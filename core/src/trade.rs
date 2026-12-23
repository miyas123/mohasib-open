//! Invoices: sales, purchases, returns and quotes.
//!
//! الفواتير: البيع والشراء والمرتجعات وعروض الأسعار.
//! الواجهة ترسل السلة كما كتبها المستخدم، وكل الحساب (الشرائح، الخصم، الضريبة، التحويل بسعر الصرف) هنا وحده:
//! `sale_calc` تعيد الأرقام للعرض، والحفظ يستخدم الدالة نفسها، فلا يختلف المعروض عن المحفوظ.

use serde_json::{json, Value};

use crate::api::{opt, s, App, Cx, NEGATIVE};
use crate::money::{line_total, mul_div, parse_amount, parse_qty, value_m, MAX, TOO_BIG};
use crate::ops::{new_id, Bill, BillLine, Cur, Line, Op, PartyKind, PartyMore, Pay, Rates, RetLine, Sums, Terms};
use crate::reports;
use crate::store::{Store, R};
use crate::views;

/// Start of the debt-limit message. The interface asks the manager, then sends the request again with `force`.
///
/// رسالة تجاوز السقف تبدأ بهذا: الواجهة تعرضها على المدير كسؤال وتعيد الطلب مع force
pub const LIMIT: &str = "سقف الدين";

struct Cart {
    lines: Vec<Line>,
    terms: Terms,
    sub: Sums,
    total: Sums,
    dues: Vec<Due>,
    rates: Rates,
}

/// ما يُسدَّد من المستند بعملة واحدة من عملات قيوده: `amount` بها، وقيمته `value` بعملة الفاتورة `cur` (نفسها إن كان كل صنف بعملته)
#[derive(Clone, Copy)]
struct Due {
    of: Cur,
    amount: i64,
    cur: Cur,
    value: i64,
}

/// خصم مكتوب مبلغاً («500») أو نسبة («5%») من قيمة
fn parse_disc(text: &str, base: i64) -> R<i64> {
    let t = text.trim().replace('٪', "%");
    if t.is_empty() {
        return Ok(0);
    }
    match t.strip_suffix('%') {
        Some(p) => Ok(mul_div(base, parse_amount(p)?, 10_000)),
        None => parse_amount(&t),
    }
}

/// Unit price for a customer's tier: 1 retail, 2 semi-wholesale, 3 wholesale. A missing price falls back to the tier above it.
///
/// سعر الوحدة حسب شريحة الزبون: الجملة ثم نصف الجملة ثم المفرّق
pub fn tier_price(item: &Value, tier: i64, pack: bool) -> i64 {
    let n = |k: &str| item[k].as_i64().unwrap_or(0);
    let special = [n("price3"), n("price2")].into_iter().skip(if tier >= 3 { 0 } else { 1 }).find(|p| tier >= 2 && *p > 0);
    match (pack, special) {
        (false, sp) => sp.unwrap_or(n("price")),
        (true, Some(sp)) => mul_div(sp, n("pack_factor"), 1000),
        (true, None) if n("pack_price") > 0 => n("pack_price"),
        (true, None) => mul_div(n("price"), n("pack_factor"), 1000),
    }
}

