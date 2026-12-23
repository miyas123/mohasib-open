//! Every command of the application. The interface, tests and other programs call [`App::call`] with a command name and JSON.
//! Each command is described in `docs/API.md`.
//!
//! أوامر الواجهة: كل ما تطلبه الشاشات يمر من هنا (call("اسم_الأمر", {...})).

use std::path::Path;
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use serde_json::{json, Value};

use crate::auto::{self, Auto};
use crate::chart;
use crate::money::{mul_div, parse_amount, parse_qty};
use crate::ops::{new_id, now_ms, AccKind, Cur, Envelope, ItemMore, JLine, Op, PartyKind, PartyMore, Rates, RetLine, StaffMore, Sums};
use crate::reports;
use crate::store::{Role, Store};
use crate::sync::{self, validate};
use crate::users::{self, User};
use crate::views;

type R<T> = Result<T, String>;

/// Version of the core, from `Cargo.toml`.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// مزامنة تلقائية كل 20 ثانية على جهاز الموظف
const SYNC_EVERY: Duration = Duration::from_secs(20);

/// Commands that change nothing, so they do not trigger a sync.
///
/// أوامر لا تغيّر شيئاً (لا تستدعي مزامنة)
const READ_ONLY: &[&str] = &[
    "status", "users", "login", "logout", "items", "item_get", "item_card", "categories", "scan", "barcode_new", "customers", "customer", "sale_calc", "sales", "sale_get",
    "doc_get", "invoices", "quotes", "purchases", "purchase_get", "transfers", "recipes", "productions", "devices", "sync", "backup_export", "pair_code", "warehouses",
    "accounts", "boxes", "currencies", "checks", "shifts", "installments", "vouchers", "voucher_get", "staff", "staff_names", "assets", "review_queue", "audit", "dashboard",
    "alerts", "report", "rejected_clear",
];

fn this_month() -> String {
    crate::backup::date_string(now_ms())[..7].to_string()
}

#[derive(Default)]
struct SyncState {
    running: bool,
    last_error: Option<String>,
}

/// من دخل على هذا الجهاز
#[derive(Default)]
struct Login {
    session: Option<String>,
    /// صاحب المحل أدخل رمزه
    unlocked: bool,
    fails: u32,
    failed_at: i64,
}

/// The application: the store, who is signed in, and the background services. Open one per data folder and share it through [`Arc`].
pub struct App {
    /// The database. Lock it only for a short time: every command needs it.
    pub store: Arc<Mutex<Store>>,
    /// Background work of the manager's device.
    pub auto: Arc<Auto>,
    port_pref: u16,
    server_port: Mutex<Option<u16>>,
    sync_tx: Mutex<Option<Sender<()>>>,
    sync_state: Arc<Mutex<SyncState>>,
    /// مزامنة واحدة في كل مرة على جهاز الموظف (التلقائية و«مزامنة الآن»)
    sync_one: Arc<Mutex<()>>,
    /// يوقظ دورة جهاز المدير (أسعار العملات، والنسخة اليومية)
    auto_tx: Mutex<Option<Sender<()>>>,
    login: Mutex<Login>,
}

/// Argument `k` as trimmed text; numbers become text, and anything else is empty.
pub(crate) fn s(args: &Value, k: &str) -> String {
    match &args[k] {
        Value::String(v) => v.trim().to_string(),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    }
}

/// Like [`s`], but `None` when empty.
pub(crate) fn opt(args: &Value, k: &str) -> Option<String> {
    let v = s(args, k);
    if v.is_empty() { None } else { Some(v) }
}

impl App {
    /// Opens (or creates) the database in `dir`, without the timed background work: for tests and embedding.
    /// `port_pref` is the first TCP port to try for the sync service of a manager's device.
    ///
    /// للاختبارات: بلا دورة تلقائية. البرنامج نفسه يستخدم `open_with`.
    pub fn open(dir: &Path, port_pref: u16) -> R<Arc<App>> {
        Self::open_with(dir, port_pref, auto::Config { auto: false, ..Default::default() })
    }

    /// Like [`App::open`], with background work as set in `cfg`: currency rates and the daily copy.
    pub fn open_with(dir: &Path, port_pref: u16, cfg: auto::Config) -> R<Arc<App>> {
        std::fs::create_dir_all(dir).map_err(|e| format!("تعذر إنشاء مجلد البيانات: {e}"))?;
        let store = Store::open(&dir.join("mohasib.db"))?;
        Ok(Self::with_store(store, port_pref, cfg))
    }

    /// Builds the application on a store that is already open, and starts its services.
    pub fn with_store(store: Store, port_pref: u16, cfg: auto::Config) -> Arc<App> {
        let session = if store.role() == Some(Role::Employee) { store.meta("session") } else { None };
        let app = Arc::new(App {
            login: Mutex::new(Login { session, ..Default::default() }),
            store: Arc::new(Mutex::new(store)),
            auto: Auto::new(cfg),
            port_pref,
            server_port: Mutex::new(None),
            sync_tx: Mutex::new(None),
            sync_state: Arc::new(Mutex::new(SyncState::default())),
            sync_one: Arc::new(Mutex::new(())),
            auto_tx: Mutex::new(None),
        });
        app.start_services();
        app
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Store> {
        let st = self.store.lock().unwrap_or_else(|p| p.into_inner());
        if st.is_stale() {
            let _ = st.tx(|s| s.rebuild()); // إن تعذّر تبقى الحالة السابقة كاملة، ويُعاد عند القراءة التالية
        }
        st
    }

    /// المدير: يشغّل خادم المزامنة المحلية ودورته التلقائية. الموظف: يشغّل المزامنة التلقائية.
    fn start_services(self: &Arc<Self>) {
        let role = self.lock().role();
        match role {
            Some(Role::Manager) => {
                let mut port = self.server_port.lock().unwrap();
                if port.is_none() {
                    match sync::start_server(self.store.clone(), self.port_pref) {
                        Ok(p) => *port = Some(p),
                        Err(e) => self.sync_state.lock().unwrap().last_error = Some(e),
                    }
                }
                drop(port);
                self.start_auto();
            }
            Some(Role::Employee) => {
                let mut tx_slot = self.sync_tx.lock().unwrap();
                if tx_slot.is_none() {
                    let (tx, rx) = channel::<()>();
                    *tx_slot = Some(tx);
                    let (store, state, one) = (self.store.clone(), self.sync_state.clone(), self.sync_one.clone());
                    std::thread::spawn(move || loop {
                        match rx.recv_timeout(SYNC_EVERY) {
                            Ok(()) | Err(RecvTimeoutError::Timeout) => {}
                            Err(RecvTimeoutError::Disconnected) => return,
                        }
                        while rx.try_recv().is_ok() {}
                        let _g = one.lock().unwrap_or_else(|p| p.into_inner());
                        let _ = Self::run_sync(&store, &state);
                    });
                }
            }
            None => {}
        }
    }

    /// دورة جهاز المدير: كل دقيقة وبعد كل تغيير. auto.rs يقرر ما يلزم.
    fn start_auto(self: &Arc<Self>) {
        if !self.auto.cfg.auto {
            return;
        }
        let mut slot = self.auto_tx.lock().unwrap();
        if slot.is_some() {
            return;
        }
        let (tx, rx) = channel::<()>();
        let _ = tx.send(()); // دورة أولى فور التشغيل
        *slot = Some(tx);
        let (store, auto) = (self.store.clone(), self.auto.clone());
        std::thread::spawn(move || loop {
            match rx.recv_timeout(auto::TICK) {
                Ok(()) | Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            while rx.try_recv().is_ok() {}
            auto.tick(&store);
        });
    }

    fn trigger_auto(&self) {
        if let Some(tx) = self.auto_tx.lock().unwrap().as_ref() {
            let _ = tx.send(());
        }
    }

    /// مزامنة جهاز الموظف مع جهاز المدير على الواي فاي
    fn run_sync(store: &Mutex<Store>, state: &Mutex<SyncState>) -> R<sync::SyncOutcome> {
        state.lock().unwrap().running = true;
        let res = sync::sync_once(store);
        let mut st = state.lock().unwrap();
        st.running = false;
        st.last_error = res.as_ref().err().cloned();
        res
    }

    fn trigger_sync(&self) {
        if let Some(tx) = self.sync_tx.lock().unwrap().as_ref() {
            let _ = tx.send(());
        }
    }
}

/// The permission a command needs: `Some("")` for any user, `None` for the manager only. A new command that employees may use is added here.
///
/// الصلاحية التي يحتاجها الأمر: Some("") = كل مستخدم، None = المدير وحده.
/// والعملية نفسها تُفحص ثانيةً عند تسجيلها (Cx::record_at) وعند وصولها إلى المدير (sync.rs).
fn perm_of(cmd: &str) -> Option<&'static str> {
    Some(match cmd {
        "items" | "item_get" | "categories" | "scan" | "customers" | "customer" | "customer_save" | "sale" | "sale_calc" | "sales" | "sale_get" | "doc_get"
        | "invoices" | "payment" | "warehouses" | "boxes" | "sync" | "quotes" | "quote_save" | "quote_cancel" | "shift_open" | "shift_close" | "shifts"
        | "currencies" | "staff_names" | "vouchers" | "voucher_get" | "dashboard" | "report" | "rejected_clear" | "installments" => "",
        "sale_return" => "return",
        "free_return" => "", // «return» أو «purchase» حسب نوعه
        "purchase" | "purchases" | "purchase_get" | "purchase_return" => "purchase",
        "expense" => "expense",
        "void" => "delete",
        _ => return None,
    })
}

/// ما يبقى للموظف في وضع «المستودع فقط» (السعر والكمية)
const STOCK_VIEW: &[&str] = &["items", "item_get", "categories", "scan", "warehouses", "currencies", "sync", "rejected_clear"];
/// تقارير الموظف: يومه هو، والبقية بصلاحية «التقارير»
const STAFF_REPORTS: &[&str] = &["daily", "low_stock", "expiry", "slow", "aging", "installments", "overdue"];

/// بقية الإعدادات التي يحفظها أمر settings بالاسم
const SETTINGS: &[&str] = &["base_cur", "doc_cur", "tax_no", "tax_pct", "footer", "logo", "lock", "staff_view", "remind_on", "remind_days", "remind_time", "remind_text"];

/// العملة التي يُسجَّل بها دين الطرف: الدولار (يتغير بالليرة مع سعره)، أو عملة أخرى (ثابت بها)، أو فارغ (كل دين بعملته)
fn acc_cur(st: &Store, party: &str) -> R<String> {
    Ok(st.row("SELECT acc_cur FROM customers WHERE id=?1", [party])?.map(|p| s(&p, "acc_cur")).unwrap_or_default())
}

/// دين يُسجَّل بعملة ربطه `to` بسعر اليوم («-» أو فارغ = كما كُتب)، ويبقى المبلغ المكتوب وسعره في البيان
fn linked(st: &Store, to: &str, cur: Cur, amount: i64, note: String) -> R<(Cur, i64, String)> {
    let to = if to.is_empty() || to == "-" { cur } else { Cur::parse(to)? };
    if to == cur {
        return Ok((cur, amount, note));
    }
    let v = st.rates()?.need(amount, cur, to)?;
    if v == 0 {
        return Err("المبلغ صغير جداً بهذه العملة".into());
    }
    let was = format!("{} بسعر اليوم", reports::money(amount, &cur));
    Ok((to, v, if note.is_empty() { was } else { format!("{note} ({was})") }))
}

/// يحوّل رصيد الطرف القائم إلى عملة ربطه بسعر اليوم، بقيد واحد يمكن إلغاؤه
fn relink(st: &Store, cx: &Cx, party: &str, to: Cur) -> R<()> {
    if reports::installments_for(st, party)?.iter().any(|p| p["cur"] != to.code() && p["left"].as_i64().unwrap_or(0) > 0) {
        return Err("على هذا الحساب أقساط بعملة أخرى. ألغِ خطتها أو سدّدها أولاً، أو اترك رصيده الحالي كما هو".into());
    }
    let (owes, owed) = st.party_balances(party)?;
    let (rates, mut lines, mut was) = (st.rates()?, vec![], vec![]);
    for (account, sums, sign) in [(chart::RECEIVABLE, owes, 1), (chart::PAYABLE, owed, -1)] {
        for (cur, v) in sums.iter().filter(|x| x.0 != to) {
            let new = rates.need(v, cur, to)?;
            if new == 0 {
                continue;
            }
            was.push(reports::money(v.abs(), &cur));
            for (account, cur, amount, party) in [(account, cur, -v, Some(party)), (chart::EXCHANGE, cur, v, None), (account, to, new, Some(party)), (chart::EXCHANGE, to, -new, None)] {
                lines.push(JLine { account: account.into(), cur, amount: amount * sign, party: party.map(String::from) });
            }
        }
    }
    if !lines.is_empty() {
        cx.record(st, Op::Journal { memo: format!("ربط الرصيد: {} بسعر اليوم", was.join(" + ")), lines })?;
    }
    Ok(())
}

const MANAGER_ONLY: &str = "هذا الإجراء من جهاز المدير فقط";
/// Start of the message for negative stock. The interface asks the user, then sends the request again with `force`.
///
/// رسالة تبدأ بهذا: الواجهة تسأل إن كان يريد المتابعة، ثم تعيد الطلب مع force
pub(crate) const NEGATIVE: &str = "سيصبح المخزون سالباً";

/// Who runs the command, the document date they chose, and whether they confirmed the warnings.
///
/// من ينفّذ الأمر، والتاريخ الذي اختاره للمستند
pub(crate) struct Cx {
    pub user: User,
    pub at: Option<i64>,
    /// سُئل المستخدم عن التنبيه (مخزون أو صندوق سالب...) واختار المتابعة
    pub force: bool,
}

impl Cx {
    /// Reads the `date` and `force` arguments. Only the manager can choose a date, and not a future one.
    ///
    /// تاريخ المستند يختاره المدير: تاريخ اليوم أو قبله (بساعة الآن)
    pub fn new(user: User, a: &Value) -> R<Cx> {
        let at = match opt(a, "date") {
            None => None,
            Some(_) if !user.manager => return Err("تاريخ المستند يغيّره المدير فقط".into()),
            Some(d) => {
                let (now, day) = (now_ms(), reports::parse_date(&d)?);
                let today = reports::day_start(now);
                if day > today {
                    return Err("تاريخ المستند في المستقبل".into());
                }
                (day < today).then(|| day + (now - today))
            }
        };
        Ok(Cx { user, at, force: a["force"].as_bool().unwrap_or(false) })
    }

