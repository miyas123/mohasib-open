//! Financial reports. All of them are calculated from the journal lines, so they always agree with each other.
//!
//! التقارير المالية: كلها تُحسب من القيود (jlines) فتبقى متسقة دائماً.
//! كل مبلغ لكل عملة على حدة (ops::Sums): لا تحويل تلقائي بين العملات.

use rusqlite::params;
use serde_json::{json, Value};

use crate::chart;
use crate::money::value_m;
use crate::ops::{Cur, Envelope, Op, Rates, Sums};
use crate::store::{Store, R};

/// One day in ms.
pub const DAY: i64 = 86_400_000;
const TZ: i64 = 3 * 3600 * 1000;

/// Start of the day, UTC+3.
///
/// بداية اليوم بتوقيت سوريا
pub fn day_start(ms: i64) -> i64 {
    (ms + TZ).div_euclid(DAY) * DAY - TZ
}

fn civil(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + if m <= 2 { 1 } else { 0 }, m, d)
}

fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Adds months to a date, keeping within the last day of the month.
///
/// يضيف أشهراً لتاريخ (مع ضبط آخر الشهر)
pub fn add_months(ms: i64, n: i64) -> i64 {
    let local = ms + TZ;
    let days = local.div_euclid(DAY);
    let rem = local.rem_euclid(DAY);
    let (y, m, d) = civil(days);
    let total = y * 12 + (m - 1) + n;
    let (ny, nm) = (total.div_euclid(12), total.rem_euclid(12) + 1);
    let last = days_from_civil(if nm == 12 { ny + 1 } else { ny }, if nm == 12 { 1 } else { nm + 1 }, 1) - days_from_civil(ny, nm, 1);
    days_from_civil(ny, nm, d.min(last)) * DAY + rem - TZ
}

/// `YYYY-MM-DD` to the start of that day, UTC+3.
///
/// "YYYY-MM-DD" → بداية ذلك اليوم بتوقيت سوريا
pub fn parse_date(v: &str) -> R<i64> {
    let v = crate::money::normalize(v.trim());
    let p: Vec<i64> = v.split(['-', '/']).filter_map(|x| x.parse().ok()).collect();
    match p[..] {
        [y, m, d] if (1..=12).contains(&m) && (1..=31).contains(&d) && y > 1900 => Ok(days_from_civil(y, m, d) * DAY - TZ),
        [d, m, y] if (1..=12).contains(&m) && (1..=31).contains(&d) && y > 1900 => Ok(days_from_civil(y, m, d) * DAY - TZ),
        _ => Err("التاريخ غير صحيح".into()),
    }
}

/// Start of the month, UTC+3.
///
/// بداية الشهر بتوقيت سوريا
pub fn month_start(ms: i64) -> i64 {
    let (y, m, _) = civil((ms + TZ).div_euclid(DAY));
    days_from_civil(y, m, 1) * DAY - TZ
}

/// Refuses a document dated in a closed period.
///
/// قفل الفترة: لا يُسجَّل ولا يُلغى مستند بتاريخ القفل أو قبله
pub fn check_lock(s: &Store, at: i64) -> R<()> {
    let Some(d) = s.setting("lock").filter(|d| !d.is_empty()) else { return Ok(()) };
    if at < parse_date(&d)? + DAY {
        return Err(format!("الفترة المحاسبية مقفلة حتى {d}"));
    }
    Ok(())
}

// ---------- دليل الحسابات وأرصدته ----------

/// Accounts with their balance per currency up to a date; debit is positive.
///
/// الحسابات مع رصيد كل عملة (موجب = مدين) حتى تاريخ to
pub fn accounts(s: &Store, to: Option<i64>) -> R<Vec<Value>> {
    s.rows(
        "SELECT a.id, a.name, a.kind, a.parent, a.is_box, a.bank, a.system, a.cur, a.closed, a.fixed, sums(l.cur, l.amount) AS total
         FROM accounts a
         LEFT JOIN jlines l ON l.account=a.id AND l.jid IN (SELECT id FROM journal WHERE voided=0 AND at<=?1)
         GROUP BY a.id ORDER BY a.id",
        [to.unwrap_or(i64::MAX)],
    )
    .map(|v| v.into_iter().map(crate::store::bools(&["is_box", "bank", "system", "closed", "fixed"])).collect())
}

/// Cash boxes with their balances. A closed box appears only when it holds money again.
///
/// الصناديق (حسابات النقد) وأرصدتها. المحذوف لا يظهر إلا إن عاد إليه رصيد (إلغاء سند قديم)
pub fn boxes(s: &Store) -> R<Vec<Value>> {
    let mut list: Vec<Value> = accounts(s, None)?.into_iter().filter(|a| a["is_box"] == json!(true) && (a["closed"] == json!(false) || a["total"] != json!({}))).collect();
    for b in list.iter_mut().filter(|b| b["fixed"] == json!(true)) {
        b["held"] = json!(held(s, b["id"].as_str().unwrap_or_default(), &Sums::of(&b["total"]))?);
    }
    Ok(list)
}

/// قيمة ما في الصندوق كله بكل عملة، بسعر يوم التسجيل لا بسعر اليوم. ما بقي فيه هو آخر ما دخله، ولكل مبلغ سعر يومه.
/// العملة التي لا سعر لها لا تظهر
fn held(s: &Store, id: &str, total: &Sums) -> R<Sums> {
    let now = s.rates()?;
    let mut log: std::collections::BTreeMap<Cur, Vec<(i64, i64)>> = Default::default();
    for r in s.rows("SELECT cur, at, per FROM rate_log WHERE per>0 ORDER BY at", [])? {
        if let Ok(c) = Cur::parse(r["cur"].as_str().unwrap_or_default()) {
            log.entry(c).or_default().push((r["at"].as_i64().unwrap_or(0), r["per"].as_i64().unwrap_or(0)));
        }
    }
    // آخر سعر سبق ذلك الوقت، أو أول سعر عُرف بعده
    let rates_at = |at: i64| log.iter().fold(now.clone(), |r, (c, v)| r.with(*c, v[v.partition_point(|x| x.0 <= at).saturating_sub(1)].1));
    // (العملة، المبلغ، أسعار يومه)
    let mut parts: Vec<(Cur, i64, Rates)> = vec![];
    for (cur, v) in total.iter() {
        let mut left = v;
        let mut q = s
            .conn
            .prepare("SELECT j.at, l.amount FROM jlines l JOIN journal j ON j.id=l.jid WHERE j.voided=0 AND l.account=?1 AND l.cur=?2 AND l.amount>0 ORDER BY j.at DESC, j.rowid DESC")
            .map_err(|x| x.to_string())?;
        let mut rows = q.query(params![id, cur.code()]).map_err(|x| x.to_string())?;
        while left > 0 {
            let Some(r) = rows.next().map_err(|x| x.to_string())? else { break };
            let (at, amount): (i64, i64) = (r.get(0).map_err(|x| x.to_string())?, r.get(1).map_err(|x| x.to_string())?);
            parts.push((cur, amount.min(left), rates_at(at)));
            left -= amount.min(left);
        }
        if left != 0 {
            parts.push((cur, left, now.clone())); // صندوق سالب
        }
    }
    let mut out = Sums::default();
    for to in now.0.keys().copied().chain([Cur::USD]) {
        if let Some(v) = parts.iter().map(|(c, v, r)| r.conv(*v, *c, to)).sum::<Option<i64>>() {
            out[to] = v;
        }
    }
    Ok(out)
}