/// كيف يُسدَّد المستند: `paid` المدفوع الآن بعملة ما (يغطي ما هو بعملته ثم غيره بسعر الصرف)، والباقي على الحساب بعملته أو بعملة الحساب.
/// `cash`: الصندوق الذي يستقبل كل عملة.
fn build_pays(dues: &[Due], credit: bool, pay_cur: Option<Cur>, paid: i64, credit_cur: Option<Cur>, rates: &Rates, cash: impl Fn(Cur) -> R<Option<String>>) -> R<Vec<Pay>> {
    let mut out = vec![];
    // قيمة جزء من المستند بعملة الدفع
    let need = |d: &Due, to: Cur| if d.of == to { Ok(d.amount) } else { rates.need(d.value, d.cur, to) };
    if !credit {
        // نقداً: كلها بعملة واحدة بسعر الصرف، أو كل عملة إلى صندوقها
        for d in dues {
            let c = pay_cur.unwrap_or(d.of);
            let cash = cash(c)?;
            if pay_cur.is_some() || cash.is_some() {
                out.push(Pay { cur: c, amount: need(d, c)?, for_cur: d.of, for_amount: d.amount, cash, credit: false });
            }
        }
        return Ok(out);
    }
    let mut left: Vec<Due> = dues.to_vec();
    if paid > 0 {
        let c = pay_cur.or(left.first().map(|d| d.cur)).unwrap_or(Cur::SYP);
        left.sort_by_key(|d| d.of != c);
        let mut p = paid;
        for d in left.iter_mut().filter(|d| d.amount > 0) {
            if p == 0 {
                break;
            }
            let all = need(d, c)?;
            let (amount, value, covers) = if p >= all {
                (all, d.value, d.amount)
            } else if d.of == c {
                (p, mul_div(d.value, p, d.amount), p)
            } else {
                let v = rates.need(p, c, d.cur)?.min(d.value);
                (p, v, mul_div(d.amount, v, d.value).min(d.amount))
            };
            if covers <= 0 {
                return Err("المبلغ المدفوع صغير جداً".into());
            }
            out.push(Pay { cur: c, amount, for_cur: d.of, for_amount: covers, cash: cash(c)?, credit: false });
            p -= amount;
            d.amount -= covers;
            d.value -= value;
        }
        if p > 0 {
            return Err("المدفوع أكبر من مجموع الفاتورة".into());
        }
    }
    if let Some(cc) = credit_cur {
        for d in left.iter().filter(|d| d.of != cc && d.amount > 0) {
            out.push(Pay { cur: cc, amount: need(d, cc)?, for_cur: d.of, for_amount: d.amount, cash: None, credit: true });
        }
    }
    Ok(out)
}

/// ما يبقى على حساب الطرف بكل عملة بعد التسديد
fn on_credit(total: &Sums, pays: &[Pay], credit: bool) -> Sums {
    let mut left = total.clone();
    let mut acc = Sums::default();
    for p in pays {
        left[p.for_cur] -= p.for_amount;
        if p.credit {
            acc[p.cur] += if p.cur == p.for_cur { p.for_amount } else { p.amount };
        }
    }
    if credit { acc.add(&left) } else { acc }
}