    /// Checks an operation, records it and returns its id. Every command that changes something ends here.
    ///
    /// تسجيل عملية بعد فحصها
    pub fn record(&self, st: &Store, op: Op) -> R<String> {
        self.record_at(st, op, self.at)
    }

    /// Like [`Cx::record`], with an explicit document date.
    pub fn record_at(&self, st: &Store, op: Op, at: Option<i64>) -> R<String> {
        validate(&op)?;
        if !self.user.manager {
            self.user.need(op.employee_perm().ok_or(MANAGER_ONLY)?)?;
        }
        if op.voidable() || matches!(op, Op::PriceChange { .. } | Op::AssetBuy { .. } | Op::AssetDispose { .. } | Op::Depreciate { .. }) {
            reports::check_lock(st, at.unwrap_or_else(now_ms))?;
        }
        // المرتجع والإلغاء لا يُسأل عنهما: يردّان ما سُجّل
        let spends = matches!(
            op,
            Op::Expense { .. } | Op::VendorPayment { back: false, .. } | Op::Payment { back: true, .. } | Op::Purchase { .. } | Op::SalaryPay { .. } | Op::Advance { .. }
                | Op::Transfer { .. } | Op::Exchange { .. } | Op::AssetBuy { .. } | Op::CheckAct { .. }
        );
        st.tx(|st| {
            let id = st.record_at(op, at, self.user.staff.clone())?.id;
            if spends && !self.force {
                self.box_enough(st, &id)?;
            }
            Ok(id)
        })
    }

    /// يرفض عملية جعلت صندوقاً سالباً (وتُلغى معها)، حتى يؤكد المستخدم
    fn box_enough(&self, st: &Store, id: &str) -> R<()> {
        let left = st.row(
            "SELECT a.name, o.cur, (SELECT SUM(l.amount) FROM jlines l JOIN journal j ON j.id=l.jid WHERE j.voided=0 AND l.account=o.account AND l.cur=o.cur) AS total
             FROM (SELECT account, cur FROM jlines WHERE jid=?1 GROUP BY account, cur HAVING SUM(amount)<0) o JOIN accounts a ON a.id=o.account WHERE a.is_box=1 AND total<0 LIMIT 1",
            [id],
        )?;
        match left {
            Some(b) => Err(format!("سيصبح الصندوق سالباً: «{}» {}", s(&b, "name"), reports::money(b["total"].as_i64().unwrap_or(0), &Cur::parse(&s(&b, "cur"))?))),
            None => Ok(()),
        }
    }

    /// Author of the operations: the signed-in staff member, otherwise the device.
    ///
    /// صاحب العمليات: الموظف الداخل، وإلا الجهاز
    pub fn who(&self, st: &Store) -> String {
        self.user.staff.as_ref().map(|s| s.0.clone()).unwrap_or_else(|| st.device_id())
    }

    /// Checks that a document can be voided or edited, and returns it. `force` skips the stock check.
    ///
    /// يفحص أن المستند يقبل الإلغاء (أو التعديل) ويعيده. `force`: لا يفحص المخزون
    pub fn can_void(&self, st: &Store, id: &str, force: bool) -> R<Envelope> {
        let env = st.op(id)?.ok_or("العملية غير موجودة")?;
        if !env.op.voidable() {
            return Err("لا يمكن إلغاء هذه العملية".into());
        }
        if !self.user.manager && !env.op.staff_voidable() {
            return Err(MANAGER_ONLY.into());
        }
        if st.is_voided(id) {
            return Err("العملية ملغاة مسبقاً".into());
        }
        if st.int("SELECT COUNT(*) FROM returns WHERE ref=?1 AND voided=0", [id])? > 0 {
            return Err("للفاتورة مرتجعات. ألغِ المرتجعات أولاً".into());
        }
        reports::check_lock(st, env.at)?;
        match &env.op {
            Op::CheckAdd { id: check, .. } if st.int("SELECT COUNT(*) FROM checks WHERE id=?1 AND status<>'pending'", [check])? > 0 => {
                return Err("تراجع عن آخر إجراء على الشيك أولاً".into());
            }
            Op::CheckAct { check, .. } if st.int("SELECT COUNT(*) FROM checks WHERE id=?1 AND act=?2", [check.as_str(), id])? == 0 => {
                return Err("تراجع عن آخر إجراء على الشيك أولاً".into());
            }
            _ => {}
        }
        if !force {
            let short = st.row(
                "SELECT i.name FROM (SELECT item, wh, SUM(qty) AS q FROM moves WHERE ref=?1 AND voided=0 GROUP BY item, wh HAVING q>0) m
                 JOIN items i ON i.id=m.item LEFT JOIN stock k ON k.item=m.item AND k.wh=m.wh WHERE COALESCE(k.qty,0)-m.q<0 LIMIT 1",
                [id],
            )?;
            if let Some(i) = short {
                return Err(format!("{NEGATIVE}: خرج جزء من كمية «{}» بعد هذا المستند", s(&i, "name")));
            }
        }
        Ok(env)
    }

    /// The cash box to use: the one in the arguments, then the user's own box if it takes this currency, otherwise `None` for the default box.
    ///
    /// الصندوق المختار، وإلا صندوق المستخدم إن كان بهذه العملة، وإلا (فارغ) صندوق العملة
    pub fn cash(&self, st: &Store, a: &Value, cur: Cur) -> R<Option<String>> {
        if let Some(b) = opt(a, "cash") {
            return Ok(Some(box_for(st, &b, cur)?));
        }
        Ok(Some(self.user.cash.clone()).filter(|c| !c.is_empty()).and_then(|b| box_for(st, &b, cur).ok()))
    }

    /// The warehouse to use: the one in the arguments, then the user's own, otherwise `None` for the main one.
    pub fn wh(&self, st: &Store, a: &Value) -> R<Option<String>> {
        match opt(a, "wh").or_else(|| Some(self.user.wh.clone()).filter(|w| !w.is_empty())) {
            None => Ok(None),
            Some(w) if st.int("SELECT COUNT(*) FROM warehouses WHERE id=?1", [&w])? > 0 => Ok(Some(w)),
            Some(_) => Err("المستودع غير موجود".into()),
        }
    }
}

pub(crate) fn box_id(st: &Store, id: &str) -> R<String> {
    if st.int("SELECT COUNT(*) FROM accounts WHERE id=?1 AND is_box=1 AND closed=0", [id])? == 0 {
        return Err("اختر الصندوق".into());
    }
    Ok(id.to_string())
}

/// صندوق مفتوح يقبل هذه العملة
fn box_for(st: &Store, id: &str, cur: Cur) -> R<String> {
    let b = st.row("SELECT name, cur FROM accounts WHERE id=?1 AND is_box=1 AND closed=0", [id])?.ok_or("اختر الصندوق")?;
    match s(&b, "cur").as_str() {
        c if c.is_empty() || c == cur.code() => Ok(id.to_string()),
        c => Err(format!("«{}» بعملة {}. اختر صندوقاً بعملة {}", s(&b, "name"), crate::currencies::name(Cur::parse(c)?), crate::currencies::name(cur))),
    }
}

/// مبلغ وعملته
fn money_in(a: &Value) -> R<(Cur, i64)> {
    Ok((Cur::parse(&s(a, "cur"))?, parse_amount(&s(a, "amount"))?))
}

/// مبالغ بعدة عملات من الطلب: {"SYP": "1000", "USD": "5"} (الفارغ صفر)
fn sums_in(a: &Value, k: &str) -> R<Sums> {
    let mut out = Sums::default();
    for c in a[k].as_object().map(|o| o.keys()).into_iter().flatten() {
        out[Cur::parse(c)?] = opt(&a[k], c).map(|v| parse_amount(&v)).transpose()?.unwrap_or(0);
    }
    Ok(out)
}

/// يحذف التكلفة والربح من كل ما يراه غير المدير
fn hide_costs(v: &mut Value) {
    match v {
        Value::Object(o) => {
            for k in ["cost", "cost_m", "cv", "ucost", "costs", "profit", "profits"] {
                o.remove(k);
            }
            o.values_mut().for_each(hide_costs);
        }
        Value::Array(a) => a.iter_mut().for_each(hide_costs),
        _ => {}
    }
}

/// رقم تحقق EAN-13
pub(crate) fn ean13(first12: &str) -> String {
    let sum: u32 = first12.bytes().enumerate().map(|(i, b)| (b - b'0') as u32 * if i % 2 == 0 { 1 } else { 3 }).sum();
    format!("{first12}{}", (10 - sum % 10) % 10)
}

impl App {
    /// Runs a command and returns its JSON reply.
    ///
    /// This is the only entry point: it checks who is signed in and what they may do, records the operation,
    /// and starts a sync in the background. The error is Arabic text to show to the user.
    /// Commands, fields, permissions and examples are in `docs/API.md`.
    pub fn call(self: &Arc<Self>, cmd: &str, args: Value) -> R<Value> {
        let out = self.call_inner(cmd, &args)?;
        // بعد أي تغيير: مزامنة فورية في الخلفية (الموظف مع المدير)
        if !READ_ONLY.contains(&cmd) {
            self.trigger_sync();
            self.trigger_auto();
        }
        Ok(out)
    }

