//! البحث عن جهاز المدير على الشبكة (ملف مستقل: منفذ البحث واحد لكل عملية).

use std::sync::Arc;

use mohasib_core::App;
use serde_json::{json, Value};

fn tmp() -> std::path::PathBuf {
    std::env::temp_dir().join(format!("mohasib-test-{}", mohasib_core::ops::new_id()))
}

fn call(app: &Arc<App>, cmd: &str, args: Value) -> Value {
    app.call(cmd, args.clone()).unwrap_or_else(|e| panic!("{cmd} {args}: {e}"))
}

fn manager(port: u16) -> Arc<App> {
    let m = App::open(&tmp(), port).unwrap();
    call(&m, "setup_manager", json!({"shop_name": "محل", "name": "مدير"}));
    m
}

fn item(app: &Arc<App>, name: &str, cur: &str, price: &str, qty: &str) {
    call(app, "item_save", json!({"name": name, "cur": cur, "price": price, "qty": qty}));
}

fn pair(m: &Arc<App>, name: &str) -> Arc<App> {
    let code = call(m, "pair_code", json!({}))["code"].as_str().unwrap().to_string();
    let e = App::open(&tmp(), 0).unwrap();
    call(&e, "pair_join", json!({"code": code, "name": name}));
    e
}

#[test]
fn employee_finds_manager_after_address_change() {
    let m = manager(48800);
    let e = pair(&m, "موظف");
    // تغيّر عنوان المدير على الشبكة: الموظف يبحث عنه برسالة بث ويحدّث العنوان
    e.store.lock().unwrap().set_meta("manager_addr", "127.0.0.1:2").unwrap();
    item(&m, "خبز", "SYP", "3000", "1");
    call(&e, "sync", json!({}));
    assert_eq!(call(&e, "items", json!({})).as_array().unwrap().len(), 1);
    assert_ne!(e.store.lock().unwrap().meta("manager_addr").unwrap(), "127.0.0.1:2");
}
