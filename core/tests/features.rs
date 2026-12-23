//! اختبارات مزايا 2.3: شروط الفواتير، الشرائح والعبوات، العروض، الشيكات، الورديات، التصنيع، الأقساط، الصلاحيات، والقوائم.
//! وفي آخرها اختبار عشوائي: مئات العمليات المتداخلة، والحسابات متوازنة دائماً، وإعادة البناء من السجل تعطي الحالة نفسها.

use std::sync::Arc;

use mohasib_core::App;
use serde_json::{json, Value};

fn tmp() -> std::path::PathBuf {
    std::env::temp_dir().join(format!("mohasib-feat-{}", mohasib_core::ops::new_id()))
}

fn call(app: &Arc<App>, cmd: &str, args: Value) -> Value {
    app.call(cmd, args.clone()).unwrap_or_else(|e| panic!("{cmd} {args}: {e}"))
}

fn err(app: &Arc<App>, cmd: &str, args: Value) -> String {
    app.call(cmd, args.clone()).expect_err(&format!("كان يجب أن يُرفض: {cmd} {args}"))
}

fn manager(port: u16) -> Arc<App> {
    let m = App::open(&tmp(), port).unwrap();
    call(&m, "setup_manager", json!({"shop_name": "محل", "name": "المدير"}));
    call(&m, "settings", json!({"rate": "100"})); // دولار = 100 ليرة
    m
}

fn employee(m: &Arc<App>, name: &str) -> Arc<App> {
    let code = call(m, "pair_code", json!({}))["code"].as_str().unwrap().to_string();
    let e = App::open(&tmp(), 0).unwrap();
    call(&e, "pair_join", json!({"code": code, "name": name}));
    e
}

fn id(v: &Value) -> String {
    v["id"].as_str().unwrap_or_else(|| panic!("بلا معرّف: {v}")).to_string()
}

fn item(m: &Arc<App>, name: &str, cur: &str, price: &str, qty: &str, cost: &str) -> String {
    id(&call(m, "item_save", json!({"name": name, "cur": cur, "price": price, "qty": qty, "cost": cost})))
}

fn party(m: &Arc<App>, name: &str, kind: &str) -> String {
    id(&call(m, "customer_save", json!({"name": name, "kind": kind})))
}

fn report(m: &Arc<App>, name: &str, extra: Value) -> Value {
    let mut a = json!({"name": name});
    for (k, v) in extra.as_object().unwrap() {
        a[k] = v.clone();
    }
    call(m, "report", a)["report"].clone()
}

fn balanced(m: &Arc<App>) {
    let t = report(m, "trial", json!({}));
    assert_eq!(t["balanced"], true, "ميزان المراجعة غير متوازن: {t}");
    let b = report(m, "balance", json!({}));
    assert_eq!(b["balanced"], true, "الميزانية غير متوازنة: {b}");
}

/// رصيد حساب بكل عملاته
fn acc_all(m: &Arc<App>, id: &str) -> Value {
    call(m, "accounts", json!({})).as_array().unwrap().iter().find(|a| a["id"] == id).map_or(json!({}), |a| a["total"].clone())
}

/// [ليرة، دولار] من مجموع العملات
fn cur2(v: &Value) -> [i64; 2] {
    ["SYP", "USD"].map(|c| v[c].as_i64().unwrap_or(0))
}

fn acc(m: &Arc<App>, code: &str) -> [i64; 2] {
    let list = call(m, "accounts", json!({}));
    let a = list.as_array().unwrap().iter().find(|a| a["id"] == code).unwrap();
    cur2(&a["total"])
}

/// رصيد طرف [له علينا أو عليه لنا: ذمة زبون ليرة، دولار، ذمة مورد ليرة، دولار]
fn bal(m: &Arc<App>, p: &str) -> [i64; 4] {
    let c = call(m, "customer", json!({"id": p}));
    let (t, p) = (cur2(&c["total"]), cur2(&c["pay"]));
    [t[0], t[1], p[0], p[1]]
}

fn get(m: &Arc<App>, item: &str) -> Value {
    call(m, "item_get", json!({"id": item}))
}

fn qty(m: &Arc<App>, item: &str) -> i64 {
    get(m, item)["qty"].as_i64().unwrap()
}

fn day(offset: i64) -> String {
    mohasib_core::backup::date_string(mohasib_core::ops::now_ms() + offset * 86_400_000)
}

#[test]
fn invoice_discount_tax_shipping_and_partial_payment() {
    let m = manager(48700);
    let a = item(&m, "شاي", "SYP", "100", "50", "60");
    let b = item(&m, "هاتف", "USD", "10", "5", "7");
    let c = party(&m, "أبو أحمد", "customer");

    // 10 شاي بـ 1000 وخصم سطر 5% = 950، وخصم فاتورة 50 = 900، وضريبة 10% = 90، ونقل 10: المجموع 1000. دُفع 400
    let args = json!({"customer": c, "debt": true, "lines": [{"item": a, "qty": "10", "disc": "5%"}], "disc": "50", "tax_pct": "10", "ship": "10", "paid": "400"});
    let calc = call(&m, "sale_calc", args.clone());
    assert_eq!(calc["total"], json!({"SYP": 100_000}));
    assert_eq!(calc["credit"], json!({"SYP": 60_000}));
    assert_eq!(calc["all"]["USD"], 1_000); // 1000 ليرة = 10 دولار
    let s = call(&m, "sale", args);
    assert_eq!((s["total"]["SYP"].as_i64(), s["paid"]["SYP"].as_i64()), (Some(100_000), Some(40_000)));
    assert_eq!(s["balance"]["total"]["SYP"], 60_000);
    assert_eq!(bal(&m, &c), [60_000, 0, 0, 0]);
    assert_eq!(acc(&m, "1101"), [40_000, 0]);
    assert_eq!(acc(&m, "4101"), [-95_000, 0]); // المبيعات بعد خصم السطر
    assert_eq!(acc(&m, "4190"), [5_000, 0]);
    assert_eq!(acc(&m, "2191"), [-9_000, 0]);
    assert_eq!(acc(&m, "4191"), [-1_000, 0]);
    assert_eq!(acc(&m, "5101"), [60_000, 0]);
    balanced(&m);

    // إرجاع 4 ثم 6: الصافي والضريبة بنسبتهما، والأخير يأخذ الباقي كله. النقل لا يُرد
    call(&m, "sale_return", json!({"id": s["id"], "lines": [{"item": a, "idx": 0, "qty": "4"}]}));
    assert_eq!(bal(&m, &c), [60_000 - 39_600, 0, 0, 0]); // (900+90)×4/10 = 396
    call(&m, "sale_return", json!({"id": s["id"], "lines": [{"item": a, "idx": 0, "qty": "6"}], "refund": "cash"}));
    assert_eq!(acc(&m, "1101"), [40_000 - 59_400, 0]);
    assert_eq!(acc(&m, "2191"), [0, 0]);
    assert_eq!(acc(&m, "5101"), [0, 0]);
    assert_eq!(qty(&m, &a), 50_000);
    assert!(err(&m, "sale_return", json!({"id": s["id"], "lines": [{"item": a, "idx": 0, "qty": "1"}]})).contains("متبقية"));
    balanced(&m);

    // سلة بعملتين تُدفع كلها بالليرة: 5 شاي (500) + هاتف (10$ = 1000) = 1500
    let s2 = call(&m, "sale", json!({"debt": false, "pay_cur": "SYP", "lines": [{"item": a, "qty": "5"}, {"item": b, "qty": "1"}]}));
    assert_eq!((s2["total"]["SYP"].as_i64(), s2["total"]["USD"].as_i64()), (Some(50_000), Some(1_000)));
    assert_eq!(acc(&m, "1101"), [40_000 - 59_400 + 150_000, 0]);
    assert_eq!(acc(&m, "1102"), [0, 0]);
    assert_eq!(acc(&m, "3103"), [-100_000, 1_000]);
    balanced(&m);
    // إرجاع الهاتف نقداً: يُرد بالليرة كما قُبض
    call(&m, "sale_return", json!({"id": s2["id"], "lines": [{"item": b, "idx": 1, "qty": "1"}]}));
    assert_eq!(acc(&m, "3103"), [0, 0]);
    assert_eq!(acc(&m, "1101"), [40_000 - 59_400 + 50_000, 0]);
    balanced(&m);

    // دفع أكبر من المجموع، وخصم أكبر من القيمة: يُرفضان
    assert!(err(&m, "sale", json!({"customer": c, "debt": true, "paid": "600", "lines": [{"item": a, "qty": "5"}]})).contains("المدفوع"));
    assert!(err(&m, "sale", json!({"disc": "600", "lines": [{"item": a, "qty": "5"}]})).contains("الخصم"));

    // المدفوع يزيد عن عملة ويغطي من الأخرى: 500 ليرة + 10$، دُفع 1200 ليرة: يبقى 3$
    let s3 = call(&m, "sale", json!({"customer": c, "debt": true, "paid": "1200", "pay_cur": "SYP", "lines": [{"item": a, "qty": "5"}, {"item": b, "qty": "1"}]}));
    assert_eq!((s3["paid"]["SYP"].as_i64(), s3["paid"]["USD"].as_i64()), (Some(50_000), Some(700)));
    assert_eq!(bal(&m, &c)[1], 300);
    balanced(&m);
}