/// Trial balance: opening, movement and closing. Debit equals credit in each currency.
///
/// ميزان المراجعة لفترة: رصيد أول المدة، وحركتها (مدين ودائن)، والرصيد الختامي الذي يجب أن يتساوى مدينه ودائنه لكل عملة
pub fn trial_balance(s: &Store, from: i64, to: i64) -> R<Value> {
    let rows = s.rows(
        "SELECT a.id, a.name, a.kind, sums(l.cur, CASE WHEN j.at<?1 THEN l.amount END) AS open,
           sums(l.cur, CASE WHEN j.at>=?1 AND l.amount>0 THEN l.amount END) AS dr, sums(l.cur, CASE WHEN j.at>=?1 AND l.amount<0 THEN -l.amount END) AS cr,
           sums(l.cur, l.amount) AS total
         FROM accounts a JOIN jlines l ON l.account=a.id JOIN journal j ON j.id=l.jid
         WHERE j.voided=0 AND j.at<=?2 GROUP BY a.id ORDER BY a.id",
        params![from, to],
    )?;
    let side = |k: &str, sign: i64| rows.iter().fold(Sums::default(), |a, r| a.add(&Sums::of(&r[k]).map(|v| (v * sign).max(0))));
    let (dr, cr, open_dr, open_cr, move_dr, move_cr) = (side("total", 1), side("total", -1), side("open", 1), side("open", -1), side("dr", 1), side("cr", 1));
    let balanced = dr == cr && open_dr == open_cr && move_dr == move_cr;
    let out: Vec<&Value> = rows.iter().filter(|r| ["open", "dr", "cr", "total"].iter().any(|k| r[*k] != json!({}))).collect();
    Ok(json!({"rows": out, "dr": dr, "cr": cr, "open_dr": open_dr, "open_cr": open_cr, "move_dr": move_dr, "move_cr": move_cr, "balanced": balanced}))
}

fn sum_kind(s: &Store, kind: &str, from: i64, to: i64) -> R<Vec<Value>> {
    s.rows(
        "SELECT a.id, a.name, sums(l.cur, l.amount) AS total
         FROM accounts a JOIN jlines l ON l.account=a.id JOIN journal j ON j.id=l.jid
         WHERE j.voided=0 AND a.kind=?1 AND j.at>=?2 AND j.at<=?3 GROUP BY a.id ORDER BY a.id",
        params![kind, from, to],
    )
}

fn total(rows: &[Value]) -> Sums {
    rows.iter().fold(Sums::default(), |a, r| a.add(&Sums::of(&r["total"])))
}

fn negate(mut rows: Vec<Value>) -> Vec<Value> {
    rows.iter_mut().for_each(|r| r["total"] = json!(Sums::of(&r["total"]).map(|v| -v)));
    rows
}

/// Income statement for a period.
///
/// قائمة الدخل (الأرباح والخسائر) لفترة
pub fn income_statement(s: &Store, from: i64, to: i64) -> R<Value> {
    let income = negate(sum_kind(s, "income", from, to)?);
    let expense = sum_kind(s, "expense", from, to)?;
    let (i, x) = (total(&income), total(&expense));
    Ok(json!({"income": income, "expense": expense, "income_total": i, "expense_total": x, "net": i.clone().sub(&x)}))
}

/// Balance sheet up to a date: assets = liabilities + equity, with the profit included.
///
/// الميزانية العمومية حتى تاريخ: الأصول = الخصوم + حقوق الملكية (مع ربح الفترة)
pub fn balance_sheet(s: &Store, to: Option<i64>) -> R<Value> {
    let to = to.unwrap_or(i64::MAX);
    let some = |rows: Vec<Value>| rows.into_iter().filter(|r| r["total"] != json!({})).collect::<Vec<_>>();
    let assets = some(sum_kind(s, "asset", i64::MIN, to)?);
    let liab = some(negate(sum_kind(s, "liability", i64::MIN, to)?));
    let mut equity = some(negate(sum_kind(s, "equity", i64::MIN, to)?));
    let profit = Sums::of(&income_statement(s, i64::MIN, to)?["net"]);
    if !profit.is_zero() {
        equity.push(json!({"id": "", "name": "الأرباح المتراكمة", "total": profit}));
    }
    let (a, l, q) = (total(&assets), total(&liab), total(&equity));
    let balanced = a == l.clone().add(&q);
    Ok(json!({"assets": assets, "liabilities": liab, "equity": equity, "assets_total": a, "liabilities_total": l, "equity_total": q, "balanced": balanced}))
}

/// Discounts on documents by kind: line discounts and each line's share of the document discount.
///
/// الخصومات على المستندات لفترة حسب نوعها: خصم كل سطر وحصته من خصم الفاتورة
pub fn discounts(s: &Store, from: i64, to: i64) -> R<Value> {
    let rows = s.rows(
        "SELECT doc, id, no, at, by, party_name, lines FROM (
           SELECT 'sale' AS doc, d.id, d.no, d.at, d.by, c.name AS party_name, d.lines FROM sales d LEFT JOIN customers c ON c.id=d.customer WHERE d.voided=0
           UNION ALL SELECT 'purchase', d.id, d.no, d.at, d.by, c.name, d.lines FROM purchases d LEFT JOIN customers c ON c.id=d.vendor WHERE d.voided=0
           UNION ALL SELECT d.kind||'_return', d.id, d.no, d.at, d.by, c.name, d.lines FROM returns d LEFT JOIN customers c ON c.id=d.party WHERE d.voided=0
         ) WHERE at>=?1 AND at<=?2 ORDER BY at DESC",
        params![from, to],
    )?;
    let mut totals: std::collections::BTreeMap<String, Sums> = Default::default();
    let mut out = vec![];
    for mut r in rows {
        let mut disc = Sums::default();
        for x in r["lines"].as_array().into_iter().flatten() {
            let n = |k: &str| x[k].as_i64().unwrap_or(0);
            disc[Cur::parse(x["cur"].as_str().unwrap_or("SYP")).unwrap_or(Cur::SYP)] += n("disc") + n("total") - n("net");
        }
        if disc.is_zero() {
            continue;
        }
        let t = totals.entry(r["doc"].as_str().unwrap_or_default().into()).or_default();
        *t = std::mem::take(t).add(&disc);
        r["total"] = json!(disc);
        r.as_object_mut().unwrap().remove("lines");
        out.push(r);
    }
    Ok(json!({"rows": out, "totals": totals}))
}