    /// المستخدم الحالي (خطأ إن كان الجهاز مقفلاً برمز المدير أو لم يُعدّ بعد)
    fn user(&self, st: &Store) -> R<User> {
        let login = self.login.lock().unwrap_or_else(|p| p.into_inner());
        users::current(st, login.session.as_deref(), st.meta("owner_pin").is_some() && !login.unlocked)
    }

    fn call_inner(self: &Arc<Self>, cmd: &str, a: &Value) -> R<Value> {
        // قبل الإعداد أو الدخول
        match cmd {
            "status" => return self.status(a),
            "setup_manager" => return self.setup_manager(a),
            "pair_join" => {
                sync::join(&self.store, &s(a, "code"), &s(a, "name"))?;
                self.start_services();
                // الربط تم. إن تعذّرت المزامنة الأولى يظهر سببها في حالة المزامنة، وتُعاد تلقائياً
                let _g = self.sync_one.lock().unwrap_or_else(|p| p.into_inner());
                let _ = Self::run_sync(&self.store, &self.sync_state);
                return self.status(a);
            }
            "backup_import" if self.lock().role().is_none() => return self.backup_import(a),
            "users" => return Ok(json!(self.lock().rows("SELECT id, name FROM staff WHERE active=1 AND pin<>'' ORDER BY name", [])?)),
            "login" => return self.login_cmd(a),
            "logout" => {
                self.lock().del_meta("session")?;
                *self.login.lock().unwrap_or_else(|p| p.into_inner()) = Login::default();
                return self.status(a);
            }
            _ => {}
        }
        let user = self.user(&self.lock())?;
        if !user.manager {
            user.need(perm_of(cmd).ok_or(MANAGER_ONLY)?)?;
            if !user.boss && self.lock().setting("staff_view").as_deref() == Some("stock") && !STOCK_VIEW.contains(&cmd) {
                return Err("تتيح لك الإدارة عرض الأصناف وكمياتها فقط".into());
            }
        }
        // العملة في أي خانة: مما أضافه المحل، فلها سعر
        for (_, v) in a.as_object().into_iter().flatten().filter(|(k, _)| k.ends_with("cur")) {
            if let Some(c) = v.as_str().filter(|c| !["", "-", "SYP", "USD"].contains(c)) {
                if self.lock().int("SELECT COUNT(*) FROM currencies WHERE code=?1", [c])? == 0 {
                    return Err("أضف هذه العملة أولاً من صفحة العملات".into());
                }
            }
        }
        let boss = user.boss;
        let cx = Cx::new(user, a)?;
        let mut out = match cmd {
            // أوامر تتصل بالشبكة أو تقفل البيانات بنفسها
            "pair_code" => self.pair_code(),
            "settings" => self.settings(&cx, a),
            "currencies_live" => {
                self.auto.update_fx(&self.store)?;
                self.currencies(&self.lock())
            }
            "sync" => {
                let _g = self.sync_one.lock().unwrap_or_else(|p| p.into_inner());
                Self::run_sync(&self.store, &self.sync_state)?;
                self.status(a)
            }
            "backup_import" => self.backup_import(a),
            "local_backup" => {
                self.auto.local_backup(&self.store, true)?;
                self.status(a)
            }
            "demo_clear" => {
                self.auto.local_backup(&self.store, true)?; // ما على الجهاز قبل مسحه (ويندوز)
                crate::demo::clear(&self.lock())?;
                *self.login.lock().unwrap_or_else(|p| p.into_inner()) = Login { unlocked: true, ..Default::default() };
                self.status(a)
            }
            _ => {
                let st = self.lock();
                self.run(&st, &cx, cmd, a)
            }
        }?;
        if !boss {
            hide_costs(&mut out);
        }
        Ok(out)
    }

    fn setup_manager(self: &Arc<Self>, a: &Value) -> R<Value> {
        let shop = s(a, "shop_name");
        let name = s(a, "name");
        if shop.is_empty() || name.is_empty() {
            return Err("اكتب اسم المحل واسمك".into());
        }
        {
            let st = self.lock();
            if st.role().is_some() {
                return Err("البرنامج مُعدّ مسبقاً".into());
            }
            st.tx(|st| {
                st.set_meta("role", "manager")?;
                st.set_meta("device_id", &new_id())?;
                st.set_meta("device_name", &name)?;
                st.set_meta("shop_id", &new_id())?;
                st.set_meta("epoch", &sync::new_epoch())?;
                st.record(Op::Settings { shop_name: Some(shop.clone()), rate: None, phone: None, address: None, more: Default::default() })?;
                Ok(())
            })?;
        }
        self.start_services();
        self.status(a)
    }

    /// دخول برمز: موظف (staff)، أو المدير صاحب الجهاز (staff فارغ)
    fn login_cmd(&self, a: &Value) -> R<Value> {
        let st = self.lock();
        let mut login = self.login.lock().unwrap_or_else(|p| p.into_inner());
        // خمس محاولات خاطئة: انتظار نصف دقيقة
        if login.fails >= 5 && now_ms() - login.failed_at < 30_000 {
            return Err("محاولات خاطئة كثيرة. انتظر نصف دقيقة ثم أعد المحاولة".into());
        }
        let staff = opt(a, "staff");
        let hash = match &staff {
            Some(id) => st.row("SELECT pin FROM staff WHERE id=?1 AND active=1 AND pin<>''", [id])?.map(|r| s(&r, "pin")).ok_or("هذا المستخدم غير فعّال")?,
            None if st.role() == Some(Role::Manager) => st.meta("owner_pin").unwrap_or_default(),
            None => return Err("اختر اسمك".into()),
        };
        if !(staff.is_none() && hash.is_empty()) && !users::check_pin(&s(a, "pin"), &hash) {
            login.fails += 1;
            login.failed_at = now_ms();
            return Err("الرمز غير صحيح".into());
        }
        *login = Login { unlocked: staff.is_none(), session: staff.clone(), ..Default::default() };
        // جهاز الموظف يبقى داخلاً بعد إعادة التشغيل، وجهاز المدير يطلب الرمز كل مرة
        if let (Some(Role::Employee), Some(id)) = (st.role(), &staff) {
            st.set_meta("session", id)?;
        }
        drop(login);
        drop(st);
        self.status(a)
    }

    fn pair_code(self: &Arc<Self>) -> R<Value> {
        let port = *self.server_port.lock().unwrap();
        let ip = match local_ip_address::local_ip() {
            Ok(std::net::IpAddr::V4(ip)) if !ip.is_loopback() => ip,
            _ => return Err("هذا الجهاز ليس على شبكة واي فاي. اتصل بشبكة المحل ثم أعد المحاولة".into()),
        };
        let addr = std::net::SocketAddrV4::new(ip, port.ok_or("تعذر تشغيل خادم المزامنة على هذا الجهاز")?);
        let key = sync::start_pairing(&self.lock())?;
        let expires = now_ms() + sync::PAIR_TTL_MS;
        let code = sync::encode_pair_code(addr, &key);
        Ok(json!({"code": code, "svg": qr(&code)?, "addr": addr.to_string(), "expires": expires}))
    }

    fn settings(&self, cx: &Cx, a: &Value) -> R<Value> {
        let st = self.lock();
        let rate = opt(a, "rate").map(|r| parse_amount(&r)).transpose()?;
        let shop_name = opt(a, "shop_name");
        let mut more = std::collections::BTreeMap::new();
        for k in SETTINGS.iter().filter(|k| a.get(**k).is_some()) {
            let v = if a[*k].is_boolean() { a[*k].as_bool().unwrap_or(false).to_string() } else { s(a, k) };
            match *k {
                "lock" if !v.is_empty() => {
                    reports::parse_date(&v)?;
                }
                "tax_pct" if !v.is_empty() && !(0..=10_000).contains(&parse_amount(&v)?) => return Err("نسبة الضريبة غير صحيحة".into()),
                "logo" if v.len() > 200_000 => return Err("الشعار كبير. اختر صورة أصغر".into()),
                "staff_view" if !["", "full", "nodebt", "stock"].contains(&v.as_str()) => return Err("وضع غير معروف".into()),
                _ => {}
            }
            more.insert(k.to_string(), v);
        }
        if let Some(n) = opt(a, "name") {
            st.set_meta("device_name", &n)?;
        }
        // رمز صاحب المحل يبقى على هذا الجهاز وحده: لا يُزامَن ولا يدخل النسخة الاحتياطية
        if a.get("owner_pin").is_some() {
            match opt(a, "owner_pin") {
                Some(pin) => st.set_meta("owner_pin", &users::hash_pin(&pin)?)?,
                None => st.del_meta("owner_pin")?,
            }
            self.login.lock().unwrap_or_else(|p| p.into_inner()).unlocked = true;
        }
        let (phone, address) = (a.get("phone").map(|_| s(a, "phone")), a.get("address").map(|_| s(a, "address")));
        if shop_name.is_some() || rate.is_some() || phone.is_some() || address.is_some() || !more.is_empty() {
            cx.record(&st, Op::Settings { shop_name, rate, phone, address, more })?;
        }
        drop(st);
        self.status(a)
    }

    fn backup_import(self: &Arc<Self>, a: &Value) -> R<Value> {
        self.restore(&B64.decode(s(a, "data")).map_err(|_| "ملف غير صالح")?)?;
        self.status(a)
    }

    fn restore(self: &Arc<Self>, data: &[u8]) -> R<()> {
        self.auto.local_backup(&self.store, true)?; // ما على الجهاز قبل استبداله (ويندوز)
        crate::backup::import(&self.lock(), data)?;
        *self.login.lock().unwrap_or_else(|p| p.into_inner()) = Login { unlocked: true, ..Default::default() };
        self.start_services();
        Ok(())
    }