#[test]
fn account_currency_limit_tiers_packs_and_scan() {
    let m = manager(48710);
    let a = id(&call(&m, "item_save", json!({
        "name": "بسكويت", "cur": "SYP", "price": "10", "price2": "9", "price3": "8", "qty": "240", "cost": "5", "barcode": "111", "code": "00042",
        "pack_unit": "كرتونة", "pack_factor": "24", "pack_barcode": "222", "pack_price": "220", "category": "حلويات", "shelf": "أ3"})));
    // جملة، دينه مثبّت بالدولار، وسقفه 3$
    let c = id(&call(&m, "customer_save", json!({"name": "جملة", "tier": 3, "acc_cur": "USD", "limit": "3", "limit_cur": "USD"})));

    // سعر العبوة للمفرّق 220، وللجملة 24 × 8 = 192
    let t = |args: Value| call(&m, "sale_calc", args)["total"]["SYP"].as_i64().unwrap();
    assert_eq!(t(json!({"lines": [{"item": a, "qty": "1", "pack": true}]})), 22_000);
    assert_eq!(t(json!({"customer": c, "lines": [{"item": a, "qty": "1", "pack": true}]})), 19_200);
    assert_eq!(t(json!({"tier": 2, "lines": [{"item": a, "qty": "2"}]})), 1_800);

    // كرتونة بالدين: تخرج 24 قطعة، والدين 1.92$
    let s = call(&m, "sale", json!({"customer": c, "debt": true, "lines": [{"item": a, "qty": "1", "pack": true}]}));
    assert_eq!(s["lines"][0]["unit"], "كرتونة");
    assert_eq!(qty(&m, &a), 216_000);
    assert_eq!(bal(&m, &c), [0, 192, 0, 0]);
    // الثانية تتجاوز السقف: المدير يُسأل ثم يتابع
    let over = json!({"customer": c, "debt": true, "lines": [{"item": a, "qty": "1", "pack": true}]});
    assert!(err(&m, "sale", over.clone()).starts_with("سقف الدين"));
    let mut forced = over;
    forced["force"] = json!(true);
    call(&m, "sale", forced);
    assert_eq!(bal(&m, &c), [0, 384, 0, 0]);
    // إرجاع نصف كرتونة: ينقص الدين بالدولار كما سُجّل
    call(&m, "sale_return", json!({"id": s["id"], "lines": [{"item": a, "qty": "12"}]}));
    assert_eq!(bal(&m, &c), [0, 288, 0, 0]);
    balanced(&m);

    // القارئ: قطعة، عبوة، ميزان (الرمز 00042، 1.250 كغ)
    assert_eq!(call(&m, "scan", json!({"code": "111"}))["pack"], false);
    assert_eq!(call(&m, "scan", json!({"code": "٢٢٢"}))["pack"], true);
    let w = call(&m, "scan", json!({"code": "2100042012506"}));
    assert_eq!((w["item"]["id"].as_str(), w["qty"].as_str()), (Some(a.as_str()), Some("1.250")));
    assert!(call(&m, "scan", json!({"code": "999"})).is_null());
    assert!(err(&m, "item_save", json!({"name": "آخر", "cur": "SYP", "price": "1", "barcode": "222"})).contains("الباركود"));
    assert!(err(&m, "item_save", json!({"id": a, "cur": "USD"})).contains("عملة"));
    // حفظ حقل واحد لا يمسح غيره
    call(&m, "item_save", json!({"id": a, "price": "11"}));
    let i = get(&m, &a);
    assert_eq!((i["price"].as_i64(), i["shelf"].as_str(), i["price3"].as_i64()), (Some(1_100), Some("أ3"), Some(800)));
    assert_eq!(call(&m, "items", json!({"q": "حلويات بسكو"})).as_array().unwrap().len(), 1);
    assert_eq!(call(&m, "barcode_new", json!({}))["code"].as_str().unwrap().len(), 13);

    // رفع أسعار الفئة 10% مع التكلفة
    call(&m, "price_change", json!({"pct": "10", "category": "حلويات", "cost": true}));
    let i = get(&m, &a);
    assert_eq!((i["price"].as_i64(), i["price3"].as_i64(), i["pack_price"].as_i64(), i["cost"].as_i64()), (Some(1_210), Some(880), Some(24_200), Some(550)));
    balanced(&m);
}

#[test]
fn edit_invoice_keeps_number_and_date() {
    let m = manager(48720);
    let a = item(&m, "سكر", "SYP", "100", "50", "60");
    let c = party(&m, "زبون", "customer");
    let s = call(&m, "sale", json!({"customer": c, "debt": true, "date": day(-3), "lines": [{"item": a, "qty": "10"}], "inst": {"count": "2", "every": "10"}}));
    assert_eq!(s["plans"].as_array().unwrap().len(), 1);
    call(&m, "sale", json!({"debt": false, "lines": [{"item": a, "qty": "1"}]}));
    let s2 = call(&m, "sale", json!({"customer": c, "debt": true, "replaces": s["id"], "lines": [{"item": a, "qty": "4"}]}));
    assert_eq!((s2["no"].as_i64(), s2["at"].as_i64()), (Some(1), s["at"].as_i64()));
    assert_eq!(qty(&m, &a), 45_000);
    assert_eq!(bal(&m, &c), [40_000, 0, 0, 0]);
    assert_eq!(call(&m, "installments", json!({})).as_array().unwrap().len(), 0, "خطة الفاتورة القديمة أُلغيت معها");
    assert_eq!(call(&m, "sale_get", json!({"id": s["id"]}))["voided"], true);
    assert!(err(&m, "sale", json!({"replaces": s["id"], "lines": [{"item": a, "qty": "4"}]})).contains("ملغاة"));
    let next = call(&m, "sale", json!({"debt": false, "lines": [{"item": a, "qty": "1"}]}));
    assert_eq!(next["no"], 3);
    // فاتورة لها مرتجع لا تُعدَّل
    call(&m, "sale_return", json!({"id": s2["id"], "lines": [{"item": a, "qty": "1"}]}));
    assert!(err(&m, "sale", json!({"replaces": s2["id"], "lines": [{"item": a, "qty": "4"}]})).contains("المرتجعات"));

    // تعديل سند: يحل محل القديم بتاريخه
    let p = call(&m, "payment", json!({"customer": c, "cur": "SYP", "amount": "100", "date": day(-2)}));
    call(&m, "payment", json!({"customer": c, "cur": "SYP", "amount": "50", "replaces": p["id"]}));
    assert_eq!(bal(&m, &c), [30_000 - 5_000, 0, 0, 0]);
    let v = call(&m, "vouchers", json!({"from": day(-5)}));
    let live: Vec<&Value> = v.as_array().unwrap().iter().filter(|x| x["voided"] == false && x["kind"] == "payment").collect();
    assert_eq!(live.len(), 1);
    assert_eq!(mohasib_core::backup::date_string(live[0]["at"].as_i64().unwrap()), day(-2));
    balanced(&m);

    // قفل الفترة: لا تسجيل ولا إلغاء قبلها
    call(&m, "settings", json!({"lock": day(-1)}));
    assert!(err(&m, "void", json!({"id": s2["id"]})).contains("المرتجعات"));
    assert!(err(&m, "void", json!({"id": live[0]["id"]})).contains("مقفلة"));
    assert!(err(&m, "sale", json!({"date": day(-1), "lines": [{"item": a, "qty": "1"}]})).contains("مقفلة"));
    assert!(err(&m, "sale", json!({"date": day(1), "lines": [{"item": a, "qty": "1"}]})).contains("المستقبل"));
    call(&m, "sale", json!({"lines": [{"item": a, "qty": "1"}]}));
    call(&m, "settings", json!({"lock": ""}));
    call(&m, "void", json!({"id": live[0]["id"]}));
}

#[test]
fn purchase_landed_cost_return_and_fifo() {
    let m = manager(48730);
    let a = item(&m, "رز", "USD", "2", "0", "0");
    let v = party(&m, "مورد", "vendor");
    // 100 بـ 1$، خصم 10$، نقل 5$، ضريبة 10% من 90 = 9: المجموع 104، والتكلفة 95 (0.95$ للوحدة)
    let p = call(&m, "purchase", json!({"force": true, "vendor": v, "credit": true, "paid": "4", "disc": "10", "ship": "5", "tax_pct": "10", "lines": [{"item": a, "qty": "100", "price": "1"}]}));
    assert_eq!(bal(&m, &v), [0, 0, 0, 10_000]);
    assert_eq!(acc(&m, "1120"), [0, 9_500]);
    assert_eq!(get(&m, &a)["cost_m"], 95_000);
    // إرجاع 10 للمورد: يخصم 9 + 0.9 ضريبة، وحصة النقل خسارة
    call(&m, "purchase_return", json!({"id": p["id"], "lines": [{"item": a, "qty": "10"}]}));
    assert_eq!(bal(&m, &v), [0, 0, 0, 10_000 - 990]);
    assert_eq!(acc(&m, "1120"), [0, 8_550]);
    assert_eq!(acc(&m, "5107"), [0, 50]);
    balanced(&m);

    // شراء ثانٍ بـ 2$ ثم بيع 90: المتوسط والوارد أولاً يختلفان
    call(&m, "purchase", json!({"force": true, "lines": [{"item": a, "qty": "90", "price": "2"}]}));
    call(&m, "sale", json!({"lines": [{"item": a, "qty": "90"}]}));
    let avg = report(&m, "inventory", json!({}))["total"]["USD"].as_i64().unwrap();
    let fifo = report(&m, "inventory", json!({"method": "fifo"}))["total"]["USD"].as_i64().unwrap();
    assert_eq!((avg, fifo), (13_275, 18_000)); // 90 × 1.475، و90 × 2

    // الخصم يوزَّع بلا ضياع قرش: 3 أصناف بخصم 0.10
    let xs: Vec<String> = ["س", "ص", "ع"].iter().map(|n| item(&m, n, "USD", "1", "0", "0")).collect();
    let lines: Vec<Value> = xs.iter().map(|x| json!({"item": x, "qty": "1", "price": "1"})).collect();
    let p = call(&m, "purchase", json!({"force": true, "disc": "0.1", "lines": lines}));
    let nets: i64 = call(&m, "purchase_get", json!({"id": p["id"]}))["lines"].as_array().unwrap().iter().map(|l| l["net"].as_i64().unwrap()).sum();
    assert_eq!(nets, 290);

    // إلغاء شراء بيع منه: يُسأل المدير
    let y = item(&m, "ي", "USD", "1", "0", "0");
    let p = call(&m, "purchase", json!({"force": true, "lines": [{"item": y, "qty": "5", "price": "1"}]}));
    call(&m, "sale", json!({"lines": [{"item": y, "qty": "2"}]}));
    assert!(err(&m, "void", json!({"id": p["id"]})).starts_with("سيصبح المخزون سالباً"));
    call(&m, "void", json!({"id": p["id"], "force": true}));
    assert_eq!(qty(&m, &y), -2_000);
    balanced(&m);

    // مرتجع بلا فاتورة: من زبون، وإلى مورد
    let q0 = qty(&m, &a);
    call(&m, "free_return", json!({"sale": true, "lines": [{"item": a, "qty": "2"}]}));
    assert_eq!(qty(&m, &a), q0 + 2_000);
    let r = call(&m, "free_return", json!({"sale": false, "vendor": v, "credit": true, "lines": [{"item": a, "qty": "2", "price": "1"}]}));
    assert_eq!(bal(&m, &v), [0, 0, 0, 10_000 - 990 - 200]);
    call(&m, "void", json!({"id": r["id"]}));
    assert_eq!(bal(&m, &v), [0, 0, 0, 10_000 - 990]);
    balanced(&m);
}

