//! اختبارات المحاسبة: القيد المزدوج، متوسط التكلفة، المرتجعات، الصناديق والتصريف، الرواتب، الأصول، الأقساط، والتقارير.

use std::sync::Arc;

use mohasib_core::App;
use serde_json::{json, Value};

fn tmp() -> std::path::PathBuf {
    std::env::temp_dir().join(format!("mohasib-acc-{}", mohasib_core::ops::new_id()))
}

fn call(app: &Arc<App>, cmd: &str, args: Value) -> Value {
    app.call(cmd, args.clone()).unwrap_or_else(|e| panic!("{cmd} {args}: {e}"))
}

fn err(app: &Arc<App>, cmd: &str, args: Value) -> String {
    app.call(cmd, args).expect_err("كان يجب أن يُرفض")
}

fn manager(port: u16) -> Arc<App> {
    let m = App::open(&tmp(), port).unwrap();
    call(&m, "setup_manager", json!({"shop_name": "محل", "name": "المدير"}));
    m
}

fn id(v: &Value) -> String {
    v["id"].as_str().unwrap().to_string()
}

fn report(m: &Arc<App>, name: &str, extra: Value) -> Value {
    let mut a = json!({"name": name});
    if let Value::Object(o) = extra {
        for (k, v) in o {
            a[k] = v;
        }
    }
    call(m, "report", a)["report"].clone()
}

/// الميزان والميزانية متوازنان دائماً
fn assert_balanced(m: &Arc<App>) {
    let t = report(m, "trial", json!({}));
    assert_eq!(t["balanced"], true, "ميزان المراجعة غير متوازن: {t}");
    let b = report(m, "balance", json!({}));
    assert_eq!(b["balanced"], true, "الميزانية غير متوازنة: {b}");
}

fn account(m: &Arc<App>, acc: &str) -> (i64, i64) {
    let list = call(m, "accounts", json!({}));
    let a = list.as_array().unwrap().iter().find(|a| a["id"] == acc).unwrap();
    (a["total"]["SYP"].as_i64().unwrap_or(0), a["total"]["USD"].as_i64().unwrap_or(0))
}

fn item(m: &Arc<App>, name: &str, cur: &str, price: &str) -> String {
    id(&call(m, "item_save", json!({"name": name, "cur": cur, "price": price})))
}

fn qty(m: &Arc<App>, item: &str) -> i64 {
    call(m, "items", json!({"all": true})).as_array().unwrap().iter().find(|i| i["id"] == item).unwrap()["qty"].as_i64().unwrap()
}

fn cost(m: &Arc<App>, item: &str) -> i64 {
    call(m, "items", json!({"all": true})).as_array().unwrap().iter().find(|i| i["id"] == item).unwrap()["cost"].as_i64().unwrap()
}

