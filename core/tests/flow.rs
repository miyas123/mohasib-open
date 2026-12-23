//! اختبارات شاملة: بيع ودين ومخزون، وربط جهاز موظف بجهاز المدير ومزامنة حقيقية عبر الشبكة.

use std::sync::Arc;

use mohasib_core::App;
use serde_json::{json, Value};

fn tmp() -> std::path::PathBuf {
    std::env::temp_dir().join(format!("mohasib-test-{}", mohasib_core::ops::new_id()))
}

fn call(app: &Arc<App>, cmd: &str, args: Value) -> Value {
    app.call(cmd, args.clone()).unwrap_or_else(|e| panic!("{cmd} {args}: {e}"))
}

fn err(app: &Arc<App>, cmd: &str, args: Value) -> String {
    app.call(cmd, args).expect_err("كان يجب أن يُرفض")
}

fn manager(port: u16) -> Arc<App> {
    let m = App::open(&tmp(), port).unwrap();
    call(&m, "setup_manager", json!({"shop_name": "محل الأمل", "name": "أبو أحمد"}));
    m
}

fn item(app: &Arc<App>, name: &str, cur: &str, price: &str, qty: &str) -> String {
    call(app, "item_save", json!({"name": name, "cur": cur, "price": price, "qty": qty}))["id"].as_str().unwrap().to_string()
}

fn qty_of(app: &Arc<App>, id: &str) -> i64 {
    let items = call(app, "items", json!({"all": true}));
    items.as_array().unwrap().iter().find(|i| i["id"] == id).map(|i| i["qty"].as_i64().unwrap()).unwrap()
}

fn customer_by_name(app: &Arc<App>, name: &str) -> Value {
    let list = call(app, "customers", json!({}));
    list["list"].as_array().unwrap().iter().find(|c| c["name"] == name).cloned().unwrap_or_else(|| panic!("لا زبون {name}"))
}

fn pair(m: &Arc<App>, name: &str) -> Arc<App> {
    let code = call(m, "pair_code", json!({}))["code"].as_str().unwrap().to_string();
    let e = App::open(&tmp(), 0).unwrap();
    call(&e, "pair_join", json!({"code": code, "name": name}));
    e
}

/// لقطة من الحالة للمقارنة بين الأجهزة
fn snapshot(app: &Arc<App>) -> Value {
    let items: Vec<Value> = call(app, "items", json!({"all": true})).as_array().unwrap().iter().map(|i| json!([i["name"], i["qty"], i["price"]])).collect();
    let mut cs: Vec<Value> =
        call(app, "customers", json!({}))["list"].as_array().unwrap().iter().map(|c| json!([c["name"], c["total"]["SYP"], c["total"]["USD"]])).collect();
    cs.sort_by_key(|v| v.to_string());
    let sales = app.store.lock().unwrap().int("SELECT COUNT(*) FROM sales", []).unwrap(); // الأمر sales يعيد للموظف مبيعاته وحدها
    json!({"items": items, "customers": cs, "sales": sales})
}

