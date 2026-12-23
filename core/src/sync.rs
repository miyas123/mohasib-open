//! Sync over the shop's Wi-Fi: the manager's device runs a small server, and employee devices connect to it directly.
//! Messages are encrypted with a key for each device, handed over at pairing. Nothing goes through the internet.
//!
//! المزامنة بين المدير والموظفين: جهاز المدير خادم صغير على شبكة الواي فاي، وجهاز الموظف يتصل به مباشرة.
//! الرسائل مشفّرة بمفتاح خاص لكل جهاز يُسلَّم عند الربط برمز QR.
//! لا شيء يمر عبر الإنترنت.

use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, UdpSocket};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64U;
use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::crypto::{self, Wire};
use crate::ops::{now_ms, Envelope, Line, Op, RetLine, Sums, Terms};
use crate::money::{MAX, TOO_BIG};
use crate::store::{Role, Store};

/// TCP port of the manager's server. The next nine are tried when it is taken.
pub const DEFAULT_PORT: u16 = 47321;
/// UDP port on which the manager's device answers a search.
pub const DISCOVERY_PORT: u16 = 47322;
const PAGE: i64 = 500;
/// Protocol version. Raise it when the meaning of what devices exchange changes; older employee devices are then asked to update.
///
/// إصدار بروتوكول المزامنة: يرتفع عند إضافة عمليات لا يفهمها الإصدار الأقدم
pub const PROTO: u32 = 5;
/// Life of a pairing code: 15 minutes.
///
/// صلاحية رمز الربط: 15 دقيقة
pub const PAIR_TTL_MS: i64 = 15 * 60 * 1000;

type R<T> = Result<T, String>;

#[derive(Serialize, Deserialize)]
struct PairReq {
    name: String,
}

#[derive(Serialize, Deserialize)]
struct PairResp {
    shop_id: String,
    key: String,
    manager: String,
}

/// What an employee's device sends: its position in the log, and its new operations.
#[derive(Serialize, Deserialize)]
pub struct SyncReq {
    /// إصدار بروتوكول المزامنة (الإصدار 2.0 لا يرسله)
    #[serde(default)]
    pub proto: u32,
    pub epoch: Option<String>,
    pub since: i64,
    pub ops: Vec<Envelope>,
}

/// The manager's reply: numbered operations after that position, and the ids it refused.
/// `more`: another page follows. `reset`: the manager's log changed (a restored backup), so start again.
#[derive(Serialize, Deserialize, Default)]
pub struct SyncResp {
    pub epoch: String,
    pub ops: Vec<(i64, Envelope)>,
    pub more: bool,
    pub rejected: Vec<String>,
    pub reset: bool,
}

// ---------- رمز الربط ----------

/// A decoded pairing code.
pub struct PairCode {
    /// عنوان جهاز المدير على الواي فاي
    pub addr: SocketAddrV4,
    /// مفتاح الربط: يشفّر طلب الربط ورده
    pub key: String,
}

/// Pairing code: "MH" + base64url(IPv4 address + port + key).
///
/// "MH" + base64url(عنوان IPv4 + المنفذ + مفتاح الربط)
pub fn encode_pair_code(addr: SocketAddrV4, key_b64: &str) -> String {
    let key = base64::engine::general_purpose::STANDARD.decode(key_b64).unwrap_or_default();
    let mut raw = Vec::with_capacity(38);
    raw.extend_from_slice(&addr.ip().octets());
    raw.extend_from_slice(&addr.port().to_be_bytes());
    raw.extend_from_slice(&key);
    format!("MH{}", B64U.encode(raw))
}

/// Reads a pairing code.
pub fn decode_pair_code(code: &str) -> R<PairCode> {
    let code: String = code.chars().filter(|c| !c.is_whitespace()).collect();
    let body = code.strip_prefix("MH").ok_or("رمز الربط غير صحيح")?;
    let raw = B64U.decode(body).map_err(|_| "رمز الربط غير صحيح")?;
    if raw.len() != 38 {
        return Err("رمز الربط غير صحيح".into());
    }
    Ok(PairCode {
        addr: SocketAddrV4::new(Ipv4Addr::new(raw[0], raw[1], raw[2], raw[3]), u16::from_be_bytes([raw[4], raw[5]])),
        key: base64::engine::general_purpose::STANDARD.encode(&raw[6..38]),
    })
}

// ---------- قواعد قبول العمليات ----------