    /// The commands that work on the database only. A new command usually goes here.
    ///
    /// بقية الأوامر: كلها على قاعدة البيانات وحدها
    pub(crate) fn run(&self, st: &Store, cx: &Cx, cmd: &str, a: &Value) -> R<Value> {
        let ok = |id: String| Ok(json!({"id": id}));
        let limit = |def: i64| a["limit"].as_i64().unwrap_or(def).clamp(1, 5000);
        let nodebt = !cx.user.boss && st.setting("staff_view").as_deref() == Some("nodebt");
        // الموظف يرى عملياته هو، ومع صلاحية التقارير يرى الكل
        let mine = (!cx.user.can("reports")).then(|| cx.who(st));
        match cmd {
            "devices" => Ok(json!(st.devices()?)),
            "device_revoke" => {
                st.conn.execute("UPDATE devices SET revoked=1 WHERE id=?1", [s(a, "id")]).map_err(|e| e.to_string())?;
                Ok(json!(st.devices()?))
            }

            // ---------- الأصناف والمخزون ----------
            "items" => Ok(json!(st.items(&s(a, "q"), a["all"].as_bool().unwrap_or(false))?)),
            "item_get" => {
                let mut i = st.item(&s(a, "id"))?.ok_or("الصنف غير موجود")?;
                i["stock"] = json!(st.rows("SELECT s.wh, w.name, s.qty FROM stock s JOIN warehouses w ON w.id=s.wh WHERE s.item=?1 AND s.qty<>0 ORDER BY w.name", [s(a, "id")])?);
                Ok(i)
            }
            "categories" => {
                let c = st.rows("SELECT DISTINCT category AS c FROM items WHERE archived=0 AND category<>'' ORDER BY category", [])?;
                Ok(json!(c.into_iter().map(|r| r["c"].clone()).collect::<Vec<_>>()))
            }
            "scan" => self.scan(st, &s(a, "code")),
            "item_save" => {
                let id = st.tx(|st| self.item_save(st, cx, a))?;
                ok(id)
            }
            "items_import" => self.items_import(st, cx, a),
            "barcode_new" => {
                // باركود داخلي جديد EAN-13 يبدأ بـ 629
                loop {
                    let rnd = u64::from_le_bytes(crate::ops::random_bytes::<8>()) % 1_000_000_000;
                    let code = ean13(&format!("629{rnd:09}"));
                    if st.int("SELECT COUNT(*) FROM items WHERE barcode=?1 OR pack_barcode=?1", [&code])? == 0 {
                        return Ok(json!({"code": code}));
                    }
                }
            }
            "item_archive" => ok(cx.record(st, Op::ItemArchive { id: s(a, "id") })?),
            "item_card" => {
                let (from, to) = dates(a, i64::MIN)?;
                views::item_card(st, &s(a, "id"), opt(a, "wh").as_deref(), from, to)
            }
            "price_change" => {
                let pct = parse_amount(s(a, "pct").trim_end_matches(['%', '٪']))?;
                ok(cx.record(st, Op::PriceChange { pct, category: opt(a, "category"), cost: a["cost"].as_bool().unwrap_or(false) })?)
            }
            "stock_add" | "stock_set" => {
                let item = s(a, "item");
                if st.item(&item)?.is_none() {
                    return Err("الصنف غير موجود".into());
                }
                let wh = cx.wh(st, a)?;
                let qty = parse_qty(&s(a, "qty"))?;
                let op = if cmd == "stock_add" {
                    if qty == 0 {
                        return Err("أدخل الكمية".into());
                    }
                    let cost = opt(a, "cost").map(|c| parse_amount(&c)).transpose()?;
                    Op::StockAdd { item, qty, note: s(a, "note"), opening: cost.is_some(), cost, wh }
                } else {
                    Op::StockSet { item, qty, wh }
                };
                ok(cx.record(st, op)?)
            }
            // إتلاف: يُخرج كل كمية الصنف من كل المستودعات، وقيمتها إلى فروقات الجرد
            "write_off" => {
                let item = s(a, "item");
                let note = opt(a, "note").unwrap_or_else(|| "إتلاف: منتهي الصلاحية".into());
                st.tx(|st| {
                    for r in st.rows("SELECT wh, qty FROM stock WHERE item=?1 AND qty>0", [&item])? {
                        let qty = -r["qty"].as_i64().unwrap_or(0);
                        cx.record(st, Op::StockAdd { item: item.clone(), qty, note: note.clone(), cost: None, wh: Some(s(&r, "wh")), opening: false })?;
                    }
                    Ok(json!({}))
                })
            }
            "stocktake" => {
                let wh = cx.wh(st, a)?.unwrap_or_else(|| "main".into());
                ok(cx.record(st, Op::Stocktake { wh, lines: qty_lines(st, a)?, note: s(a, "note") })?)
            }
            "stock_transfer" | "stock_move" => {
                let (from, to) = (s(a, "from"), s(a, "to"));
                for w in [&from, &to] {
                    if st.int("SELECT COUNT(*) FROM warehouses WHERE id=?1", [w])? == 0 {
                        return Err("اختر المستودع".into());
                    }
                }
                if cmd == "stock_transfer" {
                    return ok(cx.record(st, Op::StockTransfer { item: s(a, "item"), from, to, qty: parse_qty(&s(a, "qty"))? })?);
                }
                let lines = qty_lines(st, a)?;
                for l in &lines {
                    if st.wh_qty(&l.item, &from)? < l.qty {
                        return Err(format!("الكمية في المستودع المصدر لا تكفي من «{}»", item_name(st, &l.item)));
                    }
                }
                ok(cx.record(st, Op::StockMove { from, to, lines, note: s(a, "note") })?)
            }
            "transfers" => Ok(json!(views::transfers(st)?)),
            "warehouses" => Ok(json!(if cx.user.boss { views::warehouses(st)? } else { st.warehouses()? })),
            "warehouse_save" => {
                let id = opt(a, "id").unwrap_or_else(new_id);
                cx.record(st, Op::WarehouseSave { id: id.clone(), name: s(a, "name"), branch: s(a, "branch") })?;
                ok(id)
            }
            "warehouse_delete" => {
                let id = s(a, "id");
                if id == "main" {
                    return Err("المستودع الرئيسي لا يُحذف".into());
                }
                if st.int("SELECT COUNT(*) FROM stock WHERE wh=?1 AND qty<>0", [&id])? > 0 {
                    return Err("في المستودع كميات. انقلها إلى مستودع آخر أولاً".into());
                }
                ok(cx.record(st, Op::WarehouseDelete { id })?)
            }

            // ---------- التصنيع ----------
            "recipes" => Ok(json!(views::recipes(st)?)),
            "recipe_save" => {
                let id = opt(a, "id").unwrap_or_else(new_id);
                let item = s(a, "item");
                if st.item(&item)?.is_none() {
                    return Err("اختر المنتج".into());
                }
                let qty = parse_qty(&opt(a, "qty").unwrap_or_else(|| "1".into()))?;
                cx.record(st, Op::RecipeSave { id: id.clone(), item, qty, parts: qty_lines(st, a)?, note: s(a, "note") })?;
                ok(id)
            }
            "recipe_archive" => ok(cx.record(st, Op::RecipeArchive { id: s(a, "id") })?),
            "assemble" => self.assemble(st, cx, a),
            "productions" => Ok(json!(views::productions(st)?)),

            // ---------- الأطراف ----------
            "customers" => {
                let mut list = st.customers(&s(a, "q"), &s(a, "kind"))?;
                if nodebt {
                    for c in list.iter_mut() {
                        c["total"] = json!({});
                        c["pay"] = json!({});
                        c["lim"] = json!(0);
                    }
                    list.sort_by_key(|c| s(c, "name"));
                    return Ok(json!({"list": list, "total": {}, "pay": {}}));
                }
                let (total, pay) = st.totals_ar_ap()?;
                Ok(json!({"list": list, "total": total, "pay": pay}))
            }
            "customer" => {
                if nodebt {
                    return Err("لا تملك صلاحية عرض الحسابات".into());
                }
                let (from, to) = dates(a, i64::MIN)?;
                let mut c = st.customer(&s(a, "id"), from, to)?.ok_or("الطرف غير موجود")?;
                c["shop"] = self.shop(st);
                Ok(c)
            }
            "customer_save" => self.customer_save(st, cx, a),
            "customer_archive" => {
                let id = s(a, "id");
                let (owes, owed) = st.party_balances(&id)?;
                if !owes.is_zero() || !owed.is_zero() {
                    return Err("لا يمكن حذف طرف عليه أو له رصيد".into());
                }
                ok(cx.record(st, Op::CustomerArchive { id })?)
            }

            // ---------- الفواتير ----------
            "sale_calc" => self.sale_calc(st, cx, a),
            "sale" => self.trade(st, cx, a, false),
            "purchase" => self.trade(st, cx, a, true),
            "sale_return" => self.linked_return(st, cx, a, true),
            "purchase_return" => self.linked_return(st, cx, a, false),
            "free_return" => self.free_return(st, cx, a),
            "sales" => Ok(json!(st.sales(limit(100), mine.as_deref())?)),
            "purchases" => Ok(json!(st.purchases(limit(100))?)),
            "sale_get" => self.doc_get(st, cx, "sale", &s(a, "id")),
            "purchase_get" => self.doc_get(st, cx, "purchase", &s(a, "id")),
            "doc_get" => {
                let kind = s(a, "doc");
                if kind == "purchase" {
                    cx.user.need("purchase")?;
                }
                self.doc_get(st, cx, &kind, &s(a, "id"))
            }
            "invoices" => {
                let (from, to) = dates(a, i64::MIN)?;
                let kind = s(a, "kind");
                let who = if cx.user.boss { None } else { mine };
                views::invoices(st, if cx.user.can("purchase") || !kind.is_empty() { &kind } else { "sale" }, from, to, &s(a, "q"), who.as_deref(), limit(300) as usize)
            }
            "quotes" => Ok(json!(views::quotes(st, None)?)),
            "quote_save" => self.quote_save(st, cx, a),
            "quote_cancel" => {
                let q = views::quotes(st, Some(&s(a, "id")))?.into_iter().next().ok_or("العرض غير موجود")?;
                if q["status"] == "done" || q["status"] == "cancelled" {
                    return Err("العرض تحوّل إلى فاتورة أو أُلغي".into());
                }
                ok(cx.record(st, Op::QuoteCancel { id: s(a, "id") })?)
            }

            // ---------- القبض والدفع والصناديق ----------
            "payment" | "debt" | "vendor_payment" | "vendor_debt" => {
                let party = s(a, "customer");
                if !st.customer_exists(&party) {
                    return Err("الطرف غير موجود".into());
                }
                let note = s(a, "note");
                let (cur, amount) = money_in(a)?;
                if cmd == "debt" || cmd == "vendor_debt" {
                    let link = opt(a, "credit_cur").map_or_else(|| acc_cur(st, &party), Ok)?;
                    let (cur, amount, note) = linked(st, &link, cur, amount, note)?;
                    let op = if cmd == "debt" { Op::Debt { customer: party, cur, amount, note } } else { Op::VendorDebt { vendor: party, cur, amount, note } };
                    return self.voucher(st, cx, a, op);
                }
                let cash = cx.cash(st, a, cur)?;
                let back = a["back"].as_bool().unwrap_or(false);
                let mut a = a.clone();
                if opt(&a, "for_cur").is_none() {
                    // لم يحدّد أي دين يُسدَّد: دين بعملة الدفع إن وُجد، وإلا فعملة الحساب (الدين المربوط بالدولار يُدفع بالليرة)
                    let (owes, owed) = st.party_balances(&party)?;
                    let due = if cmd == "payment" { owes[cur] } else { owed[cur] };
                    if (if back { -due } else { due }) <= 0 {
                        a["for_cur"] = json!(acc_cur(st, &party)?);
                    }
                }
                let a = &a;
                let pays = self.pays(st, a, cur, amount)?;
                let op = match cmd {
                    "payment" => Op::Payment { customer: party, cur, amount, note, cash, pays, inst: None, back },
                    _ => Op::VendorPayment { vendor: party, cur, amount, note, cash, pays, inst: None, back },
                };
                self.voucher(st, cx, a, op)
            }
            "expense" | "income" => {
                let account = s(a, "account");
                if chart::needs_party(&account) || st.int("SELECT COUNT(*) FROM accounts WHERE id=?1 AND kind=?2", rusqlite::params![account, cmd])? == 0 {
                    return Err("اختر نوع المصروف أو الإيراد".into());
                }
                let note = s(a, "note");
                let (cur, amount) = money_in(a)?;
                let cash = cx.cash(st, a, cur)?;
                self.voucher(st, cx, a, if cmd == "expense" { Op::Expense { account, cur, amount, note, cash } } else { Op::Income { account, cur, amount, note, cash } })
            }
            // إضافة رصيد إلى صندوق أو سحب منه، مقابل رأس المال أو رصيد افتتاحي
            "box_add" | "box_take" => {
                let (cur, amount) = money_in(a)?;
                let cash = Some(box_for(st, &s(a, "box"), cur)?);
                let account = if s(a, "source") == "opening" { chart::OPENING } else { chart::CAPITAL }.to_string();
                let note = opt(a, "note").unwrap_or_else(|| if cmd == "box_add" { "إضافة رصيد إلى الصندوق" } else { "سحب من الصندوق" }.into());
                self.voucher(st, cx, a, if cmd == "box_add" { Op::Income { account, cur, amount, note, cash } } else { Op::Expense { account, cur, amount, note, cash } })
            }
            "box_close" => {
                let id = box_id(st, &s(a, "id"))?;
                let left = reports::boxes(st)?.into_iter().find(|b| s(b, "id") == id).map(|b| Sums::of(&b["total"])).unwrap_or_default();
                let to = opt(a, "to").filter(|_| !left.is_zero());
                match &to {
                    None if !left.is_zero() => return Err("في الصندوق رصيد. اختر أين يُنقل".into()),
                    Some(t) if *t == id => return Err("اختر صندوقاً آخر".into()),
                    Some(t) if t != chart::CAPITAL => {
                        for c in left.curs() {
                            box_for(st, t, c)?;
                        }
                    }
                    _ => {}
                }
                ok(cx.record(st, Op::BoxClose { id, to })?)
            }
            "transfer" => {
                let (cur, amount) = money_in(a)?;
                let (from, to) = (box_for(st, &s(a, "from"), cur)?, box_for(st, &s(a, "to"), cur)?);
                self.voucher(st, cx, a, Op::Transfer { from, to, cur, amount, note: s(a, "note") })
            }
            "exchange" => {
                let from_cur = Cur::parse(&s(a, "from_cur"))?;
                let to_cur = Cur::parse(&s(a, "to_cur"))?;
                st.tx(|st| {
                    let from = opt(a, "from").map(|b| box_for(st, &b, from_cur)).transpose()?.map(Ok).unwrap_or_else(|| st.cash_of(&None, from_cur))?;
                    let to = opt(a, "to").map(|b| box_for(st, &b, to_cur)).transpose()?.map(Ok).unwrap_or_else(|| st.cash_of(&None, to_cur))?;
                    let (from_amount, to_amount) = (parse_amount(&s(a, "from_amount"))?, parse_amount(&s(a, "to_amount"))?);
                    self.voucher(st, cx, a, Op::Exchange { from, from_cur, from_amount, to, to_cur, to_amount, note: s(a, "note") })
                })
            }
            "journal_add" => {
                let mut lines = vec![];
                for l in a["lines"].as_array().cloned().unwrap_or_default() {
                    let account = s(&l, "account");
                    if st.int("SELECT COUNT(*) FROM accounts WHERE id=?1", [&account])? == 0 {
                        return Err(format!("الحساب {account} غير موجود"));
                    }
                    let dr = opt(&l, "debit").map(|v| parse_amount(&v)).transpose()?.unwrap_or(0);
                    let cr = opt(&l, "credit").map(|v| parse_amount(&v)).transpose()?.unwrap_or(0);
                    let party = opt(&l, "party");
                    if chart::needs_party(&account) && party.is_none() {
                        return Err("حساب الذمم يحتاج اختيار الطرف".into());
                    }
                    lines.push(JLine { account, cur: Cur::parse(&s(&l, "cur"))?, amount: dr - cr, party });
                }
                self.voucher(st, cx, a, Op::Journal { memo: s(a, "memo"), lines })
            }
            "vouchers" => {
                let (from, to) = dates(a, reports::month_start(now_ms()))?;
                Ok(json!(views::vouchers(st, None, from, to, &s(a, "q"), if cx.user.boss { None } else { mine }.as_deref())?))
            }
            "voucher_get" => {
                let mut v = views::vouchers(st, Some(&s(a, "id")), i64::MIN, i64::MAX, "", None)?.into_iter().next().ok_or("السند غير موجود")?;
                v["lines"] = json!(st.rows(
                    "SELECT l.account, a.name, l.cur, l.amount, l.party, c.name AS party_name FROM jlines l JOIN accounts a ON a.id=l.account LEFT JOIN customers c ON c.id=l.party WHERE l.jid=?1 ORDER BY l.amount DESC",
                    [s(a, "id")],
                )?);
                if let (Some(p), false) = (v["party"].as_str().map(String::from), nodebt) {
                    v["balance"] = st.party_balance(&p)?;
                }
                // العملية كما كُتبت (لتعديلها)
                v["op"] = if cx.user.manager { st.op(&s(a, "id"))?.map(|e| json!(e.op)).unwrap_or(Value::Null) } else { Value::Null };
                v["shop"] = self.shop(st);
                Ok(v)
            }
            "accounts" => Ok(json!(reports::accounts(st, None)?)),
            "boxes" => {
                let mut list = reports::boxes(st)?;
                if !cx.user.boss {
                    for b in list.iter_mut() {
                        b["total"] = json!({});
                        b["held"] = Value::Null;
                    }
                }
                Ok(json!(list))
            }
            "account_save" => self.account_save(st, cx, a),
            "account_delete" => {
                let id = s(a, "id");
                if st.int("SELECT COUNT(*) FROM accounts WHERE id=?1 AND system=1", [&id])? > 0 {
                    return Err("حساب أساسي في البرنامج لا يُحذف".into());
                }
                if st.int("SELECT COUNT(*) FROM jlines WHERE account=?1", [&id])? > 0 || st.int("SELECT COUNT(*) FROM accounts WHERE parent=?1", [&id])? > 0 {
                    return Err("للحساب حركات أو حسابات تحته، فلا يُحذف".into());
                }
                ok(cx.record(st, Op::AccountDelete { id })?)
            }
            "currencies" => self.currencies(st),
            // `per` كم وحدة للدولار (سعر ثابت)، أو `auto`: مربوطة بالدولار، سعرها من السوق
            "currency_save" => {
                let cur = Cur::parse(&s(a, "code").to_uppercase()).map_err(|_| "رمز العملة ثلاثة أحرف مثل TRY")?;
                let known = crate::currencies::ALL.iter().find(|x| x.0 == cur.code());
                let auto = a["auto"].as_bool().unwrap_or(false);
                let live = auto::live_rates(st).per(cur);
                let per = match opt(a, "per") {
                    Some(v) if !auto => crate::money::parse_fixed(&v, 6)?,
                    _ if live > 0 => live,
                    _ => return Err("لم يصل سعر هذه العملة من الإنترنت. اكتب سعرها".into()),
                };
                let name = opt(a, "name").or(known.map(|x| x.1.into())).unwrap_or_else(|| cur.code().into());
                let symbol = opt(a, "symbol").or(known.map(|x| x.2.into())).unwrap_or_else(|| cur.code().into());
                ok(cx.record(st, Op::CurrencySave { code: cur.code().into(), name, symbol, rate: 0, per, auto })?)
            }
            "currency_delete" => {
                let code = s(a, "code");
                let used = st.int("SELECT (SELECT COUNT(*) FROM items WHERE cur=?1 AND archived=0) + (SELECT COUNT(*) FROM (SELECT SUM(l.amount) AS x FROM jlines l JOIN journal j ON j.id=l.jid WHERE j.voided=0 AND l.cur=?1 GROUP BY l.account, l.party HAVING x<>0))", [&code])?;
                if used > 0 {
                    return Err("العملة مستعملة في أصناف أو أرصدة، فلا تُحذف".into());
                }
                ok(cx.record(st, Op::CurrencyDelete { code })?)
            }

            // ---------- الشيكات ----------
            "checks" => Ok(json!(views::checks(st, &s(a, "status"))?)),
            "check_add" => {
                let party = s(a, "party");
                if !st.customer_exists(&party) {
                    return Err("اختر صاحب الشيك".into());
                }
                let op = Op::CheckAdd {
                    id: new_id(),
                    incoming: a["incoming"].as_bool().unwrap_or(true),
                    party,
                    cur: Cur::parse(&s(a, "cur"))?,
                    amount: parse_amount(&s(a, "amount"))?,
                    no: s(a, "no"),
                    bank: s(a, "bank"),
                    due: reports::parse_date(&s(a, "due"))?,
                    note: s(a, "note"),
                };
                ok(cx.record(st, op)?)
            }
            "check_act" => {
                let k = st.row("SELECT status, incoming, cur FROM checks WHERE id=?1", [s(a, "id")])?.ok_or("الشيك غير موجود")?;
                let act = s(a, "act");
                let allowed = match (s(&k, "status").as_str(), act.as_str()) {
                    ("pending", "endorse") => k["incoming"] == json!(1),
                    ("pending", _) | ("endorsed", "bounce") => true,
                    _ => false,
                };
                if !allowed {
                    return Err("حالة الشيك لا تسمح بهذا الإجراء".into());
                }
                let party = opt(a, "party");
                if party.as_ref().is_some_and(|p| !st.customer_exists(p)) {
                    return Err("المورد غير موجود".into());
                }
                let cash = cx.cash(st, a, Cur::parse(&s(&k, "cur"))?)?;
                ok(cx.record(st, Op::CheckAct { check: s(a, "id"), act, cash, party })?)
            }

            // ---------- الورديات ----------
            "shifts" => Ok(json!(views::shifts(st, if cx.user.boss { None } else { Some(cx.who(st)) }.as_deref(), a["open"].as_bool().unwrap_or(false))?)),
            "shift_open" => {
                if st.int("SELECT COUNT(*) FROM shifts WHERE who=?1 AND closed IS NULL", [cx.who(st)])? > 0 {
                    return Err("لديك وردية مفتوحة. أغلقها أولاً".into());
                }
                let id = new_id();
                cx.record(st, Op::ShiftOpen { id: id.clone(), open: sums_in(a, "open")?, note: s(a, "note") })?;
                ok(id)
            }
            "shift_close" => {
                let x = st.row("SELECT who, closed FROM shifts WHERE id=?1", [s(a, "id")])?.ok_or("الوردية غير موجودة")?;
                if !x["closed"].is_null() {
                    return Err("الوردية مغلقة".into());
                }
                if !cx.user.manager && s(&x, "who") != cx.who(st) {
                    return Err("هذه وردية موظف آخر".into());
                }
                cx.record(st, Op::ShiftClose { id: s(a, "id"), counted: sums_in(a, "counted")?, note: s(a, "note") })?;
                let mut r = views::shifts(st, None, false)?.into_iter().find(|r| s(r, "id") == s(a, "id")).unwrap_or_default();
                r["shop"] = self.shop(st);
                Ok(r)
            }

            // ---------- الأقساط ----------
            "installments" => {
                if nodebt {
                    return Err("لا تملك صلاحية عرض الحسابات".into());
                }
                Ok(json!(reports::installments_all(st)?))
            }
            "installment_plan" => {
                let customer = s(a, "customer");
                if !st.customer_exists(&customer) {
                    return Err("الزبون غير موجود".into());
                }
                let first_due = match &a["first_due"] {
                    Value::Number(n) => n.as_i64().unwrap_or(0),
                    _ => opt(a, "first_due").map(|d| reports::parse_date(&d)).transpose()?.unwrap_or_else(|| reports::add_months(reports::day_start(now_ms()), 1)),
                };
                let count = s(a, "count").parse::<i64>().map_err(|_| "عدد الأقساط غير صحيح")?;
                let every = opt(a, "every").map(|v| v.parse::<i64>().map_err(|_| "المدة بين الأقساط غير صحيحة")).transpose()?.unwrap_or(0);
                let id = new_id();
                let op = Op::InstallmentPlan {
                    id: id.clone(),
                    customer,
                    cur: Cur::parse(&s(a, "cur"))?,
                    total: parse_amount(&s(a, "total"))?,
                    count,
                    first_due,
                    note: s(a, "note"),
                    payable: a["payable"].as_bool().unwrap_or(false),
                    every,
                    doc: None,
                };
                cx.record(st, op)?;
                ok(id)
            }
            "installment_pay" => self.installment_pay(st, cx, a),
            "installment_edit" => {
                let (plan, n) = (s(a, "plan"), s(a, "n").parse::<i64>().unwrap_or(0));
                if st.int("SELECT COUNT(*) FROM installments WHERE id=?1 AND cancelled=0 AND count>=?2 AND ?2>0", rusqlite::params![plan, n])? == 0 {
                    return Err("القسط غير موجود".into());
                }
                ok(cx.record(st, Op::InstallmentEdit { plan, n, due: reports::parse_date(&s(a, "due"))?, note: s(a, "note") })?)
            }
            "installment_cancel" => {
                let id = s(a, "id");
                if st.int("SELECT COUNT(*) FROM inst_pay WHERE plan=?1", [&id])? > 0 {
                    return Err("دُفع من هذه الخطة أقساط. ألغِ سندات القبض أولاً".into());
                }
                ok(cx.record(st, Op::InstallmentCancel { id })?)
            }

            // ---------- الموظفون والرواتب ----------
            "staff" => Ok(json!(reports::payroll(st, &opt(a, "month").unwrap_or_else(this_month))?)),
            "staff_names" => Ok(json!(st.rows("SELECT id, name FROM staff WHERE active=1 ORDER BY name", [])?)),
            "staff_save" => self.staff_save(st, cx, a),
            "salary_pay" => {
                let staff = s(a, "staff");
                let row = st.row("SELECT salary, cur FROM staff WHERE id=?1", [&staff])?.ok_or("الموظف غير موجود")?;
                let amount = match opt(a, "amount") {
                    Some(v) => parse_amount(&v)?,
                    None => row["salary"].as_i64().unwrap_or(0),
                };
                let deduct = opt(a, "deduct").map(|v| parse_amount(&v)).transpose()?.unwrap_or(0);
                ok(cx.record(st, Op::SalaryPay { staff, month: opt(a, "month").unwrap_or_else(this_month), amount, deduct, note: s(a, "note"), cash: cx.cash(st, a, Cur::parse(&s(&row, "cur"))?)? })?)
            }
            "advance" => {
                let staff = s(a, "staff");
                let row = st.row("SELECT cur FROM staff WHERE id=?1", [&staff])?.ok_or("الموظف غير موجود")?;
                let cur = Cur::parse(row["cur"].as_str().unwrap_or("SYP"))?;
                ok(cx.record(st, Op::Advance { staff, cur, amount: parse_amount(&s(a, "amount"))?, note: s(a, "note"), cash: cx.cash(st, a, cur)? })?)
            }

            // ---------- الأصول الثابتة ----------
            "assets" => Ok(json!(reports::assets(st)?)),
            "asset_buy" => {
                let id = new_id();
                let cur = Cur::parse(&s(a, "cur"))?;
                let op = Op::AssetBuy {
                    id: id.clone(),
                    name: s(a, "name"),
                    cur,
                    cost: parse_amount(&s(a, "cost"))?,
                    salvage: opt(a, "salvage").map(|v| parse_amount(&v)).transpose()?.unwrap_or(0),
                    life_months: s(a, "life_months").parse::<i64>().map_err(|_| "العمر بالأشهر مطلوب")?,
                    cash: cx.cash(st, a, cur)?,
                    vendor: opt(a, "vendor"),
                    code: s(a, "code"),
                    category: s(a, "category"),
                };
                cx.record(st, op)?;
                ok(id)
            }
            "asset_edit" => ok(cx.record(st, Op::AssetEdit { id: s(a, "id"), name: s(a, "name"), code: s(a, "code"), category: s(a, "category") })?),
            "depreciate" => ok(cx.record(st, Op::Depreciate { month: opt(a, "month").unwrap_or_else(this_month) })?),
            "asset_dispose" => {
                let amount = parse_amount(&opt(a, "amount").unwrap_or_else(|| "0".into()))?;
                let x = st.row("SELECT cur FROM assets WHERE id=?1", [s(a, "id")])?.ok_or("الأصل غير موجود")?;
                ok(cx.record(st, Op::AssetDispose { id: s(a, "id"), amount, cash: cx.cash(st, a, Cur::parse(&s(&x, "cur"))?)? })?)
            }

            // ---------- المراجعة والسجل والإلغاء ----------
            "review_queue" => Ok(json!(reports::review_queue(st)?)),
            "review" => {
                let ids: Vec<String> = match a["ids"].as_array() {
                    Some(v) => v.iter().filter_map(|x| x.as_str().map(String::from)).collect(),
                    None => vec![s(a, "id")],
                };
                st.tx(|st| {
                    for target in ids {
                        if st.has_op(&target)? {
                            cx.record(st, Op::Review { target })?;
                        }
                    }
                    Ok(json!({}))
                })
            }
            "audit" => Ok(json!(reports::audit(st, a["limit"].as_i64().unwrap_or(100).clamp(1, 1000), a["offset"].as_i64().unwrap_or(0).max(0), &s(a, "q"))?)),
            "void" => {
                let target = s(a, "id");
                cx.can_void(st, &target, cx.force)?;
                ok(cx.record_at(st, Op::Void { target }, None)?)
            }
            "rejected_clear" => {
                st.del_meta("rejected")?;
                Ok(json!({}))
            }

            // ---------- التقارير ----------
            "dashboard" => {
                let now = now_ms();
                if !cx.user.boss {
                    return views::my_day(st, &cx.who(st), cx.user.staff.as_ref().map(|x| x.0.as_str()), now);
                }
                let (from, _) = dates(a, reports::day_start(now))?;
                views::dashboard(st, now, from)
            }
            "alerts" => views::alerts(st, now_ms()),
            "report" => self.report(st, cx, a, nodebt),

            "backup_export" => {
                let (name, data) = crate::backup::export(st)?;
                Ok(json!({"name": name, "data": B64.encode(data)}))
            }
            "demo_load" => crate::demo::load(self, st, cx).map(|_| json!({})),
            "backup_done" => {
                st.set_meta("last_backup", &now_ms().to_string())?;
                Ok(json!({}))
            }
            _ => Err(format!("أمر غير معروف: {cmd}")),
        }
    }