/// Ledger of one account, and of one party when given, with a running balance.
///
/// دفتر الأستاذ لحساب (واختيارياً لطرف): رصيد أول المدة ثم الحركات مع الرصيد الجاري
pub fn ledger(s: &Store, account: &str, party: Option<&str>, from: i64, to: i64) -> R<Value> {
    let name = s.row("SELECT name, kind FROM accounts WHERE id=?1", [account])?.ok_or("الحساب غير موجود")?;
    let open = s.row(
        "SELECT sums(l.cur, l.amount) AS open FROM jlines l JOIN journal j ON j.id=l.jid WHERE j.voided=0 AND l.account=?1 AND (?2 IS NULL OR l.party=?2) AND j.at<?3",
        params![account, party, from],
    )?;
    let open = Sums::of(&open.unwrap_or_default()["open"]);
    let mut lines = s.rows(
        "SELECT j.id, j.ref, j.at, j.kind, j.no, j.memo, j.by, l.cur, l.amount, l.party, c.name AS party_name
         FROM jlines l JOIN journal j ON j.id=l.jid LEFT JOIN customers c ON c.id=l.party
         WHERE j.voided=0 AND l.account=?1 AND (?2 IS NULL OR l.party=?2) AND j.at>=?3 AND j.at<=?4
         ORDER BY j.at, j.rec, j.id LIMIT 5000",
        params![account, party, from, to],
    )?;
    let mut bal = open.clone();
    for l in lines.iter_mut() {
        let cur = Cur::parse(l["cur"].as_str().unwrap_or("SYP"))?;
        bal[cur] += l["amount"].as_i64().unwrap_or(0);
        l["balance"] = json!(bal[cur]);
    }
    Ok(json!({"account": account, "name": name["name"], "kind": name["kind"], "open": open, "lines": lines, "total": bal}))
}

/// Journal entries of a period.
///
/// القيود (دفتر اليومية) لفترة
pub fn journal(s: &Store, from: i64, to: i64, limit: i64) -> R<Vec<Value>> {
    let mut js = s.rows(
        "SELECT id, ref, at, by, kind, no, memo, voided FROM journal WHERE at>=?1 AND at<=?2 ORDER BY at DESC, id LIMIT ?3",
        params![from, to, limit],
    )?;
    for j in js.iter_mut() {
        let id = j["id"].as_str().unwrap_or_default().to_string();
        j["lines"] = json!(s.rows(
            "SELECT l.account, a.name, l.cur, l.amount, l.party, c.name AS party_name FROM jlines l
             JOIN accounts a ON a.id=l.account LEFT JOIN customers c ON c.id=l.party WHERE l.jid=?1 ORDER BY l.amount DESC",
            [id]
        )?);
    }
    Ok(js.into_iter().map(crate::store::bools(&["voided"])).collect())
}

/// Cash flow: money in and out of the boxes by kind of operation.
///
/// التدفق النقدي: الداخل والخارج من الصناديق حسب نوع العملية
pub fn cash_flow(s: &Store, from: i64, to: i64) -> R<Value> {
    let rows = s.rows(
        "SELECT j.kind, l.cur,
           COALESCE(SUM(CASE WHEN l.amount>0 THEN l.amount END),0) AS cash_in,
           COALESCE(-SUM(CASE WHEN l.amount<0 THEN l.amount END),0) AS cash_out
         FROM jlines l JOIN journal j ON j.id=l.jid JOIN accounts a ON a.id=l.account
         WHERE j.voided=0 AND a.is_box=1 AND j.at>=?1 AND j.at<=?2 AND j.kind<>'transfer'
         GROUP BY j.kind, l.cur ORDER BY j.kind",
        params![from, to],
    )?;
    let sum = |k: &str| {
        let mut out = Sums::default();
        for r in &rows {
            out[Cur::parse(r["cur"].as_str().unwrap_or("SYP")).unwrap_or(Cur::SYP)] += r[k].as_i64().unwrap_or(0);
        }
        out
    };
    Ok(json!({"in": sum("cash_in"), "out": sum("cash_out"), "rows": rows}))
}

// ---------- الذمم ----------

/// Age of debts; payments settle the oldest first. `side`: `r` for customers, `p` for vendors.
///
/// أعمار الذمم: الرصيد المتبقي يُنسب لأحدث الحركات (الأقدم يُسدَّد أولاً)
/// side: "r" = ذمم الزبائن، "p" = ذمم الموردين
pub fn aging(s: &Store, side: &str, now: i64) -> R<Value> {
    let (acc, sign) = if side == "p" { (chart::PAYABLE, -1) } else { (chart::RECEIVABLE, 1) };
    let parties = s.rows(
        "SELECT l.party, c.name, c.phone, l.cur, SUM(l.amount)*?2 AS bal FROM jlines l JOIN journal j ON j.id=l.jid
         LEFT JOIN customers c ON c.id=l.party
         WHERE j.voided=0 AND l.account=?1 AND l.party IS NOT NULL GROUP BY l.party, l.cur HAVING bal>0 ORDER BY bal DESC",
        params![acc, sign],
    )?;
    let mut out = vec![];
    let mut totals: std::collections::BTreeMap<String, [i64; 4]> = Default::default();
    for p in parties {
        let party = p["party"].as_str().unwrap_or_default();
        let cur = p["cur"].as_str().unwrap_or("SYP");
        let mut left = p["bal"].as_i64().unwrap_or(0);
        let incs = s.rows(
            "SELECT j.at, l.amount*?4 AS amount FROM jlines l JOIN journal j ON j.id=l.jid
             WHERE j.voided=0 AND l.account=?1 AND l.party=?2 AND l.cur=?3 AND l.amount*?4>0 ORDER BY j.at DESC",
            params![acc, party, cur, sign],
        )?;
        let mut b = [0i64; 4];
        let mut oldest = now;
        for inc in incs {
            if left <= 0 {
                break;
            }
            let take = inc["amount"].as_i64().unwrap_or(0).min(left);
            left -= take;
            let at = inc["at"].as_i64().unwrap_or(now);
            oldest = oldest.min(at);
            let days = (now - at) / DAY;
            b[match days {
                ..=30 => 0,
                31..=60 => 1,
                61..=90 => 2,
                _ => 3,
            }] += take;
        }
        b[3] += left.max(0);
        for (i, v) in b.iter().enumerate() {
            totals.entry(cur.into()).or_default()[i] += v;
        }
        out.push(json!({"party": party, "name": p["name"], "phone": p["phone"], "cur": cur, "balance": p["bal"], "buckets": b, "days": (now - oldest) / DAY}));
    }
    Ok(json!({"rows": out, "totals": totals}))
}