/// Checks that an operation makes sense, whichever device it came from: amounts, dates, required fields. A new operation needs its rules here.
///
/// فحص منطقي لعملية قبل تسجيلها (من أي جهاز).
pub fn validate(op: &Op) -> R<()> {
    let nonempty = |s: &str, what: &str| if s.trim().is_empty() { Err(format!("{what} مطلوب")) } else { Ok(()) };
    let positive = |v: i64| if v <= 0 { Err("المبلغ يجب أن يكون أكبر من صفر".to_string()) } else { Ok(()) };
    let ret_ok = |lines: &[RetLine]| {
        if lines.is_empty() || lines.iter().any(|l| l.qty <= 0) {
            return Err("حدد الكميات المرتجعة".to_string());
        }
        Ok(())
    };
    let qtys_ok = |lines: &[RetLine]| {
        if lines.is_empty() || lines.iter().any(|l| l.qty <= 0) {
            return Err("حدد الأصناف وكمياتها".to_string());
        }
        Ok(())
    };
    if too_big(&serde_json::to_value(op).map_err(|e| e.to_string())?) {
        return Err(TOO_BIG.into());
    }
    match op {
        Op::ItemSave { name, price, min_qty, more, .. } => {
            nonempty(name, "اسم الصنف")?;
            if [*price, *min_qty, more.price2, more.price3, more.pack_price, more.pack_factor].iter().any(|v| *v < 0) {
                return Err("السعر لا يكون سالباً".into());
            }
            if more.pack_unit.is_empty() != (more.pack_factor == 0) {
                return Err("اكتب اسم العبوة وعدد الوحدات فيها معاً".into());
            }
            if !more.expiry.is_empty() {
                crate::reports::parse_date(&more.expiry)?;
            }
        }
        Op::CustomerSave { name, .. } => nonempty(name, "الاسم")?,
        Op::WarehouseSave { name, .. } => nonempty(name, "اسم المستودع")?,
        Op::StaffSave { name, salary, .. } => {
            nonempty(name, "اسم الموظف")?;
            if *salary < 0 {
                return Err("الراتب لا يكون سالباً".into());
            }
        }
        Op::AccountSave { id, name, .. } => {
            nonempty(name, "اسم الحساب")?;
            nonempty(id, "رمز الحساب")?;
        }
        Op::Sale { customer, debt, lines, terms, .. } => {
            doc_ok(lines, terms, customer.is_some())?;
            if *debt && customer.is_none() {
                return Err("اختر الزبون للبيع بالدين".into());
            }
        }
        Op::Purchase { vendor, credit, lines, terms, .. } => {
            doc_ok(lines, terms, vendor.is_some())?;
            if *credit && vendor.is_none() {
                return Err("اختر المورد للشراء بالدين".into());
            }
        }
        Op::FreeReturn { party, credit, lines, terms, .. } => {
            doc_ok(lines, terms, party.is_some())?;
            if *credit && party.is_none() {
                return Err("اختر صاحب المرتجع ليُسجَّل على حسابه".into());
            }
        }
        Op::Quote { lines, terms, .. } => doc_ok(lines, terms, true)?,
        Op::SaleReturn { lines, .. } | Op::PurchaseReturn { lines, .. } => ret_ok(lines)?,
        Op::Payment { amount, pays, .. } | Op::VendorPayment { amount, pays, .. } => {
            positive(*amount)?;
            positive(pays.map_or(1, |p| p.1))?;
        }
        Op::Debt { amount, .. }
        | Op::VendorDebt { amount, .. }
        | Op::Expense { amount, .. }
        | Op::Income { amount, .. }
        | Op::Advance { amount, .. } => positive(*amount)?,
        Op::Transfer { from, to, amount, .. } => {
            positive(*amount)?;
            if from == to {
                return Err("اختر صندوقين مختلفين".into());
            }
        }
        Op::Exchange { from_cur, from_amount, to_cur, to_amount, .. } => {
            positive(*from_amount)?;
            positive(*to_amount)?;
            if from_cur == to_cur {
                return Err("التصريف يكون بين عملتين مختلفتين".into());
            }
        }
        Op::Journal { memo, lines } => {
            nonempty(memo, "البيان")?;
            if lines.len() < 2 || lines.iter().any(|l| l.amount == 0) {
                return Err("القيد يحتاج سطرين على الأقل بمبالغ غير صفرية".into());
            }
            let mut sum = Sums::default();
            lines.iter().for_each(|l| sum[l.cur] += l.amount);
            if !sum.is_zero() {
                return Err("القيد غير متوازن: المدين يجب أن يساوي الدائن لكل عملة".into());
            }
        }
        Op::InstallmentPlan { total, count, every, .. } => {
            positive(*total)?;
            if *count < 1 || *count > 120 {
                return Err("عدد الأقساط من 1 إلى 120".into());
            }
            if *every < 0 || *every > 3650 {
                return Err("المدة بين الأقساط غير صحيحة".into());
            }
        }
        Op::CheckAdd { no, amount, .. } => {
            nonempty(no, "رقم الشيك")?;
            positive(*amount)?;
        }
        Op::CheckAct { act, party, .. } => match act.as_str() {
            "collect" | "bounce" => {}
            "endorse" if party.is_some() => {}
            "endorse" => return Err("اختر المورد الذي يُجيَّر له الشيك".into()),
            _ => return Err("إجراء غير معروف على الشيك".into()),
        },
        Op::ShiftOpen { open: v, .. } | Op::ShiftClose { counted: v, .. } if v.iter().any(|x| x.1 < 0) => return Err("المبلغ لا يكون سالباً".into()),
        Op::CurrencySave { code, name, rate, per, .. } => {
            nonempty(code, "رمز العملة")?;
            nonempty(name, "اسم العملة")?;
            positive((*rate).max(*per))?;
            if ["SYP", "USD"].contains(&code.as_str()) {
                return Err("الليرة والدولار موجودتان في البرنامج".into());
            }
        }
        Op::PriceChange { pct, .. } if *pct == 0 || !(-9_000..=100_000).contains(pct) => return Err("النسبة غير صحيحة".into()),
        Op::RecipeSave { item, qty, parts, .. } | Op::Assemble { item, qty, parts, .. } => {
            qtys_ok(parts)?;
            if *qty <= 0 {
                return Err("كمية المنتج غير صحيحة".into());
            }
            if parts.iter().any(|p| p.item == *item) {
                return Err("المنتج لا يكون من مكوّنات نفسه".into());
            }
        }
        Op::Stocktake { lines, .. } if lines.is_empty() || lines.iter().any(|l| l.qty < 0) => return Err("اكتب الكميات الفعلية".into()),
        Op::StockMove { from, to, lines, .. } => {
            qtys_ok(lines)?;
            if from == to {
                return Err("اختر مستودعين مختلفين".into());
            }
        }
        Op::SalaryPay { month, amount, deduct, .. } => {
            positive(*amount)?;
            if *deduct < 0 || deduct > amount {
                return Err("الخصم من السلف غير صحيح".into());
            }
            if month.len() != 7 {
                return Err("الشهر غير صحيح".into());
            }
        }
        Op::AssetBuy { name, cost, salvage, life_months, .. } => {
            nonempty(name, "اسم الأصل")?;
            positive(*cost)?;
            if *salvage < 0 || salvage > cost || *life_months < 1 {
                return Err("قيمة الخردة أو العمر غير صحيح".into());
            }
        }
        Op::Depreciate { month } if month.len() != 7 => return Err("الشهر غير صحيح".into()),
        Op::AssetDispose { amount, .. } if *amount < 0 => return Err("المبلغ لا يكون سالباً".into()),
        Op::StockSet { qty, .. } if *qty < 0 => return Err("الكمية لا تكون سالبة".into()),
        Op::StockTransfer { from, to, qty, .. } => {
            if from == to || *qty <= 0 {
                return Err("اختر مستودعين مختلفين وكمية صحيحة".into());
            }
        }
        Op::Settings { rate: Some(r), .. } if *r < 0 => return Err("سعر الصرف لا يكون سالباً".into()),
        _ => {}
    }
    Ok(())
}

