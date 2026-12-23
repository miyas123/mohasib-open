//! قاعدة البيانات (SQLite): سجل العمليات + الحالة المبنية منه.
//! الحالة (الجداول بعد STATE) تُحذف وتُعاد من السجل عند تغيّر قواعدها، فلا ترحيل للبيانات.

use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};

use crate::chart;
use crate::ops::{now_ms, Cur, Envelope, Op, Rates, Sums};

/// يُرفع عند تغيير طريقة بناء الحالة: يُعاد البناء من السجل تلقائياً
pub const STATE_VERSION: &str = "7";

const LOG_SCHEMA: &str = r#"
PRAGMA journal_mode=WAL;
PRAGMA synchronous=NORMAL;
CREATE TABLE IF NOT EXISTS meta(k TEXT PRIMARY KEY, v TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS ops(
  id TEXT PRIMARY KEY,
  cseq INTEGER UNIQUE,          -- ترتيب جهاز المدير (فارغ = لم يُرفع بعد)
  lseq INTEGER NOT NULL,        -- ترتيب الإدخال على هذا الجهاز
  dev TEXT NOT NULL,
  body TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS ops_lseq ON ops(lseq);
CREATE TABLE IF NOT EXISTS devices(
  id TEXT PRIMARY KEY, name TEXT NOT NULL, key TEXT NOT NULL,
  revoked INTEGER NOT NULL DEFAULT 0, last_seen INTEGER, added INTEGER NOT NULL
);
"#;

const STATE_TABLES: &[&str] = &[
    "accounts", "journal", "jlines", "items", "stock", "moves", "warehouses", "transfers", "recipes", "productions", "customers", "sales",
    "purchases", "returns", "ret_lines", "quotes", "checks", "shifts", "currencies", "rate_log", "installments", "inst_pay", "inst_edits", "staff",
    "payroll", "assets", "depreciation", "reviewed", "voided", "settings", "entries",
];

// كل مبلغ ×100، وكل كمية ×1000، والتكلفة cost_m ×100000، وval قيمة المخزون في الدفاتر (سعر الوحدة الصغيرة قد يكون أقل من سنت).
// مبالغ المستندات لكل عملة: نص {"SYP":..,"USD":..} (ops::Sums)، وتُجمع بالدالتين sums وsums_add.
// at = تاريخ المستند، rec = وقت تسجيله الفعلي، who = الموظف الداخل برمزه أو الجهاز.
const STATE_SCHEMA: &str = r#"
CREATE TABLE accounts(id TEXT PRIMARY KEY, name TEXT NOT NULL, kind TEXT NOT NULL, parent TEXT, is_box INTEGER NOT NULL DEFAULT 0, bank INTEGER NOT NULL DEFAULT 0, system INTEGER NOT NULL DEFAULT 0, cur TEXT NOT NULL DEFAULT '', closed INTEGER NOT NULL DEFAULT 0, fixed INTEGER NOT NULL DEFAULT 0);
CREATE TABLE journal(id TEXT PRIMARY KEY, ref TEXT NOT NULL, at INTEGER NOT NULL, rec INTEGER NOT NULL, by TEXT NOT NULL, who TEXT NOT NULL, kind TEXT NOT NULL, no INTEGER, memo TEXT NOT NULL, voided INTEGER NOT NULL DEFAULT 0);
CREATE INDEX journal_at ON journal(at);
CREATE INDEX journal_ref ON journal(ref);
CREATE INDEX journal_who ON journal(who, rec);
CREATE TABLE jlines(jid TEXT NOT NULL, account TEXT NOT NULL, cur TEXT NOT NULL, amount INTEGER NOT NULL, party TEXT);
CREATE INDEX jlines_jid ON jlines(jid);
CREATE INDEX jlines_account ON jlines(account);
CREATE INDEX jlines_party ON jlines(party);
CREATE TABLE items(
  id TEXT PRIMARY KEY, name TEXT NOT NULL, unit TEXT NOT NULL, cur TEXT NOT NULL, price INTEGER NOT NULL,
  qty INTEGER NOT NULL DEFAULT 0, cost_m INTEGER NOT NULL DEFAULT 0, val INTEGER NOT NULL DEFAULT 0, barcode TEXT NOT NULL DEFAULT '', min_qty INTEGER NOT NULL DEFAULT 0,
  archived INTEGER NOT NULL DEFAULT 0, last_sale INTEGER,
  code TEXT NOT NULL DEFAULT '', category TEXT NOT NULL DEFAULT '', pack_unit TEXT NOT NULL DEFAULT '', pack_factor INTEGER NOT NULL DEFAULT 0,
  pack_barcode TEXT NOT NULL DEFAULT '', pack_price INTEGER NOT NULL DEFAULT 0, price2 INTEGER NOT NULL DEFAULT 0, price3 INTEGER NOT NULL DEFAULT 0,
  expiry TEXT NOT NULL DEFAULT '', shelf TEXT NOT NULL DEFAULT '', specs TEXT NOT NULL DEFAULT '', norm TEXT NOT NULL DEFAULT ''
);
CREATE TABLE stock(item TEXT NOT NULL, wh TEXT NOT NULL, qty INTEGER NOT NULL, PRIMARY KEY(item, wh));
-- كل دخول وخروج. ucost: تكلفة الوحدة التي دخلت بها إلى المتوسط أو خرجت منه (فارغ = بالمتوسط الحالي فلا يتغيّر). val: ما غيّرته من قيمة المخزون، ويُعكس نفسه عند الإلغاء
CREATE TABLE moves(item TEXT NOT NULL, wh TEXT NOT NULL, qty INTEGER NOT NULL, at INTEGER NOT NULL, rec INTEGER NOT NULL, ref TEXT NOT NULL, by TEXT NOT NULL, kind TEXT NOT NULL, note TEXT NOT NULL, ucost INTEGER, val INTEGER NOT NULL DEFAULT 0, voided INTEGER NOT NULL DEFAULT 0);
CREATE INDEX moves_item ON moves(item);
CREATE INDEX moves_ref ON moves(ref);
CREATE TABLE warehouses(id TEXT PRIMARY KEY, name TEXT NOT NULL, branch TEXT NOT NULL DEFAULT '');
CREATE TABLE transfers(id TEXT PRIMARY KEY, no INTEGER NOT NULL, at INTEGER NOT NULL, by TEXT NOT NULL, src TEXT NOT NULL, dst TEXT NOT NULL, lines TEXT NOT NULL, note TEXT NOT NULL, voided INTEGER NOT NULL DEFAULT 0);
CREATE TABLE recipes(id TEXT PRIMARY KEY, item TEXT NOT NULL, qty INTEGER NOT NULL, parts TEXT NOT NULL, note TEXT NOT NULL, archived INTEGER NOT NULL DEFAULT 0);
CREATE TABLE productions(id TEXT PRIMARY KEY, no INTEGER NOT NULL, at INTEGER NOT NULL, by TEXT NOT NULL, item TEXT NOT NULL, qty INTEGER NOT NULL, reverse INTEGER NOT NULL, parts TEXT NOT NULL, wh TEXT NOT NULL, cost INTEGER NOT NULL, note TEXT NOT NULL, voided INTEGER NOT NULL DEFAULT 0);
CREATE TABLE customers(
  id TEXT PRIMARY KEY, name TEXT NOT NULL, phone TEXT NOT NULL, kind TEXT NOT NULL DEFAULT 'customer', archived INTEGER NOT NULL DEFAULT 0, created INTEGER NOT NULL,
  address TEXT NOT NULL DEFAULT '', grp TEXT NOT NULL DEFAULT '', lim INTEGER NOT NULL DEFAULT 0, lim_cur TEXT NOT NULL DEFAULT '', tier INTEGER NOT NULL DEFAULT 1,
  rep TEXT NOT NULL DEFAULT '', acc_cur TEXT NOT NULL DEFAULT '', note TEXT NOT NULL DEFAULT '', norm TEXT NOT NULL DEFAULT ''
);
-- total: الصافي بعد الخصم والضريبة والنقل. paid: ما سُدّد منه نقداً عند التسجيل
CREATE TABLE sales(
  id TEXT PRIMARY KEY, no INTEGER NOT NULL, at INTEGER NOT NULL, rec INTEGER NOT NULL, by TEXT NOT NULL, who TEXT NOT NULL, rep TEXT, customer TEXT, debt INTEGER NOT NULL,
  total TEXT NOT NULL, paid TEXT NOT NULL, costs TEXT NOT NULL,
  voided INTEGER NOT NULL DEFAULT 0, lines TEXT NOT NULL, terms TEXT NOT NULL, cash TEXT, wh TEXT NOT NULL DEFAULT 'main'
);
CREATE INDEX sales_at ON sales(at);
CREATE TABLE purchases(
  id TEXT PRIMARY KEY, no INTEGER NOT NULL, at INTEGER NOT NULL, rec INTEGER NOT NULL, by TEXT NOT NULL, who TEXT NOT NULL, vendor TEXT, credit INTEGER NOT NULL,
  total TEXT NOT NULL, paid TEXT NOT NULL,
  voided INTEGER NOT NULL DEFAULT 0, lines TEXT NOT NULL, terms TEXT NOT NULL, cash TEXT, wh TEXT NOT NULL DEFAULT 'main', note TEXT NOT NULL DEFAULT ''
);
-- ref فارغ = مرتجع بلا فاتورة أصلية
CREATE TABLE returns(
  id TEXT PRIMARY KEY, no INTEGER NOT NULL, kind TEXT NOT NULL, ref TEXT NOT NULL, at INTEGER NOT NULL, rec INTEGER NOT NULL, by TEXT NOT NULL, who TEXT NOT NULL, party TEXT, credit INTEGER NOT NULL,
  total TEXT NOT NULL, taxes TEXT NOT NULL, voided INTEGER NOT NULL DEFAULT 0, lines TEXT NOT NULL, terms TEXT NOT NULL DEFAULT '{}', wh TEXT NOT NULL DEFAULT 'main'
);
CREATE INDEX returns_ref ON returns(ref);
CREATE TABLE ret_lines(ret TEXT NOT NULL, doc TEXT NOT NULL, idx INTEGER NOT NULL, item TEXT NOT NULL, qty INTEGER NOT NULL, total INTEGER NOT NULL, net INTEGER NOT NULL, cv INTEGER NOT NULL, voided INTEGER NOT NULL DEFAULT 0);
CREATE INDEX ret_lines_doc ON ret_lines(doc);
CREATE TABLE quotes(id TEXT PRIMARY KEY, no INTEGER NOT NULL, ord INTEGER NOT NULL, at INTEGER NOT NULL, by TEXT NOT NULL, who TEXT NOT NULL, party TEXT, name TEXT NOT NULL, total TEXT NOT NULL, lines TEXT NOT NULL, terms TEXT NOT NULL, valid INTEGER, cancelled INTEGER NOT NULL DEFAULT 0, doc TEXT);
CREATE TABLE checks(id TEXT PRIMARY KEY, op TEXT NOT NULL, no TEXT NOT NULL, incoming INTEGER NOT NULL, party TEXT NOT NULL, cur TEXT NOT NULL, amount INTEGER NOT NULL, bank TEXT NOT NULL, due INTEGER NOT NULL, note TEXT NOT NULL, at INTEGER NOT NULL, by TEXT NOT NULL, status TEXT NOT NULL DEFAULT 'pending', act TEXT, act_at INTEGER, to_party TEXT);
CREATE TABLE shifts(id TEXT PRIMARY KEY, no INTEGER NOT NULL, who TEXT NOT NULL, by TEXT NOT NULL, opened INTEGER NOT NULL, open TEXT NOT NULL, note TEXT NOT NULL, closed INTEGER, exp TEXT, counted TEXT, close_note TEXT);
CREATE TABLE currencies(code TEXT PRIMARY KEY, name TEXT NOT NULL, symbol TEXT NOT NULL, per INTEGER NOT NULL, auto INTEGER NOT NULL DEFAULT 0);
-- كل سعر مرّ على عملة: منه «سعر يوم التسجيل»
CREATE TABLE rate_log(cur TEXT NOT NULL, at INTEGER NOT NULL, per INTEGER NOT NULL, PRIMARY KEY(cur, at));
CREATE TABLE installments(id TEXT PRIMARY KEY, customer TEXT NOT NULL, cur TEXT NOT NULL, total INTEGER NOT NULL, count INTEGER NOT NULL, first_due INTEGER NOT NULL, note TEXT NOT NULL, at INTEGER NOT NULL, payable INTEGER NOT NULL DEFAULT 0, every INTEGER NOT NULL DEFAULT 0, doc TEXT, cancelled INTEGER NOT NULL DEFAULT 0);
CREATE TABLE inst_pay(plan TEXT NOT NULL, n INTEGER NOT NULL, ref TEXT NOT NULL, amount INTEGER NOT NULL);
CREATE TABLE inst_edits(plan TEXT NOT NULL, n INTEGER NOT NULL, due INTEGER NOT NULL, note TEXT NOT NULL, PRIMARY KEY(plan, n));
CREATE TABLE staff(
  id TEXT PRIMARY KEY, name TEXT NOT NULL, salary INTEGER NOT NULL, cur TEXT NOT NULL, active INTEGER NOT NULL, manager INTEGER NOT NULL DEFAULT 0, pin TEXT NOT NULL DEFAULT '',
  perms TEXT NOT NULL DEFAULT '', commission INTEGER NOT NULL DEFAULT 0, wh TEXT NOT NULL DEFAULT '', cash TEXT NOT NULL DEFAULT '', phone TEXT NOT NULL DEFAULT ''
);
CREATE TABLE payroll(id TEXT PRIMARY KEY, staff TEXT NOT NULL, month TEXT NOT NULL, amount INTEGER NOT NULL, deduct INTEGER NOT NULL, at INTEGER NOT NULL, voided INTEGER NOT NULL DEFAULT 0);
CREATE TABLE assets(id TEXT PRIMARY KEY, name TEXT NOT NULL, cur TEXT NOT NULL, cost INTEGER NOT NULL, salvage INTEGER NOT NULL, life INTEGER NOT NULL, bought_at INTEGER NOT NULL, disposed INTEGER NOT NULL DEFAULT 0, code TEXT NOT NULL DEFAULT '', category TEXT NOT NULL DEFAULT '');
CREATE TABLE depreciation(month TEXT NOT NULL, asset TEXT NOT NULL, amount INTEGER NOT NULL, PRIMARY KEY(month, asset));
CREATE TABLE reviewed(target TEXT PRIMARY KEY, at INTEGER NOT NULL);
CREATE TABLE voided(target TEXT PRIMARY KEY);
CREATE TABLE settings(k TEXT PRIMARY KEY, v TEXT NOT NULL);
CREATE TABLE entries(id TEXT PRIMARY KEY);
"#;

/// أعمدة الصنف كما تصل الواجهة (التكلفة لعين المدير وحده: تحذفها api.rs لغيره)
pub const ITEM_COLS: &str = "id,name,unit,cur,price,qty,(cost_m+500)/1000 AS cost,cost_m,barcode,min_qty,archived,last_sale,code,category,pack_unit,pack_factor,pack_barcode,pack_price,price2,price3,expiry,shelf,specs";

/// أعمدة نصها JSON
const JSON_COLS: &[&str] = &["lines", "terms", "parts", "total", "paid", "costs", "taxes", "open", "exp", "counted", "pay", "dr", "cr", "doc_total", "bill"];

/// sums(عملة، مبلغ) تجمع لكل عملة وحدها، وsums_add(نص، إشارة) تجمع نصوصاً سبق جمعها
fn sum_functions(conn: &Connection) -> rusqlite::Result<()> {
    use rusqlite::functions::{Aggregate, Context, FunctionFlags};
    struct Add(bool);
    impl Aggregate<Sums, String> for Add {
        fn init(&self, _: &mut Context<'_>) -> rusqlite::Result<Sums> {
            Ok(Sums::default())
        }
        fn step(&self, c: &mut Context<'_>, acc: &mut Sums) -> rusqlite::Result<()> {
            if self.0 {
                if let (Some(text), sign) = (c.get::<Option<String>>(0)?, c.get::<i64>(1)?) {
                    let s: Sums = serde_json::from_str(&text).unwrap_or_default();
                    s.iter().for_each(|(cur, v)| acc[cur] += sign * v);
                }
            } else if let (Some(Ok(cur)), Some(v)) = (c.get::<Option<String>>(0)?.map(|x| Cur::parse(&x)), c.get::<Option<i64>>(1)?) {
                acc[cur] += v;
            }
            Ok(())
        }
        fn finalize(&self, _: &mut Context<'_>, acc: Option<Sums>) -> rusqlite::Result<String> {
            Ok(serde_json::to_string(&acc.unwrap_or_default()).unwrap_or_default())
        }
    }
    let flags = FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC;
    conn.create_aggregate_function("sums", 2, flags, Add(false))?;
    conn.create_aggregate_function("sums_add", 2, flags, Add(true))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Role {
    Manager,
    Employee,
}

pub struct Store {
    pub conn: Connection,
}

pub type R<T> = Result<T, String>;

pub fn e<E: std::fmt::Display>(err: E) -> String {
    format!("خطأ في قاعدة البيانات: {err}")
}

impl Store {
    pub fn open(path: &std::path::Path) -> R<Store> {
        Self::init(Connection::open(path).map_err(e)?)
    }

    pub fn open_memory() -> R<Store> {
        Self::init(Connection::open_in_memory().map_err(e)?)
    }

    fn init(conn: Connection) -> R<Store> {
        conn.execute_batch(LOG_SCHEMA).map_err(e)?;
        sum_functions(&conn).map_err(e)?;
        let s = Store { conn };
        if s.meta("state_v").as_deref() != Some(STATE_VERSION) || s.is_stale() {
            s.tx(|s| {
                s.rebuild()?;
                s.set_meta("state_v", STATE_VERSION)
            })?;
        }
        Ok(s)
    }

    /// يحذف جداول الحالة وينشئها فارغة مع دليل الحسابات الجاهز.
    fn reset_state(&self) -> R<()> {
        for t in STATE_TABLES {
            self.conn.execute_batch(&format!("DROP TABLE IF EXISTS {t};")).map_err(e)?;
        }
        self.conn.execute_batch(STATE_SCHEMA).map_err(e)?;
        for (id, name, kind, parent, is_box) in chart::DEFAULT {
            self.conn
                .execute(
                    "INSERT INTO accounts(id,name,kind,parent,is_box,system,cur,bank) VALUES(?1,?2,?3,?4,?5,1,?6,?7)",
                    params![id, name, kind.code(), if parent.is_empty() { None } else { Some(*parent) }, *is_box as i64, chart::box_cur(id), (*id == chart::BANK) as i64],
                )
                .map_err(e)?;
        }
        self.conn.execute("INSERT INTO warehouses(id,name) VALUES('main','المستودع الرئيسي')", []).map_err(e)?;
        Ok(())
    }

    // ---------- meta ----------
    pub fn meta(&self, k: &str) -> Option<String> {
        self.conn.query_row("SELECT v FROM meta WHERE k=?1", [k], |r| r.get(0)).optional().ok().flatten()
    }

    pub fn set_meta(&self, k: &str, v: &str) -> R<()> {
        self.conn
            .execute("INSERT INTO meta(k,v) VALUES(?1,?2) ON CONFLICT(k) DO UPDATE SET v=excluded.v", params![k, v])
            .map_err(e)?;
        Ok(())
    }

    pub fn del_meta(&self, k: &str) -> R<()> {
        self.conn.execute("DELETE FROM meta WHERE k=?1", [k]).map_err(e)?;
        Ok(())
    }

    pub fn role(&self) -> Option<Role> {
        match self.meta("role").as_deref() {
            Some("manager") => Some(Role::Manager),
            Some("employee") => Some(Role::Employee),
            _ => None,
        }
    }

    pub fn device_id(&self) -> String {
        self.meta("device_id").unwrap_or_default()
    }

    pub fn device_name(&self) -> String {
        self.meta("device_name").unwrap_or_default()
    }

    pub fn setting(&self, k: &str) -> Option<String> {
        self.conn.query_row("SELECT v FROM settings WHERE k=?1", [k], |r| r.get(0)).optional().ok().flatten()
    }

    pub fn set_setting(&self, k: &str, v: &str) -> R<()> {
        self.conn.execute("INSERT OR REPLACE INTO settings(k,v) VALUES(?1,?2)", params![k, v]).map_err(e)?;
        Ok(())
    }

    pub fn rate(&self) -> i64 {
        self.setting("rate").and_then(|v| v.parse().ok()).unwrap_or(0)
    }

    /// أسعار عملات المحل مقابل الدولار
    pub fn rates(&self) -> R<Rates> {
        let mut r = Rates::syp(self.rate());
        for c in self.rows("SELECT code, per FROM currencies", [])? {
            if let Ok(cur) = Cur::parse(c["code"].as_str().unwrap_or_default()) {
                r = r.with(cur, c["per"].as_i64().unwrap_or(0));
            }
        }
        Ok(r)
    }

    // ---------- سجل العمليات ----------
    fn next_lseq(&self) -> R<i64> {
        self.conn.query_row("SELECT COALESCE(MAX(lseq),0)+1 FROM ops", [], |r| r.get(0)).map_err(e)
    }

    pub fn max_cseq(&self) -> R<i64> {
        self.conn.query_row("SELECT COALESCE(MAX(cseq),0) FROM ops", [], |r| r.get(0)).map_err(e)
    }

    pub fn has_op(&self, id: &str) -> R<bool> {
        Ok(self.conn.query_row("SELECT 1 FROM ops WHERE id=?1", [id], |_| Ok(())).optional().map_err(e)?.is_some())
    }

    /// عملية جديدة من هذا الجهاز: تُسجَّل وتُطبَّق فوراً.
    pub fn record(&self, op: Op) -> R<Envelope> {
        self.record_at(op, None, None)
    }

    /// `at`: تاريخ المستند إن اختاره المدير. `staff`: (معرّف، اسم) الموظف الداخل برمزه.
    pub fn record_at(&self, op: Op, at: Option<i64>, staff: Option<(String, String)>) -> R<Envelope> {
        let now = now_ms();
        let (staff, by) = match staff {
            Some((id, name)) => (Some(id), name),
            None => (None, self.device_name()),
        };
        let env = Envelope { id: crate::ops::new_id(), dev: self.device_id(), by, at: at.unwrap_or(now), rec: at.filter(|a| *a != now).map(|_| now), staff, op };
        let canonical = self.role() == Some(Role::Manager);
        self.insert(&env, canonical)?;
        self.apply(&env)?;
        Ok(env)
    }

    pub fn insert(&self, env: &Envelope, canonical: bool) -> R<()> {
        let body = serde_json::to_string(env).map_err(e)?;
        let lseq = self.next_lseq()?;
        let cseq: Option<i64> = if canonical { Some(self.max_cseq()? + 1) } else { None };
        self.conn
            .execute("INSERT INTO ops(id,cseq,lseq,dev,body) VALUES(?1,?2,?3,?4,?5)", params![env.id, cseq, lseq, env.dev, body])
            .map_err(e)?;
        Ok(())
    }

    pub fn insert_from_manager(&self, cseq: i64, env: &Envelope) -> R<()> {
        let n = self.conn.execute("UPDATE ops SET cseq=?1 WHERE id=?2", params![cseq, env.id]).map_err(e)?;
        if n == 0 {
            let body = serde_json::to_string(env).map_err(e)?;
            let lseq = self.next_lseq()?;
            self.conn
                .execute("INSERT INTO ops(id,cseq,lseq,dev,body) VALUES(?1,?2,?3,?4,?5)", params![env.id, cseq, lseq, env.dev, body])
                .map_err(e)?;
        }
        Ok(())
    }

    pub(crate) fn envs(&self, sql: &str, p: impl rusqlite::Params) -> R<Vec<Envelope>> {
        let mut st = self.conn.prepare(sql).map_err(e)?;
        let rows = st.query_map(p, |r| r.get::<_, String>(0)).map_err(e)?;
        let mut out = vec![];
        for b in rows {
            out.push(serde_json::from_str(&b.map_err(e)?).map_err(e)?);
        }
        Ok(out)
    }

    pub fn pending(&self) -> R<Vec<Envelope>> {
        self.envs("SELECT body FROM ops WHERE cseq IS NULL ORDER BY lseq", [])
    }

    pub fn pending_count(&self) -> i64 {
        self.conn.query_row("SELECT COUNT(*) FROM ops WHERE cseq IS NULL", [], |r| r.get(0)).unwrap_or(0)
    }

    pub fn ops_after(&self, since: i64, limit: i64) -> R<Vec<(i64, Envelope)>> {
        let mut st = self.conn.prepare("SELECT cseq, body FROM ops WHERE cseq > ?1 ORDER BY cseq LIMIT ?2").map_err(e)?;
        let rows = st.query_map(params![since, limit], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))).map_err(e)?;
        let mut out = vec![];
        for row in rows {
            let (c, b) = row.map_err(e)?;
            out.push((c, serde_json::from_str(&b).map_err(e)?));
        }
        Ok(out)
    }

    pub fn all_ops(&self) -> R<Vec<Envelope>> {
        self.envs("SELECT body FROM ops ORDER BY cseq IS NULL, cseq, lseq", [])
    }

    pub fn op(&self, id: &str) -> R<Option<Envelope>> {
        Ok(self.envs("SELECT body FROM ops WHERE id=?1", [id])?.into_iter().next())
    }

    pub fn op_kind(&self, id: &str) -> R<Option<Op>> {
        Ok(self.op(id)?.map(|e| e.op))
    }

    fn replay(&self) -> R<()> {
        for env in self.all_ops()? {
            self.apply(&env)?;
        }
        Ok(())
    }

    /// يعيد بناء الحالة كلها من السجل.
    pub fn rebuild(&self) -> R<()> {
        self.reset_state()?;
        self.replay()?;
        self.del_meta("stale")
    }

    /// في السجل عمليات لم تدخل الحالة بعد (وصلت صفحة من عدة صفحات): تُبنى قبل أي قراءة
    pub fn is_stale(&self) -> bool {
        self.meta("stale").is_some()
    }

    pub fn tx<T>(&self, f: impl FnOnce(&Store) -> R<T>) -> R<T> {
        let nested = !self.conn.is_autocommit();
        if nested {
            return f(self);
        }
        self.conn.execute_batch("BEGIN IMMEDIATE").map_err(e)?;
        match f(self) {
            Ok(v) => {
                self.conn.execute_batch("COMMIT").map_err(e)?;
                Ok(v)
            }
            Err(err) => {
                let _ = self.conn.execute_batch("ROLLBACK");
                Err(err)
            }
        }
    }

    // ---------- استعلامات عامة ----------
    pub fn rows(&self, sql: &str, p: impl rusqlite::Params) -> R<Vec<Value>> {
        let mut st = self.conn.prepare(sql).map_err(e)?;
        let names: Vec<String> = st.column_names().map(|s| s.to_string()).collect();
        let rows = st
            .query_map(p, |r| {
                let mut o = serde_json::Map::new();
                for (i, n) in names.iter().enumerate() {
                    let v = match r.get_ref(i)? {
                        rusqlite::types::ValueRef::Null => Value::Null,
                        rusqlite::types::ValueRef::Integer(x) => json!(x),
                        rusqlite::types::ValueRef::Real(x) => json!(x),
                        rusqlite::types::ValueRef::Text(t) => {
                            let s = String::from_utf8_lossy(t).to_string();
                            if JSON_COLS.contains(&n.as_str()) { serde_json::from_str(&s).unwrap_or(Value::String(s)) } else { Value::String(s) }
                        }
                        rusqlite::types::ValueRef::Blob(_) => Value::Null,
                    };
                    o.insert(n.clone(), v);
                }
                Ok(Value::Object(o))
            })
            .map_err(e)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(e)
    }

    pub fn row(&self, sql: &str, p: impl rusqlite::Params) -> R<Option<Value>> {
        Ok(self.rows(sql, p)?.into_iter().next())
    }

    pub fn int(&self, sql: &str, p: impl rusqlite::Params) -> R<i64> {
        self.conn.query_row(sql, p, |r| r.get::<_, Option<i64>>(0)).map(|v| v.unwrap_or(0)).map_err(e)
    }

    pub fn is_voided(&self, id: &str) -> bool {
        self.int("SELECT COUNT(*) FROM voided WHERE target=?1", [id]).unwrap_or(0) > 0
    }

    // ---------- الأصناف ----------
    pub fn item(&self, id: &str) -> R<Option<Value>> {
        self.row(&format!("SELECT {ITEM_COLS} FROM items WHERE id=?1"), [id])
    }

    /// بحث بكل كلمات النص (بلا فرق بين أشكال الحروف)، أو بالباركود كاملاً
    pub fn items(&self, q: &str, include_archived: bool) -> R<Vec<Value>> {
        let (cond, words) = search(q);
        let mut p: Vec<String> = vec![q.trim().to_string()];
        p.extend(words);
        let mut list = self.rows(
            &format!(
                "SELECT {ITEM_COLS} FROM items WHERE (({cond}) OR (?1<>'' AND (barcode=?1 OR pack_barcode=?1))) {} ORDER BY archived, name",
                if include_archived { "" } else { "AND archived=0" }
            ),
            rusqlite::params_from_iter(p),
        )?;
        let multi = self.int("SELECT COUNT(*) FROM warehouses", [])? > 1;
        if multi {
            for it in list.iter_mut() {
                let id = it["id"].as_str().unwrap_or_default().to_string();
                it["stock"] = json!(self.rows(
                    "SELECT s.wh, w.name, s.qty FROM stock s JOIN warehouses w ON w.id=s.wh WHERE s.item=?1 AND s.qty<>0 ORDER BY w.name",
                    [id]
                )?);
            }
        }
        Ok(list)
    }

    pub fn warehouses(&self) -> R<Vec<Value>> {
        self.rows("SELECT id,name,branch FROM warehouses ORDER BY id<>'main', name", [])
    }

    // ---------- الأطراف (زبائن وموردون) ----------
    pub fn customer_exists(&self, id: &str) -> bool {
        self.int("SELECT COUNT(*) FROM customers WHERE id=?1", [id]).unwrap_or(0) > 0
    }

    /// (ما على الطرف زبوناً، ما له مورداً)
    pub fn party_balances(&self, party: &str) -> R<(Sums, Sums)> {
        let r = self
            .row(
                "SELECT sums(l.cur, CASE WHEN l.account=?2 THEN l.amount END) AS total, sums(l.cur, CASE WHEN l.account=?3 THEN -l.amount END) AS pay
                 FROM jlines l JOIN journal j ON j.id=l.jid WHERE j.voided=0 AND l.party=?1",
                params![party, chart::RECEIVABLE, chart::PAYABLE],
            )?
            .unwrap_or_default();
        Ok((Sums::of(&r["total"]), Sums::of(&r["pay"])))
    }

    /// رصيد الطرف كما تعرضه الواجهة
    pub fn party_balance(&self, party: &str) -> R<Value> {
        let (total, pay) = self.party_balances(party)?;
        Ok(json!({"total": total, "pay": pay}))
    }

    /// kind: "" = الكل، "customer" = الزبائن، "vendor" = الموردون
    pub fn customers(&self, q: &str, kind: &str) -> R<Vec<Value>> {
        let (cond, words) = search(q);
        let mut p: Vec<String> = vec![kind.to_string()];
        p.extend(words);
        self.rows(
            &format!(
                "SELECT c.id, c.name, c.phone, c.kind, c.address, c.grp, c.lim, c.lim_cur, c.tier, c.rep, c.acc_cur, c.note,
                   sums(l.cur, CASE WHEN l.account='{ar}' THEN l.amount END) AS total,
                   sums(l.cur, CASE WHEN l.account='{ap}' THEN -l.amount END) AS pay
                 FROM customers c
                 LEFT JOIN jlines l ON l.party=c.id AND l.jid IN (SELECT id FROM journal WHERE voided=0)
                 WHERE c.archived=0 AND ({cond}) AND (?1='' OR c.kind=?1 OR c.kind='both')
                 GROUP BY c.id ORDER BY (total<>'{{}}' OR pay<>'{{}}') DESC, c.name",
                ar = chart::RECEIVABLE,
                ap = chart::PAYABLE,
            ),
            rusqlite::params_from_iter(p),
        )
    }

    /// (ذمم الزبائن، ذمم الموردين)
    pub fn totals_ar_ap(&self) -> R<(Sums, Sums)> {
        let r = self
            .row(
                "SELECT sums(l.cur, CASE WHEN l.account=?1 THEN l.amount END) AS total, sums(l.cur, CASE WHEN l.account=?2 THEN -l.amount END) AS pay
                 FROM jlines l JOIN journal j ON j.id=l.jid WHERE j.voided=0",
                params![chart::RECEIVABLE, chart::PAYABLE],
            )?
            .unwrap_or_default();
        Ok((Sums::of(&r["total"]), Sums::of(&r["pay"])))
    }

    /// كشف الطرف: حركات الذمم (المدينة والدائنة) في فترة، مع رصيد أول المدة والرصيد الحالي
    pub fn customer(&self, id: &str, from: i64, to: i64) -> R<Option<Value>> {
        let Some(mut c) = self.row("SELECT id,name,phone,kind,archived,address,grp,lim,lim_cur,tier,rep,acc_cur,note FROM customers WHERE id=?1", [id])? else {
            return Ok(None);
        };
        let (total, pay) = self.party_balances(id)?;
        let entries = self.rows(
            "SELECT j.id, j.ref, j.kind, j.no, l.cur, CASE WHEN l.account=?2 THEN l.amount ELSE -l.amount END AS amount,
                    CASE WHEN l.account=?2 THEN 'r' ELSE 'p' END AS side,
                    j.at, j.memo AS note, j.by, j.voided
             FROM jlines l JOIN journal j ON j.id=l.jid
             WHERE l.party=?1 AND l.account IN (?2, ?3) AND j.at>=?4 AND j.at<=?5 ORDER BY j.at DESC, j.rec DESC, j.id LIMIT 2000",
            params![id, chart::RECEIVABLE, chart::PAYABLE, from, to],
        )?;
        // رصيد أول المدة: ما على الطرف ناقص ما له
        let open = self.row(
            "SELECT sums(l.cur, l.amount) AS open
             FROM jlines l JOIN journal j ON j.id=l.jid WHERE j.voided=0 AND l.party=?1 AND l.account IN (?2, ?3) AND j.at<?4",
            params![id, chart::RECEIVABLE, chart::PAYABLE, from],
        )?;
        c["total"] = json!(total);
        c["pay"] = json!(pay);
        c["entries"] = json!(entries);
        c["open"] = open.unwrap_or_default()["open"].clone();
        c["installments"] = json!(crate::reports::installments_for(self, id)?);
        Ok(Some(c))
    }

    /// `who`: مبيعات مستخدم واحد
    pub fn sales(&self, limit: i64, who: Option<&str>) -> R<Vec<Value>> {
        self.rows(
            "SELECT s.id,s.no,s.at,s.by,s.customer,c.name AS customer_name,s.debt,s.total,s.paid,s.voided,s.lines,s.terms,s.cash,s.wh,
                    (SELECT COUNT(*) FROM returns r WHERE r.ref=s.id AND r.voided=0) AS returns
             FROM sales s LEFT JOIN customers c ON c.id=s.customer WHERE (?2 IS NULL OR s.who=?2) ORDER BY s.at DESC, s.no DESC LIMIT ?1",
            params![limit, who],
        )
        .map(|v| v.into_iter().map(bools(&["debt", "voided"])).collect())
    }

    pub fn sale(&self, id: &str) -> R<Option<Value>> {
        Ok(self
            .row(
                "SELECT s.id,s.no,s.at,s.by,s.who,s.rep,s.customer,c.name AS customer_name,c.phone AS customer_phone,c.address AS customer_address,
                        s.debt,s.total,s.paid,s.voided,s.lines,s.terms,s.cash,s.wh
                 FROM sales s LEFT JOIN customers c ON c.id=s.customer WHERE s.id=?1",
                [id],
            )?
            .map(bools(&["debt", "voided"])))
    }

    pub fn purchases(&self, limit: i64) -> R<Vec<Value>> {
        self.rows(
            "SELECT p.id,p.no,p.at,p.by,p.vendor,c.name AS vendor_name,p.credit,p.total,p.paid,p.voided,p.lines,p.terms,p.cash,p.wh,p.note,
                    (SELECT COUNT(*) FROM returns r WHERE r.ref=p.id AND r.voided=0) AS returns
             FROM purchases p LEFT JOIN customers c ON c.id=p.vendor ORDER BY p.at DESC, p.no DESC LIMIT ?1",
            [limit],
        )
        .map(|v| v.into_iter().map(bools(&["credit", "voided"])).collect())
    }

    pub fn purchase(&self, id: &str) -> R<Option<Value>> {
        Ok(self
            .row(
                "SELECT p.id,p.no,p.at,p.by,p.who,p.vendor,c.name AS vendor_name,c.phone AS vendor_phone,c.address AS vendor_address,
                        p.credit,p.total,p.paid,p.voided,p.lines,p.terms,p.cash,p.wh,p.note
                 FROM purchases p LEFT JOIN customers c ON c.id=p.vendor WHERE p.id=?1",
                [id],
            )?
            .map(bools(&["credit", "voided"])))
    }

    /// who: مبيعات موظف واحد
    pub fn sales_total_since(&self, since: i64, who: Option<&str>) -> R<Value> {
        Ok(self
            .row("SELECT COUNT(*) AS count, sums_add(total, 1) AS total FROM sales WHERE voided=0 AND at>=?1 AND (?2 IS NULL OR who=?2)", params![since, who])?
            .unwrap_or_default())
    }

    // ---------- الأجهزة (المدير) ----------
    pub fn devices(&self) -> R<Vec<Value>> {
        self.rows("SELECT id,name,revoked,last_seen,added FROM devices ORDER BY added", [])
            .map(|v| v.into_iter().map(bools(&["revoked"])).collect())
    }

    /// مفاتيح كل الأجهزة المربوطة (والموقوفة أيضاً لتصلها رسالة الإيقاف)
    pub fn device_keys(&self) -> R<Vec<String>> {
        let mut st = self.conn.prepare("SELECT key FROM devices").map_err(e)?;
        let keys = st.query_map([], |r| r.get(0)).map_err(e)?.collect::<Result<Vec<String>, _>>().map_err(e);
        keys
    }

    pub fn device_key(&self, id: &str) -> R<Option<(String, bool)>> {
        self.conn
            .query_row("SELECT key, revoked FROM devices WHERE id=?1", [id], |r| Ok((r.get(0)?, r.get::<_, i64>(1)? != 0)))
            .optional()
            .map_err(e)
    }
}

/// شرط بحث: كل كلمة في عمود norm. المعاملات تبدأ من ?2
fn search(q: &str) -> (String, Vec<String>) {
    let words: Vec<String> = crate::money::fold(q.trim()).split_whitespace().map(|w| format!("%{w}%")).collect();
    if words.is_empty() {
        return ("1".into(), vec![]);
    }
    ((0..words.len()).map(|i| format!("norm LIKE ?{}", i + 2)).collect::<Vec<_>>().join(" AND "), words)
}

/// يحوّل أعمدة 0/1 إلى true/false في الناتج
pub fn bools(keys: &'static [&'static str]) -> impl Fn(Value) -> Value {
    move |mut v| {
        for k in keys {
            if let Some(n) = v.get(*k).and_then(|x| x.as_i64()) {
                v[*k] = json!(n != 0);
            }
        }
        v
    }
}