#[test]
fn sales_debts_and_stock() {
    let m = manager(48100);
    let sugar = item(&m, "سكر", "SYP", "12,500", "10");
    let oil = item(&m, "زيت", "USD", "3.5", "4");
    assert_eq!(qty_of(&m, &sugar), 10_000);

    // بيع نقدي: ينقص المخزون ولا دين
    call(&m, "sale", json!({"debt": false, "lines": [{"item": sugar, "qty": "2"}]}));
    assert_eq!(qty_of(&m, &sugar), 8_000);

    // بيع بالدين لزبون جديد بعملتين
    let s = call(&m, "sale", json!({"debt": true, "new_customer": {"name": "خالد", "phone": "0933"},
        "lines": [{"item": sugar, "qty": "1.5"}, {"item": oil, "qty": "2"}]}));
    assert_eq!(s["total"]["SYP"], 1_875_000); // 1.5 × 12500 ل.س
    assert_eq!(s["total"]["USD"], 700); // 2 × 3.5 $
    let k = customer_by_name(&m, "خالد");
    assert_eq!((k["total"]["SYP"].as_i64().unwrap_or(0), k["total"]["USD"].as_i64().unwrap_or(0)), (1_875_000, 700));

    // دفعة بالأرقام العربية
    call(&m, "payment", json!({"customer": k["id"], "cur": "SYP", "amount": "٨٧٥٠"}));
    let k = customer_by_name(&m, "خالد");
    assert_eq!(k["total"]["SYP"], 1_000_000);
    let totals = call(&m, "customers", json!({}));
    assert_eq!((totals["total"]["SYP"].as_i64().unwrap(), totals["total"]["USD"].as_i64().unwrap()), (1_000_000, 700));

    // إلغاء البيع يعيد المخزون ويحذف الدين، والدفعة تبقى
    call(&m, "void", json!({"id": s["id"]}));
    assert_eq!(qty_of(&m, &sugar), 8_000);
    assert_eq!(qty_of(&m, &oil), 4_000);
    let k = customer_by_name(&m, "خالد");
    assert_eq!((k["total"]["SYP"].as_i64().unwrap_or(0), k["total"]["USD"].as_i64().unwrap_or(0)), (-875_000, 0));
    // الإلغاء مرة واحدة فقط
    assert!(err(&m, "void", json!({"id": s["id"]})).contains("مسبقاً"));
    assert_eq!(qty_of(&m, &sugar), 8_000);

    // لا يُحذف زبون عليه رصيد
    assert!(err(&m, "customer_archive", json!({"id": k["id"]})).contains("رصيد"));

    // قيود الإدخال
    assert!(err(&m, "sale", json!({"debt": true, "lines": [{"item": sugar, "qty": "1"}]})).contains("الزبون"));
    assert!(err(&m, "sale", json!({"debt": false, "lines": []})).contains("فارغة"));
    assert!(err(&m, "payment", json!({"customer": k["id"], "cur": "SYP", "amount": "0"})).contains("أكبر"));
    assert!(err(&m, "item_save", json!({"name": "", "cur": "SYP", "price": "1"})).contains("مطلوب"));
    assert!(err(&m, "item_save", json!({"name": "x", "cur": "EUR", "price": "1"})).contains("العملة"));

    // الجرد يضبط الكمية، وإدخال بضاعة يزيدها
    call(&m, "stock_set", json!({"item": sugar, "qty": "20"}));
    call(&m, "stock_add", json!({"item": sugar, "qty": "5"}));
    assert_eq!(qty_of(&m, &sugar), 25_000);

    // إعادة البناء من السجل تعطي الحالة نفسها
    let before = snapshot(&m);
    m.store.lock().unwrap().rebuild().unwrap();
    assert_eq!(snapshot(&m), before);

    // سعر الصرف واسم المحل
    let st = call(&m, "settings", json!({"rate": "13000"}));
    assert_eq!(st["rate"], 1_300_000);
    assert_eq!(st["shop_name"], "محل الأمل");
}