#[test]
fn quotes_checks_and_shifts() {
    let m = manager(48740);
    let a = item(&m, "دهان", "USD", "10", "20", "6");
    let (c, v) = (party(&m, "زبون", "customer"), party(&m, "مورد", "vendor"));
    // عرض سعر ثم فاتورة منه
    let q = call(&m, "quote_save", json!({"customer": c, "lines": [{"item": a, "qty": "2"}], "disc": "5%", "valid": day(3)}));
    assert_eq!((q["total"]["USD"].as_i64(), q["status"].as_str(), q["no"].as_i64()), (Some(1_900), Some("open"), Some(1)));
    assert_eq!(qty(&m, &a), 20_000);
    let s = call(&m, "sale", json!({"customer": c, "debt": true, "quote": q["id"], "disc": "5%", "lines": [{"item": a, "qty": "2"}]}));
    assert_eq!(call(&m, "quotes", json!({}))[0]["status"], "done");
    assert!(err(&m, "quote_cancel", json!({"id": q["id"]})).contains("تحوّل"));
    call(&m, "void", json!({"id": s["id"]}));
    assert_eq!(call(&m, "quotes", json!({}))[0]["status"], "open");
    call(&m, "quote_cancel", json!({"id": q["id"]}));
    let o = call(&m, "quote_save", json!({"order": true, "vendor": v, "lines": [{"item": a, "qty": "2", "price": "5"}]}));
    assert_eq!((o["total"]["USD"].as_i64(), o["is_order"].as_bool(), o["no"].as_i64()), (Some(1_000), Some(true), Some(1)));

    // شيك وارد 100$: ينقص دين الزبون، ثم يُجيَّر للمورد، ثم يرتد
    call(&m, "debt", json!({"customer": c, "cur": "USD", "amount": "100"}));
    call(&m, "vendor_debt", json!({"customer": v, "cur": "USD", "amount": "150"}));
    call(&m, "check_add", json!({"incoming": true, "party": c, "cur": "USD", "amount": "100", "no": "778", "bank": "بيمو", "due": day(2)}));
    let k = call(&m, "checks", json!({"status": "pending"}))[0].clone();
    assert_eq!(bal(&m, &c)[1], 0);
    assert_eq!(acc(&m, "1190"), [0, 10_000]);
    assert_eq!(call(&m, "alerts", json!({}))["checks"].as_array().unwrap().len(), 1);
    assert!(err(&m, "check_act", json!({"id": k["id"], "act": "endorse"})).contains("المورد"));
    call(&m, "check_act", json!({"force": true, "id": k["id"], "act": "endorse", "party": v}));
    assert_eq!(bal(&m, &v)[3], 5_000);
    assert!(err(&m, "void", json!({"id": k["op"]})).contains("الشيك"));
    let b = call(&m, "check_act", json!({"force": true, "id": k["id"], "act": "bounce"}));
    assert_eq!((bal(&m, &c)[1], bal(&m, &v)[3], acc(&m, "1190")[1]), (10_000, 15_000, 0));
    // تراجع عن الارتداد ثم عن التجيير ثم حُصّل
    call(&m, "void", json!({"id": b["id"]}));
    let k2 = call(&m, "checks", json!({}))[0].clone();
    assert_eq!((k2["status"].as_str(), k2["to_party"].as_str()), (Some("endorsed"), Some(v.as_str())));
    assert_eq!(bal(&m, &v)[3], 5_000);
    balanced(&m);

    // صادر: يُسدَّد للمورد ثم يُصرف من البنك
    call(&m, "check_add", json!({"incoming": false, "party": v, "cur": "USD", "amount": "50", "no": "12", "due": day(0)}));
    let k = call(&m, "checks", json!({"status": "pending"}))[0].clone();
    assert_eq!(bal(&m, &v)[3], 0);
    let x = call(&m, "check_act", json!({"force": true, "id": k["id"], "act": "collect", "cash": "1103"}));
    assert_eq!((acc(&m, "2190")[1], acc(&m, "1103")[1]), (0, -5_000));
    call(&m, "void", json!({"id": x["id"]}));
    assert_eq!(call(&m, "checks", json!({"status": "pending"})).as_array().unwrap().len(), 1);
    balanced(&m);

    // وردية: 100 في الدرج، بيع نقدي 10$ ومصروف 3$ ودفعة إلى البنك لا تُحسب
    let sh = call(&m, "shift_open", json!({"open": {"SYP": "100", "USD": "5"}}));
    assert!(err(&m, "shift_open", json!({})).contains("مفتوحة"));
    call(&m, "sale", json!({"lines": [{"item": a, "qty": "1"}]}));
    call(&m, "expense", json!({"force": true, "account": "5103", "cur": "USD", "amount": "3"}));
    call(&m, "payment", json!({"customer": c, "cur": "USD", "amount": "9", "cash": "1103"}));
    let open = call(&m, "shifts", json!({"open": true}))[0].clone();
    assert_eq!((open["exp"]["SYP"].as_i64(), open["exp"]["USD"].as_i64()), (Some(10_000), Some(500 + 1_000 - 300)));
    let z = call(&m, "shift_close", json!({"id": sh["id"], "counted": {"SYP": "100", "USD": "11"}}));
    assert_eq!((cur2(&z["diff"]), z["sales"]["count"].as_i64()), ([0, -100], Some(1)));
    assert!(err(&m, "shift_close", json!({"id": sh["id"]})).contains("مغلقة"));
}

#[test]
fn stock_movements_and_manufacturing() {
    let m = manager(48750);
    let flour = item(&m, "طحين", "SYP", "10", "100", "8");
    let oil = item(&m, "زيت", "USD", "3", "10", "2");
    let cake = item(&m, "كيك", "SYP", "200", "0", "0");
    let w2 = id(&call(&m, "warehouse_save", json!({"name": "فرعي", "branch": "حلب"})));
    // مناقلة عدة أصناف وإلغاؤها
    assert!(err(&m, "stock_move", json!({"from": "main", "to": w2, "lines": [{"item": oil, "qty": "11"}]})).contains("زيت"));
    let t = call(&m, "stock_move", json!({"from": "main", "to": w2, "lines": [{"item": flour, "qty": "30"}, {"item": oil, "qty": "2"}], "note": "نقل"}));
    assert_eq!(call(&m, "transfers", json!({}))[0]["lines"].as_array().unwrap().len(), 2);
    let w = call(&m, "warehouses", json!({}));
    assert_eq!((w[1]["branch"].as_str(), w[1]["items"].as_i64(), w[1]["costs"]["SYP"].as_i64()), (Some("حلب"), Some(2), Some(24_000)));
    assert!(err(&m, "warehouse_delete", json!({"id": w2})).contains("كميات"));
    call(&m, "void", json!({"id": t["id"]}));
    call(&m, "warehouse_delete", json!({"id": w2}));
    assert_eq!(call(&m, "warehouses", json!({})).as_array().unwrap().len(), 1);

    // وصفة: 10 كيك من 5 طحين (40 ل.س) ولتر زيت (2$ = 200 ل.س): الكيكة 24
    let r = id(&call(&m, "recipe_save", json!({"item": cake, "qty": "10", "lines": [{"item": flour, "qty": "5"}, {"item": oil, "qty": "1"}]})));
    assert_eq!(call(&m, "recipes", json!({}))[0]["cost"], 2_400);
    let p = call(&m, "assemble", json!({"recipe": r, "qty": "20"}));
    assert_eq!((qty(&m, &cake), qty(&m, &flour), qty(&m, &oil), get(&m, &cake)["cost"].as_i64()), (20_000, 90_000, 8_000, Some(2_400)));
    balanced(&m);
    assert!(err(&m, "assemble", json!({"recipe": r, "qty": "200"})).contains("لا تكفي"));
    // تفكيك 10: تعود المكوّنات
    call(&m, "assemble", json!({"recipe": r, "qty": "10", "reverse": true}));
    assert_eq!((qty(&m, &cake), qty(&m, &flour), qty(&m, &oil)), (10_000, 95_000, 9_000));
    assert_eq!(get(&m, &flour)["cost"], 800);
    assert!(err(&m, "void", json!({"id": p["id"]})).starts_with("سيصبح المخزون"));
    assert_eq!(call(&m, "productions", json!({})).as_array().unwrap().len(), 2);
    balanced(&m);

    // جرد المستودع: نقص طحين 5 (40 ل.س) وزيادة زيت 1 (2$)
    let j = call(&m, "stocktake", json!({"lines": [{"item": flour, "qty": "90"}, {"item": oil, "qty": "10"}], "note": "جرد شهري"}));
    assert_eq!(acc(&m, "5107"), [4_000, -200]);
    let card = call(&m, "item_card", json!({"id": flour}));
    assert_eq!((card["balance"].as_i64(), card["rows"].as_array().unwrap().last().unwrap()["kind"].as_str()), (Some(90_000), Some("stock_adjust")));
    call(&m, "void", json!({"id": j["id"]}));
    assert_eq!((acc(&m, "5107"), qty(&m, &flour)), ([0, 0], 95_000));

    // إتلاف منتهي الصلاحية
    call(&m, "item_save", json!({"id": oil, "expiry": day(5)}));
    assert_eq!(call(&m, "alerts", json!({}))["expiring"].as_array().unwrap().len(), 1);
    call(&m, "write_off", json!({"item": oil}));
    assert_eq!((qty(&m, &oil), acc(&m, "5107")), (0, [0, 1_800]));
    assert_eq!(call(&m, "alerts", json!({}))["expiring"].as_array().unwrap().len(), 0);
    balanced(&m);
}

