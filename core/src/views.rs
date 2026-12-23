//! What the screens show: document lists, quotes, item card, shifts, alerts, sales representatives and the home page.
//!
//! القوائم والشاشات المجمّعة: سجل الفواتير، العروض، بطاقة الصنف، الورديات، التنبيهات، المندوبون، لوحة البداية.
//! كلها للقراءة، وتُحسب من الجداول نفسها التي تبني التقارير.

use rusqlite::params;
use serde_json::{json, Value};

use crate::chart;
use crate::money::{fold, mul_div};
use crate::ops::{Cur, Rates, Sums, Terms};
use crate::reports::{self, DAY};
use crate::store::{bools, Store, R};

fn n(v: &Value, k: &str) -> i64 {
    v[k].as_i64().unwrap_or(0)
}

fn t<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or_default()
}

/// مجموع حقل من نوع Sums في كل الأسطر
fn sums<'a>(rows: impl IntoIterator<Item = &'a Value>, k: &str) -> Sums {
    rows.into_iter().fold(Sums::default(), |a, r| a.add(&Sums::of(&r[k])))
}

/// وزن مبلغ بعدة عملات للترتيب: بالدولار، أو بالليرة إن لم يُعرف سعر الدولار
fn weight(rates: &Rates, v: &Value) -> i64 {
    rates.all(&Sums::of(v), if rates.per(Cur::SYP) > 0 { Cur::USD } else { Cur::SYP })
}

/// What was paid of an invoice in one currency, in that currency.
///
/// ما دُفع من فاتورة بعملة واحدة، بعملتها
pub fn bill_paid(terms: &Value) -> Value {
    let Ok(Terms { bill: Some(b), pay, rate, .. }) = serde_json::from_value::<Terms>(terms.clone()) else { return Value::Null };
    let rates = Rates::syp(rate).with(b.cur, b.per);
    let paid: i64 = pay.iter().filter(|p| !p.credit).map(|p| rates.conv(p.amount, p.cur, b.cur).or_else(|| rates.conv(p.for_amount, p.for_cur, b.cur)).unwrap_or(0)).sum();
    json!(paid.min(b.total))
}

/// هل يحوي السطر كل كلمات البحث (في هذه الحقول)؟
fn matches(q: &str, row: &Value, keys: &[&str]) -> bool {
    if q.trim().is_empty() {
        return true;
    }
    let text = fold(&keys.iter().map(|k| row[*k].as_str().map(String::from).unwrap_or_else(|| row[*k].to_string())).collect::<Vec<_>>().join(" "));
    fold(q).split_whitespace().all(|w| text.contains(w))
}

// ---------- الفواتير ----------