fn cart(st: &Store, cx: &Cx, a: &Value, buy: bool) -> R<Cart> {
    let party = opt(a, "customer").or_else(|| opt(a, "vendor"));
    let p = match &party {
        Some(id) => Some(st.row("SELECT tier, acc_cur, rep FROM customers WHERE id=?1", [id])?.ok_or(if buy { "المورد غير موجود" } else { "الزبون غير موجود" })?),
        None => None,
    };
    let tier = match a["tier"].as_i64() {
        Some(t) if cx.user.can("price") => t,
        _ => p.as_ref().and_then(|x| x["tier"].as_i64()).unwrap_or(1),
    };
    // عملة الفاتورة: كل أسعارها ومبالغها بها (فارغ = كل صنف بعملته)
    let doc_cur = opt(a, "cur").map(|c| Cur::parse(&c)).transpose()?;
    let mut rates = st.rates()?;
    // سعر مكتوب في الفاتورة: كم وحدة من عملتها (أو ليرة) للدولار
    if let Some(v) = opt(a, "rate") {
        let c = doc_cur.filter(|c| *c != Cur::USD).unwrap_or(Cur::SYP);
        rates = rates.with(c, crate::money::parse_fixed(&v, 6)?);
    }
    let mut lines = vec![];
    for x in a["lines"].as_array().cloned().unwrap_or_default() {
        let item = st.item(&s(&x, "item"))?.ok_or("صنف غير موجود في السلة")?;
        let pack = x["pack"].as_bool().unwrap_or(false);
        let factor = item["pack_factor"].as_i64().unwrap_or(0);
        if pack && factor <= 0 {
            return Err(format!("الصنف «{}» ليس له عبوة", item["name"].as_str().unwrap_or_default()));
        }
        let cur = Cur::parse(item["cur"].as_str().unwrap_or("SYP"))?;
        let bill_cur = doc_cur.unwrap_or(cur);
        let n = parse_qty(&s(&x, "qty"))?;
        let (qty, packs) = if pack { (mul_div(n, factor, 1000), n) } else { (n, 0) };
        // من لا يملك صلاحية السعر يبيع بسعر الصنف دائماً. والسعر المكتوب بعملة الفاتورة
        let typed = opt(&x, "price").filter(|_| buy || cx.user.can("price")).map(|v| parse_amount(&v)).transpose()?;
        let own = if buy { mul_div(item["cost_m"].as_i64().unwrap_or(0), if pack { factor } else { 1000 }, 1_000_000) } else { tier_price(&item, tier, pack) };
        let price = typed.map(|v| rates.need(v, bill_cur, cur)).transpose()?.unwrap_or(own);
        let shown = typed.map(Ok).unwrap_or_else(|| rates.need(own, cur, bill_cur))?;
        if [qty, price, shown, line_total(n, shown), line_total(if pack { n } else { qty }, price)].iter().any(|v| *v > MAX) {
            return Err(TOO_BIG.into());
        }
        let shown_disc = parse_disc(&s(&x, "disc"), line_total(n, shown))?;
        if shown_disc != 0 && !buy {
            cx.user.need("discount")?;
        }
        let mut line = Line {
            item: item["id"].as_str().unwrap_or_default().into(),
            name: item["name"].as_str().unwrap_or_default().into(),
            qty,
            price,
            cur,
            packs,
            unit: if pack { item["pack_unit"].as_str().unwrap_or_default().into() } else { String::new() },
            disc: rates.need(shown_disc, bill_cur, cur)?,
            note: s(&x, "note"),
            amount: None,
            bill: None,
        };
        if doc_cur.is_some() {
            let mut total = line_total(n, shown) - shown_disc;
            if bill_cur != cur {
                let (exact, back) = (line.total(), rates.need(total, bill_cur, cur)?);
                // سعر صنف زهيد يفقد دقته بعملة قوية (0.033$ تصبح 0.03): تُحوَّل قيمة السطر كلها بدلاً منه
                if typed.is_none() && (back - exact).abs() * 100 > exact {
                    total = rates.need(exact, cur, bill_cur)?;
                } else {
                    line.amount = Some(back);
                }
            }
            line.bill = Some(BillLine { price: shown, disc: shown_disc, total });
        }
        lines.push(line);
    }
    // sub بعملات الأصناف، وbill_sub قيمتها بعملة الفاتورة (مفصّلة بعملات الأصناف أيضاً)
    let (mut sub, mut bill_sub) = (Sums::default(), Sums::default());
    for l in &lines {
        sub[l.cur] += l.total();
        bill_sub[l.cur] += l.bill.map_or(l.total(), |b| b.total);
    }
    let rep = opt(a, "rep").or_else(|| if buy { None } else { p.as_ref().and_then(|x| x["rep"].as_str().filter(|r| !r.is_empty()).map(String::from)) });
    let mut t = Terms { rate: rates.per(Cur::SYP) / 10_000, note: s(a, "note"), rep, quote: opt(a, "quote"), replaces: opt(a, "replaces"), ..Default::default() };
    // المبالغ المكتوبة بعملة: المختارة، وإلا عملة الفاتورة، وإلا عملة السلة الوحيدة
    let main = doc_cur.or_else(|| Some(Cur::SYP).filter(|c| sub[*c] != 0)).or_else(|| sub.curs().first().copied()).unwrap_or(Cur::SYP);
    let cur_of = |k: &str| opt(a, k).map(|c| Cur::parse(&c)).transpose().map(|c| c.unwrap_or(main));
    let disc = s(a, "disc");
    let mut bill_disc = Sums::default();
    if disc.contains(['%', '٪']) {
        for (c, v) in sub.iter() {
            t.disc[c] = parse_disc(&disc, v)?;
            bill_disc[c] = parse_disc(&disc, bill_sub[c])?;
        }
    } else if !disc.is_empty() {
        let (c, v) = (cur_of("disc_cur")?, parse_amount(&disc)?);
        if doc_cur.is_some() {
            let v = rates.need(v, c, main)?;
            let curs = sub.curs();
            let shares = crate::post::spread(v, &curs.iter().map(|c| bill_sub[*c]).collect::<Vec<_>>());
            for (c, x) in curs.into_iter().zip(shares) {
                bill_disc[c] = x;
                t.disc[c] = if x == bill_sub[c] { sub[c] } else { mul_div(sub[c], x, bill_sub[c]) };
            }
        } else if sub[c] == 0 && sub[main] != 0 {
            t.disc[main] = rates.need(v, c, main)?;
        } else {
            t.disc[c] = v;
        }
    }
    if !t.disc.is_zero() && !buy {
        cx.user.need("discount")?;
    }
    if t.disc.iter().any(|(c, v)| v < 0 || v > sub[c].max(0)) {
        return Err("الخصم أكبر من قيمة الفاتورة".into());
    }
    t.tax_pct = opt(a, "tax_pct").map(|v| parse_amount(v.trim_end_matches(['%', '٪']))).transpose()?.unwrap_or(0);
    if !(0..=10_000).contains(&t.tax_pct) {
        return Err("نسبة الضريبة غير صحيحة".into());
    }
    let tax = |net: Sums| net.map(|v| mul_div(v, t.tax_pct, 10_000));
    let bill_tax = tax(bill_sub.clone().sub(&bill_disc));
    t.tax = tax(sub.clone().sub(&t.disc));
    if let Some(v) = opt(a, "ship") {
        let (c, v) = (cur_of("ship_cur")?, parse_amount(&v)?);
        let c2 = doc_cur.unwrap_or(c);
        t.ship[c2] = rates.need(v, c, c2)?;
    }
    let total = crate::post::doc_total(&lines, &t);
    let bill_total = bill_sub.clone().sub(&bill_disc).add(&bill_tax).add(&t.ship);
    if let Some(cur) = doc_cur {
        let all = |x: &Sums| x.iter().map(|(_, v)| v).sum::<i64>();
        if bill_total.iter().any(|(c, _)| total[c] == 0) {
            return Err("قيمة الفاتورة صغيرة جداً بعملة أصنافها".into());
        }
        t.bill = Some(Bill { cur, per: rates.per(cur), sub: all(&bill_sub), disc: all(&bill_disc), tax: all(&bill_tax), ship: all(&t.ship), total: all(&bill_total) });
    }
    let dues: Vec<Due> = total
        .iter()
        .map(|(c, v)| match doc_cur {
            Some(d) => Due { of: c, amount: v, cur: d, value: bill_total[c] },
            None => Due { of: c, amount: v, cur: c, value: v },
        })
        .collect();
    let credit = a["debt"].as_bool().or(a["credit"].as_bool()).unwrap_or(false);
    let pay_cur = opt(a, "pay_cur").map(|c| Cur::parse(&c)).transpose()?.or(doc_cur);
    let paid = opt(a, "paid").map(|v| parse_amount(&v)).transpose()?.unwrap_or(0);
    let acc_cur = match opt(a, "credit_cur").as_deref() {
        Some("-") => None, // كل دين بعملته
        Some(c) => Some(Cur::parse(c)?),
        None => p.as_ref().and_then(|x| x["acc_cur"].as_str().and_then(|c| Cur::parse(c).ok())).or(doc_cur),
    };
    t.pay = build_pays(&dues, credit && party.is_some(), pay_cur, paid, acc_cur, &rates, |c| cx.cash(st, a, c))?;
    Ok(Cart { lines, terms: t, sub, total, dues, rates })
}