/// هل في العملية رقم فوق الحد؟
fn too_big(v: &Value) -> bool {
    match v {
        Value::Number(n) => n.as_i64().map_or(true, |n| n.unsigned_abs() > MAX as u64),
        Value::Array(a) => a.iter().any(too_big),
        Value::Object(o) => o.values().any(too_big),
        _ => false,
    }
}

/// أسطر المستند وشروطه: لا كميات ولا مبالغ سالبة، والمدفوع لا يتجاوز المجموع
fn doc_ok(lines: &[Line], t: &Terms, party: bool) -> R<()> {
    if lines.is_empty() {
        return Err("السلة فارغة".into());
    }
    if lines.iter().any(|l| l.qty <= 0 || l.price < 0 || l.packs < 0) {
        return Err("كمية أو سعر غير صحيح".into());
    }
    if lines.iter().any(|l| l.disc < 0 || l.total() < 0) {
        return Err("خصم السطر أكبر من قيمته".into());
    }
    let mut sum = Sums::default();
    for l in lines {
        sum[l.cur] += l.total(); // كل سطر حتى 10^18، فيُفحص المجموع بعد كل سطر
        if sum[l.cur] > MAX {
            return Err(TOO_BIG.into());
        }
    }
    let total = crate::post::doc_total(lines, t);
    if total.iter().any(|(_, v)| v > MAX) {
        return Err(TOO_BIG.into());
    }
    let (mut sub, mut paid) = (Sums::default(), Sums::default());
    lines.iter().for_each(|l| sub[l.cur] += l.total());
    t.pay.iter().for_each(|p| paid[p.for_cur] += p.for_amount);
    if t.disc.iter().any(|(c, v)| v < 0 || v > sub[c]) || t.tax.iter().chain(t.ship.iter()).any(|(_, v)| v < 0) {
        return Err("الخصم أو الضريبة أو النقل غير صحيح".into());
    }
    if paid.iter().any(|(c, v)| v > total[c]) {
        return Err("المدفوع أكبر من مجموع الفاتورة".into());
    }
    if t.pay.iter().any(|p| p.amount < 0 || p.for_amount <= 0 || (p.credit && !party)) {
        return Err("طريقة الدفع غير صحيحة".into());
    }
    Ok(())
}