#[test]
fn employee_pairs_sells_and_syncs() {
    let m = manager(48200);
    let rice = item(&m, "رز", "SYP", "9000", "50");
    let ali = call(&m, "customer_save", json!({"name": "علي", "phone": ""}))["id"].as_str().unwrap().to_string();
    call(&m, "debt", json!({"customer": ali, "cur": "USD", "amount": "20", "note": "رصيد سابق"}));

    let e = pair(&m, "سامر");
    // الموظف استلم كل شيء عند الربط
    assert_eq!(snapshot(&e), snapshot(&m));
    let st = call(&e, "status", json!({}));
    assert_eq!(st["role"], "employee");
    assert_eq!(st["shop_name"], "محل الأمل");

    // الموظف يبيع ويقبض فقط
    call(&e, "sale", json!({"debt": true, "customer": ali, "lines": [{"item": rice, "qty": "3"}]}));
    call(&e, "sale", json!({"debt": true, "new_customer": {"name": "منى", "phone": "0944"}, "lines": [{"item": rice, "qty": "1"}]}));
    call(&e, "payment", json!({"customer": ali, "cur": "USD", "amount": "5"}));
    assert!(err(&e, "item_save", json!({"name": "x", "cur": "SYP", "price": "1"})).contains("المدير"));
    assert!(err(&e, "debt", json!({"customer": ali, "cur": "SYP", "amount": "1"})).contains("المدير"));
    assert!(err(&e, "stock_add", json!({"item": rice, "qty": "1"})).contains("المدير"));
    assert!(err(&e, "backup_export", json!({})).contains("المدير"));
    assert!(err(&e, "customer_save", json!({"id": ali, "name": "تعديل"})).contains("المدير"));

    // الموظف يرى أثر عمله فوراً قبل المزامنة
    assert_eq!(qty_of(&e, &rice), 46_000);

    call(&e, "sync", json!({}));
    assert_eq!(call(&e, "status", json!({}))["pending"], 0);
    assert_eq!(qty_of(&m, &rice), 46_000);
    let a = customer_by_name(&m, "علي");
    assert_eq!((a["total"]["SYP"].as_i64().unwrap(), a["total"]["USD"].as_i64().unwrap()), (2_700_000, 1_500));
    assert_eq!(customer_by_name(&m, "منى")["total"]["SYP"], 900_000);
    let sales = call(&m, "sales", json!({}));
    assert_eq!(sales[0]["by"], "سامر");

    // المدير يغيّر السعر ويلغي بيعاً → يصل للموظف
    call(&m, "item_save", json!({"id": rice, "name": "رز مصري", "cur": "SYP", "price": "9500"}));
    let first_sale = sales.as_array().unwrap().iter().find(|s| s["customer_name"] == "علي").unwrap()["id"].clone();
    call(&m, "void", json!({"id": first_sale}));
    call(&e, "sync", json!({}));
    assert_eq!(snapshot(&e), snapshot(&m));
    assert_eq!(qty_of(&e, &rice), 49_000);

    // الأجهزة المربوطة، ثم إيقاف الجهاز
    let devs = call(&m, "devices", json!({}));
    assert_eq!(devs[0]["name"], "سامر");
    assert!(devs[0]["last_seen"].as_i64().is_some());
    call(&m, "device_revoke", json!({"id": devs[0]["id"]}));
    assert!(err(&e, "sync", json!({})).contains("أوقف"));
}