    /// سند جديد، أو معدَّل: يُلغى القديم ويحل الجديد محله بتاريخه
    fn voucher(&self, st: &Store, cx: &Cx, a: &Value, op: Op) -> R<Value> {
        st.tx(|st| {
            let mut at = cx.at;
            if let Some(old) = opt(a, "replaces") {
                if !cx.user.manager {
                    return Err(MANAGER_ONLY.into());
                }
                let env = cx.can_void(st, &old, true)?;
                at = at.or(Some(env.at));
                cx.record_at(st, Op::Void { target: old }, None)?;
            }
            Ok(json!({"id": cx.record_at(st, op, at)?}))
        })
    }

    /// دفع بعملة لتسديد دين بعملة أخرى: for_cur («-» = العملة نفسها)، والمبلغ المقابل بسعر الصرف ما لم يُكتب
    fn pays(&self, st: &Store, a: &Value, cur: Cur, amount: i64) -> R<Option<(Cur, i64)>> {
        let Some(fc) = opt(a, "for_cur").filter(|c| c != "-").map(|c| Cur::parse(&c)).transpose()?.filter(|c| *c != cur) else { return Ok(None) };
        if let Some(v) = opt(a, "for_amount") {
            return Ok(Some((fc, parse_amount(&v)?)));
        }
        let mut rates = st.rates()?;
        if let Some(r) = opt(a, "rate") {
            rates = rates.with(Cur::SYP, parse_amount(&r)? * 10_000);
        }
        Ok(Some((fc, rates.need(amount, cur, fc)?)))
    }