// ---------- الأقساط ----------

/// Installment plans of a party with their schedule.
///
/// خطط تقسيط طرف مع جدول الأقساط. دفعة قسط بعينه تُحسب له، وبقية ما دُفع بعد إنشاء الخطة يسدّد الأقدم أولاً.
pub fn installments_for(s: &Store, party: &str) -> R<Vec<Value>> {
    use std::collections::HashMap;
    let plans = s.rows(
        "SELECT id, customer, cur, total, count, first_due, note, at, payable, every, doc FROM installments WHERE customer=?1 AND cancelled=0 ORDER BY at, id",
        [party],
    )?;
    let mut out = vec![];
    let mut pool: HashMap<(bool, String), i64> = HashMap::new();
    let today = day_start(crate::ops::now_ms());
    for mut plan in plans {
        let n = |k: &str| plan[k].as_i64().unwrap_or(0);
        let (id, cur) = (plan["id"].as_str().unwrap_or_default().to_string(), plan["cur"].as_str().unwrap_or("SYP").to_string());
        let (total, count, first, every, payable) = (n("total"), n("count").max(1), n("first_due"), n("every"), n("payable") == 1);
        let key = (payable, cur.clone());
        if !pool.contains_key(&key) {
            // القبض يُنقص ذمة الزبون (دائن)، والدفع يُنقص ذمة المورد (مدين)
            let (acc, sign) = if payable { (chart::PAYABLE, 1) } else { (chart::RECEIVABLE, -1) };
            let paid = s.int(
                "SELECT COALESCE(SUM(l.amount)*?5,0) FROM jlines l JOIN journal j ON j.id=l.jid
                 WHERE j.voided=0 AND l.account=?1 AND l.party=?2 AND l.cur=?3 AND l.amount*?5>0 AND j.at>=?4
                   AND j.id NOT IN (SELECT ip.ref FROM inst_pay ip JOIN installments i ON i.id=ip.plan WHERE i.cancelled=0)",
                params![acc, party, cur, n("at"), sign],
            )?;
            pool.insert(key.clone(), paid);
        }
        let avail = pool.get_mut(&key).unwrap();
        let direct: HashMap<i64, i64> = s
            .rows("SELECT n, SUM(amount) AS amount FROM inst_pay WHERE plan=?1 GROUP BY n", [&id])?
            .iter()
            .map(|r| (r["n"].as_i64().unwrap_or(0), r["amount"].as_i64().unwrap_or(0)))
            .collect();
        let edits: HashMap<i64, Value> = s.rows("SELECT n, due, note FROM inst_edits WHERE plan=?1", [&id])?.into_iter().map(|r| (r["n"].as_i64().unwrap_or(0), r)).collect();
        let each = total / count;
        let mut rows = vec![];
        for i in 1..=count {
            let amount = if i == count { total - each * (count - 1) } else { each };
            let mine = direct.get(&i).copied().unwrap_or(0);
            *avail += (mine - amount).max(0); // ما زاد عن القسط ينتقل إلى غيره
            let due = if every > 0 { first + (i - 1) * every * DAY } else { add_months(first, i - 1) };
            rows.push((i, amount, mine.min(amount), due));
        }
        let (mut sched, mut paid_plan) = (vec![], 0);
        for (i, amount, mine, due) in rows {
            let from_pool = (amount - mine).min(*avail).max(0);
            *avail -= from_pool;
            let paid = mine + from_pool;
            paid_plan += paid;
            let edit = edits.get(&i);
            let due = edit.and_then(|e| e["due"].as_i64()).unwrap_or(due);
            let status = if paid >= amount { "paid" } else if due < today { "late" } else if paid > 0 { "partial" } else { "due" };
            sched.push(json!({"n": i, "due": due, "amount": amount, "paid": paid, "status": status, "note": edit.map(|e| e["note"].clone()).unwrap_or(json!(""))}));
        }
        plan["schedule"] = json!(sched);
        plan["paid"] = json!(paid_plan);
        plan["left"] = json!(total - paid_plan);
        out.push(crate::store::bools(&["payable"])(plan));
    }
    Ok(out)
}

/// All open plans with their parties.
///
/// كل الخطط القائمة مع أصحابها
pub fn installments_all(s: &Store) -> R<Vec<Value>> {
    let mut out = vec![];
    for c in s.rows("SELECT DISTINCT i.customer, c.name, c.phone FROM installments i JOIN customers c ON c.id=i.customer WHERE i.cancelled=0 ORDER BY c.name", [])? {
        for mut plan in installments_for(s, c["customer"].as_str().unwrap_or_default())? {
            plan["name"] = c["name"].clone();
            plan["phone"] = c["phone"].clone();
            out.push(plan);
        }
    }
    Ok(out)
}

/// Installments due up to a date, late ones included.
///
/// الأقساط المستحقة حتى تاريخ (المتأخرة والقريبة)
pub fn installments_due(s: &Store, until: i64) -> R<Vec<Value>> {
    let mut out = vec![];
    for plan in installments_all(s)? {
        for row in plan["schedule"].as_array().cloned().unwrap_or_default() {
            if row["status"] != "paid" && row["due"].as_i64().unwrap_or(0) <= until {
                out.push(json!({
                    "customer": plan["customer"], "name": plan["name"], "phone": plan["phone"], "plan": plan["id"], "cur": plan["cur"], "payable": plan["payable"],
                    "n": row["n"], "due": row["due"], "amount": row["amount"].as_i64().unwrap_or(0) - row["paid"].as_i64().unwrap_or(0), "status": row["status"], "note": row["note"],
                }));
            }
        }
    }
    out.sort_by_key(|x| x["due"].as_i64().unwrap_or(0));
    Ok(out)
}

// ---------- المخزون ----------