#[test]
fn purchases_sales_returns_and_reports() {
    let m = manager(48600);
    let tea = item(&m, "شاي", "SYP", "300");
    let vendor = id(&call(&m, "customer_save", json!({"name": "مورد الشاي", "kind": "vendor"})));

    // شراءان بتكلفتين مختلفتين: متوسط التكلفة المرجّح
    call(&m, "purchase", json!({"force": true, "vendor": vendor, "credit": true, "lines": [{"item": tea, "qty": "10", "price": "100"}]}));
    call(&m, "purchase", json!({"force": true, "vendor": vendor, "credit": false, "lines": [{"item": tea, "qty": "10", "price": "200"}]}));
    assert_eq!(qty(&m, &tea), 20_000);
    assert_eq!(cost(&m, &tea), 15_000); // 150 ل.س
    assert_eq!(account(&m, "1120"), (300_000, 0)); // المخزون 3000
    assert_eq!(account(&m, "2101"), (-100_000, 0)); // للمورد 1000
    assert_eq!(account(&m, "1101"), (-200_000, 0)); // دفعنا 2000 نقداً
    assert_balanced(&m);

    // بيع 5 بسعر 300: الإيراد 1500، التكلفة 750
    let sale = call(&m, "sale", json!({"debt": false, "lines": [{"item": tea, "qty": "5"}]}));
    assert_eq!(sale["no"], 1);
    let inc = report(&m, "income", json!({}));
    assert_eq!(inc["income_total"]["SYP"], 150_000);
    assert_eq!(inc["expense_total"]["SYP"], 75_000);
    assert_eq!(inc["net"]["SYP"], 75_000);
    assert_balanced(&m);

    // مرتجع 2 ثم محاولة إرجاع 5: لا يتجاوز المتبقي (3)
    call(&m, "sale_return", json!({"id": sale["id"], "lines": [{"item": tea, "qty": "2"}]}));
    call(&m, "sale_return", json!({"id": sale["id"], "lines": [{"item": tea, "qty": "5"}]}));
    assert_eq!(qty(&m, &tea), 20_000);
    assert!(err(&m, "sale_return", json!({"id": sale["id"], "lines": [{"item": tea, "qty": "1"}]})).contains("متبقية"));
    let inc = report(&m, "income", json!({}));
    assert_eq!(inc["net"], json!({})); // كل البيع رجع
    assert_eq!(account(&m, "1101").0, -200_000);
    assert_balanced(&m);

    // لا يُلغى بيع له مرتجعات
    assert!(err(&m, "void", json!({"id": sale["id"]})).contains("المرتجعات"));

    // مرتجع مشتريات بالسعر الأصلي يُنقص ذمة المورد
    let purchases = call(&m, "purchases", json!({}));
    let first = purchases.as_array().unwrap().iter().find(|p| p["credit"] == true).unwrap();
    call(&m, "purchase_return", json!({"id": first["id"], "lines": [{"item": tea, "qty": "4"}]}));
    assert_eq!(account(&m, "2101"), (-60_000, 0));
    assert_eq!(qty(&m, &tea), 16_000);
    assert_balanced(&m);

    // دفع للمورد
    call(&m, "vendor_payment", json!({"force": true, "customer": vendor, "cur": "SYP", "amount": "600"}));
    assert_eq!(account(&m, "2101"), (0, 0));
    let v = call(&m, "customer", json!({"id": vendor}));
    assert_eq!(v["pay"], json!({}));
    assert_balanced(&m);

    // ربح الصنف وقيمة المخزون
    let inv = report(&m, "inventory", json!({}));
    assert_eq!(inv["total"]["SYP"], account(&m, "1120").0);

    // إعادة البناء تعطي النتيجة نفسها
    let before = report(&m, "trial", json!({}));
    m.store.lock().unwrap().rebuild().unwrap();
    assert_eq!(report(&m, "trial", json!({})), before);
}