/// صندوق صالح: فارغ (الافتراضي) أو حساب صندوق موجود
fn box_ok(store: &Store, cash: &Option<String>) -> bool {
    match cash {
        None => true,
        Some(c) => store.int("SELECT COUNT(*) FROM accounts WHERE id=?1 AND is_box=1", [c]).unwrap_or(0) > 0,
    }
}

/// Whether the manager accepts an operation from an employee's device: permissions, references and limits.
///
/// هل يقبل المدير هذه العملية القادمة من جهاز آخر؟
fn accept_remote(store: &Store, env: &Envelope) -> bool {
    if validate(&env.op).is_err() {
        return false;
    }
    if env.dev == store.device_id() {
        return true; // عملية للمدير نفسه أعادها موظف بعد استعادة نسخة احتياطية
    }
    // صلاحية الموظف الداخل برمزه كما سجّلها المدير. البيع والقبض لكل جهاز مربوط
    let allowed = match env.op.employee_perm() {
        None => false,
        Some("") => true,
        Some(perm) => env.staff.as_deref().is_some_and(|id| crate::users::staff_can(store, id, perm)),
    };
    allowed
        && match &env.op {
            Op::CustomerSave { id, .. } => !store.customer_exists(id), // الموظف يضيف زبوناً ولا يعدّل
            Op::Sale { cash, terms, .. } => {
                box_ok(store, cash) && terms.pay.iter().all(|p| box_ok(store, &p.cash)) && terms.replaces.as_deref().is_none_or(|t| staff_void_ok(store, t))
            }
            // تعديل فاتورة الشراء للمدير وحده
            Op::Purchase { cash, terms, .. } => box_ok(store, cash) && terms.pay.iter().all(|p| box_ok(store, &p.cash)) && terms.replaces.is_none(),
            Op::Payment { cash, .. }
            | Op::SaleReturn { cash, .. }
            | Op::PurchaseReturn { cash, .. }
            | Op::FreeReturn { cash, .. } => box_ok(store, cash),
            // المصاريف وحدها: السحب من الصندوق (رأس المال) للمدير
            Op::Expense { cash, account, .. } => {
                box_ok(store, cash) && store.int("SELECT COUNT(*) FROM accounts WHERE id=?1 AND kind='expense'", [account]).unwrap_or(0) > 0
            }
            Op::Void { target } => staff_void_ok(store, target),
            Op::Quote { id, .. } | Op::QuoteCancel { id } => {
                store.int("SELECT COUNT(*) FROM quotes WHERE id=?1 AND (doc IS NOT NULL OR cancelled=1)", [id]).unwrap_or(1) == 0
            }
            Op::ShiftClose { id, .. } => store.int("SELECT COUNT(*) FROM shifts WHERE id=?1 AND who=?2", [id.as_str(), env.who()]).unwrap_or(0) > 0,
            _ => true,
        }
}

/// هل يقبل المدير إلغاء هذا المستند أو تعديله من جهاز موظف؟ (لم يُلغَ قبلها، وبلا مرتجعات، وخارج الفترة المقفلة)
fn staff_void_ok(store: &Store, target: &str) -> bool {
    store.op(target).ok().flatten().is_some_and(|e| {
        e.op.staff_voidable()
            && !store.is_voided(target)
            && store.int("SELECT COUNT(*) FROM returns WHERE ref=?1 AND voided=0", [target]).unwrap_or(1) == 0
            && crate::reports::check_lock(store, e.at).is_ok()
    })
}

// ---------- جهة المدير ----------

/// A new id for the log. When it changes, employee devices upload everything again.
pub fn new_epoch() -> String {
    crate::ops::new_id()
}

/// Starts a new pairing code, valid for 15 minutes, for the first device that uses it.
///
/// يبدأ رمز ربط جديد صالحاً 15 دقيقة، لأول جهاز يستعمله.
pub fn start_pairing(store: &Store) -> R<String> {
    let key = crypto::new_key();
    store.set_meta("pair_key", &key)?;
    store.del_meta("pair_dev")?;
    store.set_meta("pair_exp", &(now_ms() + PAIR_TTL_MS).to_string())?;
    Ok(key)
}