/// Stock value at average cost, or first in, first out with `fifo`.
///
/// قيمة المخزون بمتوسط التكلفة، أو بأن الأقدم دخولاً خرج أولاً (fifo)
pub fn inventory(s: &Store, wh: Option<&str>, fifo: bool) -> R<Value> {
    let rows = s.rows(
        "SELECT i.id, i.name, i.unit, i.cur, i.category, i.shelf, (i.cost_m+500)/1000 AS cost, i.cost_m, i.val, i.price, i.min_qty,
           CASE WHEN ?1 IS NULL THEN i.qty ELSE COALESCE((SELECT qty FROM stock WHERE item=i.id AND wh=?1),0) END AS qty
         FROM items i WHERE i.archived=0 ORDER BY i.name",
        [wh],
    )?;
    let mut out = vec![];
    let mut total = Sums::default();
    for mut r in rows {
        let (qty, avg) = (r["qty"].as_i64().unwrap_or(0), r["cost_m"].as_i64().unwrap_or(0));
        let v = if fifo && qty > 0 {
            fifo_value(s, r["id"].as_str().unwrap_or_default(), qty, avg)?
        } else if wh.is_none() {
            r["val"].as_i64().unwrap_or(0) // كما في الدفاتر تماماً
        } else {
            value_m(qty, avg)
        };
        r["value"] = json!(v);
        total[Cur::parse(r["cur"].as_str().unwrap_or("SYP"))?] += v;
        out.push(r);
    }
    Ok(json!({"rows": out, "total": total}))
}

/// الكمية الباقية هي من آخر ما دخل، فتُقيَّم بتكلفته
fn fifo_value(s: &Store, item: &str, qty: i64, avg: i64) -> R<i64> {
    let (mut left, mut value) = (qty, 0);
    for m in s.rows("SELECT qty, ucost FROM moves WHERE item=?1 AND voided=0 AND qty>0 AND ucost IS NOT NULL AND kind<>'sale_return' ORDER BY at DESC, rowid DESC", [item])? {
        let take = m["qty"].as_i64().unwrap_or(0).min(left);
        value += value_m(take, m["ucost"].as_i64().unwrap_or(avg));
        left -= take;
        if left == 0 {
            break;
        }
    }
    Ok(value + value_m(left, avg))
}

/// Items at or below their alert quantity.
///
/// أصناف تحت حد التنبيه
pub fn low_stock(s: &Store) -> R<Vec<Value>> {
    s.rows("SELECT id, name, unit, qty, min_qty, category, shelf FROM items WHERE archived=0 AND min_qty>0 AND qty<=min_qty ORDER BY name", [])
}

/// Items in stock that expire within `days`, or already have.
///
/// أصناف لها كمية وتنتهي صلاحيتها خلال مدة (أو انتهت)
pub fn expiring(s: &Store, days: i64, now: i64) -> R<Vec<Value>> {
    s.rows(
        "SELECT id, name, unit, cur, qty, (cost_m+500)/1000 AS cost, expiry, shelf FROM items WHERE archived=0 AND qty>0 AND expiry<>'' AND expiry<=?1 ORDER BY expiry",
        [crate::backup::date_string(now + days * DAY)],
    )
}

/// Items in stock that were not sold for `days`.
///
/// أصناف راكدة: عندها كمية ولم تُبع منذ مدة
pub fn slow_items(s: &Store, days: i64, now: i64) -> R<Vec<Value>> {
    s.rows(
        "SELECT id, name, unit, cur, qty, (cost_m+500)/1000 AS cost, last_sale FROM items
         WHERE archived=0 AND qty>0 AND (last_sale IS NULL OR last_sale<?1) ORDER BY COALESCE(last_sale,0)",
        [now - days * DAY],
    )
}

/// Profit by item, after discounts and returns, at the cost recorded with each sale.
///
/// الربح حسب الصنف لفترة (المبيعات بعد الخصم ناقص المرتجعات، بالتكلفة المسجلة عند البيع)
pub fn profit_by_item(s: &Store, from: i64, to: i64) -> R<Vec<Value>> {
    use std::collections::BTreeMap;
    let mut m: BTreeMap<(String, String), (String, i64, i64, i64)> = BTreeMap::new();
    let mut add = |lines: &Value, sign: i64| {
        for x in lines.as_array().cloned().unwrap_or_default() {
            let key = (x["item"].as_str().unwrap_or_default().to_string(), x["cur"].as_str().unwrap_or("SYP").to_string());
            let qty = x["qty"].as_i64().unwrap_or(0);
            let e = m.entry(key).or_insert((x["name"].as_str().unwrap_or_default().to_string(), 0, 0, 0));
            e.1 += sign * qty;
            e.2 += sign * x["net"].as_i64().unwrap_or(0);
            e.3 += sign * x["cv"].as_i64().unwrap_or(0);
        }
    };
    for r in s.rows("SELECT lines FROM sales WHERE voided=0 AND at>=?1 AND at<=?2", params![from, to])? {
        add(&r["lines"], 1);
    }
    for r in s.rows("SELECT lines FROM returns WHERE voided=0 AND kind='sale' AND at>=?1 AND at<=?2", params![from, to])? {
        add(&r["lines"], -1);
    }
    let mut out: Vec<Value> = m
        .into_iter()
        .map(|((item, cur), (name, qty, rev, cost))| json!({"item": item, "name": name, "cur": cur, "qty": qty, "revenue": rev, "cost": cost, "profit": rev - cost}))
        .collect();
    out.sort_by_key(|x| -x["profit"].as_i64().unwrap_or(0));
    Ok(out)
}

// ---------- الرواتب والأصول ----------

/// Staff: salary, what was paid for the month, and advances.
///
/// الموظفون: الراتب، المدفوع لشهر، ورصيد السلف
pub fn payroll(s: &Store, month: &str) -> R<Vec<Value>> {
    s.rows(
        "SELECT st.id, st.name, st.salary, st.cur, st.active, st.manager, st.pin<>'' AS has_pin, st.perms, st.commission, st.wh, st.cash, st.phone,
           COALESCE((SELECT SUM(amount) FROM payroll p WHERE p.staff=st.id AND p.month=?1 AND p.voided=0),0) AS paid,
           COALESCE((SELECT SUM(l.amount) FROM jlines l JOIN journal j ON j.id=l.jid WHERE j.voided=0 AND l.account=?2 AND l.party=st.id),0) AS advances
         FROM staff st ORDER BY st.active DESC, st.name",
        params![month, chart::ADVANCES],
    )
    .map(|v| v.into_iter().map(crate::store::bools(&["active", "manager", "has_pin"])).collect())
}

/// Fixed assets with depreciation and book value.
pub fn assets(s: &Store) -> R<Vec<Value>> {
    s.rows(
        "SELECT a.id, a.name, a.code, a.category, a.cur, a.cost, a.salvage, a.life, a.bought_at, a.disposed,
           COALESCE((SELECT SUM(amount) FROM depreciation d WHERE d.asset=a.id),0) AS depreciated
         FROM assets a ORDER BY a.disposed, a.bought_at DESC",
        [],
    )
    .map(|v| {
        v.into_iter()
            .map(|mut a| {
                a["book"] = json!(a["cost"].as_i64().unwrap_or(0) - a["depreciated"].as_i64().unwrap_or(0));
                crate::store::bools(&["disposed"])(a)
            })
            .collect()
    })
}

// ---------- السجل والمراجعة ----------