/// Sales, purchases and returns of a period with a summary. Empty `kind` means all.
///
/// سجل الفواتير والمرتجعات في فترة، مع ملخصها. kind فارغ = الكل
pub fn invoices(s: &Store, kind: &str, from: i64, to: i64, q: &str, who: Option<&str>, limit: usize) -> R<Value> {
    let doc = |kind: &str, table: &str, party: &str, credit: &str, cost: &str| {
        format!(
            "SELECT '{kind}' AS doc, d.id, d.no, d.at, d.rec, d.by, d.{party} AS party, c.name AS party_name, d.{credit} AS credit, d.total, d.paid, d.terms,
                    json_extract(d.terms,'$.tax') AS taxes, {cost}, d.voided,
                    (SELECT COUNT(*) FROM returns r WHERE r.ref=d.id AND r.voided=0) AS returns, NULL AS ref, json_array_length(d.lines) AS items
             FROM {table} d LEFT JOIN customers c ON c.id=d.{party} WHERE d.at>=?1 AND d.at<=?2 AND (?3 IS NULL OR d.who=?3)"
        )
    };
    let ret = |kind: &str| {
        format!(
            "SELECT '{kind}_return' AS doc, d.id, d.no, d.at, d.rec, d.by, d.party, c.name AS party_name, d.credit, d.total, '{{}}' AS paid, d.terms, d.taxes,
                    (SELECT sums(json_extract(x.value,'$.cur'), json_extract(x.value,'$.cv')) FROM json_each(d.lines) x) AS costs,
                    d.voided, 0 AS returns, d.ref, json_array_length(d.lines) AS items
             FROM returns d LEFT JOIN customers c ON c.id=d.party WHERE d.kind='{kind}' AND d.at>=?1 AND d.at<=?2 AND (?3 IS NULL OR d.who=?3)"
        )
    };
    let all = [
        ("sale", doc("sale", "sales", "customer", "debt", "d.costs")),
        ("purchase", doc("purchase", "purchases", "vendor", "credit", "'{}' AS costs")),
        ("sale_return", ret("sale")),
        ("purchase_return", ret("purchase")),
    ];
    let sql: Vec<String> = all.into_iter().filter(|(k, _)| kind.is_empty() || *k == kind).map(|(_, q)| q).collect();
    if sql.is_empty() {
        return Err("نوع المستند غير معروف".into());
    }
    let mut rows: Vec<Value> = s
        .rows(&format!("{} ORDER BY at DESC, rec DESC, no DESC", sql.join(" UNION ALL ")), params![from, to, who])?
        .into_iter()
        .map(bools(&["credit", "voided"]))
        .filter(|r| matches(q, r, &["no", "party_name", "by"]))
        .collect();
    for r in rows.iter_mut() {
        if t(r, "doc").starts_with("sale") {
            r["profits"] = json!(Sums::of(&r["total"]).sub(&Sums::of(&r["taxes"])).sub(&Sums::of(&r["costs"])));
        }
        r["bill"] = r["terms"]["bill"].clone();
        r["bill_paid"] = bill_paid(&r["terms"]);
        r.as_object_mut().unwrap().remove("terms");
    }
    let live: Vec<&Value> = rows.iter().filter(|r| r["voided"] != json!(true)).collect();
    let of = |doc: &str, k: &str| sums(live.iter().copied().filter(|r| t(r, "doc") == doc), k);
    let net = |a: &str, b: &str, k: &str| of(a, k).sub(&of(b, k));
    let debts = |k: &str| sums(live.iter().copied().filter(|r| r["credit"] == json!(true) && t(r, "doc") == "sale"), k);
    let summary = json!({
        "count": live.len(),
        "sales": net("sale", "sale_return", "total"),
        "purchases": net("purchase", "purchase_return", "total"),
        "credit": debts("total").sub(&debts("paid")),
        "profits": net("sale", "sale_return", "profits"),
    });
    let total = rows.len();
    rows.truncate(limit);
    Ok(json!({"rows": rows, "total": total, "summary": summary}))
}

/// Quotes and purchase orders with their status.
///
/// عروض الأسعار وأوامر الشراء مع حالتها
pub fn quotes(s: &Store, id: Option<&str>) -> R<Vec<Value>> {
    let now = reports::day_start(crate::ops::now_ms());
    let rows = s.rows(
        "SELECT q.id, q.no, q.ord AS is_order, q.at, q.by, q.party AS customer, COALESCE(c.name, NULLIF(q.name,'')) AS customer_name, COALESCE(c.phone,'') AS customer_phone,
                COALESCE(c.address,'') AS customer_address, q.name, q.total, q.lines, q.terms, q.valid, q.cancelled, q.doc AS invoice
         FROM quotes q LEFT JOIN customers c ON c.id=q.party WHERE (?1 IS NULL OR q.id=?1) ORDER BY q.at DESC, q.no DESC LIMIT 1000",
        [id],
    )?;
    Ok(rows
        .into_iter()
        .map(bools(&["is_order", "cancelled"]))
        .map(|mut q| {
            let expired = q["valid"].as_i64().is_some_and(|v| v < now);
            q["status"] = json!(if q["cancelled"] == json!(true) {
                "cancelled"
            } else if !q["invoice"].is_null() {
                "done"
            } else if expired {
                "expired"
            } else {
                "open"
            });
            q
        })
        .collect())
}

// ---------- المخزون ----------