#[test]
fn boxes_expenses_exchange_and_manual_journal() {
    let m = manager(48610);
    // رأس مال افتتاحي بقيد يدوي
    call(&m, "journal_add", json!({"memo": "رأس المال", "lines": [
        {"account": "1101", "cur": "SYP", "debit": "1000000"},
        {"account": "3101", "cur": "SYP", "credit": "1000000"},
    ]}));
    assert!(err(&m, "journal_add", json!({"memo": "خطأ", "lines": [
        {"account": "1101", "cur": "SYP", "debit": "10"}, {"account": "3101", "cur": "SYP", "credit": "9"}]}))
    .contains("متوازن"));

    // مصروف كهرباء، إيراد آخر
    call(&m, "expense", json!({"account": "5104", "cur": "SYP", "amount": "50000", "note": "أمبيرات"}));
    call(&m, "income", json!({"account": "4103", "cur": "SYP", "amount": "10000"}));
    assert!(err(&m, "expense", json!({"account": "1101", "cur": "SYP", "amount": "1"})).contains("المصروف"));

    // صندوق جديد وتحويل إليه
    let drawer = id(&call(&m, "account_save", json!({"name": "درج المحل", "kind": "asset", "is_box": true})));
    assert_eq!(drawer, "1104");
    call(&m, "transfer", json!({"from": "1101", "to": drawer, "cur": "SYP", "amount": "100000"}));
    assert_eq!(account(&m, &drawer), (10_000_000, 0));

    // تصريف 130000 ل.س إلى 10 دولار
    call(&m, "exchange", json!({"from_cur": "SYP", "from_amount": "130000", "to_cur": "USD", "to_amount": "10"}));
    assert_eq!(account(&m, "1102"), (0, 1_000));
    assert_eq!(account(&m, "1101").0, (1_000_000 - 50_000 + 10_000 - 100_000 - 130_000) * 100);
    assert_balanced(&m);

    // حساب مصروف جديد يأخذ الرمز التالي
    let acc = id(&call(&m, "account_save", json!({"name": "ضيافة", "kind": "expense"})));
    assert_eq!(acc, "5110");

    let inc = report(&m, "income", json!({}));
    assert_eq!(inc["net"]["SYP"], (10_000 - 50_000) * 100);
    let cash = report(&m, "cash", json!({}));
    assert_eq!(cash["out"]["SYP"], (50_000 + 130_000) * 100);

    // دفتر الأستاذ: رصيد جارٍ
    let l = report(&m, "ledger", json!({"account": "1101", "from": "2000-01-01"}));
    assert_eq!(l["total"]["SYP"], account(&m, "1101").0);
    // إلغاء المصروف يعيد المال
    let audit = call(&m, "audit", json!({}));
    let exp = audit.as_array().unwrap().iter().find(|o| o["text"].as_str().unwrap().contains("الكهرباء")).unwrap();
    call(&m, "void", json!({"id": exp["id"]}));
    assert_eq!(report(&m, "income", json!({}))["net"]["SYP"], 10_000 * 100);
    assert_balanced(&m);
}

#[test]
fn payroll_assets_and_installments() {
    let m = manager(48620);
    let staff = id(&call(&m, "staff_save", json!({"name": "سامر", "salary": "500000", "cur": "SYP"})));
    call(&m, "advance", json!({"force": true, "staff": staff, "amount": "100000"}));
    call(&m, "salary_pay", json!({"force": true, "staff": staff, "month": "2026-05", "deduct": "100000"}));
    let p = call(&m, "staff", json!({"month": "2026-05"}));
    assert_eq!(p[0]["paid"], 50_000_000);
    assert_eq!(p[0]["advances"], 0);
    assert_eq!(account(&m, "1101").0, -50_000_000);
    assert_eq!(account(&m, "5102").0, 50_000_000);
    assert_balanced(&m);

    // أصل: 1200 دولار على 12 شهراً، الإهلاك مرة واحدة لكل شهر
    let month = mohasib_core::backup::date_string(mohasib_core::ops::now_ms())[..7].to_string();
    let asset = id(&call(&m, "asset_buy", json!({"force": true, "name": "براد", "cur": "USD", "cost": "1200", "life_months": "12"})));
    call(&m, "depreciate", json!({"month": month}));
    call(&m, "depreciate", json!({"month": month}));
    call(&m, "depreciate", json!({"month": "2000-01"})); // قبل الشراء: لا شيء
    assert_eq!(account(&m, "1202"), (0, -10_000));
    let a = call(&m, "assets", json!({}));
    assert_eq!(a[0]["book"], 110_000);
    // بيعه بـ 1000: خسارة 100
    call(&m, "asset_dispose", json!({"id": asset, "amount": "1000"}));
    assert_eq!(account(&m, "1201"), (0, 0));
    assert_eq!(account(&m, "5199"), (0, 10_000));
    assert_balanced(&m);

    // تقسيط: 300 دولار على 3 أقساط، دفع 150
    let c = id(&call(&m, "customer_save", json!({"name": "زبون تقسيط"})));
    call(&m, "debt", json!({"customer": c, "cur": "USD", "amount": "300"}));
    call(&m, "installment_plan", json!({"customer": c, "cur": "USD", "total": "300", "count": "3", "first_due": "2020-01-15"}));
    call(&m, "payment", json!({"customer": c, "cur": "USD", "amount": "150"}));
    let cust = call(&m, "customer", json!({"id": c}));
    let sched = cust["installments"][0]["schedule"].as_array().unwrap().clone();
    assert_eq!(sched.len(), 3);
    assert_eq!(sched[0]["status"], "paid");
    assert_eq!(sched[1]["paid"], 5_000);
    assert_eq!(sched[1]["status"], "late");
    assert_eq!(mohasib_core::backup::date_string(sched[2]["due"].as_i64().unwrap()), "2020-03-15");
    let due = report(&m, "installments", json!({}));
    assert_eq!(due.as_array().unwrap().len(), 2);

    // أعمار الذمم
    let aging = report(&m, "aging", json!({"side": "r"}));
    assert_eq!(aging["rows"][0]["balance"], 15_000);
    assert_eq!(aging["totals"]["USD"][0], 15_000);
}