    fn installment_pay(&self, st: &Store, cx: &Cx, a: &Value) -> R<Value> {
        let (plan, n) = (s(a, "plan"), s(a, "n").parse::<i64>().unwrap_or(0));
        let p = st.row("SELECT customer, cur, payable FROM installments WHERE id=?1 AND cancelled=0 AND count>=?2 AND ?2>0", rusqlite::params![plan, n])?.ok_or("القسط غير موجود")?;
        let note = opt(a, "note").unwrap_or_else(|| format!("القسط {n}"));
        let (cur, amount) = money_in(a)?;
        let mut b = a.clone();
        b["for_cur"] = p["cur"].clone();
        let pays = self.pays(st, &b, cur, amount)?;
        let (party, cash, inst) = (s(&p, "customer"), cx.cash(st, a, cur)?, Some((plan, n)));
        let op = if p["payable"] == json!(1) {
            Op::VendorPayment { vendor: party, cur, amount, note, cash, pays, inst, back: false }
        } else {
            Op::Payment { customer: party, cur, amount, note, cash, pays, inst, back: false }
        };
        Ok(json!({"id": cx.record(st, op)?}))
    }

    /// صنف جديد أو معدَّل. الحقول التي لا تُرسل تبقى كما هي
    fn item_save(&self, st: &Store, cx: &Cx, a: &Value) -> R<String> {
        let id = opt(a, "id").unwrap_or_else(new_id);
        let old = st.item(&id)?;
        let is_new = old.is_none();
        let old = old.unwrap_or_default();
        let text = |k: &str| if a.get(k).is_some() { s(a, k) } else { s(&old, k) };
        let amount = |k: &str| if a.get(k).is_some() { opt(a, k).map(|v| parse_amount(&v)).transpose().map(|v| v.unwrap_or(0)) } else { Ok(old[k].as_i64().unwrap_or(0)) };
        let qty_of = |k: &str| if a.get(k).is_some() { opt(a, k).map(|v| parse_qty(&v)).transpose().map(|v| v.unwrap_or(0)) } else { Ok(old[k].as_i64().unwrap_or(0)) };
        let (barcode, pack_barcode, code) = (text("barcode"), text("pack_barcode"), text("code"));
        for b in [&barcode, &pack_barcode] {
            if !b.is_empty() && st.int("SELECT COUNT(*) FROM items WHERE (barcode=?1 OR pack_barcode=?1) AND id<>?2", [b, &id])? > 0 {
                return Err("هذا الباركود مستخدم لصنف آخر".into());
            }
        }
        if !barcode.is_empty() && barcode == pack_barcode {
            return Err("باركود العبوة مثل باركود القطعة".into());
        }
        if !code.is_empty() && st.int("SELECT COUNT(*) FROM items WHERE code=?1 AND id<>?2", [&code, &id])? > 0 {
            return Err("هذا الرمز مستخدم لصنف آخر".into());
        }
        let cur = Cur::parse(&if a.get("cur").is_some() || is_new { s(a, "cur") } else { s(&old, "cur") })?;
        if !is_new && s(&old, "cur") != cur.code() && old["qty"].as_i64().unwrap_or(0) != 0 {
            return Err("لا تتغيّر عملة صنف له كمية في المخزون".into());
        }
        let op = Op::ItemSave {
            id: id.clone(),
            name: text("name"),
            unit: Some(text("unit")).filter(|u| !u.is_empty()).unwrap_or_else(|| "قطعة".into()),
            cur,
            price: if is_new { parse_amount(&s(a, "price"))? } else { amount("price")? },
            barcode,
            min_qty: qty_of("min_qty")?,
            more: ItemMore {
                code,
                category: text("category"),
                pack_unit: text("pack_unit"),
                pack_factor: qty_of("pack_factor")?,
                pack_barcode,
                pack_price: amount("pack_price")?,
                price2: amount("price2")?,
                price3: amount("price3")?,
                expiry: text("expiry"),
                shelf: text("shelf"),
                specs: text("specs"),
            },
        };
        let qty = opt(a, "qty").map(|q| parse_qty(&q)).transpose()?;
        let cost = opt(a, "cost").map(|c| parse_amount(&c)).transpose()?;
        cx.record(st, op)?;
        match (qty, is_new) {
            // صنف جديد بكمية: رصيد افتتاحي بتكلفته
            (Some(q), true) if q > 0 => {
                cx.record(st, Op::StockAdd { item: id.clone(), qty: q, note: String::new(), cost: Some(cost.unwrap_or(0)), wh: opt(a, "wh"), opening: true })?;
            }
            (Some(q), false) => {
                cx.record(st, Op::StockSet { item: id.clone(), qty: q, wh: opt(a, "wh") })?;
            }
            _ => {}
        }
        Ok(id)
    }