#[test]
fn installments_on_invoices_and_direct_payments() {
    let m = manager(48760);
    let a = item(&m, "غسالة", "USD", "100", "5", "70");
    let c = party(&m, "زبون", "customer");
    let s = call(&m, "sale", json!({"customer": c, "debt": true, "paid": "10", "lines": [{"item": a, "qty": "1"}], "inst": {"count": "4", "every": "7"}, "date": day(-10)}));
    let plan = call(&m, "installments", json!({}))[0].clone();
    assert_eq!((plan["total"].as_i64(), plan["count"].as_i64(), plan["doc"].as_str()), (Some(9_000), Some(4), s["id"].as_str()));
    let st = |i: usize| call(&m, "installments", json!({}))[0]["schedule"][i].clone();
    assert_eq!((st(0)["status"].as_str(), st(0)["amount"].as_i64(), st(1)["status"].as_str()), (Some("late"), Some(2_250), Some("due")));
    // دفع القسط الثالث بعينه بالليرة (10$ = 1000 ل.س) ثم دفعة عامة 5$ تذهب للأقدم
    let p = call(&m, "installment_pay", json!({"force": true, "plan": plan["id"], "n": 3, "cur": "SYP", "amount": "1000"}));
    assert_eq!((st(2)["paid"].as_i64(), st(0)["paid"].as_i64(), bal(&m, &c)[1]), (Some(1_000), Some(0), 8_000));
    call(&m, "payment", json!({"customer": c, "cur": "USD", "amount": "5"}));
    assert_eq!((st(0)["paid"].as_i64(), st(2)["paid"].as_i64()), (Some(500), Some(1_000)));
    call(&m, "installment_edit", json!({"plan": plan["id"], "n": 1, "due": day(20), "note": "بعد الراتب"}));
    assert_eq!((st(0)["status"].as_str(), st(0)["note"].as_str()), (Some("partial"), Some("بعد الراتب")));
    assert!(err(&m, "installment_cancel", json!({"id": plan["id"]})).contains("دُفع"));
    call(&m, "void", json!({"id": p["id"]}));
    assert_eq!(st(2)["paid"], 0);
    call(&m, "installment_cancel", json!({"id": plan["id"]}));
    balanced(&m);

    // أقساط لمورد
    let v = party(&m, "مورد", "vendor");
    call(&m, "purchase", json!({"force": true, "vendor": v, "credit": true, "lines": [{"item": a, "qty": "1", "price": "60"}], "inst": {"count": "3", "first_due": day(2)}}));
    let plan = call(&m, "installments", json!({}))[0].clone();
    assert_eq!((plan["payable"].as_bool(), plan["total"].as_i64()), (Some(true), Some(6_000)));
    call(&m, "installment_pay", json!({"force": true, "plan": plan["id"], "n": 1, "cur": "USD", "amount": "20"}));
    assert_eq!((bal(&m, &v)[3], call(&m, "installments", json!({}))[0]["schedule"][0]["status"].as_str()), (4_000, Some("paid")));
    balanced(&m);
}

#[test]
fn pins_permissions_and_what_staff_sees() {
    let m = manager(48770);
    let a = item(&m, "عصير", "SYP", "100", "50", "60");
    let c = party(&m, "زبون", "customer");
    let ali = id(&call(&m, "staff_save", json!({"name": "علي", "pin": "1111", "perms": ["return", "discount", "delete", "nonsense"], "commission": "5"})));
    let boss = id(&call(&m, "staff_save", json!({"name": "سامر", "pin": "2222", "manager": true})));
    let e = employee(&m, "جهاز الصندوق");

    // بلا دخول: بيع وقبض فقط، بلا خصم، ولا تظهر التكلفة
    assert!(get(&e, &a).get("cost").is_none() && get(&e, &a).get("cost_m").is_none());
    assert!(get(&m, &a).get("cost").is_some());
    assert!(err(&e, "sale", json!({"disc": "5", "lines": [{"item": a, "qty": "1"}]})).contains("الخصم"));
    let s0 = call(&e, "sale", json!({"lines": [{"item": a, "qty": "2"}]}));
    assert!(err(&e, "sale_return", json!({"id": s0["id"], "lines": [{"item": a, "qty": "1"}]})).contains("صلاحية"));
    assert!(err(&e, "sale", json!({"date": day(-1), "lines": [{"item": a, "qty": "1"}]})).contains("المدير"));

    // دخول علي: رمز خاطئ ثم صحيح، ويبقى داخلاً
    assert!(err(&e, "login", json!({"staff": ali, "pin": "9999"})).contains("غير صحيح"));
    let st = call(&e, "login", json!({"staff": ali, "pin": "١١١١"}));
    assert_eq!((st["user"]["name"].as_str(), st["user"]["perms"].as_array().unwrap().len()), (Some("علي"), 3));
    let s1 = call(&e, "sale", json!({"disc": "10", "lines": [{"item": a, "qty": "3"}]}));
    assert_eq!((s1["total"]["SYP"].as_i64(), s1["by"].as_str(), s1["lines"][0].get("cv")), (Some(29_000), Some("علي"), None));
    call(&e, "sale_return", json!({"id": s1["id"], "lines": [{"item": a, "qty": "1"}]}));
    call(&e, "void", json!({"id": s0["id"]}));
    assert!(err(&e, "expense", json!({"account": "5103", "cur": "SYP", "amount": "1"})).contains("صلاحية"));
    assert!(err(&e, "price_change", json!({"pct": "5"})).contains("المدير"));
    call(&e, "sync", json!({}));
    assert_eq!(call(&m, "sale_get", json!({"id": s0["id"]}))["voided"], true);
    assert_eq!(qty(&m, &a), 48_000);
    assert_eq!(call(&e, "status", json!({}))["rejected"], json!([]));
    balanced(&m);

    // عمولة علي: (290 − 96.67) × 5%
    let r = report(&m, "reps", json!({}));
    let r = r.as_array().unwrap().iter().find(|x| x["id"] == ali.as_str()).unwrap().clone();
    assert_eq!((r["total"]["SYP"].as_i64(), r["commission"]["SYP"].as_i64()), (Some(19_333), Some(967)));
    let d = call(&e, "dashboard", json!({}));
    assert_eq!((d["today"]["count"].as_i64(), d["rep"]["commission"]["SYP"].as_i64()), (Some(1), Some(967)));

    // سُحبت صلاحية الإرجاع قبل أن تصل عمليته: يرفضها المدير ويُخبَر الموظف
    let s2 = call(&e, "sale", json!({"lines": [{"item": a, "qty": "2"}]}));
    call(&m, "staff_save", json!({"id": ali, "perms": []}));
    call(&e, "sale_return", json!({"id": s2["id"], "lines": [{"item": a, "qty": "2"}]}));
    call(&e, "sync", json!({}));
    assert_eq!(call(&e, "status", json!({}))["rejected"], json!(["مرتجع مبيعات"]));
    call(&e, "rejected_clear", json!({}));
    assert_eq!((qty(&m, &a), qty(&e, &a)), (46_000, 46_000));
    assert!(err(&e, "sale_return", json!({"id": s2["id"], "lines": [{"item": a, "qty": "1"}]})).contains("صلاحية"));

    // ما يراه الموظفون: بلا ديون، ثم المستودع فقط
    call(&m, "debt", json!({"customer": c, "cur": "SYP", "amount": "500"}));
    call(&m, "settings", json!({"staff_view": "nodebt"}));
    call(&e, "sync", json!({}));
    assert_eq!(call(&e, "customers", json!({}))["list"][0]["total"], json!({}));
    assert!(err(&e, "customer", json!({"id": c})).contains("صلاحية"));
    call(&m, "settings", json!({"staff_view": "stock"}));
    call(&e, "sync", json!({}));
    assert!(err(&e, "sale", json!({"lines": [{"item": a, "qty": "1"}]})).contains("الأصناف"));
    assert_eq!(call(&e, "items", json!({})).as_array().unwrap().len(), 1);
    // مدير على جهاز موظف يرى كل شيء
    call(&e, "login", json!({"staff": boss, "pin": "2222"}));
    assert_eq!(call(&e, "customers", json!({}))["list"][0]["total"]["SYP"], 50_000);
    call(&e, "logout", json!({}));

    // جهاز المدير مقفل برمز: لا أوامر حتى الدخول، والموظف يدخل بصلاحياته
    call(&m, "settings", json!({"owner_pin": "4321", "staff_view": ""}));
    call(&m, "logout", json!({}));
    let s = call(&m, "status", json!({}));
    assert_eq!((s["locked"].as_bool(), s.get("rate")), (Some(true), None));
    assert!(err(&m, "items", json!({})).contains("رمز الدخول"));
    assert!(err(&m, "backup_import", json!({"data": ""})).contains("رمز الدخول"));
    assert_eq!(call(&m, "users", json!({})).as_array().unwrap().len(), 2);
    call(&m, "login", json!({"staff": ali, "pin": "1111"}));
    assert!(err(&m, "report", json!({"name": "income"})).contains("المدير"));
    assert!(err(&m, "backup_export", json!({})).contains("المدير"));
    call(&m, "sale", json!({"lines": [{"item": a, "qty": "1"}]}));
    call(&m, "logout", json!({}));
    call(&m, "login", json!({"pin": "4321"}));
    assert_eq!(call(&m, "review_queue", json!({}))[0]["by"], "علي", "عمل الموظف على جهاز المدير يظهر للمراجعة");
    for _ in 0..5 {
        err(&m, "login", json!({"pin": "0000"}));
    }
    assert!(err(&m, "login", json!({"pin": "4321"})).contains("انتظر"));
}