#[test]
fn warehouses_opening_stock_and_numbers() {
    let m = manager(48630);
    let wh2 = id(&call(&m, "warehouse_save", json!({"name": "مستودع الحارة"})));
    let soap = id(&call(&m, "item_save", json!({"name": "صابون", "cur": "SYP", "price": "2000", "qty": "10", "cost": "1500", "barcode": "6291"})));
    assert_eq!(cost(&m, &soap), 150_000);
    assert_eq!(account(&m, "3102"), (-1_500_000, 0)); // رصيد افتتاحي
    assert!(err(&m, "item_save", json!({"name": "آخر", "cur": "SYP", "price": "1", "barcode": "6291"})).contains("الباركود"));
    // البحث بالباركود
    assert_eq!(call(&m, "items", json!({"q": "6291"}))[0]["id"], soap);

    call(&m, "stock_transfer", json!({"item": soap, "from": "main", "to": wh2, "qty": "4"}));
    let s = call(&m, "sale", json!({"debt": false, "wh": wh2, "lines": [{"item": soap, "qty": "1"}]}));
    let it = call(&m, "items", json!({"q": "صابون"}));
    let stock = it[0]["stock"].as_array().unwrap();
    let in_wh2 = stock.iter().find(|x| x["wh"] == wh2.as_str()).unwrap();
    assert_eq!(in_wh2["qty"], 3_000);
    assert_eq!(qty(&m, &soap), 9_000);
    // الجرد في مستودع واحد
    call(&m, "stock_set", json!({"item": soap, "wh": wh2, "qty": "2"}));
    assert_eq!(qty(&m, &soap), 8_000);
    assert_eq!(account(&m, "5107").0, 150_000); // نقص قطعة بتكلفتها
    assert_balanced(&m);

    // أرقام الفواتير متتابعة، والمدير يعدّل السعر
    let s2 = call(&m, "sale", json!({"debt": false, "lines": [{"item": soap, "qty": "1", "price": "1800"}]}));
    assert_eq!((s["no"].as_i64(), s2["no"].as_i64()), (Some(1), Some(2)));
    assert_eq!(s2["total"]["SYP"], 180_000);
    let inv = call(&m, "sale_get", json!({"id": s2["id"]}));
    assert_eq!(inv["shop"]["name"], "محل");

    // لوحة البداية
    let d = call(&m, "dashboard", json!({}));
    assert_eq!(d["today"]["count"], 2);
}