/// Movements of an item in a period, with the balance after each.
///
/// بطاقة الصنف: كل حركاته في فترة مع الرصيد بعد كل حركة
pub fn item_card(s: &Store, item: &str, wh: Option<&str>, from: i64, to: i64) -> R<Value> {
    let it = s.item(item)?.ok_or("الصنف غير موجود")?;
    let open = s.int("SELECT COALESCE(SUM(qty),0) FROM moves WHERE item=?1 AND voided=0 AND (?2 IS NULL OR wh=?2) AND at<?3", params![item, wh, from])?;
    let mut rows = s.rows(
        "SELECT m.at, m.kind, m.note, m.qty, m.by, m.ref, m.ucost, w.name AS wh FROM moves m LEFT JOIN warehouses w ON w.id=m.wh
         WHERE m.item=?1 AND m.voided=0 AND (?2 IS NULL OR m.wh=?2) AND m.at>=?3 AND m.at<=?4 ORDER BY m.at, m.rec, m.rowid LIMIT 5000",
        params![item, wh, from, to],
    )?;
    let mut bal = open;
    for r in rows.iter_mut() {
        bal += n(r, "qty");
        r["balance"] = json!(bal);
        let cost = r["ucost"].as_i64().map(|u| (u + 500) / 1000);
        r["cost"] = json!(cost);
    }
    let (qin, qout) = rows.iter().fold((0, 0), |(a, b), r| if n(r, "qty") > 0 { (a + n(r, "qty"), b) } else { (a, b - n(r, "qty")) });
    Ok(json!({"item": it, "open": open, "rows": rows, "in": qin, "out": qout, "balance": bal}))
}

/// Warehouses with their number of items and stock value.
///
/// المستودعات مع عدد الأصناف وقيمة المخزون في كل منها
pub fn warehouses(s: &Store) -> R<Vec<Value>> {
    let mut list = s.warehouses()?;
    for w in list.iter_mut() {
        let v = s
            .row(
                "SELECT COUNT(*) AS items, sums(i.cur, k.qty*i.cost_m/1000000) AS total
                 FROM stock k JOIN items i ON i.id=k.item WHERE k.wh=?1 AND k.qty<>0",
                [t(w, "id")],
            )?
            .unwrap_or_default();
        w["items"] = v["items"].clone();
        w["costs"] = v["total"].clone();
    }
    Ok(list)
}

/// Recipes with the cost of one unit from its parts now.
///
/// وصفات التصنيع مع تكلفة المنتج الواحد من مكوّناته الآن
pub fn recipes(s: &Store) -> R<Vec<Value>> {
    let rates = s.rates()?;
    let mut list = s.rows(
        "SELECT r.id, r.item, i.name, i.unit, i.cur, i.price, r.qty, r.parts, r.note FROM recipes r JOIN items i ON i.id=r.item WHERE r.archived=0 ORDER BY i.name",
        [],
    )?;
    for r in list.iter_mut() {
        let cur = Cur::parse(t(r, "cur")).unwrap_or(Cur::SYP);
        let mut total = 0;
        let mut parts = r["parts"].as_array().cloned().unwrap_or_default();
        for p in parts.iter_mut() {
            let Some(i) = s.item(t(p, "item"))? else { continue };
            let from = Cur::parse(t(&i, "cur")).unwrap_or(Cur::SYP);
            total += rates.conv(crate::money::value_m(n(p, "qty"), n(&i, "cost_m")), from, cur).unwrap_or(0);
            p["name"] = i["name"].clone();
            p["unit"] = i["unit"].clone();
            p["have"] = i["qty"].clone();
        }
        r["parts"] = json!(parts);
        r["cost"] = json!(mul_div(total, 1000, n(r, "qty")));
    }
    Ok(list)
}

/// Production runs, newest first.
pub fn productions(s: &Store) -> R<Vec<Value>> {
    s.rows(
        "SELECT p.id, p.no, p.at, p.by, p.item, i.name, i.unit, i.cur, p.qty, p.reverse, p.parts, p.cost, p.note, p.voided, w.name AS wh
         FROM productions p LEFT JOIN items i ON i.id=p.item LEFT JOIN warehouses w ON w.id=p.wh ORDER BY p.at DESC, p.no DESC LIMIT 500",
        [],
    )
    .map(|v| v.into_iter().map(bools(&["reverse", "voided"])).collect())
}

/// Transfers between warehouses, newest first.
pub fn transfers(s: &Store) -> R<Vec<Value>> {
    s.rows(
        "SELECT t.id, t.no, t.at, t.by, a.name AS src, b.name AS dst, t.lines, t.note, t.voided
         FROM transfers t LEFT JOIN warehouses a ON a.id=t.src LEFT JOIN warehouses b ON b.id=t.dst ORDER BY t.at DESC, t.no DESC LIMIT 500",
        [],
    )
    .map(|v| v.into_iter().map(bools(&["voided"])).collect())
}