/// An amount (× 100) as text: `12,500` or `3.5`.
///
/// مبلغ (×100) كنص: 12,500 أو 3.5
pub fn num_text(v: i64) -> String {
    let (neg, a) = (v < 0, v.unsigned_abs());
    let int = (a / 100).to_string();
    let mut grouped = String::new();
    for (i, ch) in int.chars().enumerate() {
        if i > 0 && (int.len() - i) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(ch);
    }
    let frac = a % 100;
    let mut s = if frac == 0 { grouped } else { format!("{grouped}.{frac:02}").trim_end_matches('0').to_string() };
    if neg {
        s.insert(0, '-');
    }
    s
}

/// An amount with its currency inside Arabic text.
///
/// مبلغ مقروء داخل نص عربي: 12,500 ل.س أو 3.5 دولار
pub fn money(v: i64, cur: &Cur) -> String {
    format!("{} {}", num_text(v), crate::currencies::unit(*cur))
}

/// مجموع بعدة عملات: «500 ل.س + 2 دولار»
fn sums_text(t: &Sums) -> String {
    let p: Vec<String> = t.iter().map(|(c, v)| money(v, &c)).collect();
    if p.is_empty() { "0".into() } else { p.join(" + ") }
}

/// مبلغ الفاتورة كما يراه الزبون
fn doc_text(lines: &[crate::ops::Line], t: &crate::ops::Terms) -> String {
    match &t.bill {
        Some(b) => money(b.total, &b.cur),
        None => sums_text(&crate::post::doc_total(lines, t)),
    }
}

fn party_name(s: &Store, id: &str) -> String {
    s.row("SELECT name FROM customers WHERE id=?1", [id]).ok().flatten().and_then(|r| r["name"].as_str().map(String::from)).unwrap_or_else(|| "—".into())
}

fn item_name(s: &Store, id: &str) -> String {
    s.row("SELECT name FROM items WHERE id=?1", [id]).ok().flatten().and_then(|r| r["name"].as_str().map(String::from)).unwrap_or_else(|| "—".into())
}

fn acc_name(s: &Store, id: &str) -> String {
    s.row("SELECT name FROM accounts WHERE id=?1", [id]).ok().flatten().and_then(|r| r["name"].as_str().map(String::from)).unwrap_or_else(|| id.into())
}

/// Short Arabic description of an operation, for the audit log and warnings. A new operation needs its text here.
///
/// وصف عربي قصير للعملية
pub fn describe(s: &Store, env: &Envelope) -> String {
    match &env.op {
        Op::ItemSave { name, .. } => format!("حفظ صنف: {name}"),
        Op::ItemArchive { id } => format!("أرشفة صنف: {}", item_name(s, id)),
        Op::StockAdd { item, qty, opening, .. } => format!("{}: {} ({})", if *opening { "رصيد افتتاحي" } else { "إدخال كمية" }, item_name(s, item), *qty as f64 / 1000.0),
        Op::StockSet { item, qty, .. } => format!("جرد: {} = {}", item_name(s, item), *qty as f64 / 1000.0),
        Op::StockTransfer { item, qty, .. } => format!("نقل بين المستودعات: {} ({})", item_name(s, item), *qty as f64 / 1000.0),
        Op::StockMove { lines, .. } => format!("مناقلة بين المستودعات: {} صنف", lines.len()),
        Op::Stocktake { lines, .. } => format!("جرد مستودع: {} صنف", lines.len()),
        Op::PriceChange { pct, category, cost } => {
            format!("تغيير الأسعار {}% ({}){}", *pct as f64 / 100.0, category.as_deref().unwrap_or("كل الأصناف"), if *cost { " مع التكلفة" } else { "" })
        }
        Op::WarehouseSave { name, .. } => format!("حفظ مستودع: {name}"),
        Op::WarehouseDelete { .. } => "حذف مستودع".into(),
        Op::RecipeSave { item, .. } => format!("حفظ وصفة تصنيع: {}", item_name(s, item)),
        Op::RecipeArchive { .. } => "حذف وصفة تصنيع".into(),
        Op::Assemble { item, qty, reverse, .. } => format!("{}: {} ({})", if *reverse { "تفكيك" } else { "تصنيع" }, item_name(s, item), *qty as f64 / 1000.0),
        Op::Quote { order, lines, terms, .. } => format!("{}: {}", if *order { "أمر شراء" } else { "عرض سعر" }, doc_text(lines, terms)),
        Op::QuoteCancel { .. } => "إلغاء عرض أو أمر".into(),
        Op::CheckAdd { incoming, party, cur, amount, no, .. } => {
            format!("شيك {} رقم {no} ({}): {}", if *incoming { "وارد" } else { "صادر" }, party_name(s, party), money(*amount, cur))
        }
        Op::CheckAct { act, .. } => match act.as_str() {
            "collect" => "تحصيل شيك",
            "endorse" => "تجيير شيك",
            _ => "ارتداد شيك",
        }
        .into(),
        Op::ShiftOpen { open, .. } => format!("فتح وردية: {}", sums_text(open)),
        Op::ShiftClose { counted, .. } => format!("إغلاق وردية: {}", sums_text(counted)),
        Op::AccountDelete { id } => format!("حذف حساب: {id}"),
        Op::CurrencySave { name, .. } => format!("حفظ عملة: {name}"),
        Op::BoxClose { id, .. } => format!("حذف صندوق: {}", acc_name(s, id)),
        Op::RatesUpdate { .. } => "تحديث أسعار العملات".into(),
        Op::CurrencyDelete { code } => format!("حذف عملة: {code}"),
        Op::InstallmentEdit { n, .. } => format!("تعديل القسط {n}"),
        Op::AssetEdit { name, .. } => format!("تعديل أصل: {name}"),
        Op::CustomerSave { name, .. } => format!("حفظ طرف: {name}"),
        Op::CustomerArchive { id } => format!("أرشفة طرف: {}", party_name(s, id)),
        Op::Sale { customer, debt, lines, terms, .. } => {
            let who = customer.as_deref().map(|c| party_name(s, c)).unwrap_or_else(|| "زبون نقدي".into());
            let what = if terms.replaces.is_some() { "تعديل فاتورة بيع" } else if *debt { "بيع بالدين" } else { "بيع نقداً" };
            format!("{what} ({who}): {}", doc_text(lines, terms))
        }
        Op::SaleReturn { .. } => "مرتجع مبيعات".into(),
        Op::FreeReturn { sale, party, lines, terms, .. } => {
            let who = party.as_deref().map(|c| format!(" ({})", party_name(s, c))).unwrap_or_default();
            format!("مرتجع {} بلا فاتورة{who}: {}", if *sale { "بيع" } else { "شراء" }, doc_text(lines, terms))
        }
        Op::Purchase { vendor, lines, terms, .. } => {
            let who = vendor.as_deref().map(|c| party_name(s, c)).unwrap_or_else(|| "—".into());
            format!("{} ({who}): {}", if terms.replaces.is_some() { "تعديل فاتورة شراء" } else { "شراء" }, doc_text(lines, terms))
        }
        Op::PurchaseReturn { .. } => "مرتجع مشتريات".into(),
        Op::Payment { customer, cur, amount, back, .. } => format!("{} {}: {}", if *back { "رد مبلغ إلى" } else { "قبض من" }, party_name(s, customer), money(*amount, cur)),
        Op::VendorPayment { vendor, cur, amount, back, .. } => format!("{} {}: {}", if *back { "استرداد من" } else { "دفع إلى" }, party_name(s, vendor), money(*amount, cur)),
        Op::Debt { customer, cur, amount, .. } => format!("دين سابق على {}: {}", party_name(s, customer), money(*amount, cur)),
        Op::VendorDebt { vendor, cur, amount, .. } => format!("دين سابق لـ {}: {}", party_name(s, vendor), money(*amount, cur)),
        Op::Expense { account, cur, amount, cash, .. } if account.starts_with('3') => format!("سحب من {}: {}", acc_name(s, cash.as_deref().unwrap_or_default()), money(*amount, cur)),
        Op::Income { account, cur, amount, cash, .. } if account.starts_with('3') => format!("إضافة رصيد إلى {}: {}", acc_name(s, cash.as_deref().unwrap_or_default()), money(*amount, cur)),
        Op::Expense { account, cur, amount, note, .. } => format!("مصروف {}: {} {note}", acc_name(s, account), money(*amount, cur)),
        Op::Income { account, cur, amount, .. } => format!("إيراد {}: {}", acc_name(s, account), money(*amount, cur)),
        Op::Transfer { from, to, cur, amount, .. } => format!("تحويل من {} إلى {}: {}", acc_name(s, from), acc_name(s, to), money(*amount, cur)),
        Op::Exchange { from_cur, from_amount, to_cur, to_amount, .. } => format!("تصريف {} ← {}", money(*to_amount, to_cur), money(*from_amount, from_cur)),
        Op::Journal { memo, .. } => format!("قيد يدوي: {memo}"),
        Op::AccountSave { name, .. } => format!("حفظ حساب: {name}"),
        Op::InstallmentPlan { customer, cur, total, count, .. } => format!("تقسيط على {}: {} على {count} أقساط", party_name(s, customer), money(*total, cur)),
        Op::InstallmentCancel { .. } => "إلغاء خطة تقسيط".into(),
        Op::StaffSave { name, .. } => format!("حفظ موظف: {name}"),
        Op::SalaryPay { staff, month, amount, .. } => {
            let cur = s.row("SELECT cur FROM staff WHERE id=?1", [staff]).ok().flatten().and_then(|r| r["cur"].as_str().map(String::from));
            let cur = Cur::parse(cur.as_deref().unwrap_or("SYP")).unwrap_or(Cur::SYP);
            format!("راتب {month} لـ {}: {}", party_name_staff(s, staff), money(*amount, &cur))
        }
        Op::Advance { staff, cur, amount, .. } => format!("سلفة لـ {}: {}", party_name_staff(s, staff), money(*amount, cur)),
        Op::AssetBuy { name, cur, cost, .. } => format!("شراء أصل {name}: {}", money(*cost, cur)),
        Op::Depreciate { month } => format!("إهلاك شهر {month}"),
        Op::AssetDispose { .. } => "بيع/استبعاد أصل".into(),
        Op::Review { .. } => "مراجعة عملية".into(),
        Op::Void { target } => match s.op(target).ok().flatten() {
            Some(t) => format!("إلغاء: {}", describe(s, &t)),
            None => "إلغاء".into(),
        },
        Op::Settings { .. } => "تعديل الإعدادات".into(),
        Op::Unknown => "عملية من إصدار أحدث".into(),
    }
}