#[test]
fn employee_limits_review_and_numbers_after_sync() {
    let m = manager(48640);
    let x = item(&m, "بسكويت", "SYP", "1000");
    call(&m, "stock_add", json!({"item": x, "qty": "50", "cost": "700"}));
    let code = call(&m, "pair_code", json!({}))["code"].as_str().unwrap().to_string();
    let e = App::open(&tmp(), 0).unwrap();
    call(&e, "pair_join", json!({"code": code, "name": "موظف"}));

    // الموظف لا يشتري ولا يصرف ولا يرى التقارير
    assert!(err(&e, "purchase", json!({"lines": []})).contains("المدير"));
    assert!(err(&e, "expense", json!({})).contains("المدير"));
    assert!(err(&e, "report", json!({"name": "income"})).contains("المدير"));
    assert!(err(&e, "void", json!({"id": "x"})).contains("المدير"));

    call(&m, "sale", json!({"debt": false, "lines": [{"item": x, "qty": "1"}]}));
    // الموظف يبيع بسعر الصنف حتى لو أرسل سعراً آخر
    let es = call(&e, "sale", json!({"debt": false, "lines": [{"item": x, "qty": "2", "price": "1"}]}));
    assert_eq!(es["total"]["SYP"], 200_000);
    call(&e, "sync", json!({}));
    // رقم الفاتورة نفسه على الجهازين بعد المزامنة
    let ms = call(&m, "sale_get", json!({"id": es["id"]}));
    let es2 = call(&e, "sale_get", json!({"id": es["id"]}));
    assert_eq!(ms["no"], 2);
    assert_eq!(es2["no"], 2);
    // التكلفة سُجّلت عند المدير
    assert_eq!(report(&m, "income", json!({}))["expense_total"]["SYP"], 210_000);
    assert_balanced(&m);

    // قائمة المراجعة
    let q = call(&m, "review_queue", json!({}));
    assert_eq!(q.as_array().unwrap().len(), 1);
    assert_eq!(call(&m, "dashboard", json!({}))["review"], 1);
    call(&m, "review", json!({"ids": [q[0]["id"]]}));
    assert_eq!(call(&m, "review_queue", json!({})).as_array().unwrap().len(), 0);
    assert_eq!(call(&m, "dashboard", json!({}))["review"], 0);
}

#[test]
fn old_and_future_ops_still_load() {
    use mohasib_core::ops::{Envelope, Op};
    // عملية بيع من الإصدار 2.0 (بلا صندوق ولا مستودع)
    let old = r#"{"id":"a","dev":"d","by":"x","at":1,"op":{"t":"sale","customer":null,"debt":false,"lines":[{"item":"i","name":"n","qty":1000,"price":100,"cur":"SYP"}]}}"#;
    let env: Envelope = serde_json::from_str(old).unwrap();
    assert!(matches!(env.op, Op::Sale { cash: None, wh: None, .. }));
    let old_item = r#"{"id":"b","dev":"d","by":"x","at":1,"op":{"t":"item_save","id":"i","name":"n","unit":"u","cur":"USD","price":5}}"#;
    assert!(serde_json::from_str::<Envelope>(old_item).is_ok());
    // عملية من إصدار أحدث لا نعرفها
    let future = r#"{"id":"c","dev":"d","by":"x","at":1,"op":{"t":"time_travel","year":3000}}"#;
    let env: Envelope = serde_json::from_str(future).unwrap();
    assert_eq!(env.op, Op::Unknown);
}

/// تقرير المخزون يساوي حساب المخزون في الدفاتر تماماً، بكل عملة
fn assert_stock_matches(m: &Arc<App>, after: &str) {
    let inv = report(m, "inventory", json!({}))["total"].clone();
    let of = |c: &str| inv[c].as_i64().unwrap_or(0);
    assert_eq!((of("SYP"), of("USD")), account(m, "1120"), "تقرير المخزون ≠ الدفاتر بعد: {after}");
}