/// Manager's side of pairing: takes the encrypted request and returns the encrypted reply, or an HTTP status and a text.
pub fn handle_pair(store: &Store, body: &str) -> Result<String, (u16, String)> {
    let wire: Wire = serde_json::from_str(body).map_err(|_| (400, "طلب غير صحيح".to_string()))?;
    let key = store.meta("pair_key").ok_or((410, "انتهت صلاحية رمز الربط، اطلب من المدير رمزاً جديداً".to_string()))?;
    let exp: i64 = store.meta("pair_exp").and_then(|v| v.parse().ok()).unwrap_or(0);
    if now_ms() > exp {
        return Err((410, "انتهت صلاحية رمز الربط، اطلب من المدير رمزاً جديداً".into()));
    }
    let plain = crypto::open(&key, &wire).map_err(|m| (401, m))?;
    let req: PairReq = serde_json::from_slice(&plain).map_err(|_| (400, "طلب غير صحيح".to_string()))?;
    if wire.d.trim().is_empty() || wire.d == store.device_id() {
        return Err((400, "معرّف جهاز غير صحيح".into()));
    }
    // الجهاز نفسه يُقبل ثانية: قد يضيع الرد في الشبكة فيعيد المحاولة
    if store.meta("pair_dev").is_some_and(|d| d != wire.d) {
        return Err((410, "هذا الرمز استُعمل لجهاز آخر، اطلب من المدير رمزاً جديداً".into()));
    }
    store.set_meta("pair_dev", &wire.d).map_err(|m| (500, m))?;
    let dev_key = crypto::new_key();
    let name = if req.name.trim().is_empty() { "موظف".to_string() } else { req.name.trim().to_string() };
    store
        .conn
        .execute(
            "INSERT INTO devices(id,name,key,added) VALUES(?1,?2,?3,?4)
             ON CONFLICT(id) DO UPDATE SET name=excluded.name, key=excluded.key, revoked=0",
            rusqlite::params![wire.d, name, dev_key, now_ms()],
        )
        .map_err(|e| (500, e.to_string()))?;
    let resp = PairResp { shop_id: store.meta("shop_id").unwrap_or_default(), key: dev_key, manager: store.device_id() };
    crypto::seal(&key, &store.device_id(), &serde_json::to_vec(&resp).unwrap()).map_err(|m| (500, m))
}

/// Manager's side of a sync: checks each operation, numbers and applies the accepted ones, and replies with what is new.
pub fn handle_sync(store: &Store, body: &str) -> Result<String, (u16, String)> {
    let wire: Wire = serde_json::from_str(body).map_err(|_| (400, "طلب غير صحيح".to_string()))?;
    let (key, revoked) = store
        .device_key(&wire.d)
        .map_err(|m| (500, m))?
        .ok_or((401, "هذا الجهاز غير مربوط بجهاز المدير. اربطه من جديد".to_string()))?;
    if revoked {
        return Err((403, "أوقف المدير ربط هذا الجهاز".into()));
    }
    let plain = crypto::open(&key, &wire).map_err(|m| (401, m))?;
    let req: SyncReq = serde_json::from_slice(&plain).map_err(|_| (426, OLD_EMPLOYEE.to_string()))?;
    if req.proto < PROTO {
        return Err((426, OLD_EMPLOYEE.into()));
    }
    let epoch = store.meta("epoch").unwrap_or_default();
    let resp = store
        .tx(|s| {
            let mut rejected = vec![];
            for env in &req.ops {
                if s.has_op(&env.id)? {
                    continue;
                }
                if accept_remote(s, env) {
                    s.insert(env, true)?;
                    s.apply(env)?;
                } else {
                    rejected.push(env.id.clone());
                }
            }
            s.conn
                .execute("UPDATE devices SET last_seen=?1 WHERE id=?2", rusqlite::params![now_ms(), wire.d])
                .map_err(|e| e.to_string())?;
            if req.epoch.as_deref().is_some_and(|e| e != epoch) {
                return Ok(SyncResp { epoch: epoch.clone(), reset: true, rejected, ..Default::default() });
            }
            let since = if req.epoch.is_none() { 0 } else { req.since };
            let ops = s.ops_after(since, PAGE)?;
            Ok(SyncResp { epoch: epoch.clone(), more: ops.len() as i64 == PAGE, ops, rejected, reset: false })
        })
        .map_err(|m| (500, m))?;
    crypto::seal(&key, &store.device_id(), &serde_json::to_vec(&resp).unwrap()).map_err(|m| (500, m))
}

/// Starts the manager's sync server and returns its port.
///
/// خادم المزامنة على جهاز المدير. يعيد المنفذ الذي يعمل عليه.
pub fn start_server(store: Arc<Mutex<Store>>, first_port: u16) -> R<u16> {
    let mut last_err = String::new();
    for port in first_port..first_port + 10 {
        match tiny_http::Server::http(("0.0.0.0", port)) {
            Ok(server) => {
                let st = store.clone();
                std::thread::spawn(move || {
                    serve(server, &st);
                    // tiny_http ينهي الخادم عند أول خطأ في استقبال اتصال: يُعاد على المنفذ نفسه الذي يعرفه الموظفون
                    loop {
                        std::thread::sleep(Duration::from_secs(1));
                        if let Ok(server) = tiny_http::Server::http(("0.0.0.0", port)) {
                            serve(server, &st);
                        }
                    }
                });
                let st = store.clone();
                std::thread::spawn(move || discovery_responder(st, port));
                return Ok(port);
            }
            Err(e) => last_err = e.to_string(),
        }
    }
    Err(format!("تعذر تشغيل خادم المزامنة: {last_err}"))
}