impl App {
    /// Calculates a cart without recording it.
    ///
    /// أرقام السلة للعرض قبل الحفظ
    pub(crate) fn sale_calc(&self, st: &Store, cx: &Cx, a: &Value) -> R<Value> {
        let buy = a["buy"].as_bool().unwrap_or(false);
        let c = cart(st, cx, a, buy)?;
        let credit = a["debt"].as_bool().or(a["credit"].as_bool()).unwrap_or(false);
        let left = on_credit(&c.total, &c.terms.pay, credit);
        // المجموع كله بكل عملة من عملات المحل (للعرض وللدفع بها)
        let mut all = Sums::default();
        for to in [Cur::SYP, Cur::USD].into_iter().chain(c.rates.0.keys().copied()).chain(c.terms.bill.as_ref().map(|b| b.cur)) {
            let v: Option<i64> = c.dues.iter().map(|d| if d.of == to { Some(d.amount) } else { c.rates.conv(d.value, d.cur, to) }).sum();
            all[to] = v.unwrap_or(0);
        }
        let party = opt(a, "customer").or_else(|| opt(a, "vendor"));
        let balance = party.as_ref().map(|p| st.party_balance(p)).transpose()?;
        let limit = match (&party, buy) {
            (Some(p), false) if cx.user.boss || st.setting("staff_view").as_deref() != Some("nodebt") => over_limit(st, p, &left, &c.rates)?,
            _ => None,
        };
        Ok(json!({
            "lines": c.lines.iter().map(|l| json!({"price": l.price, "cur": l.cur, "disc": l.disc, "total": l.total(), "qty": l.qty, "bill": l.bill})).collect::<Vec<_>>(),
            "sub": c.sub, "disc": c.terms.disc, "tax": c.terms.tax, "ship": c.terms.ship, "total": c.total,
            "all": all, "bill": c.terms.bill, "credit": left, "balance": balance, "limit": limit, "rate": c.terms.rate,
        }))
    }