/// إلغاء بيع قديم أو تعديله، ومرتجعه وإلغاء المرتجع: البضاعة تعود بالتكلفة التي خرجت بها
#[test]
fn undoing_an_old_sale_keeps_stock_value_equal_to_the_books() {
    let shop = |port| {
        let m = manager(port);
        let i = id(&call(&m, "item_save", json!({"name": "أ", "cur": "SYP", "price": "300", "qty": "10", "cost": "100"})));
        let s = id(&call(&m, "sale", json!({"lines": [{"item": i, "qty": "5"}]})));
        call(&m, "purchase", json!({"force": true, "lines": [{"item": i, "qty": "10", "price": "200"}]}));
        (m, i, s)
    };
    // إلغاء: 10 بـ 100 و10 بـ 200
    let (m, i, s) = shop(48700);
    call(&m, "void", json!({"id": s}));
    assert_stock_matches(&m, "إلغاء البيع");
    assert_eq!((account(&m, "1120").0, cost(&m, &i)), (300_000, 15_000));
    // تعديل ملاحظة الفاتورة
    let (m, i, s) = shop(48701);
    call(&m, "sale", json!({"replaces": s, "note": "ملاحظة", "lines": [{"item": i, "qty": "5"}]}));
    assert_stock_matches(&m, "تعديل البيع");
    // مرتجع ثم إلغاء المرتجع: كما كان
    let (m, i, s) = shop(48702);
    let before = (account(&m, "1120"), cost(&m, &i));
    let r = id(&call(&m, "sale_return", json!({"id": s, "lines": [{"item": i, "qty": "2"}]})));
    assert_stock_matches(&m, "مرتجع");
    assert_eq!(account(&m, "1120").0 - before.0 .0, 20_000); // قطعتان بتكلفة 100
    let wh2 = id(&call(&m, "warehouse_save", json!({"name": "الثاني"})));
    let avg = cost(&m, &i);
    call(&m, "stock_transfer", json!({"item": i, "from": "main", "to": wh2, "qty": "4"}));
    assert_eq!(cost(&m, &i), avg); // المناقلة لا تغيّر المتوسط
    call(&m, "void", json!({"id": r}));
    assert_stock_matches(&m, "إلغاء المرتجع");
    assert_eq!((account(&m, "1120"), cost(&m, &i)), before);
    assert_balanced(&m);
}

/// مئات الخطوات العشوائية: بيع وشراء وتعديل ومرتجع وجرد ومناقلة وتصنيع وإلغاء، ولو صار المخزون سالباً
#[test]
fn stock_value_equals_the_books_after_any_sequence() {
    let m = manager(48710);
    let mut seed = 20_261_223u64;
    let mut rnd = |n: u64| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) % n
    };
    let wh2 = id(&call(&m, "warehouse_save", json!({"name": "الثاني"})));
    let items: Vec<String> = (0..4).map(|k| item(&m, &format!("مادة {k}"), if k % 2 == 0 { "SYP" } else { "USD" }, "7.77")).collect();
    let recipe = id(&call(&m, "recipe_save", json!({"item": items[3], "qty": "1", "lines": [{"item": items[1], "qty": "2"}, {"item": items[0], "qty": "1.5"}]})));
    call(&m, "settings", json!({"rate": "13000"}));
    let (mut sales, mut docs): (Vec<(String, String)>, Vec<String>) = (vec![], vec![]);
    let mut negative = 0;
    for step in 0..700 {
        let (i, wh) = (items[rnd(4) as usize].clone(), if rnd(3) == 0 { wh2.clone() } else { "main".into() });
        let q = format!("{}.{}", rnd(9), rnd(9) + 1);
        let price = format!("{}.{:02}", rnd(30), rnd(100));
        let line = json!([{"item": i, "qty": q, "price": price}]);
        let buy = json!({"wh": wh, "lines": line, "ship": "1.5", "force": true});
        let pick = |v: usize, r: u64| (r as usize) % v.max(1);
        let what = rnd(12);
        let r = match what {
            0..=2 => m.call("sale", json!({"wh": wh, "lines": line, "force": true})).inspect(|v| sales.push((id(v), i.clone()))),
            3 | 4 => m.call("purchase", buy),
            5 if !sales.is_empty() => {
                let at = pick(sales.len(), rnd(1 << 20));
                m.call("sale", json!({"replaces": sales[at].0, "lines": line, "force": true})).inspect(|v| sales[at] = (id(v), i.clone()))
            }
            6 if !sales.is_empty() => {
                let (s, it) = sales[pick(sales.len(), rnd(1 << 20))].clone();
                m.call("sale_return", json!({"id": s, "lines": [{"item": it, "qty": "1.3"}]}))
            }
            7 => m.call("free_return", json!({"sale": rnd(2) == 0, "wh": wh, "lines": line, "force": true})),
            8 => m.call("stock_set", json!({"item": i, "wh": wh, "qty": if rnd(3) == 0 { "0" } else { q.as_str() }})),
            9 => m.call("stock_transfer", json!({"item": i, "from": "main", "to": wh2, "qty": q})),
            10 if rnd(8) == 0 => m.call("price_change", json!({"pct": "7", "cost": true})),
            10 => m.call("assemble", json!({"recipe": recipe, "qty": "1", "reverse": rnd(3) == 0, "force": true})),
            _ if !docs.is_empty() => m.call("void", json!({"id": docs[pick(docs.len(), rnd(1 << 20))], "force": true})),
            _ => continue,
        };
        if let Some(d) = r.ok().and_then(|v| v["id"].as_str().map(String::from)) {
            docs.push(d);
        }
        negative += items.iter().filter(|x| qty(&m, x) < 0).count();
        assert_stock_matches(&m, &format!("الخطوة {step}، النوع {what}"));
    }
    assert!(negative > 30, "لم يصبح المخزون سالباً في التجربة");
    // تصفير الكميات لا يترك قيمة
    for i in &items {
        for wh in ["main", wh2.as_str()] {
            call(&m, "stock_set", json!({"item": i, "wh": wh, "qty": "0"}));
        }
    }
    assert_eq!(account(&m, "1120"), (0, 0));
    assert_balanced(&m);
    let before = report(&m, "trial", json!({}));
    m.store.lock().unwrap().rebuild().unwrap();
    assert_eq!(report(&m, "trial", json!({})), before);
}