fn serve(server: tiny_http::Server, store: &Mutex<Store>) {
    use std::io::Read;
    for mut req in server.incoming_requests() {
        let mut body = String::new();
        let too_big = req.body_length().unwrap_or(0) > 50 * 1024 * 1024;
        let res = if too_big || req.as_reader().take(50 * 1024 * 1024).read_to_string(&mut body).is_err() {
            Err((413, "طلب كبير جداً".to_string()))
        } else {
            let path = req.url().to_string();
            let store = store.lock().unwrap_or_else(|p| p.into_inner());
            match (req.method(), path.as_str()) {
                (tiny_http::Method::Post, "/pair") => handle_pair(&store, &body),
                (tiny_http::Method::Post, "/sync") => handle_sync(&store, &body),
                (tiny_http::Method::Get, "/ping") => Ok("{\"app\":\"mohasib\"}".to_string()),
                _ => Err((404, "غير موجود".to_string())),
            }
        };
        let (code, text) = match res {
            Ok(t) => (200, t),
            Err((c, m)) => (c, serde_json::json!({ "error": m }).to_string()),
        };
        let header = tiny_http::Header::from_bytes(&b"Content-Type"[..], &b"application/json; charset=utf-8"[..]).unwrap();
        let _ = req.respond(tiny_http::Response::from_string(text).with_status_code(code).with_header(header));
    }
}

/// يرد على أجهزة الموظفين التي تبحث عن المدير إن تغيّر عنوانه على الشبكة.
fn discovery_responder(store: Arc<Mutex<Store>>, port: u16) {
    let Ok(sock) = UdpSocket::bind(("0.0.0.0", DISCOVERY_PORT)) else { return };
    let mut buf = [0u8; 128];
    loop {
        let Ok((n, from)) = sock.recv_from(&mut buf) else { continue };
        let msg = &buf[..n];
        let shop = store.lock().map(|s| s.meta("shop_id").unwrap_or_default()).unwrap_or_default();
        if msg.starts_with(b"MHQ?") && &msg[4..] == shop.as_bytes() && !shop.is_empty() {
            let mut reply = b"MHA!".to_vec();
            reply.extend_from_slice(&port.to_be_bytes());
            reply.extend_from_slice(shop.as_bytes());
            let _ = sock.send_to(&reply, from);
        }
    }
}

// ---------- جهة الموظف ----------

enum NetErr {
    Unreachable,
    Status(String),
}

fn post(addr: &str, path: &str, body: String) -> Result<String, NetErr> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(20)))
        .timeout_connect(Some(Duration::from_secs(4)))
        .http_status_as_error(false)
        .proxy(None) // اتصال محلي مباشر دائماً، لا يمر عبر أي وسيط
        .build()
        .into();
    let mut resp = agent
        .post(&format!("http://{addr}{path}"))
        .header("Content-Type", "application/json")
        .send(body)
        .map_err(|_| NetErr::Unreachable)?;
    let status = resp.status().as_u16();
    let text = resp
        .body_mut()
        .with_config()
        .limit(64 * 1024 * 1024)
        .read_to_string()
        .map_err(|_| NetErr::Unreachable)?;
    if status == 200 {
        Ok(text)
    } else {
        let msg = serde_json::from_str::<serde_json::Value>(&text)
            .ok()
            .and_then(|v| v["error"].as_str().map(String::from))
            .unwrap_or_else(|| format!("رد غير متوقع ({status})"));
        Err(NetErr::Status(msg))
    }
}

const OLD_EMPLOYEE: &str = "برنامج محاسب على جهاز الموظف قديم. حدّثه إلى آخر إصدار ثم زامن";
/// Error text when the manager's device does not answer.
pub const UNREACHABLE: &str = "تعذر الوصول إلى جهاز المدير. تأكد أن الجهازين على نفس شبكة الواي فاي وأن البرنامج مفتوح على جهاز المدير";

/// Looks for the manager's device of this shop with a broadcast on the local network.
///
/// يبحث عن جهاز المدير على الشبكة المحلية برسالة بث.
pub fn discover(shop_id: &str) -> Option<SocketAddr> {
    let sock = UdpSocket::bind(("0.0.0.0", 0)).ok()?;
    sock.set_broadcast(true).ok()?;
    sock.set_read_timeout(Some(Duration::from_millis(700))).ok()?;
    let mut q = b"MHQ?".to_vec();
    q.extend_from_slice(shop_id.as_bytes());
    let mut buf = [0u8; 128];
    for _ in 0..3 {
        let _ = sock.send_to(&q, (Ipv4Addr::BROADCAST, DISCOVERY_PORT));
        while let Ok((n, from)) = sock.recv_from(&mut buf) {
            let m = &buf[..n];
            if n >= 6 && m.starts_with(b"MHA!") && &m[6..] == shop_id.as_bytes() {
                let port = u16::from_be_bytes([m[4], m[5]]);
                return Some(SocketAddr::new(from.ip(), port));
            }
        }
    }
    None
}