    /// Records a sale, or a purchase with `buy`, or replaces an earlier one.
    ///
    /// فاتورة بيع أو شراء (buy)، جديدة أو معدَّلة (replaces)
    pub(crate) fn trade(&self, st: &Store, cx: &Cx, a: &Value, buy: bool) -> R<Value> {
        let key = if buy { "vendor" } else { "customer" };
        let mut a = a.clone();
        let mut at = cx.at;
        if let Some(old) = opt(&a, "replaces") {
            cx.user.need("edit")?;
            let env = cx.can_void(st, &old, true)?;
            if matches!(env.op, Op::Sale { .. }) == buy || matches!(env.op, Op::Purchase { .. }) != buy {
                return Err("الفاتورة المعدَّلة من نوع آخر".into());
            }
            at = at.or(Some(env.at)); // يبقى تاريخها ما لم يُغيَّر
        }
        let new = a.get("new_customer").filter(|v| v.is_object()).cloned();
        st.tx(|st| {
            if opt(&a, key).is_none() {
                if let Some(n) = &new {
                    let id = new_id();
                    let kind = if buy { PartyKind::Vendor } else { PartyKind::Customer };
                    cx.record(st, Op::CustomerSave { id: id.clone(), name: s(n, "name"), phone: s(n, "phone"), kind, more: PartyMore { address: s(n, "address"), tier: 1, ..Default::default() } })?;
                    a[key] = json!(id);
                }
            }
            let c = cart(st, cx, &a, buy)?;
            let party = opt(&a, key);
            let credit = a["debt"].as_bool().or(a["credit"].as_bool()).unwrap_or(false);
            let left = on_credit(&c.total, &c.terms.pay, credit);
            let (cash, wh) = (None, cx.wh(st, &a)?); // الصندوق في كل دفعة (Terms::pay)
            // ما يُسأل عنه قبل الحفظ. كله في رسالة واحدة، لأن force يتجاوزه كله
            let mut warn = vec![];
            if let (Some(p), false) = (&party, buy) {
                // المدير يُنبَّه ويستطيع المتابعة (force)، والموظف يتوقف
                if let Some(m) = over_limit(st, p, &left, &c.rates)? {
                    if !cx.user.boss {
                        return Err("تجاوز الزبون سقف الدين المسموح. راجع المدير".into());
                    }
                    warn.push(m);
                }
            }
            if !buy && !cx.force {
                warn.extend(short_stock(st, &c.lines, wh.as_deref().unwrap_or("main"), c.terms.replaces.as_deref())?);
                if cx.user.boss {
                    warn.extend(at_loss(st, &c.lines, &c.terms)?);
                }
            }
            if !cx.force && !warn.is_empty() {
                return Err(warn.join(". "));
            }
            let op = if buy {
                let note = c.terms.note.clone();
                Op::Purchase { vendor: party.clone(), credit, lines: c.lines, cash, wh, note, terms: Terms { note: String::new(), ..c.terms } }
            } else {
                Op::Sale { customer: party.clone(), debt: credit, lines: c.lines, cash, wh, terms: c.terms }
            };
            let id = cx.record_at(st, op, at)?;
            // تقسيط الباقي: خطة لكل عملة عليها دين
            let inst = &a["inst"];
            if let (true, Some(p)) = (inst.is_object(), &party) {
                let count = s(inst, "count").parse::<i64>().map_err(|_| "عدد الأقساط غير صحيح")?;
                let every = opt(inst, "every").map(|v| v.parse::<i64>().map_err(|_| "المدة بين الأقساط غير صحيحة")).transpose()?.unwrap_or(0);
                let now = reports::day_start(at.unwrap_or_else(crate::ops::now_ms));
                let first_due = match opt(inst, "first_due") {
                    Some(d) => reports::parse_date(&d)?,
                    None if every > 0 => now + every * 86_400_000,
                    None => reports::add_months(now, 1),
                };
                for (cur, total) in left.iter() {
                    if total > 0 {
                        cx.record_at(st, Op::InstallmentPlan { id: new_id(), customer: p.clone(), cur, total, count, first_due, note: String::new(), payable: buy, every, doc: Some(id.clone()) }, at)?;
                    }
                }
            }
            if buy {
                return Ok(json!({"id": id}));
            }
            self.doc_get(st, cx, "sale", &id)
        })
    }