/// البيع فوق المتاح: سؤال (force)، على مستودع الفاتورة، ومع حساب ما تعيده الفاتورة المعدَّلة. والموظف يستطيعه أيضاً
#[test]
fn overselling_asks_first_and_the_next_purchase_fixes_the_cost() {
    const NEG: &str = "سيصبح المخزون سالباً";
    let m = manager(48720);
    let i = id(&call(&m, "item_save", json!({"name": "زيت", "cur": "SYP", "price": "9000", "qty": "1", "cost": "7000"})));
    let sale = |q: &str, more: Value| {
        let mut a = json!({"lines": [{"item": i, "qty": q}]});
        a.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        a
    };
    let e = err(&m, "sale", sale("5", json!({})));
    assert!(e.starts_with(NEG) && e.contains("«زيت» المتاح منها 1 والمطلوب 5"), "{e}");
    assert_eq!(qty(&m, &i), 1_000);
    // السطران للمادة نفسها يُجمعان
    assert!(err(&m, "sale", json!({"lines": [{"item": i, "qty": "1"}, {"item": i, "qty": "1"}]})).starts_with(NEG));
    let s = id(&call(&m, "sale", sale("5", json!({"force": true}))));
    assert_stock_matches(&m, "بيع فوق المتاح");
    // دخلت بضاعة: المكشوف (4) يُحسب بتكلفتها، والباقي 6 × 8000
    let p = id(&call(&m, "purchase", json!({"force": true, "lines": [{"item": i, "qty": "10", "price": "8000"}]})));
    assert_stock_matches(&m, "شراء بعد السالب");
    assert_eq!((account(&m, "1120").0, account(&m, "5101").0), (4_800_000, 700_000 + 4 * 800_000));
    // إلغاء الشراء يعيد ما كان، ثم يدخل من جديد
    call(&m, "void", json!({"id": p, "force": true}));
    assert_eq!((account(&m, "1120").0, account(&m, "5101").0), (-4 * 700_000, 5 * 700_000));
    call(&m, "purchase", json!({"force": true, "lines": [{"item": i, "qty": "10", "price": "8000"}]}));

    // تعديل الفاتورة: كميتها القديمة (5) تعود، فالمتاح 6 + 5
    assert!(err(&m, "sale", sale("12", json!({"replaces": s}))).contains("المتاح منها 11"));
    let s = id(&call(&m, "sale", sale("11", json!({"replaces": s}))));
    assert_eq!(qty(&m, &i), 0);
    assert_eq!(account(&m, "1120").0, 0);
    call(&m, "sale", sale("1", json!({"replaces": s})));

    // مستودعان: المتاح في مستودع الفاتورة وحده
    let wh2 = id(&call(&m, "warehouse_save", json!({"name": "الثاني"})));
    call(&m, "stock_transfer", json!({"item": i, "from": "main", "to": wh2, "qty": "4"}));
    assert!(err(&m, "sale", sale("5", json!({"wh": wh2}))).contains("المتاح منها 4"));
    call(&m, "sale", sale("4", json!({"wh": wh2})));
    assert!(err(&m, "sale", sale("1", json!({"wh": wh2}))).starts_with(NEG));

    // الجرد بصفر لا يترك قيمة
    call(&m, "sale", sale("3", json!({"wh": wh2, "force": true})));
    for wh in ["main", wh2.as_str()] {
        call(&m, "stock_set", json!({"item": i, "wh": wh, "qty": "0"}));
    }
    assert_eq!((qty(&m, &i), account(&m, "1120").0), (0, 0));

    // الموظف: يُسأل ويتابع، والمدير لا يرفض بيعاً حصل
    let code = call(&m, "pair_code", json!({}))["code"].as_str().unwrap().to_string();
    let w = App::open(&tmp(), 0).unwrap();
    call(&w, "pair_join", json!({"code": code, "name": "موظف"}));
    assert!(err(&w, "sale", sale("2", json!({}))).starts_with(NEG));
    let es = id(&call(&w, "sale", sale("2", json!({"force": true}))));
    call(&w, "sync", json!({}));
    assert!(call(&m, "sales", json!({})).as_array().unwrap().iter().any(|x| x["id"] == es.as_str()));
    assert_eq!((qty(&m, &i), qty(&w, &i)), (-2_000, -2_000));
    assert_stock_matches(&m, "بيع الموظف فوق المتاح");
    assert_balanced(&m);
}