#[test]
fn import_currencies_accounts_and_lists() {
    let m = manager(48780);
    let r = call(&m, "items_import", json!({"rows": [
        {"name": "قلم", "code": "P1", "price": "5", "cost": "3", "qty": "100", "category": "قرطاسية"},
        {"name": "دفتر", "code": "P2", "price": "خطأ"},
        {"name": "ممحاة", "cur": "USD", "price": "0.5", "barcode": "555"}]}));
    assert_eq!((r["added"].as_i64(), r["errors"][0]["row"].as_i64()), (Some(2), Some(2)));
    let rows = json!([{"name": "قلم أزرق", "code": "P1", "price": "6", "qty": "1"}]);
    assert_eq!(call(&m, "items_import", json!({"rows": rows}))["skipped"], 1);
    assert_eq!(call(&m, "items_import", json!({"rows": rows, "update": true}))["updated"], 1);
    let pen = call(&m, "scan", json!({"code": "P1"}))["item"].clone();
    assert_eq!((pen["name"].as_str(), pen["price"].as_i64(), pen["qty"].as_i64(), pen["category"].as_str()), (Some("قلم أزرق"), Some(600), Some(100_000), Some("قرطاسية")));

    // عملة إضافية: 88 يورو والدولار 0.8 يورو = 110 دولار
    call(&m, "currency_save", json!({"code": "eur", "name": "يورو", "symbol": "€", "per": "0.8"}));
    let c = id(&call(&m, "customer_save", json!({"name": "زبون", "open": {"USD": "200"}, "limit": "50", "limit_cur": "USD"})));
    let p = call(&m, "payment", json!({"customer": c, "cur": "EUR", "amount": "88", "for_cur": "USD"}));
    assert_eq!(bal(&m, &c), [0, 9_000, 0, 0]);
    // دخلت صندوق اليورو باليورو نفسه
    assert_eq!(acc_all(&m, "cash-EUR"), json!({"EUR": 8_800}));
    assert_eq!(call(&m, "voucher_get", json!({"id": p["id"]}))["total"], json!({"EUR": 8_800}));
    assert_eq!(call(&m, "alerts", json!({}))["limits"][0]["balance"], 9_000);
    // قبض بالليرة يسدّد ديناً بالدولار، ورد مبلغ
    call(&m, "payment", json!({"customer": c, "cur": "SYP", "amount": "4000", "for_cur": "USD"}));
    call(&m, "payment", json!({"force": true, "customer": c, "cur": "USD", "amount": "10", "back": true}));
    assert_eq!(bal(&m, &c), [0, 6_000, 0, 0]);
    balanced(&m);

    // حسابات: رمز تلقائي لا يصطدم بحسابات البرنامج، ورصيد افتتاحي، وحذف
    let b = id(&call(&m, "account_save", json!({"name": "بنك بيمو", "kind": "asset", "is_box": true, "bank": true, "open": {"USD": "500"}})));
    assert_eq!((b.as_str(), acc(&m, &b)), ("1104", [0, 50_000]));
    assert_eq!(id(&call(&m, "account_save", json!({"name": "عمولات", "kind": "income"}))), "4104");
    let x = id(&call(&m, "account_save", json!({"name": "ضيافة", "kind": "expense", "code": "5120"})));
    assert!(err(&m, "account_save", json!({"name": "مكرر", "kind": "expense", "code": "5120"})).contains("مستخدم"));
    call(&m, "account_delete", json!({"id": x}));
    assert!(err(&m, "account_delete", json!({"id": b})).contains("حركات"));
    assert!(err(&m, "account_delete", json!({"id": "1101"})).contains("أساسي"));

    // سجل الفواتير وملخصه، والبحث
    let s = call(&m, "sale", json!({"customer": c, "debt": true, "paid": "100", "force": true, "lines": [{"item": pen["id"], "qty": "50"}]}));
    call(&m, "sale", json!({"lines": [{"item": pen["id"], "qty": "10"}]}));
    call(&m, "sale_return", json!({"id": s["id"], "lines": [{"item": pen["id"], "qty": "10"}]}));
    let l = call(&m, "invoices", json!({}));
    assert_eq!((l["total"].as_i64(), l["summary"]["sales"]["SYP"].as_i64(), l["summary"]["profits"]["SYP"].as_i64()), (Some(3), Some(30_000), Some(15_000)));
    assert_eq!(l["summary"]["credit"]["SYP"], 20_000);
    assert_eq!(call(&m, "invoices", json!({"kind": "sale", "q": "زبون"}))["total"], 1);
    assert_eq!(call(&m, "invoices", json!({"to": day(-1)}))["total"], 0);
    assert_eq!(call(&m, "audit", json!({"q": "مرتجع"})).as_array().unwrap().len(), 1);
    let d = call(&m, "dashboard", json!({}));
    assert_eq!((d["period"]["sales"]["SYP"].as_i64(), d["chart"][13]["total"]["SYP"].as_i64(), d["top_items"][0]["revenue"].as_i64()), (Some(30_000), Some(30_000), Some(30_000)));
    let dd = report(&m, "daily", json!({}));
    assert_eq!(dd["rows"].as_array().unwrap().iter().filter(|r| r["kind"] == "sale").count(), 2);

    // المتأخرون: دين قديم
    let old = party(&m, "متأخر", "customer");
    call(&m, "debt", json!({"customer": old, "cur": "SYP", "amount": "70", "date": day(-45)}));
    let o = report(&m, "overdue", json!({"days": "30"}));
    assert_eq!((o.as_array().unwrap().len(), o[0]["total"]["SYP"].as_i64(), o[0]["days"].as_i64()), (1, Some(7_000), Some(45)));
    let stm = call(&m, "customer", json!({"id": old, "from": day(-10)}));
    assert_eq!((stm["open"]["SYP"].as_i64(), stm["entries"].as_array().unwrap().len()), (Some(7_000), 0));
    balanced(&m);
}

/// فواتير وديون وصناديق بأي عملة: لا يُفقد قرش، والميزان متوازن لكل عملة
#[test]
fn any_currency_everywhere() {
    let m = manager(48790);
    let list = call(&m, "currencies", json!({}));
    assert!(list["all"].as_array().unwrap().len() > 150);
    assert!(err(&m, "customer_save", json!({"name": "x", "acc_cur": "TRY"})).contains("أضف هذه العملة"));
    call(&m, "currency_save", json!({"code": "TRY", "per": "40"}));
    call(&m, "currency_save", json!({"code": "EUR", "per": "0.8"}));
    assert!(err(&m, "currency_save", json!({"code": "GBP", "auto": true})).contains("سعر"));

    // صنف بالدولار وآخر بالليرة (100 ليرة للدولار)، والفاتورة كلها بالتركي: 10$ + 100 ل.س = 400 + 40 = 440، خصم 10% = 396
    let phone = item(&m, "هاتف", "USD", "10", "5", "7");
    let tea = item(&m, "شاي", "SYP", "100", "50", "60");
    let ali = party(&m, "علي", "customer");
    let args = json!({"customer": ali, "debt": true, "cur": "TRY", "disc": "10%", "paid": "96", "lines": [{"item": phone, "qty": "1"}, {"item": tea, "qty": "1"}]});
    let calc = call(&m, "sale_calc", args.clone());
    assert_eq!((calc["bill"]["sub"].as_i64(), calc["bill"]["disc"].as_i64(), calc["bill"]["total"].as_i64()), (Some(44_000), Some(4_400), Some(39_600)));
    assert_eq!(calc["credit"], json!({"TRY": 30_000}));
    let s = call(&m, "sale", args);
    assert_eq!(call(&m, "customer", json!({"id": ali}))["total"], json!({"TRY": 30_000}));
    assert_eq!(acc_all(&m, "cash-TRY"), json!({"TRY": 9_600}));
    balanced(&m);
    // الدين يُسدَّد بالدولار، والقبض في صندوقه
    call(&m, "payment", json!({"customer": ali, "cur": "USD", "amount": "5", "for_cur": "TRY"}));
    assert_eq!(call(&m, "customer", json!({"id": ali}))["total"], json!({"TRY": 10_000}));
    balanced(&m);
    // سعر مكتوب بعملة الفاتورة يبقى كما كُتب بالضبط
    let odd = call(&m, "sale", json!({"cur": "TRY", "pay_cur": "TRY", "lines": [{"item": phone, "qty": "3", "price": "333.33"}]}));
    assert_eq!((odd["terms"]["bill"]["total"].as_i64(), odd["terms"]["bill"]["cur"].as_str()), (Some(99_999), Some("TRY")));
    assert_eq!(acc_all(&m, "cash-TRY"), json!({"TRY": 9_600 + 99_999}));
    balanced(&m);
    // مرتجع الفاتورة كلها يعيد الذمة إلى ما كانت
    call(&m, "sale_return", json!({"id": s["id"], "lines": [{"item": phone, "idx": 0, "qty": "1"}, {"item": tea, "idx": 1, "qty": "1"}]}));
    assert_eq!(call(&m, "customer", json!({"id": ali}))["total"], json!({"TRY": 10_000 - 39_600}));
    balanced(&m);

    // صندوق بعملة واحدة: لا يقبل غيرها، يُضاف إليه ويُسحب منه، ولا يُحذف وفيه رصيد إلا بنقله
    let safe = id(&call(&m, "account_save", json!({"name": "خزنة اليورو", "kind": "asset", "is_box": true, "cur": "EUR", "open": {"EUR": "50"}})));
    call(&m, "box_add", json!({"box": safe, "cur": "EUR", "amount": "25"}));
    call(&m, "box_take", json!({"box": safe, "cur": "EUR", "amount": "15"}));
    assert_eq!(acc_all(&m, &safe), json!({"EUR": 6_000}));
    assert!(err(&m, "box_add", json!({"box": safe, "cur": "USD", "amount": "1"})).contains("بعملة"));
    assert_eq!(report(&m, "income", json!({}))["income_total"]["EUR"], Value::Null); // إضافة الرصيد ليست ربحاً
    assert!(err(&m, "box_close", json!({"id": safe})).contains("رصيد"));
    let other = id(&call(&m, "account_save", json!({"name": "خزنة ثانية", "kind": "asset", "is_box": true})));
    call(&m, "box_close", json!({"id": safe, "to": other}));
    assert_eq!(acc_all(&m, &other), json!({"EUR": 6_000}));
    assert!(call(&m, "boxes", json!({})).as_array().unwrap().iter().all(|b| b["id"] != safe.as_str()));
    call(&m, "box_close", json!({"id": other, "to": "3101"}));
    balanced(&m);

    // ما هو مستعمل لا يُحذف، وإعادة البناء من السجل تعطي الأرصدة نفسها
    assert!(err(&m, "currency_delete", json!({"code": "TRY"})).contains("مستعملة"));
    call(&m, "currency_save", json!({"code": "GBP", "per": "0.75"}));
    call(&m, "currency_delete", json!({"code": "GBP"}));
    let before = report(&m, "trial", json!({}));
    m.store.lock().unwrap().rebuild().unwrap();
    assert_eq!(report(&m, "trial", json!({})), before);
}