fn party_name_staff(s: &Store, id: &str) -> String {
    s.row("SELECT name FROM staff WHERE id=?1", [id]).ok().flatten().and_then(|r| r["name"].as_str().map(String::from)).unwrap_or_else(|| "—".into())
}

/// عمليات الموظفين: من أجهزتهم، أو من موظف دخل برمزه على جهاز المدير. ?1 = جهاز المدير
const BY_STAFF: &str = "(dev<>?1 OR json_extract(body,'$.staff') IS NOT NULL) AND COALESCE(json_extract(body,'$.staff'),'') NOT IN (SELECT id FROM staff WHERE manager=1)";
/// ما يحتاج مراجعة منها
const TO_REVIEW: &str = "id NOT IN (SELECT target FROM reviewed) AND json_extract(body,'$.op.t') IN ('sale','payment','customer_save','sale_return','free_return','purchase','purchase_return','expense','void','installment_plan')";

fn op_row(s: &Store, env: &Envelope, mine: &str) -> Value {
    let staff = env.staff.as_deref().is_some_and(|id| s.int("SELECT COUNT(*) FROM staff WHERE id=?1 AND manager=1", [id]).unwrap_or(0) == 0);
    json!({
        "id": env.id, "at": env.at, "rec": env.recorded(), "by": env.by, "text": describe(s, env),
        "employee": env.dev != mine || staff, "voided": s.is_voided(&env.id),
        "voidable": env.op.voidable(),
        "reviewed": s.int("SELECT COUNT(*) FROM reviewed WHERE target=?1", [&env.id]).unwrap_or(0) > 0,
    })
}

/// Audit log, newest first. `q`: words of the description or the author.
///
/// سجل التدقيق: كل العمليات من الأحدث. `q`: كلمات من الوصف أو اسم من سجّلها
pub fn audit(s: &Store, limit: i64, offset: i64, q: &str) -> R<Vec<Value>> {
    let mine = s.device_id();
    let words: Vec<String> = crate::money::fold(q).split_whitespace().map(String::from).collect();
    let page = |limit: i64, offset: i64| -> R<Vec<Envelope>> {
        s.envs("SELECT body FROM ops ORDER BY cseq IS NULL DESC, cseq DESC, lseq DESC LIMIT ?1 OFFSET ?2", params![limit, offset])
    };
    let rows = |envs: &[Envelope]| -> Vec<Value> { envs.iter().filter(|e| !matches!(e.op, Op::Review { .. })).map(|e| op_row(s, e, &mine)).collect() };
    if words.is_empty() {
        return Ok(rows(&page(limit, offset)?));
    }
    // الوصف يُبنى ولا يُخزَّن: يُفتَّش السجل دفعة بعد دفعة
    let (mut out, mut at) = (vec![], 0);
    loop {
        let envs = page(500, at)?;
        let n = envs.len() as i64;
        at += n;
        out.extend(rows(&envs).into_iter().filter(|r| {
            let text = crate::money::fold(&format!("{} {}", r["text"].as_str().unwrap_or_default(), r["by"].as_str().unwrap_or_default()));
            words.iter().all(|w| text.contains(w))
        }));
        if n < 500 || out.len() as i64 >= offset + limit {
            return Ok(out.into_iter().skip(offset as usize).take(limit as usize).collect());
        }
    }
}