/// Pairs this device with the manager's device. The first sync follows from `api.rs`.
///
/// يربط هذا الجهاز بجهاز المدير برمز الربط، على شبكة الواي فاي نفسها.
/// المزامنة الأولى بعده من api.rs.
pub fn join(store: &Mutex<Store>, code: &str, name: &str) -> R<()> {
    let pc = decode_pair_code(code)?;
    let name = name.trim();
    if name.is_empty() {
        return Err("اكتب اسمك".into());
    }
    let dev = {
        let s = store.lock().unwrap();
        if s.role().is_some() {
            return Err("هذا الجهاز مُعدّ مسبقاً".into());
        }
        let mut d = s.device_id();
        if d.is_empty() {
            d = crate::ops::new_id();
            s.set_meta("device_id", &d)?;
        }
        d
    };
    let body = crypto::seal(&pc.key, &dev, &serde_json::to_vec(&PairReq { name: name.into() }).unwrap())?;
    let text = post(&pc.addr.to_string(), "/pair", body).map_err(|e| match e {
        NetErr::Unreachable => UNREACHABLE.to_string(),
        NetErr::Status(m) => m,
    })?;
    let wire: Wire = serde_json::from_str(&text).map_err(|_| "رد غير صحيح من جهاز المدير")?;
    let resp: PairResp = serde_json::from_slice(&crypto::open(&pc.key, &wire)?).map_err(|_| "رد غير صحيح من جهاز المدير")?;
    let s = store.lock().unwrap();
    s.tx(|s| {
        s.set_meta("role", "employee")?;
        s.set_meta("device_name", name)?;
        s.set_meta("shop_id", &resp.shop_id)?;
        s.set_meta("manager_id", &resp.manager)?;
        s.set_meta("dev_key", &resp.key)?;
        s.set_meta("manager_addr", &pc.addr.to_string())?;
        s.set_meta("last_cseq", "0")
    })
}

/// Number of operations received and sent in a sync.
#[derive(Default)]
pub struct SyncOutcome {
    pub received: usize,
    pub sent: usize,
}

/// طلب مزامنة مشفّر بمفتاح هذا الجهاز. `with_ops`: ومعه العمليات التي لم يقبلها المدير بعد.
/// يعيد (الرسالة، عدد العمليات فيها).
fn build_request(store: &Mutex<Store>, with_ops: bool) -> R<(String, usize)> {
    let s = store.lock().unwrap();
    if s.role() != Some(Role::Employee) {
        return Err("المزامنة من جهاز الموظف فقط".into());
    }
    let ops = if with_ops { s.pending()? } else { vec![] };
    let n = ops.len();
    let req = SyncReq { proto: PROTO, epoch: s.meta("epoch"), since: s.meta("last_cseq").and_then(|v| v.parse().ok()).unwrap_or(0), ops };
    Ok((crypto::seal(&s.meta("dev_key").unwrap_or_default(), &s.device_id(), &serde_json::to_vec(&req).unwrap())?, n))
}

#[derive(PartialEq)]
enum Next {
    Done,
    /// بقية العمليات في رد تالٍ
    More,
    /// سجل المدير تغيّر: يُعاد رفع كل شيء
    Reset,
}

/// ما يكفي تطبيقه من عمليات المدير فوق الحالة الحالية بلا إعادة بناء، أو None إن تغيّر ترتيب ما طُبّق.
/// يصح إن كانت العمليات بعد كل ما عندنا، وبدأت بعملياتنا المعلّقة كلها بترتيبها (أو كانت كلها منها): تلك طُبّقت هنا، فيكفي ترقيمها.
fn unseen<'a>(s: &Store, ops: &'a [(i64, Envelope)]) -> R<Option<Vec<&'a Envelope>>> {
    let mut new = vec![];
    for (cseq, env) in ops {
        match s.row("SELECT cseq FROM ops WHERE id=?1", [&env.id])? {
            Some(r) if r["cseq"] == *cseq => {} // رد مكرر
            Some(r) if !r["cseq"].is_null() => return Ok(None),
            _ => new.push((cseq, env)),
        }
    }
    let Some((first, _)) = new.first() else { return Ok(Some(vec![])) };
    if **first <= s.max_cseq()? {
        return Ok(None);
    }
    let mine = s.rows("SELECT id FROM ops WHERE cseq IS NULL ORDER BY lseq LIMIT ?1", [new.len() as i64])?;
    let same = new.iter().zip(&mine).take_while(|((_, e), m)| m["id"] == e.id.as_str()).count();
    if same < new.len() && (same as i64) < s.pending_count() {
        return Ok(None);
    }
    Ok(Some(new[same..].iter().map(|(_, e)| *e).collect()))
}