    /// Records a return without an original invoice.
    ///
    /// مرتجع بلا فاتورة أصلية (sale: من زبون، وإلا إلى مورد)
    pub(crate) fn free_return(&self, st: &Store, cx: &Cx, a: &Value) -> R<Value> {
        let sale = a["sale"].as_bool().unwrap_or(true);
        cx.user.need(if sale { "return" } else { "purchase" })?;
        let c = cart(st, cx, a, !sale)?;
        let party = opt(a, "customer").or_else(|| opt(a, "vendor"));
        let credit = a["debt"].as_bool().or(a["credit"].as_bool()).unwrap_or(false);
        let op = Op::FreeReturn { sale, party, credit, lines: c.lines, cash: None, wh: cx.wh(st, a)?, terms: c.terms };
        let id = cx.record(st, op)?;
        self.doc_get(st, cx, "return", &id)
    }

    /// Records a return from a sale or a purchase.
    ///
    /// مرتجع من فاتورة: حتى الكمية المتبقية من كل سطر
    pub(crate) fn linked_return(&self, st: &Store, cx: &Cx, a: &Value, sale: bool) -> R<Value> {
        let doc = s(a, "id");
        let d = st.row(&format!("SELECT voided, total, terms FROM {} WHERE id=?1", if sale { "sales" } else { "purchases" }), [&doc])?.ok_or("الفاتورة غير موجودة")?;
        if d["voided"].as_i64() == Some(1) {
            return Err("الفاتورة ملغاة".into());
        }
        let mut lines = vec![];
        for x in a["lines"].as_array().cloned().unwrap_or_default() {
            let qty = parse_qty(&s(&x, "qty"))?;
            if qty > 0 {
                lines.push(RetLine { item: s(&x, "item"), qty, idx: x["idx"].as_i64() });
            }
        }
        // الصندوق: المختار أو صندوق المستخدم إن كان بعملة الفاتورة
        let terms: Terms = serde_json::from_value(d["terms"].clone()).unwrap_or_default();
        let cash = match (terms.bill.map(|b| b.cur), &Sums::of(&d["total"]).curs()[..]) {
            (Some(c), _) | (None, &[c]) => cx.cash(st, a, c)?,
            _ => opt(a, "cash").map(|b| crate::api::box_id(st, &b)).transpose()?,
        };
        let credit = match s(a, "refund").as_str() {
            "cash" => Some(false),
            "credit" => Some(true),
            _ => None,
        };
        let op = if sale { Op::SaleReturn { sale: doc, lines, cash, credit } } else { Op::PurchaseReturn { purchase: doc, lines, cash, credit } };
        st.tx(|st| {
            let id = cx.record(st, op)?;
            if st.row("SELECT id FROM returns WHERE id=?1", [&id])?.is_none() {
                return Err("لا توجد كمية متبقية للإرجاع".into());
            }
            Ok(json!({"id": id}))
        })
    }