/// Employees' operations the manager has not reviewed.
///
/// عمليات الموظفين التي لم يراجعها المدير
pub fn review_queue(s: &Store) -> R<Vec<Value>> {
    let mine = s.device_id();
    let envs = s.envs(&format!("SELECT body FROM ops WHERE {BY_STAFF} AND {TO_REVIEW} ORDER BY cseq DESC LIMIT 300"), [&mine])?;
    let mut history = None;
    envs.iter()
        .map(|e| {
            let mut r = op_row(s, e, &mine);
            if let Some(w) = staff_warn(s, e, &mut history)? {
                r["warn"] = json!(w);
            }
            Ok(r)
        })
        .collect()
}

/// أسعار كل مادة كما سُجّلت على مر الوقت: من حفظ المادة ومن تغيير الأسعار بنسبة
type Prices = std::collections::HashMap<String, Vec<Value>>;

fn price_history(s: &Store) -> R<Prices> {
    let mut all = Prices::new();
    for env in s.envs("SELECT body FROM ops WHERE json_extract(body,'$.op.t') IN ('item_save','price_change') ORDER BY cseq IS NULL, cseq, lseq", [])? {
        match env.op {
            Op::ItemSave { id, cur, price, more, .. } => {
                let mut v = json!(more);
                v["cur"] = json!(cur);
                v["price"] = json!(price);
                all.entry(id).or_default().push(v);
            }
            Op::PriceChange { pct, category, .. } => {
                for v in all.values_mut() {
                    let mut new = v.last().cloned().unwrap_or_default();
                    if category.as_deref().is_none_or(|c| new["category"] == c) {
                        for k in ["price", "price2", "price3", "pack_price"] {
                            new[k] = json!((new[k].as_i64().unwrap_or(0) * (10_000 + pct) + 5_000) / 10_000);
                        }
                        v.push(new);
                    }
                }
            }
            _ => {}
        }
    }
    Ok(all)
}

fn party_tier(s: &Store, party: &Option<String>) -> R<i64> {
    Ok(party.as_deref().map(|p| s.row("SELECT tier FROM customers WHERE id=?1", [p])).transpose()?.flatten().and_then(|r| r["tier"].as_i64()).unwrap_or(1))
}

/// ما لا يملك الموظف صلاحيته في فاتورته: سعر يخالف سعر المادة، أو خصم. تنبيه للمراجعة لا رفض: البيع حصل فعلاً
fn staff_warn(s: &Store, env: &Envelope, history: &mut Option<Prices>) -> R<Option<String>> {
    let (party, lines, terms) = match &env.op {
        Op::Sale { customer, lines, terms, .. } => (customer, lines, terms),
        Op::FreeReturn { sale: true, party, lines, terms, .. } => (party, lines, terms),
        _ => return Ok(None),
    };
    let can = |perm: &str| env.staff.as_deref().is_some_and(|id| crate::users::staff_can(s, id, perm));
    let mut out = vec![];
    if !can("price") {
        // شريحة الزبون الآن أو كما كانت (الموظف قد يبيع قبل أن يصله تغييرها)
        let mut tiers = vec![1];
        if let Some(p) = party {
            let old = s.rows("SELECT DISTINCT COALESCE(json_extract(body,'$.op.more.tier'),1) AS tier FROM ops WHERE json_extract(body,'$.op.t')='customer_save' AND json_extract(body,'$.op.id')=?1", [p])?;
            tiers.extend(old.iter().filter_map(|r| r["tier"].as_i64()));
        }
        for x in lines {
            let Some(item) = s.item(&x.item)? else { continue };
            let n = if x.packs > 0 { x.packs } else { x.qty };
            let value = x.total() + x.disc;
            let fits = |v: &Value| {
                let packed = x.packs == 0 || crate::money::mul_div(x.packs, v["pack_factor"].as_i64().unwrap_or(0), 1000) == x.qty;
                v["cur"] == x.cur.code()
                    && packed
                    && tiers.iter().any(|t| {
                        let own = crate::money::line_total(n, crate::trade::tier_price(v, *t, x.packs > 0));
                        // قيمة محوّلة من عملة الفاتورة تفرق بالتقريب حتى 1% (راجع trade::cart)
                        own == value || x.amount.is_some() && (own - value).abs() * 100 <= own
                    })
            };
            if fits(&item) {
                continue;
            }
            if history.is_none() {
                *history = Some(price_history(s)?);
            }
            if history.as_ref().and_then(|h| h.get(&x.item)).is_some_and(|v| v.iter().any(fits)) {
                continue; // سعر سابق: كان بلا اتصال حين غيّره المدير
            }
            let (sold, own) = (crate::money::mul_div(value, 1000, n), crate::trade::tier_price(&item, party_tier(s, party)?, x.packs > 0));
            out.push(format!("«{}»: السعر {} {} سعر المادة {}", x.name, num_text(sold), if sold < own { "أقل من" } else { "يخالف" }, num_text(own)));
        }
    }
    if !can("discount") && (lines.iter().any(|x| x.disc != 0) || !terms.disc.is_zero()) {
        out.push("خصم بلا صلاحية".into());
    }
    Ok((!out.is_empty()).then(|| out.join(" · ")))
}

/// Number of operations waiting for review.
pub fn review_count(s: &Store) -> i64 {
    s.int(&format!("SELECT COUNT(*) FROM ops WHERE {BY_STAFF} AND {TO_REVIEW}"), [s.device_id()]).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn months() {
        // 31 كانون الثاني + شهر = 28 شباط
        let jan31 = days_from_civil(2025, 1, 31) * DAY - TZ;
        assert_eq!(crate::backup::date_string(add_months(jan31, 1)), "2025-02-28");
        assert_eq!(crate::backup::date_string(add_months(jan31, 12)), "2026-01-31");
        assert_eq!(crate::backup::date_string(month_start(jan31 + 5 * 3600 * 1000)), "2025-01-01");
        assert_eq!(day_start(jan31 + 1000), jan31);
    }

    #[test]
    fn money_text() {
        use crate::ops::Cur;
        assert_eq!(money(1_250_000, &Cur::SYP), "12,500 ل.س");
        assert_eq!(money(350, &Cur::USD), "3.5 دولار");
        assert_eq!(money(-100_005, &Cur::USD), "-1,000.05 دولار");
        assert_eq!(money(0, &Cur::SYP), "0 ل.س");
    }
}