// ---------- الخزينة ----------

/// Vouchers of a period. `id`: one voucher.
///
/// السندات (قبض، دفع، مصروف، تحويل، قيود، شيكات...) في فترة. id = سند واحد للطباعة
pub fn vouchers(s: &Store, id: Option<&str>, from: i64, to: i64, q: &str, who: Option<&str>) -> R<Vec<Value>> {
    let rows = s.rows(
        "SELECT j.id, j.no, j.at, j.kind, j.memo, j.by, j.voided,
           (SELECT c.name FROM jlines l JOIN customers c ON c.id=l.party WHERE l.jid=j.id LIMIT 1) AS party_name,
           (SELECT l.party FROM jlines l WHERE l.jid=j.id AND l.party IS NOT NULL LIMIT 1) AS party,
           (SELECT a.name FROM jlines l JOIN accounts a ON a.id=l.account WHERE l.jid=j.id AND a.is_box=1 ORDER BY l.amount DESC LIMIT 1) AS box,
           (SELECT a.name FROM jlines l JOIN accounts a ON a.id=l.account WHERE l.jid=j.id AND a.is_box=0 AND a.id<>?6 LIMIT 1) AS account,
           (SELECT sums(l.cur, l.amount) FROM jlines l JOIN accounts a ON a.id=l.account WHERE l.jid=j.id AND a.is_box=1) AS total
         FROM journal j WHERE (?1 IS NULL OR j.id=?1) AND j.at>=?2 AND j.at<=?3 AND (?4 IS NULL OR j.who=?4)
           AND (?1 IS NOT NULL OR j.kind NOT IN ('sale','purchase','sale_return','purchase_return','stock_adjust','stock_open','revalue','assemble','disassemble'))
           AND ?5=?5
         ORDER BY j.at DESC, j.rec DESC LIMIT 2000",
        params![id, from, to, who, "", chart::EXCHANGE],
    )?;
    Ok(rows.into_iter().map(bools(&["voided"])).filter(|r| matches(q, r, &["no", "party_name", "memo", "by", "box", "account"])).collect())
}

/// Cheques, all or with one status.
pub fn checks(s: &Store, status: &str) -> R<Vec<Value>> {
    s.rows(
        "SELECT k.*, c.name AS party_name, c.phone AS phone, e.name AS to_name FROM checks k LEFT JOIN customers c ON c.id=k.party LEFT JOIN customers e ON e.id=k.to_party
         WHERE k.status<>'void' AND (?1='' OR k.status=?1) ORDER BY k.status<>'pending', k.due LIMIT 2000",
        [status],
    )
    .map(|v| v.into_iter().map(bools(&["incoming"])).collect())
}

/// Cash movement in a person's drawer between two times; banks are left out.
///
/// حركة النقد في صناديق البيع لصاحب الوردية بين وقتين (البنوك لا تدخل الدرج)
pub fn drawer(s: &Store, who: &str, from: i64, to: i64) -> R<Vec<Value>> {
    s.rows(
        "SELECT j.kind, sums(l.cur, l.amount) AS total
         FROM journal j JOIN jlines l ON l.jid=j.id JOIN accounts a ON a.id=l.account
         WHERE j.voided=0 AND j.who=?1 AND j.rec>=?2 AND j.rec<=?3 AND a.is_box=1 AND a.bank=0 AND a.id<>?4 GROUP BY j.kind ORDER BY j.kind",
        params![who, from, to, chart::BANK],
    )
}

/// تقرير وردية: المتوقع في الدرج، والمعدود، والفرق، وحركة النقد حسب نوعها
fn shift_report(s: &Store, mut x: Value) -> R<Value> {
    let (who, from) = (t(&x, "who").to_string(), n(&x, "opened"));
    let to = x["closed"].as_i64().unwrap_or(i64::MAX);
    let moves = drawer(s, &who, from, to)?;
    let sales = s
        .row(
            "SELECT COUNT(*) AS count, sums_add(total, 1) AS total, sums_add(paid, 1) AS paid
             FROM sales WHERE voided=0 AND who=?1 AND rec>=?2 AND rec<=?3",
            params![who, from, to],
        )?
        .unwrap_or_default();
    if x["closed"].is_null() {
        x["exp"] = json!(sums(&moves, "total").add(&Sums::of(&x["open"])));
    } else {
        x["diff"] = json!(Sums::of(&x["counted"]).sub(&Sums::of(&x["exp"])));
    }
    x["moves"] = json!(moves);
    x["sales"] = sales;
    Ok(x)
}