/// خطأ في استقبال اتصال (يحدث على ويندوز إن انقطع الطرف الآخر، وقد يغلق أندرويد منافذ برنامج مجمّد) لا يوقف خادم المدير
#[cfg(target_os = "linux")]
#[test]
fn manager_server_comes_back_after_a_socket_error() {
    use std::os::fd::{FromRawFd, IntoRawFd};
    let m = manager(48350);
    let tea = item(&m, "شاي", "SYP", "20000", "10");
    let e = pair(&m, "موظف");
    // يُغلق منفذ الخادم من خارجه: نبحث عن رقمه بين ملفات هذه العملية
    let port = call(&m, "status", json!({}))["server_port"].as_u64().unwrap();
    let tcp = std::fs::read_to_string("/proc/net/tcp").unwrap();
    let inode = tcp.lines().map(|l| l.split_whitespace().collect::<Vec<_>>()).find(|c| c[1].ends_with(&format!(":{port:04X}")) && c[3] == "0A").unwrap()[9];
    let is_listener = |f: &std::fs::DirEntry| std::fs::read_link(f.path()).is_ok_and(|l| l.to_string_lossy() == format!("socket:[{inode}]"));
    let fd = std::fs::read_dir("/proc/self/fd").unwrap().flatten().find(is_listener).unwrap().file_name().to_string_lossy().parse().unwrap();
    let sock = unsafe { std::net::TcpStream::from_raw_fd(fd) };
    sock.shutdown(std::net::Shutdown::Both).unwrap();
    let _ = sock.into_raw_fd(); // يغلقه صاحبه

    call(&e, "sale", json!({"debt": false, "lines": [{"item": tea, "qty": "4"}]}));
    for _ in 0..50 {
        if e.call("sync", json!({})).is_ok() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    assert_eq!(qty_of(&m, &tea), 6_000, "لم يعد خادم المدير");
}

#[test]
fn offline_employee_and_two_employees_converge() {
    let m = manager(48300);
    let tea = item(&m, "شاي", "SYP", "20000", "10");
    let e1 = pair(&m, "موظف ١");
    let e2 = pair(&m, "موظف ٢");

    // الموظفان يبيعان الصنف نفسه بلا اتصال (عنوان خاطئ)
    let good = e1.store.lock().unwrap().meta("manager_addr").unwrap();
    for e in [&e1, &e2] {
        e.store.lock().unwrap().set_meta("manager_addr", "127.0.0.1:1").unwrap();
        e.store.lock().unwrap().set_meta("shop_id", "غير-موجود").unwrap(); // لا يجد المدير بالبحث
    }
    call(&e1, "sale", json!({"debt": false, "lines": [{"item": tea, "qty": "4"}]}));
    call(&e2, "sale", json!({"debt": false, "lines": [{"item": tea, "qty": "3"}]}));
    call(&m, "sale", json!({"debt": false, "lines": [{"item": tea, "qty": "1"}]}));
    assert!(err(&e1, "sync", json!({})).contains("الواي فاي"));
    assert_eq!(call(&e1, "status", json!({}))["pending"], 1);
    assert_eq!(qty_of(&e1, &tea), 6_000);

    // عاد الاتصال
    let shop = m.store.lock().unwrap().meta("shop_id").unwrap();
    for e in [&e1, &e2] {
        e.store.lock().unwrap().set_meta("manager_addr", &good).unwrap();
        e.store.lock().unwrap().set_meta("shop_id", &shop).unwrap();
        call(e, "sync", json!({}));
    }
    call(&e1, "sync", json!({}));
    assert_eq!(qty_of(&m, &tea), 2_000);
    assert_eq!(snapshot(&e1), snapshot(&m));
    assert_eq!(snapshot(&e2), snapshot(&m));
    assert_eq!(call(&m, "sales", json!({})).as_array().unwrap().len(), 3);
}

#[test]
fn manager_rejects_forbidden_ops_from_employee() {
    let m = manager(48400);
    let x = item(&m, "صابون", "SYP", "5000", "5");
    let e = pair(&m, "موظف");
    // جهاز موظف معدّل يحاول تسجيل عمليات ممنوعة مباشرة في قاعدته
    {
        let st = e.store.lock().unwrap();
        st.record(mohasib_core::ops::Op::ItemSave { id: x.clone(), name: "مجاني".into(), unit: "قطعة".into(), cur: mohasib_core::ops::Cur::SYP, price: 0, barcode: String::new(), min_qty: 0, more: Default::default() }).unwrap();
        st.record(mohasib_core::ops::Op::StockSet { item: x.clone(), qty: 999_000, wh: None }).unwrap();
    }
    assert_eq!(qty_of(&e, &x), 999_000);
    call(&e, "sync", json!({}));
    // رُفضت عند المدير وأُزيلت من جهاز الموظف
    assert_eq!(qty_of(&m, &x), 5_000);
    assert_eq!(qty_of(&e, &x), 5_000);
    assert_eq!(call(&e, "status", json!({}))["pending"], 0);
    let items = call(&e, "items", json!({}));
    assert_eq!(items[0]["name"], "صابون");
}

#[test]
fn pairing_code_rules() {
    let m = manager(48500);
    let e = App::open(&tmp(), 0).unwrap();
    assert!(err(&e, "pair_join", json!({"code": "abc", "name": "x"})).contains("غير صحيح"));
    let code = call(&m, "pair_code", json!({}))["code"].as_str().unwrap().to_string();
    assert!(err(&e, "pair_join", json!({"code": code, "name": " "})).contains("اسمك"));
    // رمز منتهي الصلاحية
    m.store.lock().unwrap().set_meta("pair_exp", "1").unwrap();
    assert!(err(&e, "pair_join", json!({"code": code, "name": "سامر"})).contains("صلاحية"));
    // رمز جديد يُبطل القديم
    let code2 = call(&m, "pair_code", json!({}))["code"].as_str().unwrap().to_string();
    assert!(err(&e, "pair_join", json!({"code": code, "name": "سامر"})).contains("مفتاح"));
    call(&e, "pair_join", json!({"code": code2, "name": "سامر"}));
    assert!(err(&e, "pair_join", json!({"code": code2, "name": "سامر"})).contains("مسبقاً"));
    // الرمز لجهاز واحد: جهاز ثانٍ يُرفض ولو لم تنتهِ المهلة
    let f = App::open(&tmp(), 0).unwrap();
    assert!(err(&f, "pair_join", json!({"code": code2, "name": "علي"})).contains("استُعمل لجهاز آخر"));
    // ضاع رد المدير في الشبكة: الجهاز نفسه يعيد المحاولة بالرمز نفسه ويعمل
    e.store.lock().unwrap().del_meta("role").unwrap();
    call(&e, "pair_join", json!({"code": code2, "name": "سامر"}));
    call(&e, "sync", json!({}));
    assert_eq!(call(&m, "devices", json!({})).as_array().unwrap().len(), 1);
    // رمز جديد يبدأ من جديد
    let code3 = call(&m, "pair_code", json!({}))["code"].as_str().unwrap().to_string();
    call(&f, "pair_join", json!({"code": code3, "name": "علي"}));
    assert_eq!(call(&m, "devices", json!({})).as_array().unwrap().len(), 2);
}

#[test]
fn backup_restore_on_new_device_and_employee_recovery() {
    let m = manager(48600);
    let soap = item(&m, "صابون", "USD", "1.25", "100");
    let e = pair(&m, "سامر");
    call(&m, "sale", json!({"debt": true, "new_customer": {"name": "ريم", "phone": ""}, "lines": [{"item": soap, "qty": "10"}]}));
    call(&e, "sync", json!({}));

    let backup = call(&m, "backup_export", json!({}));
    assert!(backup["name"].as_str().unwrap().starts_with("mohasib-") && backup["name"].as_str().unwrap().ends_with(".mhb"));

    // استعادة على جهاز جديد (ضاع الهاتف)
    let fresh = App::open(&tmp(), 48650).unwrap();
    assert!(err(&e, "backup_import", json!({"data": backup["data"]})).contains("المدير"));
    assert!(err(&fresh, "backup_import", json!({"data": "aGVsbG8="})).contains("ليس نسخة"));
    let st = call(&fresh, "backup_import", json!({"data": backup["data"]}));
    assert_eq!(st["role"], "manager");
    assert_eq!(st["shop_name"], "محل الأمل");
    assert_eq!(snapshot(&fresh), snapshot(&m));
    assert_eq!(call(&fresh, "devices", json!({}))[0]["name"], "سامر");

    // بعد النسخة: الموظف باع، والمدير الأصلي يستعيد النسخة الأقدم
    call(&e, "sale", json!({"debt": false, "lines": [{"item": soap, "qty": "5"}]}));
    call(&e, "sync", json!({}));
    assert_eq!(qty_of(&m, &soap), 85_000);
    let epoch = m.store.lock().unwrap().meta("epoch");
    call(&m, "backup_import", json!({"data": backup["data"]}));
    // رجع للنسخة (رقم سجل جديد). قد تكون مزامنة الموظف التلقائية أعادت البيع المفقود فوراً
    assert_ne!(m.store.lock().unwrap().meta("epoch"), epoch);
    assert!([85_000, 90_000].contains(&qty_of(&m, &soap)));
    // الموظف يكتشف التغيير ويعيد رفع ما فُقد
    call(&e, "sync", json!({}));
    assert_eq!(qty_of(&m, &soap), 85_000);
    assert_eq!(snapshot(&e), snapshot(&m));
    assert_eq!(call(&m, "sales", json!({})).as_array().unwrap().len(), 2);
}

#[test]
fn many_ops_sync_in_pages() {
    let m = manager(48700);
    let x = item(&m, "علكة", "SYP", "100", "0");
    for _ in 0..1200 {
        call(&m, "stock_add", json!({"item": x, "qty": "1"}));
    }
    let e = pair(&m, "موظف");
    assert_eq!(qty_of(&e, &x), 1_200_000);
}


#[test]
fn outdated_employee_is_told_to_update() {
    let m = manager(48700);
    let e = pair(&m, "قديم");
    let (dev, key) = {
        let s = e.store.lock().unwrap();
        (s.device_id(), s.meta("dev_key").unwrap())
    };
    // طلب بصيغة الإصدار 2.0: بلا رقم بروتوكول
    let old = json!({"epoch": null, "since": 0, "ops": []}).to_string();
    let body = mohasib_core::crypto::seal(&key, &dev, old.as_bytes()).unwrap();
    let res = mohasib_core::sync::handle_sync(&m.store.lock().unwrap(), &body);
    let (code, msg) = res.expect_err("كان يجب أن يُرفض");
    assert_eq!(code, 426);
    assert!(msg.contains("حدّثه"), "{msg}");
}

/// كل جداول الحالة صفاً صفاً
fn state_dump(app: &Arc<App>) -> Vec<(String, Vec<Value>)> {
    let st = app.store.lock().unwrap();
    let tables = st.rows("SELECT name FROM sqlite_master WHERE type='table' AND name NOT IN ('ops','meta','devices') AND name NOT LIKE 'sqlite_%' ORDER BY name", []).unwrap();
    tables.iter().map(|t| t["name"].as_str().unwrap().to_string()).map(|t| (t.clone(), st.rows(&format!("SELECT * FROM {t} ORDER BY rowid"), []).unwrap())).collect()
}

/// علامة في جدول حالة: تختفي إن أُعيد البناء، وتبقى إن طُبّق الجديد وحده
fn mark(app: &Arc<App>) {
    app.store.lock().unwrap().set_setting("_mark", "1").unwrap();
}

fn unmark(app: &Arc<App>) -> bool {
    let st = app.store.lock().unwrap();
    let kept = st.setting("_mark").is_some();
    st.conn.execute("DELETE FROM settings WHERE k='_mark'", []).unwrap();
    kept
}

/// موظفان يعملان دون اتصال مع المدير: الحالة التي تُطبَّق بالتدريج هي نفسها حالة إعادة البناء من السجل، بكل جداولها
#[test]
fn incremental_sync_equals_full_rebuild() {
    let m = manager(48900);
    let mut seed = 5_410_2026u64;
    let mut rnd = |n: u64| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) % n
    };
    let items: Vec<String> = (0..5).map(|k| item(&m, &format!("مادة {k}"), if k % 2 == 0 { "SYP" } else { "USD" }, "12.5", "40")).collect();
    let c = call(&m, "customer_save", json!({"name": "زبون", "kind": "customer"}))["id"].as_str().unwrap().to_string();
    let staff = call(&m, "staff_save", json!({"name": "علي", "pin": "1111", "perms": ["return", "discount", "delete", "edit", "expense"]}))["id"].as_str().unwrap().to_string();
    let es = [pair(&m, "الأول"), pair(&m, "الثاني")];
    call(&es[1], "login", json!({"staff": staff, "pin": "1111"}));
    // الموظف «دون اتصال»: مسار يرفضه المدير فوراً، فلا تصل المزامنة التلقائية ولا ينتظر الاختبار البحث على الشبكة
    let addr = es[0].store.lock().unwrap().meta("manager_addr").unwrap();
    let off = format!("{addr}/off");
    let online = |e: &Arc<App>, on: bool| e.store.lock().unwrap().set_meta("manager_addr", if on { &addr } else { &off }).unwrap();
    let (mut fast, mut full) = (0, 0);
    let mut docs: Vec<Vec<String>> = vec![vec![]; 3];
    for round in 0..60 {
        for (who, app) in [&m, &es[0], &es[1]].into_iter().enumerate() {
            if who > 0 {
                online(app, false);
            }
            for _ in 0..rnd(4) {
                let i = &items[rnd(5) as usize];
                let line = json!([{"item": i, "qty": format!("{}.5", rnd(5))}]);
                let old = docs[who].get(rnd(1 << 20) as usize % docs[who].len().max(1)).cloned().unwrap_or_default();
                let r = match rnd(9) {
                    0..=2 => app.call("sale", json!({"lines": line, "force": true})),
                    3 => app.call("sale", json!({"customer": c, "debt": true, "lines": line, "force": true})),
                    4 => app.call("payment", json!({"customer": c, "cur": "SYP", "amount": "3"})),
                    5 => app.call("void", json!({"id": old, "force": true})),
                    6 => app.call("sale", json!({"replaces": old, "lines": line, "force": true})),
                    7 if who == 0 => app.call("purchase", json!({"lines": [{"item": i, "qty": "7", "price": format!("{}", rnd(20))}], "force": true})),
                    7 => app.call("sale_return", json!({"id": old, "lines": [{"item": i, "qty": "0.5"}]})),
                    _ if who == 0 => app.call("item_save", json!({"id": i, "price": format!("{}", 10 + rnd(9))})),
                    _ => app.call("customer_save", json!({"name": format!("زبون {round}-{who}"), "kind": "customer"})),
                };
                if let Some(d) = r.ok().and_then(|v| v["id"].as_str().map(String::from)) {
                    docs[who].push(d);
                }
            }
        }
        for e in &es {
            online(e, true);
            if rnd(4) == 0 {
                continue; // يبقى بلا مزامنة هذه الجولة
            }
            mark(e);
            call(e, "sync", json!({}));
            if unmark(e) { fast += 1 } else { full += 1 }
            let now = state_dump(e);
            e.store.lock().unwrap().rebuild().unwrap();
            for (a, b) in now.iter().zip(state_dump(e)) {
                assert_eq!(*a, b, "الجولة {round}");
            }
        }
    }
    assert!(fast > 15 && full > 15, "المساران لم يُختبرا: تدريجي {fast}، كامل {full}");
    for e in &es {
        call(e, "sync", json!({}));
        call(e, "sync", json!({}));
        assert_eq!(state_dump(e), state_dump(&m));
    }
}