    /// استيراد أصناف من جدول: الموجود (بالرمز أو الباركود أو الاسم) يُحدَّث أو يُتخطى، والسطر الخاطئ يُذكر سببه ولا يوقف غيره
    fn items_import(&self, st: &Store, cx: &Cx, a: &Value) -> R<Value> {
        let update = a["update"].as_bool().unwrap_or(false);
        let (mut added, mut updated, mut skipped, mut errors) = (0, 0, 0, vec![]);
        st.tx(|st| {
            for (i, r) in a["rows"].as_array().ok_or("لا توجد أسطر")?.iter().enumerate() {
                let mut found = None;
                for (col, v) in [("code", s(r, "code")), ("barcode", s(r, "barcode")), ("name", s(r, "name"))] {
                    if found.is_none() && !v.is_empty() {
                        found = st.row(&format!("SELECT id FROM items WHERE {col}=?1 AND archived=0"), [&v])?.map(|x| s(&x, "id"));
                    }
                }
                let mut r = r.clone();
                if let Some(id) = &found {
                    if !update {
                        skipped += 1;
                        continue;
                    }
                    r["id"] = json!(id);
                    // تحديث البيانات والأسعار فقط: الكمية والتكلفة من الفواتير والجرد
                    if let Some(o) = r.as_object_mut() {
                        o.retain(|k, v| !matches!(k.as_str(), "qty" | "cost") && v.as_str() != Some(""));
                    }
                } else if s(&r, "cur").is_empty() {
                    r["cur"] = json!("SYP");
                }
                // نقطة رجوع: سطر حُفظ نصفه يُلغى كله
                st.conn.execute_batch("SAVEPOINT row").map_err(|e| e.to_string())?;
                match self.item_save(st, cx, &r) {
                    Ok(_) => {
                        st.conn.execute_batch("RELEASE row").map_err(|e| e.to_string())?;
                        if found.is_some() {
                            updated += 1
                        } else {
                            added += 1
                        }
                    }
                    Err(m) => {
                        st.conn.execute_batch("ROLLBACK TO row; RELEASE row").map_err(|e| e.to_string())?;
                        errors.push(json!({"row": i + 1, "name": r["name"], "error": m}));
                    }
                }
            }
            Ok(())
        })?;
        Ok(json!({"added": added, "updated": updated, "skipped": skipped, "errors": errors}))
    }

    fn customer_save(&self, st: &Store, cx: &Cx, a: &Value) -> R<Value> {
        let old = match opt(a, "id") {
            Some(_) if !cx.user.manager => return Err(MANAGER_ONLY.into()),
            Some(id) => st.row("SELECT * FROM customers WHERE id=?1", [&id])?.ok_or("الطرف غير موجود")?,
            None => json!({}),
        };
        let is_new = old.get("id").is_none();
        let id = opt(a, "id").unwrap_or_else(new_id);
        let text = |k: &str, col: &str| if a.get(k).is_some() { s(a, k) } else { s(&old, col) };
        let kind = match text("kind", "kind").as_str() {
            "vendor" => PartyKind::Vendor,
            "both" => PartyKind::Both,
            _ => PartyKind::Customer,
        };
        let more = PartyMore {
            address: text("address", "address"),
            group: text("group", "grp"),
            limit: if a.get("limit").is_some() { opt(a, "limit").map(|v| parse_amount(&v)).transpose()?.unwrap_or(0) } else { old["lim"].as_i64().unwrap_or(0) },
            limit_cur: text("limit_cur", "lim_cur"),
            tier: text("tier", "tier").parse().unwrap_or(1),
            rep: text("rep", "rep"),
            cur: text("acc_cur", "acc_cur"),
            note: text("note", "note"),
        };
        let open = sums_in(a, "open")?;
        st.tx(|st| {
            cx.record(st, Op::CustomerSave { id: id.clone(), name: text("name", "name"), phone: text("phone", "phone"), kind, more: more.clone() })?;
            if a["acc_conv"].as_bool().unwrap_or(false) && !is_new && !more.cur.is_empty() {
                relink(st, cx, &id, Cur::parse(&more.cur)?)?;
            }
            // رصيد سابق عند الإضافة: على الزبون، أو للمورد علينا
            for (cur, v) in open.iter() {
                if is_new {
                    let (cur, v, note) = linked(st, &more.cur, cur, v, "رصيد سابق".into())?;
                    let vendor = kind == PartyKind::Vendor;
                    cx.record(st, if vendor { Op::VendorDebt { vendor: id.clone(), cur, amount: v, note } } else { Op::Debt { customer: id.clone(), cur, amount: v, note } })?;
                }
            }
            Ok(json!({"id": id}))
        })
    }

    fn account_save(&self, st: &Store, cx: &Cx, a: &Value) -> R<Value> {
        let kind = AccKind::parse(&s(a, "kind"))?;
        let is_box = a["is_box"].as_bool().unwrap_or(false);
        let parent = opt(a, "parent").unwrap_or_else(|| {
            match kind {
                AccKind::Asset => "11",
                AccKind::Liability => "2",
                AccKind::Equity => "3",
                AccKind::Income => "4",
                AccKind::Expense => "5",
            }
            .to_string()
        });
        if st.int("SELECT COUNT(*) FROM accounts WHERE id=?1", [&parent])? == 0 {
            return Err("الحساب الأب غير موجود".into());
        }
        let exists = |id: &str| st.int("SELECT COUNT(*) FROM accounts WHERE id=?1", [id]).map(|n| n > 0);
        let id = match (opt(a, "id"), opt(a, "code")) {
            (Some(id), _) => id,
            (None, Some(code)) => {
                let code = crate::money::normalize(&code);
                if !code.bytes().all(|b| b.is_ascii_digit()) || code.len() > 10 {
                    return Err("رمز الحساب أرقام فقط".into());
                }
                if exists(&code)? {
                    return Err("رمز الحساب مستخدم".into());
                }
                code
            }
            (None, None) => {
                // الرمز التالي تحت الأب: 11 → 11xx، 5 → 51xx. ما ينتهي بـ 9x محجوز لحسابات البرنامج
                let base = if parent.len() == 1 { parent.parse::<i64>().unwrap_or(0) * 1000 + 100 } else { parent.parse::<i64>().unwrap_or(0) * 100 };
                // الصناديق تتجاور: 1101، 1102، 1103، 1104...
                let sql = if is_box { "is_box=1 OR ?1 IS NULL" } else { "parent=?1 AND id GLOB '[0-9]*'" };
                let max = st.int(&format!("SELECT COALESCE(MAX(CAST(id AS INTEGER)),0) FROM accounts WHERE ({sql}) AND CAST(id AS INTEGER)%100<90"), [&parent])?;
                let mut next = max.max(base) + 1;
                while exists(&next.to_string())? {
                    next += 1;
                }
                next.to_string()
            }
        };
        let open = sums_in(a, "open")?;
        let fixed = match a["fixed"].as_bool() {
            Some(f) => f,
            None => st.int("SELECT COUNT(*) FROM accounts WHERE id=?1 AND fixed=1", [&id])? > 0,
        };
        let cur = opt(a, "cur").map(|c| Cur::parse(&c)).transpose()?.map(|c| c.code().to_string()).unwrap_or_default();
        if !cur.is_empty() && open.curs().iter().any(|c| c.code() != cur) {
            return Err("الرصيد الافتتاحي بغير عملة الصندوق".into());
        }
        st.tx(|st| {
            let name = s(a, "name");
            cx.record(st, Op::AccountSave { id: id.clone(), name: name.clone(), kind, parent: Some(parent), is_box, bank: a["bank"].as_bool().unwrap_or(false), cur, fixed })?;
            // رصيد افتتاحي في الجهة الطبيعية للحساب
            let sign = if matches!(kind, AccKind::Asset | AccKind::Expense) { 1 } else { -1 };
            let lines: Vec<JLine> = open
                .iter()
                .flat_map(|(cur, v)| {
                    let v = v * sign;
                    [JLine { account: id.clone(), cur, amount: v, party: None }, JLine { account: chart::OPENING.into(), cur, amount: -v, party: None }]
                })
                .collect();
            if !lines.is_empty() {
                cx.record(st, Op::Journal { memo: format!("رصيد افتتاحي: {name}"), lines })?;
            }
            Ok(json!({"id": id}))
        })
    }

    fn staff_save(&self, st: &Store, cx: &Cx, a: &Value) -> R<Value> {
        let id = opt(a, "id").unwrap_or_else(new_id);
        let old = st.row("SELECT * FROM staff WHERE id=?1", [&id])?.unwrap_or_default();
        let text = |k: &str| if a.get(k).is_some() { s(a, k) } else { s(&old, k) };
        let flag = |k: &str, def: bool| a[k].as_bool().unwrap_or_else(|| old[k].as_i64().map(|v| v == 1).unwrap_or(def));
        // pin: فارغ أو غائب = كما هو، «-» = إلغاء الدخول
        let pin = match opt(a, "pin").as_deref() {
            None => s(&old, "pin"),
            Some("-") => String::new(),
            Some(p) => users::hash_pin(p)?,
        };
        let perms = match a["perms"].as_array() {
            Some(v) => v.iter().filter_map(|p| p.as_str()).filter(|p| users::PERMS.contains(p)).map(String::from).collect(),
            None => s(&old, "perms").split(',').filter(|p| !p.is_empty()).map(String::from).collect(),
        };
        let amount = |k: &str| if a.get(k).is_some() { opt(a, k).map(|v| parse_amount(&v)).transpose().map(|v| v.unwrap_or(0)) } else { Ok(old[k].as_i64().unwrap_or(0)) };
        let op = Op::StaffSave {
            id: id.clone(),
            name: text("name"),
            salary: amount("salary")?,
            cur: Cur::parse(&Some(text("cur")).filter(|c| !c.is_empty()).unwrap_or_else(|| "SYP".into()))?,
            active: flag("active", true),
            more: StaffMore { manager: flag("manager", false), pin, perms, commission: amount("commission")?, wh: text("wh"), cash: text("cash"), phone: text("phone") },
        };
        cx.record(st, op)?;
        Ok(json!({"id": id}))
    }