/// ما فوق الحد يُرفض برسالة ولا يُقصّ، وسجل قديم فيه فاتورة بأرقام ضخمة يُعاد بناؤه بلا انهيار
#[test]
fn huge_numbers_are_refused_and_old_logs_still_open() {
    let m = manager(48745);
    let a = item(&m, "ض", "SYP", "5");
    let ops = || m.store.lock().unwrap().int("SELECT COUNT(*) FROM ops", []).unwrap();
    let before = ops();
    let big = |qty: &str, price: &str| json!({"force": true, "lines": [{"item": a, "qty": qty, "price": price}]});
    let half = json!({"item": a, "qty": "1", "price": "6000000000000"}); // 6 تريليون: سطر مقبول، والسطران فوق الحد
    for args in [big("999999999", "99999999999"), big("1000", "10000000001"), json!({"force": true, "lines": [half, half]})] {
        for cmd in ["sale", "purchase"] {
            let e = err(&m, cmd, args.clone());
            assert!(e.contains("الرقم كبير جداً"), "{e}");
        }
    }
    assert!(err(&m, "expense", json!({"cur": "SYP", "amount": "10000000000001", "account": "5103", "force": true})).contains("كبير"));
    let op: mohasib_core::ops::Op = serde_json::from_value(json!({"t": "expense", "account": "5103", "cur": "SYP", "amount": 1_000_000_000_000_001i64, "note": ""})).unwrap();
    assert!(mohasib_core::sync::validate(&op).unwrap_err().contains("كبير")); // من جهاز آخر
    assert_eq!(ops(), before);
    let s = call(&m, "sale", big("1000", "10000000000")); // عند الحد تماماً
    assert_eq!(s["total"]["SYP"], 1_000_000_000_000_000i64);

    // فاتورة حفظها إصدار قديم قبل هذا الحد
    {
        let st = m.store.lock().unwrap();
        st.conn.execute("UPDATE ops SET body=json_set(body, '$.op.lines[0].qty', 999999999000, '$.op.lines[0].price', 9999999999900) WHERE id=?1", [id(&s)]).unwrap();
        st.rebuild().unwrap();
    }
    assert_eq!(call(&m, "sale_get", json!({"id": id(&s)}))["total"]["SYP"], 1_000_000_000_000_000_000i64);
    report(&m, "income", json!({}));
    assert_balanced(&m);
    call(&m, "void", json!({"id": id(&s), "force": true}));
    assert_eq!(account(&m, "1101"), (0, 0));
}