/// كل دين إما يتغير مع سعر الدولار (يُسجَّل به) أو يبقى ثابتاً بسعر يوم التسجيل (يُسجَّل بعملة المحل)
#[test]
fn debts_follow_the_dollar_or_stay_fixed() {
    let m = manager(48860);
    let new = |name: &str, cur: &str, more: Value| {
        let mut a = json!({"name": name, "acc_cur": cur});
        more.as_object().unwrap().iter().for_each(|(k, v)| a[k] = v.clone());
        id(&call(&m, "customer_save", a))
    };
    // الدولار 100: رصيد سابق ودين مكتوبان بالليرة لحساب مربوط يصيران 10$ + 5$، والمكتوب بالدولار لحساب ثابت يصير ليرة
    let follow = new("مربوط", "USD", json!({"open": {"SYP": "1000"}}));
    let fixed = new("ثابت", "SYP", json!({}));
    let plain = new("بلا ربط", "", json!({}));
    let debt = |c: &str, cur: &str, amount: &str, link: &str| id(&call(&m, "debt", json!({"customer": c, "cur": cur, "amount": amount, "credit_cur": link, "note": "بضاعة"})));
    let d = debt(&follow, "SYP", "500", "");
    debt(&fixed, "USD", "10", "");
    debt(&plain, "SYP", "1000", "");
    assert_eq!(bal(&m, &follow), [0, 1_500, 0, 0]);
    assert_eq!(bal(&m, &fixed), [100_000, 0, 0, 0]);
    assert_eq!(bal(&m, &plain), [100_000, 0, 0, 0]);
    // المبلغ كما كُتب يبقى في البيان
    let memo = call(&m, "voucher_get", json!({"id": d}))["memo"].as_str().unwrap().to_string();
    assert!(memo.contains("بضاعة") && memo.contains("500 ل.س"), "{memo}");

    // الدولار 125: المربوط يدفع 1875 ليرة عن 15$ دون أن يُختار الدين، والثابت ما زال 1000 ليرة
    call(&m, "settings", json!({"rate": "125"}));
    call(&m, "payment", json!({"customer": follow, "cur": "SYP", "amount": "1875"}));
    call(&m, "payment", json!({"customer": fixed, "cur": "USD", "amount": "8"}));
    call(&m, "payment", json!({"customer": plain, "cur": "SYP", "amount": "400"}));
    assert_eq!((bal(&m, &follow), bal(&m, &fixed), bal(&m, &plain)), ([0; 4], [0; 4], [60_000, 0, 0, 0]));
    // ورد مبلغ إليه يعود ديناً بعملة حسابه. و«-»: العملة نفسها مهما كان الربط
    call(&m, "payment", json!({"force": true, "customer": follow, "cur": "SYP", "amount": "125", "back": true}));
    assert_eq!(bal(&m, &follow), [0, 100, 0, 0]);
    debt(&follow, "SYP", "300", "-");
    assert_eq!(bal(&m, &follow), [30_000, 100, 0, 0]);
    // عليه دين بعملة الدفع: يُسدَّد هو أولاً
    call(&m, "payment", json!({"customer": follow, "cur": "SYP", "amount": "300"}));
    assert_eq!(bal(&m, &follow), [0, 100, 0, 0]);
    // دين واحد مربوط على حساب بلا ربط
    debt(&plain, "SYP", "250", "USD");
    assert_eq!(bal(&m, &plain), [60_000, 200, 0, 0]);

    // تغيير الربط: الجديد وحده، أو مع الرصيد الحالي بسعر اليوم. وبقية البيانات تبقى
    call(&m, "customer_save", json!({"id": plain, "acc_cur": "SYP"}));
    assert_eq!(bal(&m, &plain), [60_000, 200, 0, 0]);
    call(&m, "customer_save", json!({"id": plain, "acc_cur": "USD", "acc_conv": true}));
    assert_eq!(bal(&m, &plain), [0, 680, 0, 0]);
    let c = call(&m, "customer", json!({"id": plain}));
    assert_eq!((c["name"].as_str(), c["acc_cur"].as_str()), (Some("بلا ربط"), Some("USD")));
    let link = c["entries"].as_array().unwrap().iter().find(|e| e["kind"] == "journal").unwrap()["ref"].clone();
    call(&m, "void", json!({"id": link}));
    assert_eq!(bal(&m, &plain), [60_000, 200, 0, 0]);

    // المورد كذلك: علينا 625 ليرة = 5$، ثم 750 ليرة بسعر 150
    let v = id(&call(&m, "customer_save", json!({"name": "مورد", "kind": "vendor", "open": {"SYP": "625"}})));
    call(&m, "customer_save", json!({"id": v, "acc_cur": "USD", "acc_conv": true}));
    assert_eq!(bal(&m, &v), [0, 0, 0, 500]);
    call(&m, "settings", json!({"rate": "150"}));
    call(&m, "vendor_payment", json!({"force": true, "customer": v, "cur": "SYP", "amount": "750"}));
    assert_eq!(bal(&m, &v), [0; 4]);

    // أقساط مفتوحة بالليرة: لا يُحوَّل رصيدها من تحتها، والحفظ كله يُلغى
    call(&m, "installment_plan", json!({"customer": plain, "cur": "SYP", "total": "600", "count": "3"}));
    assert!(err(&m, "customer_save", json!({"id": plain, "acc_cur": "USD", "name": "تبدّل", "acc_conv": true})).contains("أقساط"));
    assert_eq!(call(&m, "customer", json!({"id": plain}))["name"], "بلا ربط");
    balanced(&m);
}

/// قيمة الصندوق بالعملات الأخرى: بسعر اليوم، أو ثابتة بسعر يوم دخل كل مبلغ
#[test]
fn box_value_follows_the_dollar_or_stays_fixed() {
    let m = manager(48870);
    let wait = || std::thread::sleep(std::time::Duration::from_millis(5));
    let safe = id(&call(&m, "account_save", json!({"name": "خزنة", "kind": "asset", "is_box": true, "fixed": true})));
    let boxed = |id: &str| call(&m, "boxes", json!({})).as_array().unwrap().iter().find(|b| b["id"] == id).unwrap().clone();
    let held = || { let b = boxed(&safe); (cur2(&b["total"]), cur2(&b["held"])) };
    let put = |cmd: &str, cur: &str, amount: &str| { wait(); call(&m, cmd, json!({"box": safe, "cur": cur, "amount": amount})); wait() };
    put("box_add", "SYP", "1000"); // 10$ بسعر 100
    call(&m, "settings", json!({"rate": "125"}));
    assert_eq!(held(), ([100_000, 0], [100_000, 1_000]));
    put("box_add", "SYP", "1000"); // 8$ بسعر 125
    assert_eq!(held(), ([200_000, 0], [200_000, 1_800]));
    // ما بقي هو آخر ما دخل: 1000 بسعر 125 و500 بسعر 100
    put("box_take", "SYP", "500");
    assert_eq!(held(), ([150_000, 0], [150_000, 1_300]));
    // والدولار بسعر يومه بالليرة
    put("box_add", "USD", "4");
    call(&m, "settings", json!({"rate": "200"}));
    assert_eq!(held(), ([150_000, 400], [200_000, 1_700]));
    // تعديل الاسم وحده لا يغيّر الاختيار، والرجوع إلى سعر اليوم يحذف القيمة الثابتة
    let save = |more: Value| { let mut a = json!({"id": safe, "name": "الخزنة", "kind": "asset", "is_box": true}); more.as_object().unwrap().iter().for_each(|(k, v)| a[k] = v.clone()); call(&m, "account_save", a); };
    save(json!({}));
    assert_eq!(held().1, [200_000, 1_700]);
    m.store.lock().unwrap().rebuild().unwrap();
    assert_eq!(held().1, [200_000, 1_700]);
    // الموظف لا يرى الرصيد ولا قيمته
    let e = employee(&m, "سامر");
    call(&e, "sync", json!({}));
    let b = call(&e, "boxes", json!({})).as_array().unwrap().iter().find(|b| b["id"] == safe).unwrap().clone();
    assert_eq!((&b["fixed"], &b["total"], &b["held"]), (&json!(true), &json!({}), &Value::Null));
    save(json!({"fixed": false}));
    assert_eq!((boxed(&safe)["held"].clone(), boxed(&safe)["fixed"].clone()), (Value::Null, json!(false)));
    // صناديق البرنامج نفسها تقبل الاختيار
    let syp = call(&m, "boxes", json!({}))[0].clone();
    call(&m, "account_save", json!({"id": syp["id"], "name": syp["name"], "kind": "asset", "is_box": true, "fixed": true}));
    assert_eq!(boxed(syp["id"].as_str().unwrap())["fixed"], true);
    balanced(&m);
}