    /// تصنيع كمية من وصفة (أو تفكيكها)
    fn assemble(&self, st: &Store, cx: &Cx, a: &Value) -> R<Value> {
        let r = st.row("SELECT id, item, qty, parts FROM recipes WHERE id=?1 AND archived=0", [s(a, "recipe")])?.ok_or("الوصفة غير موجودة")?;
        let qty = parse_qty(&s(a, "qty"))?;
        let reverse = a["reverse"].as_bool().unwrap_or(false);
        let wh = cx.wh(st, a)?;
        let at = wh.clone().unwrap_or_else(|| "main".into());
        let item = s(&r, "item");
        let cur_of = |id: &str| -> R<String> { Ok(st.item(id)?.map(|i| s(&i, "cur")).unwrap_or_default()) };
        let main = cur_of(&item)?;
        let rates = st.rates()?;
        let mut parts = vec![];
        for p in r["parts"].as_array().cloned().unwrap_or_default() {
            let need = mul_div(p["qty"].as_i64().unwrap_or(0), qty, r["qty"].as_i64().unwrap_or(1000));
            rates.need(1, Cur::parse(&cur_of(&s(&p, "item"))?)?, Cur::parse(&main)?)?;
            parts.push(RetLine { item: s(&p, "item"), qty: need, idx: None });
        }
        let short = |id: &str, need: i64| -> R<()> {
            let have = st.wh_qty(id, &at)?;
            if have < need {
                return Err(format!("الكمية لا تكفي من «{}»: المتوفر {}", item_name(st, id), have as f64 / 1000.0));
            }
            Ok(())
        };
        if reverse {
            short(&item, qty)?;
        } else {
            for p in &parts {
                short(&p.item, p.qty)?;
            }
        }
        Ok(json!({"id": cx.record(st, Op::Assemble { recipe: s(&r, "id"), item, qty, parts, wh, reverse, rate: st.rate(), rates, note: s(a, "note") })?}))
    }

    /// كل عملات العالم وسعرها في السوق، مع ما يستعمله المحل
    fn currencies(&self, st: &Store) -> R<Value> {
        let live: Rates = auto::live_rates(st);
        let mine = shop_curs(st)?;
        let all: Vec<Value> = crate::currencies::ALL.iter().map(|(c, n, y)| json!({"code": c, "name": n, "symbol": y, "live": Cur::parse(c).map_or(0, |c| live.per(c))})).collect();
        Ok(json!({"mine": mine, "all": all, "at": st.meta("fx_at").and_then(|v| v.parse::<i64>().ok())}))
    }

    pub(crate) fn shop(&self, st: &Store) -> Value {
        let g = |k: &str| st.setting(k).unwrap_or_default();
        json!({"name": g("shop_name"), "phone": g("phone"), "address": g("address"), "tax_no": g("tax_no"), "footer": g("footer"), "logo": g("logo")})
    }

    fn report(&self, st: &Store, cx: &Cx, a: &Value, nodebt: bool) -> R<Value> {
        let now = now_ms();
        let name = s(a, "name");
        if !cx.user.boss {
            if !STAFF_REPORTS.contains(&name.as_str()) || (nodebt && ["aging", "installments", "overdue"].contains(&name.as_str())) {
                return Err("هذا التقرير من جهاز المدير فقط".into());
            }
            if name != "daily" {
                cx.user.need("reports")?;
            }
        }
        let (from, to) = dates(a, if name == "daily" { reports::day_start(now) } else { reports::month_start(now) })?;
        let to_opt = if to == i64::MAX { None } else { Some(to) };
        let days = |def: i64| s(a, "days").parse::<i64>().unwrap_or(def);
        let r = match name.as_str() {
            "trial" => reports::trial_balance(st, if opt(a, "from").is_some() { from } else { i64::MIN }, to)?,
            "discounts" => reports::discounts(st, from, to)?,
            "balance" => reports::balance_sheet(st, to_opt)?,
            "income" => reports::income_statement(st, from, to)?,
            "ledger" => reports::ledger(st, &s(a, "account"), opt(a, "party").as_deref(), from, to)?,
            "journal" => json!(reports::journal(st, from, to, 500)?),
            "cash" => reports::cash_flow(st, from, to)?,
            "aging" => reports::aging(st, &s(a, "side"), now)?,
            "inventory" => reports::inventory(st, opt(a, "wh").as_deref(), s(a, "method") == "fifo")?,
            "low_stock" => json!(reports::low_stock(st)?),
            "slow" => json!(reports::slow_items(st, days(60), now)?),
            "expiry" => json!(reports::expiring(st, days(30), now)?),
            "profit_items" => json!(reports::profit_by_item(st, from, to)?),
            "installments" => json!(reports::installments_due(st, now + 7 * reports::DAY)?),
            "payroll" => json!(reports::payroll(st, &opt(a, "month").unwrap_or_else(this_month))?),
            "assets" => json!(reports::assets(st)?),
            "reps" => json!(views::reps(st, from, to, None)?),
            "daily" => {
                let who = if cx.user.can("reports") { opt(a, "who") } else { Some(cx.who(st)) };
                views::daily(st, from, to, who.as_deref())?
            }
            "overdue" => json!(views::overdue(st, days(30), now)?),
            _ => return Err("تقرير غير معروف".into()),
        };
        Ok(json!({"report": r, "from": from, "to": to_opt, "shop": self.shop(st)}))
    }

    fn status(&self, a: &Value) -> R<Value> {
        let st = self.lock();
        let role = st.role();
        let user = self.user(&st);
        let g = |k: &str| st.setting(k).unwrap_or_default();
        let sync = self.sync_state.lock().unwrap();
        let mut out = json!({
            "setup": role.is_some(),
            "role": match role { Some(Role::Manager) => "manager", Some(Role::Employee) => "employee", None => "" },
            // جهاز مقفل: لا يظهر شيء من البيانات حتى الدخول
            "locked": role.is_some() && user.is_err(),
            "has_users": st.int("SELECT COUNT(*) FROM staff WHERE active=1 AND pin<>''", [])? > 0,
            "owner_pin": st.meta("owner_pin").is_some(),
            "shop_name": g("shop_name"),
            "device_name": st.device_name(),
            "version": VERSION,
            "last_sync": st.meta("last_sync").and_then(|v| v.parse::<i64>().ok()),
            "pending": st.pending_count(),
            "syncing": sync.running,
            "sync_error": sync.last_error,
            "server_port": *self.server_port.lock().unwrap(),
            "manager_addr": st.meta("manager_addr"),
            "daily_backup": self.auto.status(),
        });
        let Ok(u) = user else { return Ok(out) };
        let o = out.as_object_mut().unwrap();
        o.insert("user".into(), json!({"id": u.staff.as_ref().map(|s| &s.0), "name": u.staff.as_ref().map(|s| s.1.clone()).unwrap_or_else(|| st.device_name()), "manager": u.manager, "boss": u.boss, "perms": u.perms, "wh": u.wh, "cash": u.cash}));
        for k in ["phone", "address"].iter().chain(SETTINGS) {
            o.insert(k.to_string(), json!(g(k)));
        }
        o.insert("rate".into(), json!(st.rate()));
        o.insert("curs".into(), shop_curs(&st)?);
        o.insert("warehouses".into(), json!(st.int("SELECT COUNT(*) FROM warehouses", [])?));
        o.insert("rejected".into(), st.meta("rejected").and_then(|v| serde_json::from_str(&v).ok()).unwrap_or(json!([])));
        o.insert("last_backup".into(), json!(st.meta("last_backup").and_then(|v| v.parse::<i64>().ok())));
        // الموظف يرى مبيعاته هو
        let me = u.staff.as_ref().map(|s| s.0.clone()).unwrap_or_else(|| st.device_id());
        let today = st.sales_total_since(a["day_start"].as_i64().unwrap_or(0), if u.boss { None } else { Some(&me) })?;
        o.insert("demo".into(), json!(crate::demo::added(&st)));
        o.insert("today".into(), today);
        o.insert("review".into(), json!(if u.manager { reports::review_count(&st) } else { 0 }));
        Ok(out)
    }
}

fn item_name(st: &Store, id: &str) -> String {
    st.item(id).ok().flatten().map(|i| s(&i, "name")).unwrap_or_default()
}

/// أصناف وكمياتها من الطلب (مناقلة، جرد، وصفة)
fn qty_lines(st: &Store, a: &Value) -> R<Vec<RetLine>> {
    let mut out: Vec<RetLine> = vec![];
    for l in a["lines"].as_array().cloned().unwrap_or_default() {
        let (item, qty) = (s(&l, "item"), parse_qty(&s(&l, "qty"))?);
        if st.item(&item)?.is_none() {
            return Err("صنف غير موجود".into());
        }
        if out.iter().any(|x| x.item == item) {
            return Err(format!("الصنف «{}» مكرر", item_name(st, &item)));
        }
        out.push(RetLine { item, qty, idx: None });
    }
    Ok(out)
}

/// عملات المحل: الليرة والدولار وما أضافه، مع سعر كل منها (كم وحدة للدولار ×1000000) وهل هي مربوطة بالدولار
fn shop_curs(st: &Store) -> R<Value> {
    let rates = st.rates()?;
    let mut out = vec![];
    for c in [Cur::SYP, Cur::USD] {
        let k = crate::currencies::ALL.iter().find(|x| x.0 == c.code()).unwrap();
        out.push(json!({"code": c, "name": k.1, "symbol": k.2, "per": rates.per(c), "auto": false}));
    }
    out.extend(st.rows("SELECT code, name, symbol, per, auto FROM currencies WHERE length(code)=3 ORDER BY rowid", [])?.into_iter().map(crate::store::bools(&["auto"])));
    Ok(json!(out))
}

/// فترة من التاريخين from وto («إلى» تشمل اليوم كله)، وبدايتها def إن لم تُحدَّد
fn dates(a: &Value, def: i64) -> R<(i64, i64)> {
    let from = match &a["from"] {
        Value::Number(n) => n.as_i64().unwrap_or(def),
        Value::String(v) if !v.trim().is_empty() => reports::parse_date(v)?,
        _ => def,
    };
    let to = match &a["to"] {
        Value::String(v) if !v.trim().is_empty() => reports::parse_date(v)? + reports::DAY - 1,
        Value::Number(n) => n.as_i64().unwrap_or(i64::MAX),
        _ => i64::MAX,
    };
    Ok((from, to))
}

/// رمز QR كصورة SVG
pub(crate) fn qr(text: &str) -> R<String> {
    Ok(qrcode::QrCode::new(text.as_bytes())
        .map_err(|e| e.to_string())?
        .render::<qrcode::render::svg::Color>()
        .min_dimensions(240, 240)
        .quiet_zone(true)
        .build())
}

#[cfg(test)]
mod tests {
    #[test]
    fn ean13_check_digit() {
        assert_eq!(super::ean13("629104150021"), "6291041500213");
    }
}