/// Shifts, of everyone or of one person.
pub fn shifts(s: &Store, who: Option<&str>, open_only: bool) -> R<Vec<Value>> {
    s.rows(
        "SELECT * FROM shifts WHERE (?1 IS NULL OR who=?1) AND (?2=0 OR closed IS NULL) ORDER BY opened DESC LIMIT 200",
        params![who, open_only as i64],
    )?
    .into_iter()
    .map(|x| shift_report(s, x))
    .collect()
}

// ---------- الأداء والتنبيهات ----------

/// Sales representatives: net sales, collections and commission.
///
/// أداء المندوبين: صافي مبيعات كل منهم (بلا الضريبة، وبعد المرتجعات)، وما قبضه، وعمولته
pub fn reps(s: &Store, from: i64, to: i64, only: Option<&str>) -> R<Vec<Value>> {
    let mut out = vec![];
    for st in s.rows("SELECT id, name, commission FROM staff WHERE ?1 IS NULL OR id=?1 ORDER BY name", [only])? {
        let id = t(&st, "id").to_string();
        let a = s
            .row(
                "SELECT COUNT(*) AS count, sums_add(total, 1) AS total, sums_add(json_extract(terms,'$.tax'), 1) AS taxes FROM sales WHERE voided=0 AND rep=?1 AND at>=?2 AND at<=?3",
                params![id, from, to],
            )?
            .unwrap_or_default();
        let r = s
            .row(
                "SELECT sums_add(r.total, 1) AS total, sums_add(r.taxes, 1) AS taxes FROM returns r JOIN sales x ON x.id=r.ref WHERE r.voided=0 AND x.rep=?1 AND r.at>=?2 AND r.at<=?3",
                params![id, from, to],
            )?
            .unwrap_or_default();
        let c = s
            .row(
                "SELECT sums(l.cur, l.amount) AS total
                 FROM journal j JOIN jlines l ON l.jid=j.id JOIN accounts a ON a.id=l.account WHERE j.voided=0 AND j.kind='payment' AND a.is_box=1 AND j.who=?1 AND j.at>=?2 AND j.at<=?3",
                params![id, from, to],
            )?
            .unwrap_or_default();
        let net = |v: &Value| Sums::of(&v["total"]).sub(&Sums::of(&v["taxes"]));
        let (returns, pct) = (net(&r), n(&st, "commission"));
        let total = net(&a).sub(&returns);
        if only.is_some() || n(&a, "count") > 0 || c["total"] != json!({}) || pct > 0 {
            let commission = total.map(|v| mul_div(v, pct, 10_000));
            out.push(json!({"id": id, "name": st["name"], "count": a["count"], "total": total, "returns": returns, "collected": c["total"], "pct": pct, "commission": commission}));
        }
    }
    let rates = s.rates()?;
    out.sort_by_key(|x| -weight(&rates, &x["total"]));
    Ok(out)
}

/// Everything recorded in a period, with cash in and out.
///
/// حركة يوم أو فترة: كل ما سُجّل (لموظف واحد أو للجميع) مع ما دخل الصندوق وما خرج منه
pub fn daily(s: &Store, from: i64, to: i64, who: Option<&str>) -> R<Value> {
    let rows: Vec<Value> = s
        .rows(
            "SELECT j.id, j.ref, j.at, j.kind, j.no, j.memo, j.by,
               (SELECT c.name FROM jlines l JOIN customers c ON c.id=l.party WHERE l.jid=j.id LIMIT 1) AS party_name,
               sums(l.cur, CASE WHEN a.is_box=1 THEN l.amount END) AS total,
               sums(l.cur, CASE WHEN l.amount>0 AND a.id NOT IN (?4,?5) THEN l.amount END) AS doc_total
             FROM journal j JOIN jlines l ON l.jid=j.id JOIN accounts a ON a.id=l.account
             WHERE j.voided=0 AND j.at>=?1 AND j.at<=?2 AND (?3 IS NULL OR j.who=?3) AND j.kind NOT IN ('revalue','stock_adjust','stock_open')
             GROUP BY j.id ORDER BY j.at, j.rec LIMIT 5000",
            params![from, to, who, chart::COGS, chart::DISCOUNTS],
        )?
        .into_iter()
        .collect();
    let part = |sign: i64| rows.iter().fold(Sums::default(), |a, r| a.add(&Sums::of(&r["total"]).map(|v| (v * sign).max(0))));
    Ok(json!({"in": part(1), "out": part(-1), "rows": rows}))
}