/// مولّد أرقام صغير بلا مكتبة
struct Rng(u64);
impl Rng {
    fn n(&mut self, max: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % max
    }
    fn pick<'a, T>(&mut self, v: &'a [T]) -> &'a T {
        &v[self.n(v.len() as u64) as usize]
    }
}

/// كل ما يهم من الحالة، للمقارنة قبل إعادة البناء وبعدها
fn snapshot(m: &Arc<App>) -> Value {
    let s = m.store.lock().unwrap();
    let q = |sql: &str| json!(s.rows(sql, []).unwrap());
    json!([
        q("SELECT id, qty, cost_m, last_sale FROM items ORDER BY id"),
        q("SELECT * FROM stock WHERE qty<>0 ORDER BY item, wh"),
        q("SELECT account, party, cur, SUM(amount) AS a FROM jlines WHERE jid IN (SELECT id FROM journal WHERE voided=0) GROUP BY 1,2,3 ORDER BY 1,2,3"),
        q("SELECT id, no, total, voided FROM sales ORDER BY id"),
        q("SELECT id, status FROM checks ORDER BY id"),
        q("SELECT * FROM rate_log ORDER BY cur, at"),
        json!(mohasib_core::reports::boxes(&s).unwrap()),
    ])
}

#[test]
fn random_operations_stay_balanced() {
    for seed in 1..=6u64 {
        let m = manager(48790 + seed as u16 * 11);
        let mut r = Rng(seed * 7919 + 13);
        let curs = ["SYP", "USD"];
        let items: Vec<String> = (0..6).map(|i| item(&m, &format!("ص{i}"), curs[i % 2], &format!("{}.{:02}", 3 + i * 7, i * 13), "40", &format!("{}.{:02}", 2 + i * 4, i * 17))).collect();
        let parties: Vec<String> = (0..4).map(|i| party(&m, &format!("ط{i}"), "both")).collect();
        let w2 = id(&call(&m, "warehouse_save", json!({"name": "ثانٍ"})));
        let whs = ["main".to_string(), w2];
        for b in call(&m, "boxes", json!({})).as_array().unwrap() {
            call(&m, "account_save", json!({"id": b["id"], "name": b["name"], "kind": "asset", "is_box": true, "fixed": true}));
        }
        let mut docs: Vec<(String, bool)> = vec![];
        let mut done = 0;
        for _ in 0..220 {
            let lines: Vec<Value> = (0..1 + r.n(3)).map(|_| json!({"item": r.pick(&items), "qty": format!("{}.{:03}", 1 + r.n(5), r.n(4) * 250), "price": format!("{}.{:02}", 1 + r.n(30), r.n(100)), "disc": (*r.pick(&["", "3%", "0.5"]))})).collect();
            let credit = r.n(2) == 0;
            let mut doc = json!({
                "lines": lines, "debt": credit, "credit": credit, "wh": r.pick(&whs), "force": true,
                "disc": (*r.pick(&["", "5%", "1", "7.77%"])), "tax_pct": (*r.pick(&["", "11", "3.5"])), "ship": (*r.pick(&["", "2.35"])),
                "ship_cur": r.pick(&curs), "pay_cur": (*r.pick(&["", "SYP", "USD"])), "credit_cur": (*r.pick(&["", "SYP", "USD"])),
            });
            if credit {
                doc["paid"] = json!((*r.pick(&["", "5", "33.33"])));
                doc["customer"] = json!(r.pick(&parties));
                doc["vendor"] = doc["customer"].clone();
            }
            let op = r.n(13);
            let res = match op {
                0..=3 => m.call("sale", doc).map(|v| docs.push((id(&v), true))),
                4 | 5 => m.call("purchase", doc).map(|v| docs.push((id(&v), false))),
                6 | 7 if !docs.is_empty() => {
                    let (d, sale) = r.pick(&docs).clone();
                    let got = call(&m, if sale { "sale_get" } else { "purchase_get" }, json!({"id": d}));
                    let ls: Vec<Value> = got["lines"].as_array().unwrap().iter().enumerate().map(|(i, l)| json!({"item": l["item"], "idx": i, "qty": format!("{}", 1 + r.n(4))})).collect();
                    m.call(if sale { "sale_return" } else { "purchase_return" }, json!({"id": d, "lines": ls, "refund": (*r.pick(&["", "cash", "credit"]))})).map(|_| ())
                }
                8 if !docs.is_empty() => m.call("void", json!({"id": r.pick(&docs).0, "force": true})).map(|_| ()),
                9 => {
                    let rets = m.store.lock().unwrap().rows("SELECT id FROM returns WHERE voided=0", []).unwrap();
                    if rets.is_empty() { Ok(()) } else { m.call("void", json!({"id": r.pick(&rets)["id"], "force": true})).map(|_| ()) }
                }
                12 => match r.n(3) {
                    0 => m.call("settings", json!({"rate": (90 + r.n(40)).to_string()})),
                    1 => m.call("debt", json!({"customer": r.pick(&parties), "cur": r.pick(&curs), "amount": "7.77", "credit_cur": (*r.pick(&["", "-", "USD", "SYP"]))})),
                    _ => m.call("customer_save", json!({"id": r.pick(&parties), "acc_cur": (*r.pick(&["", "USD", "SYP"])), "acc_conv": r.n(2) == 0})),
                }
                .map(|_| ()),
                10 => m.call("stock_move", json!({"from": "main", "to": whs[1], "lines": [{"item": r.pick(&items), "qty": "1"}]})).map(|_| ()),
                _ => {
                    let n = 1 + r.n(20);
                    m.call(r.pick(&["payment", "vendor_payment"]), json!({"customer": r.pick(&parties), "cur": r.pick(&curs), "amount": n.to_string(), "for_cur": (*r.pick(&["", "-", "SYP", "USD"]))})).map(|_| ())
                }
            };
            done += res.is_ok() as i32;
        }
        assert!(done > 120, "نُفّذ {done} فقط");
        balanced(&m);
        let before = snapshot(&m);
        m.store.lock().unwrap().rebuild().unwrap();
        assert_eq!(before, snapshot(&m), "إعادة البناء تغيّر الحالة (بذرة {seed})");
        // لا يبقى في فاتورة مرتجعة بالكامل شيء من الضريبة ولا من التكلفة
        let s = m.store.lock().unwrap();
        for d in s.rows("SELECT id, lines FROM sales WHERE voided=0", []).unwrap() {
            for (i, l) in d["lines"].as_array().unwrap().iter().enumerate() {
                let x = s.row("SELECT COALESCE(SUM(qty),0) AS q, COALESCE(SUM(net),0) AS n, COALESCE(SUM(cv),0) AS c FROM ret_lines WHERE doc=?1 AND idx=?2 AND voided=0", rusqlite_params(&d, i)).unwrap().unwrap();
                assert!(x["q"].as_i64() <= l["qty"].as_i64());
                if x["q"] == l["qty"] {
                    assert_eq!((&x["n"], &x["c"]), (&l["net"], &l["cv"]));
                }
            }
        }
    }
}

fn rusqlite_params(d: &Value, i: usize) -> [String; 2] {
    [d["id"].as_str().unwrap().to_string(), i.to_string()]
}

#[test]
fn demo_data() {
    let m = App::open(&tmp(), 47996).unwrap();
    call(&m, "setup_manager", json!({"shop_name": "محلي", "name": "المدير"}));
    call(&m, "demo_load", json!({}));
    balanced(&m);
    let st = call(&m, "status", json!({}));
    assert_eq!(st["demo"], 0);
    let items = call(&m, "items", json!({"q": ""}));
    assert!(items.as_array().unwrap().iter().all(|i| i["qty"].as_i64().unwrap() > 0), "{items}");
    assert!(err(&m, "demo_load", json!({})).contains("بيانات"));
    // ما سجّله المستخدم بعدها يُعدّ ليُحذَّر قبل المسح
    item(&m, "مادة", "SYP", "10", "1", "5");
    assert!(call(&m, "status", json!({}))["demo"].as_i64().unwrap() > 0);
    let e = employee(&m, "سامر");
    assert!(err(&m, "demo_clear", json!({})).contains("أجهزة"));
    drop(e);

    let m = App::open(&tmp(), 0).unwrap();
    call(&m, "setup_manager", json!({"shop_name": "محلي", "name": "المدير"}));
    assert!(err(&m, "demo_clear", json!({})).contains("لا توجد"));
    call(&m, "demo_load", json!({}));
    let st = call(&m, "demo_clear", json!({}));
    assert_eq!((&st["demo"], &st["shop_name"]), (&Value::Null, &json!("محلي")));
    assert_eq!(call(&m, "items", json!({"q": ""})), json!([]));
    item(&m, "مادة", "SYP", "10", "1", "5");
    assert!(err(&m, "demo_load", json!({})).contains("بيانات"));
}

