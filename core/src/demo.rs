//! Sample data for trying the program.
//!
//! بيانات تجريبية: محل كامل ليجرّب المستخدم البرنامج قبل أن يبدأ. تُحمَّل على سجل فارغ فقط وتُمسح كلها معاً.
//! تُسجَّل بالأوامر نفسها التي تستعملها الواجهة، فقيودها متوازنة ومخزونها صحيح.

use serde_json::{json, Value};

use crate::api::{App, Cx};
use crate::ops::{now_ms, Op};
use crate::reports::DAY;
use crate::store::{Role, Store, R};

/// ما بعد البيانات التجريبية من عمليات سجّلها المستخدم (None: لا بيانات تجريبية)
pub fn added(st: &Store) -> Option<i64> {
    let n = st.meta("demo")?.parse::<i64>().ok()?;
    Some(ops(st).ok()? - n)
}

fn ops(st: &Store) -> R<i64> {
    st.int("SELECT COUNT(*) FROM ops", [])
}

/// مسح كل شيء والعودة إلى محل فارغ بالاسم نفسه
pub fn clear(st: &Store) -> R<()> {
    if added(st).is_none() {
        return Err("لا توجد بيانات تجريبية".into());
    }
    no_devices(st)?;
    let shop = st.setting("shop_name").filter(|n| !n.is_empty()).unwrap_or_else(|| "محلي".into());
    st.tx(|st| {
        st.conn.execute_batch("DELETE FROM ops").map_err(|e| e.to_string())?;
        st.set_meta("shop_id", &crate::ops::new_id())?;
        st.set_meta("epoch", &crate::sync::new_epoch())?;
        ["demo", "session", "last_backup"].iter().try_for_each(|k| st.del_meta(k))?;
        st.rebuild()?;
        st.record(Op::Settings { shop_name: Some(shop), rate: None, phone: None, address: None, more: Default::default() })?;
        Ok(())
    })
}

fn no_devices(st: &Store) -> R<()> {
    match st.int("SELECT COUNT(*) FROM devices", [])? {
        0 => Ok(()),
        _ => Err("هناك أجهزة موظفين مربوطة بهذا المحل، فلا تُحمَّل البيانات التجريبية ولا تُمسح".into()),
    }
}

pub fn load(app: &App, st: &Store, cx: &Cx) -> R<()> {
    if st.role() != Some(Role::Manager) || st.int("SELECT COUNT(*) FROM ops WHERE json_extract(body,'$.op.t')<>'settings'", [])? > 0 {
        return Err("البيانات التجريبية تُحمَّل قبل تسجيل أي شيء. عندك بيانات مسجّلة".into());
    }
    no_devices(st)?;
    st.tx(|st| {
        if st.rate() == 0 {
            cx.record(st, Op::Settings { shop_name: None, rate: Some(12_000), phone: None, address: None, more: Default::default() })?;
        }
        fill(app, st, cx)?;
        st.set_meta("demo", &ops(st)?.to_string())
    })
}

fn day(n: i64) -> String {
    crate::backup::date_string(now_ms() + n * DAY)
}