/// أطراف تجاوز دينهم السقف المحدد لهم
fn over_limits(s: &Store) -> R<Vec<Value>> {
    let rates = s.rates()?;
    let mut out = vec![];
    for c in s.customers("", "")? {
        let lim = n(&c, "lim");
        if lim <= 0 {
            continue;
        }
        let cur = Cur::parse(t(&c, "lim_cur")).unwrap_or(Cur::SYP);
        let balance = rates.all(&Sums::of(&c["total"]), cur);
        if balance > lim {
            out.push(json!({"id": c["id"], "name": c["name"], "cur": cur, "balance": balance, "limit": lim}));
        }
    }
    Ok(out)
}

/// Alerts: low stock, expiry within 30 days, installments and cheques within 7 days, and passed debt limits.
///
/// مركز التنبيهات: نواقص، صلاحية خلال 30 يوماً، أقساط وشيكات خلال 7 أيام، وتجاوز السقف
pub fn alerts(s: &Store, now: i64) -> R<Value> {
    let until = reports::day_start(now) + 8 * DAY - 1;
    let low = reports::low_stock(s)?;
    let expiring = reports::expiring(s, 30, now)?;
    let due = reports::installments_due(s, until)?;
    let checks: Vec<Value> = checks(s, "pending")?.into_iter().filter(|k| n(k, "due") <= until).collect();
    let limits = over_limits(s)?;
    let count = low.len() + expiring.len() + due.len() + checks.len() + limits.len();
    Ok(json!({"count": count, "low": low, "expiring": expiring, "installments": due, "checks": checks, "limits": limits}))
}

/// Customers with a late installment, or a debt older than `days`.
///
/// زبائن تأخروا: قسط فات موعده، أو دين أقدم من `days` يوماً
pub fn overdue(s: &Store, days: i64, now: i64) -> R<Vec<Value>> {
    let mut out: Vec<Value> = vec![];
    let mut add = |party: &str, name: &Value, phone: &Value, cur: &str, amount: i64, late: i64, why: String| {
        let cur = Cur::parse(cur).unwrap_or(Cur::SYP);
        if let Some(r) = out.iter_mut().find(|r| r["id"] == party) {
            r["total"] = json!(Sums::of(&r["total"]).add(&Sums::one(cur, amount)));
            r["days"] = json!(n(r, "days").max(late));
            return;
        }
        out.push(json!({"id": party, "name": name, "phone": phone, "total": Sums::one(cur, amount), "days": late, "why": why}));
    };
    let today = reports::day_start(now);
    let mut planned = std::collections::HashSet::new();
    for d in reports::installments_due(s, today - 1)? {
        if d["payable"] == json!(true) {
            continue;
        }
        let late = (today - reports::day_start(n(&d, "due"))) / DAY;
        planned.insert(t(&d, "customer").to_string());
        add(t(&d, "customer"), &d["name"], &d["phone"], t(&d, "cur"), n(&d, "amount"), late, format!("قسط مستحق منذ {late} يوم"));
    }
    for a in reports::aging(s, "r", now)?["rows"].as_array().cloned().unwrap_or_default() {
        let late = n(&a, "days");
        // من له خطة تقسيط متأخرة يُذكَّر بأقساطه لا بكل دينه
        if late >= days && !planned.contains(t(&a, "party")) {
            add(t(&a, "party"), &a["name"], &a["phone"], t(&a, "cur"), n(&a, "balance"), late, format!("دين منذ {late} يوم"));
        }
    }
    out.sort_by_key(|r| -n(r, "days"));
    Ok(out)
}

// ---------- لوحة البداية ----------