/// فاتورة موظف بلا صلاحية «السعر» أو «الخصم»: تُقبل وتُعلَّم في المراجعة إن خالفت، ولا يُعلَّم سعر كان صحيحاً
#[test]
fn review_flags_prices_the_employee_could_not_set() {
    use mohasib_core::ops::{Envelope, Op};
    let m = manager(48850);
    let a = id(&call(&m, "item_save", json!({"name": "زيت", "cur": "SYP", "price": "9000", "price2": "8000", "pack_unit": "كرتونة", "pack_factor": "12", "pack_price": "100000", "qty": "500", "cost": "7000"})));
    let u = item(&m, "شاحن", "USD", "4.5", "50", "2");
    let whole = id(&call(&m, "customer_save", json!({"name": "جملة", "kind": "customer", "tier": 2})));
    let ali = id(&call(&m, "staff_save", json!({"name": "علي", "pin": "1111", "perms": ["price", "discount"]})));
    let e = employee(&m, "جهاز");
    call(&e, "sync", json!({}));
    let warn = |id: &str| {
        call(&e, "sync", json!({}));
        let q = call(&m, "review_queue", json!({}));
        q.as_array().unwrap().iter().find(|x| x["id"] == id).unwrap_or_else(|| panic!("ليست في المراجعة: {id}"))["warn"].as_str().map(String::from)
    };
    // فاتورة عادية بلا دخول، ثم الفاتورة نفسها كما لو عدّلها جهاز معبوث به
    let sell = |a: Value| id(&call(&e, "sale", a));
    let tampered = |id: &str, f: &dyn Fn(&mut Envelope)| {
        let st = e.store.lock().unwrap();
        let mut env = st.op(id).unwrap().unwrap();
        f(&mut env);
        st.record(env.op).unwrap().id
    };
    let first_line = |env: &mut Envelope, f: &dyn Fn(&mut mohasib_core::ops::Line)| match &mut env.op {
        Op::Sale { lines, .. } => f(&mut lines[0]),
        _ => unreachable!(),
    };

    let ok = sell(json!({"lines": [{"item": a, "qty": "2"}, {"item": a, "qty": "3", "pack": true}]}));
    let ok_tier = sell(json!({"customer": whole, "debt": true, "lines": [{"item": a, "qty": "1"}, {"item": a, "qty": "2", "pack": true}]}));
    let ok_cur = sell(json!({"cur": "USD", "lines": [{"item": a, "qty": "0.7"}, {"item": u, "qty": "2"}]}));
    let ok_syp = sell(json!({"cur": "SYP", "lines": [{"item": u, "qty": "3"}]}));
    for x in [&ok, &ok_tier, &ok_cur, &ok_syp] {
        assert_eq!(warn(x), None);
    }

    let cheap = tampered(&ok, &|env| first_line(env, &|l| l.price = 1));
    assert_eq!(warn(&cheap).as_deref(), Some("«زيت»: السعر 0.01 أقل من سعر المادة 9,000"));
    let amount = tampered(&ok, &|env| first_line(env, &|l| l.amount = Some(100)));
    assert!(warn(&amount).unwrap().contains("السعر 0.5 أقل من سعر المادة 9,000"));
    let pack = tampered(&sell(json!({"lines": [{"item": a, "qty": "1", "pack": true}]})), &|env| first_line(env, &|l| l.qty = 60_000));
    assert!(warn(&pack).is_some()); // خمس كراتين بسعر واحدة
    let disc = tampered(&ok, &|env| first_line(env, &|l| l.disc = 100_000));
    assert_eq!(warn(&disc).as_deref(), Some("خصم بلا صلاحية"));

    // المدير غيّر السعر والموظف لم يصله بعد: سعر سابق صحيح
    call(&m, "item_save", json!({"id": a, "price": "9500"}));
    call(&m, "price_change", json!({"pct": "10"}));
    call(&m, "item_save", json!({"id": a, "price": "12000", "price2": "11000"}));
    let old = sell(json!({"lines": [{"item": a, "qty": "1"}]}));
    assert_eq!(call(&e, "sale_get", json!({"id": old}))["total"]["SYP"], 900_000);
    assert_eq!(warn(&old), None);
    // وسعر وصل إليه بتغيير الأسعار بنسبة: 9500 + 10%
    let mid = tampered(&old, &|env| first_line(env, &|l| l.price = 1_045_000));
    assert_eq!(warn(&mid), None);

    // من يملك الصلاحيتين لا يُعلَّم
    call(&e, "login", json!({"staff": ali, "pin": "1111"}));
    let free = sell(json!({"disc": "10", "lines": [{"item": a, "qty": "1", "price": "5000"}]}));
    assert_eq!(warn(&free), None);
}

/// الموظف بلا صلاحية التقارير لا يستلم مبيعات غيره: لا في القائمة ولا بفتح الفاتورة
#[test]
fn employee_reads_only_the_sales_they_made() {
    let m = manager(48855);
    let a = item(&m, "زيت", "SYP", "100", "50", "60");
    let ali = id(&call(&m, "staff_save", json!({"name": "علي", "pin": "1111", "perms": ["return"]})));
    let e = employee(&m, "جهاز");
    let theirs = id(&call(&m, "sale", json!({"lines": [{"item": a, "qty": "1"}]})));
    let ret = id(&call(&m, "free_return", json!({"sale": true, "lines": [{"item": a, "qty": "1"}]})));
    call(&e, "sync", json!({}));
    let own = id(&call(&e, "sale", json!({"lines": [{"item": a, "qty": "2"}]})));
    let ids = |app: &Arc<App>| call(app, "sales", json!({})).as_array().unwrap().iter().map(id).collect::<Vec<_>>();
    assert_eq!(ids(&e), [own.clone()]);
    for (cmd, args) in [("sale_get", json!({"id": theirs})), ("doc_get", json!({"doc": "sale", "id": theirs})), ("doc_get", json!({"doc": "return", "id": ret}))] {
        assert!(err(&e, cmd, args).contains("سجّلها غيرك"));
    }
    assert_eq!(call(&e, "sale_get", json!({"id": own}))["id"], own.as_str());
    // من يُرجع البضاعة يفتح أي فاتورة ليعمل عليها، والقائمة تبقى مبيعاته
    call(&e, "login", json!({"staff": ali, "pin": "1111"}));
    assert_eq!(call(&e, "sale_get", json!({"id": theirs}))["id"], theirs.as_str());
    assert!(ids(&e).is_empty());
    call(&e, "sync", json!({}));
    assert_eq!(ids(&m).len(), 2);
}

/// الصندوق لا يصير سالباً بصمت: يُسأل المستخدم، ولا يبقى أثر إن تراجع. والمدير لا يرفض ما وصل من موظف
#[test]
fn negative_box_asks_first() {
    let m = manager(48856);
    let a = item(&m, "زيت", "SYP", "100", "50", "60");
    let v = id(&call(&m, "customer_save", json!({"name": "مورد", "kind": "vendor"})));
    let boxes = |app: &Arc<App>| call(app, "boxes", json!({})).as_array().unwrap().clone();
    let syp = boxes(&m).iter().find(|b| b["cur"] == "SYP").map(id).unwrap();
    let to = id(&call(&m, "account_save", json!({"name": "درج ثان", "kind": "asset", "is_box": true, "cur": "SYP"})));
    let staff = id(&call(&m, "staff_save", json!({"name": "علي", "pin": "1111", "perms": ["expense"], "salary": "500", "cur": "SYP"})));
    call(&m, "box_add", json!({"box": syp, "cur": "SYP", "amount": "100", "source": "opening"}));
    let ops = |app: &Arc<App>| app.store.lock().unwrap().int("SELECT COUNT(*) FROM ops", []).unwrap();
    let before = ops(&m);
    for (cmd, args) in [
        ("expense", json!({"cur": "SYP", "amount": "101", "account": "5103"})),
        ("vendor_payment", json!({"customer": v, "cur": "SYP", "amount": "101"})),
        ("purchase", json!({"lines": [{"item": a, "qty": "3", "price": "50"}]})),
        ("box_take", json!({"box": syp, "cur": "SYP", "amount": "101"})),
        ("salary_pay", json!({"staff": staff, "amount": "101"})),
        ("advance", json!({"staff": staff, "amount": "101"})),
        ("transfer", json!({"from": syp, "to": to, "cur": "SYP", "amount": "101"})),
    ] {
        let e = err(&m, cmd, args);
        assert!(e.starts_with("سيصبح الصندوق سالباً"), "{cmd}: {e}");
    }
    assert_eq!(ops(&m), before);
    call(&m, "expense", json!({"cur": "SYP", "amount": "100", "account": "5103"})); // كل ما في الصندوق: لا سؤال
    call(&m, "purchase", json!({"credit": true, "vendor": v, "lines": [{"item": a, "qty": "3", "price": "50"}]}));

    let e = employee(&m, "جهاز");
    call(&e, "login", json!({"staff": staff, "pin": "1111"}));
    let x = json!({"cur": "SYP", "amount": "30", "account": "5103"});
    assert!(err(&e, "expense", x.clone()).starts_with("سيصبح الصندوق سالباً"));
    let mut x = x;
    x["force"] = json!(true);
    call(&e, "expense", x);
    call(&e, "sync", json!({}));
    let at = boxes(&m).into_iter().find(|b| b["id"] == syp.as_str()).unwrap();
    assert_eq!(at["total"]["SYP"], -3000);
}

/// البيع بلا ثمن أو بأقل من التكلفة يُسأل عنه المدير. والموظف لا يرى أي أثر لذلك
#[test]
fn selling_at_a_loss_asks_the_boss_only() {
    let m = manager(48857);
    let a = item(&m, "زيت", "SYP", "100", "50", "60");
    let ali = id(&call(&m, "staff_save", json!({"name": "علي", "pin": "1111", "perms": ["price", "discount"]})));
    let sale = |v: Value, disc: &str| json!({"lines": [{"item": a, "qty": "2", "price": v}], "disc": disc});
    for (price, disc) in [("0", ""), ("59", ""), ("100", "90")] {
        let e = err(&m, "sale", sale(json!(price), disc));
        assert!(e.starts_with("البيع بخسارة: «زيت» تكلفتها 120"), "{e}");
    }
    call(&m, "sale", sale(json!("60"), ""));
    let mut forced = sale(json!("0"), "");
    forced["force"] = json!(true);
    call(&m, "sale", forced);
    let e = employee(&m, "جهاز");
    call(&e, "login", json!({"staff": ali, "pin": "1111"}));
    let r = call(&e, "sale", sale(json!("1"), ""));
    assert!(!r.to_string().contains("cost"), "{r}");
}