    /// Records a quote or a purchase order.
    ///
    /// عرض سعر أو أمر شراء (order)، جديد أو معدَّل
    pub(crate) fn quote_save(&self, st: &Store, cx: &Cx, a: &Value) -> R<Value> {
        let order = a["order"].as_bool().unwrap_or(false);
        if order {
            cx.user.need("purchase")?;
        }
        let id = opt(a, "id").unwrap_or_else(new_id);
        if let Some(q) = st.row("SELECT doc, cancelled FROM quotes WHERE id=?1", [&id])? {
            if !q["doc"].is_null() || q["cancelled"].as_i64() == Some(1) {
                return Err("لا يُعدَّل عرض تحوّل إلى فاتورة أو أُلغي".into());
            }
        }
        let mut c = cart(st, cx, a, order)?;
        c.terms.pay.clear();
        let valid = opt(a, "valid").map(|d| reports::parse_date(&d)).transpose()?;
        let party = opt(a, "customer").or_else(|| opt(a, "vendor"));
        cx.record(st, Op::Quote { id: id.clone(), order, party, name: s(a, "name"), lines: c.lines, terms: c.terms, valid })?;
        self.doc_get(st, cx, "quote", &id)
    }

    /// One document with everything needed to show or print it.
    ///
    /// مستند كامل للعرض والطباعة
    pub(crate) fn doc_get(&self, st: &Store, cx: &Cx, kind: &str, id: &str) -> R<Value> {
        let mut d = match kind {
            "sale" => st.sale(id)?,
            "purchase" => st.purchase(id)?,
            "return" => st
                .row(
                    "SELECT r.id,r.no,r.kind AS side,r.ref,r.at,r.by,r.who,r.party AS customer,c.name AS customer_name,c.phone AS customer_phone,c.address AS customer_address,
                            r.credit AS debt,r.total,r.taxes,r.voided,r.lines,r.terms,r.wh,
                            COALESCE((SELECT no FROM sales WHERE id=r.ref),(SELECT no FROM purchases WHERE id=r.ref)) AS ref_no
                     FROM returns r LEFT JOIN customers c ON c.id=r.party WHERE r.id=?1",
                    [id],
                )?
                .map(crate::store::bools(&["debt", "voided"])),
            "quote" => views::quotes(st, Some(id))?.into_iter().next(),
            _ => return Err("نوع المستند غير معروف".into()),
        }
        .ok_or(if kind == "quote" { "العرض غير موجود" } else { "الفاتورة غير موجودة" })?;
        // الموظف يفتح ما سجّله هو، إلا من يعمل على فواتير غيره: التقارير أو الإرجاع أو التعديل أو الإلغاء
        if kind != "quote" && !["reports", "return", "edit", "delete"].iter().any(|p| cx.user.can(p)) && d["who"] != cx.who(st) {
            return Err("هذه الفاتورة سجّلها غيرك. راجع المدير".into());
        }
        d["doc"] = json!(kind);
        d["bill_paid"] = views::bill_paid(&d["terms"]);
        d["shop"] = self.shop(st);
        d["returns"] = json!(st.rows("SELECT id, no, at, total, terms, lines, voided FROM returns WHERE ref=?1 ORDER BY at", [id])?);
        d["plans"] = json!(st.rows("SELECT id, cur, total, count FROM installments WHERE doc=?1 AND cancelled=0", [id])?);
        d["wh_name"] = json!(st.row("SELECT name FROM warehouses WHERE id=?1", [d["wh"].as_str().unwrap_or("main")])?.map(|w| w["name"].clone()));
        if let Some(p) = d["customer"].as_str().or(d["vendor"].as_str()).map(String::from) {
            if cx.user.boss || st.setting("staff_view").unwrap_or_default() != "nodebt" {
                d["balance"] = st.party_balance(&p)?;
            }
        }
        Ok(d)
    }