fn fill(app: &App, st: &Store, cx: &Cx) -> R<()> {
    // تاريخ كل عملية في حقل date، كما ترسله الواجهة
    let run = |cmd: &str, at: i64, mut a: Value| -> R<Value> {
        if at < 0 {
            a["date"] = json!(day(at));
        }
        app.run(st, &Cx::new(cx.user.clone(), &a)?, cmd, &a).map_err(|e| format!("{cmd}: {e}"))
    };
    let id = |v: Value| v["id"].as_str().unwrap_or_default().to_string();
    let rate = st.rate(); // ليرة لكل دولار ×100
    let syp = |cents: i64| (cents * rate / 10_000).max(1).to_string(); // سعر بالليرة من سعر بالسنت

    run("journal_add", -40, json!({"memo": "رأس مال البداية", "lines": [
        {"account": "1102", "cur": "USD", "debit": "1500"}, {"account": "3101", "cur": "USD", "credit": "1500"},
        {"account": "1101", "cur": "SYP", "debit": syp(40_000)}, {"account": "3101", "cur": "SYP", "credit": syp(40_000)}]}))?;
    let shop2 = id(run("warehouse_save", 0, json!({"name": "مستودع الصالة", "branch": "الفرع الثاني"}))?);
    let ahmad = id(run("staff_save", 0, json!({"name": "أحمد", "salary": "150", "cur": "USD", "pin": "1111", "commission": "2", "perms": ["discount", "return", "expense", "reports"]}))?);
    let samer = id(run("staff_save", 0, json!({"name": "سامر", "salary": "120", "cur": "USD", "pin": "2222", "perms": ["return"]}))?);

    // (الاسم، الفئة، الوحدة، عملة، سعر، تكلفة (سنت)، كمية، حد، عبوة، عددها، أيام للانتهاء)
    type Row = (&'static str, &'static str, &'static str, &'static str, i64, i64, i64, i64, &'static str, i64, i64);
    const ITEMS: &[Row] = &[
        ("سكر ناعم 1 كغ", "مواد غذائية", "كيس", "SYP", 110, 90, 240, 40, "شوال", 25, 300),
        ("أرز مصري 5 كغ", "مواد غذائية", "كيس", "USD", 750, 610, 60, 12, "طرد", 4, 400),
        ("زيت دوار الشمس 1 لتر", "مواد غذائية", "عبوة", "USD", 210, 175, 96, 24, "كرتونة", 12, 200),
        ("شاي سيلاني 400 غ", "مواد غذائية", "علبة", "USD", 380, 290, 48, 10, "كرتونة", 24, 500),
        ("قهوة بالهيل 250 غ", "مواد غذائية", "ظرف", "SYP", 320, 250, 50, 10, "علبة", 10, 25),
        ("حليب مجفف 900 غ", "مواد غذائية", "علبة", "USD", 690, 560, 8, 12, "كرتونة", 6, 90),
        ("مياه معدنية 1.5 لتر", "مشروبات", "عبوة", "SYP", 45, 32, 180, 60, "طرد", 6, 250),
        ("عصير برتقال 1 لتر", "مشروبات", "عبوة", "SYP", 130, 95, 36, 12, "كرتونة", 12, 12),
        ("منظف أرضيات 2 لتر", "منظفات", "عبوة", "USD", 260, 190, 30, 6, "كرتونة", 6, 0),
        ("صابون سائل 500 مل", "منظفات", "عبوة", "SYP", 150, 105, 5, 12, "كرتونة", 12, 0),
        ("شاحن سريع Type-C", "إلكترونيات", "قطعة", "USD", 450, 250, 25, 5, "", 0, 0),
        ("سماعة أذن", "إلكترونيات", "قطعة", "USD", 250, 120, 40, 5, "", 0, 0),
        ("سلة غذائية عائلية", "سلال", "سلة", "USD", 1650, 0, 0, 2, "", 0, 0),
    ];
    let usd = |c: i64| format!("{}.{:02}", c / 100, c % 100);
    let mut it = vec![];
    for (i, r) in ITEMS.iter().enumerate() {
        let price = |c: i64| if r.3 == "USD" { usd(c) } else { syp(c) };
        it.push(id(run("item_save", -30, json!({
            "name": r.0, "category": r.1, "unit": r.2, "cur": r.3, "price": price(r.4), "price2": price(r.4 * 97 / 100), "price3": price(r.4 * 94 / 100),
            "cost": if r.5 > 0 { price(r.5) } else { String::new() }, "qty": if r.6 > 0 { r.6.to_string() } else { String::new() }, "min_qty": r.7.to_string(),
            "code": format!("{:05}", i + 1), "barcode": crate::api::ean13(&format!("20000000{:04}", i + 1)), "shelf": format!("A{}", i / 4 + 1),
            "pack_unit": r.8, "pack_factor": if r.9 > 0 { r.9.to_string() } else { String::new() }, "expiry": if r.10 > 0 { day(r.10) } else { String::new() },
        }))?));
    }
    let party = |name: &str, kind: &str, phone: &str| -> R<String> { Ok(id(run("customer_save", 0, json!({"name": name, "kind": kind, "phone": phone}))?)) };
    let (c1, c2, c3) = (party("أبو خالد", "customer", "0900000001")?, party("بقالية النور", "customer", "0900000002")?, party("أم سامي", "customer", "0900000003")?);
    let (v1, v2) = (party("شركة الشام للتوزيع", "vendor", "0900000004")?, party("مستودع المنظفات", "vendor", "0900000005")?);
    let line = |i: usize, q: &str| json!({"item": it[i], "qty": q});

    run("debt", -35, json!({"customer": c3, "cur": "SYP", "amount": syp(1_800), "note": "رصيد من الدفتر القديم"}))?;
    run("purchase", -20, json!({"vendor": v1, "credit": true, "paid": "100", "lines": [{"item": it[1], "qty": "20", "price": "6.2"}, {"item": it[2], "qty": "24", "price": "1.8"}]}))?;
    run("purchase", -12, json!({"vendor": v2, "credit": true, "lines": [{"item": it[8], "qty": "12", "price": "1.95"}]}))?;
    // مبيعات كل يوم، ليظهر الرسم والتقارير
    for d in (0..14).rev() {
        let (a, b) = ((d * 5 % 12) as usize, (d * 7 + 3) as usize % 12);
        let mut l = vec![line(if a == 5 || a == 9 { 0 } else { a }, "2")];
        if b != a && b != 5 && b != 9 && b != 0 {
            l.push(line(b, "1"));
        }
        run("sale", -d, json!({"debt": false, "pay_cur": if d % 3 == 0 { "USD" } else { "SYP" }, "rep": if d % 2 == 0 { &ahmad } else { &samer }, "lines": l}))?;
    }
    run("sale", -9, json!({"customer": c1, "debt": true, "paid": "5", "pay_cur": "USD", "lines": [line(1, "3"), line(3, "2")]}))?;
    run("sale", -45 + 35, json!({"customer": c2, "debt": true, "disc": "5%", "lines": [{"item": it[2], "qty": "2", "pack": true}, line(8, "6")], "inst": {"count": "3", "every": "7", "first_due": day(-3)}}))?;
    run("payment", -4, json!({"customer": c1, "cur": "USD", "amount": "10", "note": "دفعة"}))?;
    run("vendor_payment", -5, json!({"customer": v1, "cur": "USD", "amount": "30"}))?;
    run("expense", -8, json!({"account": "5103", "cur": "USD", "amount": "100", "note": "إيجار المحل"}))?;
    run("expense", -3, json!({"account": "5104", "cur": "SYP", "amount": syp(1_500), "note": "أمبيرات"}))?;
    run("check_add", -2, json!({"incoming": true, "party": c2, "cur": "USD", "amount": "20", "no": "100245", "bank": "بنك بيمو", "due": day(4)}))?;
    run("quote_save", 0, json!({"customer": c1, "lines": [line(10, "5"), line(11, "5")], "disc": "5%", "valid": day(7)}))?;
    run("stock_move", -1, json!({"from": "main", "to": shop2, "lines": [line(6, "30"), line(0, "20")], "note": "تزويد الصالة"}))?;
    let basket = id(run("recipe_save", 0, json!({"item": it[12], "qty": "1", "note": "سلة رمضان", "lines": [line(0, "2"), line(1, "1"), line(2, "1"), line(3, "1")]}))?);
    run("assemble", 0, json!({"recipe": basket, "qty": "4"}))?;
    run("advance", -6, json!({"staff": samer, "amount": "20", "note": "سلفة"}))?;
    run("asset_buy", -25, json!({"name": "براد عرض", "category": "تجهيزات", "cur": "USD", "cost": "300", "salvage": "60", "life_months": "48"}))?;
    Ok(())
}