/// يطبّق رد المدير على هذا الجهاز. يعيد ما يلزم بعده وعدد العمليات المستلمة.
/// تطبيق رد قديم أو مكرر لا يضر: العملية الموجودة يُحدَّث ترتيبها فقط، والمرفوضة تُحذف إن لم تُقبل.
fn apply_response(store: &Mutex<Store>, text: &str) -> R<(Next, usize)> {
    let s = store.lock().unwrap();
    let key = s.meta("dev_key").unwrap_or_default();
    let wire: Wire = serde_json::from_str(text).map_err(|_| "رد غير صحيح من جهاز المدير")?;
    let resp: SyncResp = serde_json::from_slice(&crypto::open(&key, &wire)?).map_err(|_| "رد غير صحيح من جهاز المدير")?;
    if resp.reset {
        // سجل المدير تغيّر (استعادة نسخة احتياطية): نعيد رفع كل ما لدينا ثم نستلم من البداية
        s.tx(|s| {
            s.conn
                .execute_batch(
                    "CREATE TEMP TABLE IF NOT EXISTS reorder AS SELECT id, ROW_NUMBER() OVER (ORDER BY cseq IS NULL, cseq, lseq) AS n FROM ops;
                     UPDATE ops SET cseq=NULL, lseq=(SELECT n FROM reorder WHERE reorder.id=ops.id);
                     DROP TABLE reorder;",
                )
                .map_err(|e| e.to_string())?;
            s.set_meta("last_cseq", "0")?;
            s.del_meta("epoch")
        })?;
        return Ok((Next::Reset, 0));
    }
    s.tx(|s| {
        // ما رفضه المدير يُحذف هنا، ويُخبَر المستخدم به فلا يضيع بصمت
        if !resp.rejected.is_empty() {
            let mut told: Vec<String> = s.meta("rejected").and_then(|v| serde_json::from_str(&v).ok()).unwrap_or_default();
            for id in &resp.rejected {
                if let Some(env) = s.op(id)? {
                    told.push(crate::reports::describe(s, &env));
                }
            }
            told.drain(..told.len().saturating_sub(20));
            s.set_meta("rejected", &serde_json::to_string(&told).unwrap())?;
        }
        let mut removed = 0;
        for id in &resp.rejected {
            removed += s.conn.execute("DELETE FROM ops WHERE id=?1 AND cseq IS NULL", [id]).map_err(|e| e.to_string())?;
        }
        let new = if removed == 0 && !s.is_stale() { unseen(s, &resp.ops)? } else { None };
        let mut last = s.meta("last_cseq").and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
        for (cseq, env) in &resp.ops {
            s.insert_from_manager(*cseq, env)?;
            last = last.max(*cseq);
        }
        s.set_meta("last_cseq", &last.to_string())?;
        s.set_meta("epoch", &resp.epoch)?;
        s.set_meta("last_sync", &now_ms().to_string())?;
        match new {
            Some(new) => new.iter().try_for_each(|env| s.apply(env)),
            // بقيت صفحات: يُبنى مرة واحدة بعد آخرها، أو قبل أول قراءة إن انقطعت
            None if resp.more => s.set_meta("stale", "1"),
            None => s.rebuild(),
        }
    })?;
    Ok((if resp.more { Next::More } else { Next::Done }, resp.ops.len()))
}

/// One full sync of an employee's device: sends pending operations and receives what is new. The network runs while the database is unlocked.
///
/// مزامنة واحدة على الواي فاي: يرفع العمليات المعلّقة ويستلم الجديد من المدير.
pub fn sync_once(store: &Mutex<Store>) -> R<SyncOutcome> {
    let mut out = SyncOutcome::default();
    let (mut resets, mut first) = (0, true);
    loop {
        let (body, n) = build_request(store, first)?;
        let text = lan_send(store, "/sync", body)?;
        out.sent += n;
        let (next, got) = apply_response(store, &text)?;
        out.received += got;
        match next {
            Next::Done => return Ok(out),
            Next::More => first = false,
            Next::Reset => {
                resets += 1;
                if resets > 2 {
                    return Err("تعذرت مطابقة البيانات مع جهاز المدير".into());
                }
                first = true;
            }
        }
    }
}

/// يرسل إلى جهاز المدير على الواي فاي، ويبحث عنه على الشبكة إن تغيّر عنوانه.
fn lan_send(store: &Mutex<Store>, path: &str, body: String) -> R<String> {
    let (addr, shop) = {
        let s = store.lock().unwrap();
        (s.meta("manager_addr").unwrap_or_default(), s.meta("shop_id").unwrap_or_default())
    };
    match post(&addr, path, body.clone()) {
        Ok(t) => Ok(t),
        Err(NetErr::Status(m)) => Err(m),
        Err(NetErr::Unreachable) => {
            let found = discover(&shop).ok_or(UNREACHABLE)?;
            store.lock().unwrap().set_meta("manager_addr", &found.to_string())?;
            post(&found.to_string(), path, body).map_err(|e| match e {
                NetErr::Unreachable => UNREACHABLE.to_string(),
                NetErr::Status(m) => m,
            })
        }
    }
}