    /// Finds an item by barcode, internal code or scale barcode.
    ///
    /// قراءة باركود: صنف، أو عبوته، أو باركود ميزان (20–29: خمسة أرقام للرمز ثم خمسة للوزن بالغرام)
    pub(crate) fn scan(&self, st: &Store, code: &str) -> R<Value> {
        let code = crate::money::normalize(code.trim());
        if code.is_empty() {
            return Ok(Value::Null);
        }
        let find = |col: &str, v: &str| -> R<Option<Value>> {
            let r = st.row(&format!("SELECT id FROM items WHERE archived=0 AND {col}=?1 LIMIT 1"), [v])?;
            r.map(|r| st.item(r["id"].as_str().unwrap_or_default())).transpose().map(Option::flatten)
        };
        let mut hit = None;
        if let Some(i) = find("barcode", &code)? {
            hit = Some((i, "1".to_string(), false));
        } else if let Some(i) = find("pack_barcode", &code)? {
            hit = Some((i, "1".to_string(), true));
        } else if code.len() == 13 && code.bytes().all(|b| b.is_ascii_digit()) && ("20".."30").contains(&&code[..2]) {
            let (item, grams) = (&code[2..7], code[7..12].parse::<i64>().unwrap_or(0));
            let i = find("code", item)?.map(Ok).or_else(|| find("code", item.trim_start_matches('0')).transpose()).transpose()?;
            if let (Some(i), true) = (i, grams > 0) {
                hit = Some((i, format!("{}.{:03}", grams / 1000, grams % 1000), false));
            }
        } else if let Some(i) = find("code", &code)? {
            hit = Some((i, "1".to_string(), false));
        }
        Ok(match hit {
            Some((item, qty, pack)) => json!({"item": item, "qty": qty, "pack": pack}),
            None => Value::Null,
        })
    }
}

/// ما لا يكفي من مواد الفاتورة في مستودعها. `old`: الفاتورة التي تحل محلها، وما خرج بها يعود أولاً
fn short_stock(st: &Store, lines: &[Line], wh: &str, old: Option<&str>) -> R<Option<String>> {
    let mut short: Vec<String> = vec![];
    for (i, l) in lines.iter().enumerate().filter(|(i, l)| !lines[..*i].iter().any(|x| x.item == l.item)) {
        let need: i64 = lines[i..].iter().filter(|x| x.item == l.item).map(|x| x.qty).sum();
        let back = st.int("SELECT COALESCE(-SUM(qty),0) FROM moves WHERE ref=?1 AND item=?2 AND wh=?3 AND voided=0", [old.unwrap_or_default(), &l.item, wh])?;
        let have = st.wh_qty(&l.item, wh)? + back;
        if have < need {
            short.push(format!("«{}» المتاح منها {} والمطلوب {}", l.name, have as f64 / 1000.0, need as f64 / 1000.0));
        }
    }
    let more = short.len().saturating_sub(3);
    short.truncate(3);
    Ok((!short.is_empty()).then(|| format!("{NEGATIVE}: {}{}", short.join("، "), if more > 0 { format!("، و{more} غيرها") } else { String::new() })))
}

/// مواد تُباع بأقل من تكلفتها، أو بلا ثمن، بعد كل خصم. للمدير وحده: الرسالة تكشف التكلفة
fn at_loss(st: &Store, lines: &[Line], terms: &Terms) -> R<Option<String>> {
    let mut low = vec![];
    for (l, net) in lines.iter().zip(crate::post::nets(lines, terms).2) {
        let cost_m = st.row("SELECT cost_m FROM items WHERE id=?1", [&l.item])?.and_then(|i| i["cost_m"].as_i64()).unwrap_or(0);
        let cost = value_m(l.qty, cost_m);
        if net == 0 || net < cost {
            low.push(format!("«{}» تكلفتها {} وتُباع بـ {}", l.name, reports::money(cost, &l.cur), reports::money(net, &l.cur)));
        }
    }
    let more = low.len().saturating_sub(3);
    low.truncate(3);
    Ok((!low.is_empty()).then(|| format!("البيع بخسارة: {}{}", low.join("، "), if more > 0 { format!("، و{more} غيرها") } else { String::new() })))
}

/// رسالة إن تجاوز دين الزبون سقفه بعد إضافة هذا المبلغ
fn over_limit(st: &Store, party: &str, add: &Sums, rates: &Rates) -> R<Option<String>> {
    let Some(p) = st.row("SELECT lim, lim_cur FROM customers WHERE id=?1", [party])? else { return Ok(None) };
    let lim = p["lim"].as_i64().unwrap_or(0);
    if lim <= 0 || add.is_zero() {
        return Ok(None);
    }
    let cur = Cur::parse(p["lim_cur"].as_str().unwrap_or("SYP")).unwrap_or(Cur::SYP);
    let after = rates.all(&st.party_balances(party)?.0.add(add), cur);
    Ok((after > lim).then(|| format!("{LIMIT} لهذا الزبون {}، ويصبح دينه {}", reports::money(lim, &cur), reports::money(after, &cur))))
}