/// Figures of the manager's home page.
pub fn dashboard(s: &Store, now: i64, from: i64) -> R<Value> {
    let today = reports::day_start(now);
    let month = reports::month_start(now);
    let pl = reports::income_statement(s, month, i64::MAX)?;
    let (receivable, payable) = s.totals_ar_ap()?;
    let boxes: Vec<Value> = reports::boxes(s)?.into_iter().filter(|b| b["total"] != json!({}) || b["system"] == json!(true)).collect();
    // الفترة المختارة
    let inv = invoices(s, "", from, i64::MAX, "", None, 0)?["summary"].clone();
    let pp = reports::income_statement(s, from, i64::MAX)?;
    let cogs = sums(pp["expense"].as_array().into_iter().flatten().filter(|r| r["id"] == chart::COGS), "total");
    // آخر 14 يوماً: صافي المبيعات وما دخل الصندوق
    let start = today - 13 * DAY;
    let mut chart_rows: Vec<Value> = (0..14).map(|i| json!({"at": start + i * DAY, "total": {}, "in": {}})).collect();
    for (key, sql) in [
        (
            "total",
            "SELECT (at-?1)/86400000 AS i, sums_add(total, x) AS total FROM (
               SELECT at, 1 AS x, total FROM sales WHERE voided=0 AND at>=?1 UNION ALL SELECT at, -1, total FROM returns WHERE voided=0 AND kind='sale' AND at>=?1) GROUP BY i",
        ),
        (
            "in",
            "SELECT (j.at-?1)/86400000 AS i, sums(l.cur, l.amount) AS total FROM journal j JOIN jlines l ON l.jid=j.id JOIN accounts a ON a.id=l.account
             WHERE j.voided=0 AND a.is_box=1 AND l.amount>0 AND j.kind NOT IN ('transfer','exchange') AND j.at>=?1
               AND NOT EXISTS(SELECT 1 FROM jlines c WHERE c.jid=j.id AND c.account LIKE '31%') GROUP BY i" /* ما وُضع من رأس المال ليس دخلاً */,
        ),
    ] {
        for r in s.rows(sql, [start])? {
            if let Some(d) = chart_rows.get_mut(n(&r, "i") as usize) {
                d[key] = r["total"].clone();
            }
        }
    }
    let rates = s.rates()?;
    let mut debtors: Vec<Value> = s.customers("", "")?.into_iter().filter(|c| Sums::of(&c["total"]).iter().any(|x| x.1 > 0)).collect();
    debtors.sort_by_key(|c| -weight(&rates, &c["total"]));
    debtors.truncate(5);
    let mut top = reports::profit_by_item(s, from, i64::MAX)?;
    top.sort_by_key(|x| -Cur::parse(t(x, "cur")).map_or(0, |c| weight(&rates, &json!(Sums::one(c, n(x, "revenue"))))));
    top.truncate(5);
    let al = alerts(s, now)?;
    let len = |k: &str| al[k].as_array().map(|v| v.len()).unwrap_or(0);
    let mut month = s.sales_total_since(month, None)?;
    month["profits"] = pl["net"].clone();
    Ok(json!({
        "today": s.sales_total_since(today, None)?, "month": month, "receivable": receivable, "payable": payable,
        "boxes": boxes, "low_stock": len("low"), "expiring": len("expiring"), "installments_due": len("installments"), "checks_due": len("checks"), "over_limit": len("limits"),
        "alerts": al["count"], "review": reports::review_count(s),
        "period": {
            "from": from, "count": inv["count"], "sales": inv["sales"], "purchases": inv["purchases"], "credit": inv["credit"],
            "profits": pp["net"], "expenses": Sums::of(&pp["expense_total"]).sub(&cogs),
        },
        "chart": chart_rows, "debtors": debtors, "top_items": top,
    }))
}

/// An employee's home page: their own work only.
///
/// ما يراه الموظف في البداية: عمله هو
pub fn my_day(s: &Store, who: &str, staff: Option<&str>, now: i64) -> R<Value> {
    let (today, month) = (reports::day_start(now), reports::month_start(now));
    let rep = staff.map(|id| reps(s, month, i64::MAX, Some(id))).transpose()?.and_then(|v| v.into_iter().next());
    let got = sums(drawer(s, who, today, i64::MAX)?.iter().filter(|r| r["kind"] == "payment"), "total");
    Ok(json!({"today": s.sales_total_since(today, Some(who))?, "month": s.sales_total_since(month, Some(who))?, "collected": got, "rep": rep}))
}