/// صفحات كثيرة مع عمليات معلّقة: بناء واحد في آخرها، وإن انقطعت تُبنى الحالة قبل أول قراءة وعند الفتح
#[test]
fn many_pages_and_interrupted_sync() {
    let m = manager(48910);
    let soap = item(&m, "صابون", "SYP", "10", "100");
    let dir = tmp();
    let e = App::open(&dir, 0).unwrap();
    call(&e, "pair_join", json!({"code": call(&m, "pair_code", json!({}))["code"], "name": "سامر"}));
    let addr = e.store.lock().unwrap().meta("manager_addr").unwrap();
    e.store.lock().unwrap().set_meta("manager_addr", "127.0.0.1:1").unwrap();
    call(&e, "sale", json!({"lines": [{"item": soap, "qty": "3"}]}));
    for i in 0..1100 {
        call(&m, "customer_save", json!({"name": format!("زبون {i}"), "kind": "customer"}));
    }
    e.store.lock().unwrap().set_meta("manager_addr", &addr).unwrap();
    call(&e, "sync", json!({}));
    assert_eq!(e.store.lock().unwrap().meta("stale"), None);
    assert_eq!(state_dump(&e), state_dump(&m));

    // انقطع بعد صفحة: السجل فيه ما ليس في الحالة
    let broken = |e: &Arc<App>| {
        let st = e.store.lock().unwrap();
        st.conn.execute_batch("DELETE FROM customers; UPDATE items SET qty=0").unwrap();
        st.set_meta("stale", "1").unwrap();
    };
    broken(&e);
    assert_eq!(qty_of(&e, &soap), 97_000);
    assert_eq!(state_dump(&e), state_dump(&m));
    broken(&e);
    drop(e);
    let st = mohasib_core::store::Store::open(&dir.join("mohasib.db")).unwrap();
    assert_eq!((st.meta("stale"), st.int("SELECT COUNT(*) FROM customers", []).unwrap()), (None, 1100));
}
