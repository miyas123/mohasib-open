//! أسعار العملات من ملف عام، والنسخة اليومية على الجهاز، واستعادة جهاز المدير الضائع مع استمرار الموظف على الواي فاي.

use std::sync::{Arc, Mutex};

use base64::{engine::general_purpose::STANDARD as B64, Engine};
use mohasib_core::auto::Config;
use mohasib_core::App;
use serde_json::{json, Value};

fn temp(name: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("mohasib-{name}-{}", mohasib_core::ops::new_id()))
}

fn app(port: u16, cfg: Config) -> Arc<App> {
    App::open_with(&temp("local"), port, Config { auto: false, ..cfg }).unwrap()
}

fn call(a: &Arc<App>, cmd: &str, args: Value) -> Value {
    a.call(cmd, args.clone()).unwrap_or_else(|e| panic!("{cmd} {args}: {e}"))
}

fn sell_something(a: &Arc<App>, name: &str) {
    let id = call(a, "item_save", json!({"name": name, "cur": "SYP", "price": "1000", "qty": "50", "cost": "700"}))["id"].clone();
    call(a, "sale", json!({"lines": [{"item": id, "qty": "2"}]}));
}

fn count(a: &Arc<App>, cmd: &str) -> usize {
    call(a, cmd, json!({})).as_array().unwrap().len()
}

/// العملة المربوطة بالدولار تتبع السوق، والثابتة لا تتحرك، وسعر الليرة لا يؤخذ من هذا الملف
#[test]
fn world_rates_follow_the_market_unless_fixed() {
    let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
    let url = format!("http://{}/fx", server.server_addr().to_ip().unwrap());
    let lira = Arc::new(Mutex::new(43.0));
    let l = lira.clone();
    std::thread::spawn(move || {
        for r in server.incoming_requests() {
            let _ = r.respond(tiny_http::Response::from_string(json!({"usd": {"try": *l.lock().unwrap(), "eur": 0.85, "syp": 11000.0, "btc": 0.00001}}).to_string()));
        }
    });
    let m = app(46510, Config { fx_urls: vec![url], ..Default::default() });
    call(&m, "setup_manager", json!({"shop_name": "محل", "name": "مدير"}));
    let before = call(&m, "status", json!({}))["rate"].clone();
    let list = call(&m, "currencies_live", json!({}));
    let live = |c: &str| list["all"].as_array().unwrap().iter().find(|x| x["code"] == c).unwrap()["live"].as_i64().unwrap();
    assert_eq!((live("TRY"), live("SYP")), (43_000_000, 0));
    call(&m, "currency_save", json!({"code": "TRY", "auto": true}));
    call(&m, "currency_save", json!({"code": "EUR", "per": "0.9"}));
    *lira.lock().unwrap() = 44.5;
    let list = call(&m, "currencies_live", json!({}));
    let per = |c: &str| list["mine"].as_array().unwrap().iter().find(|x| x["code"] == c).unwrap()["per"].as_i64().unwrap();
    assert_eq!((per("TRY"), per("EUR")), (44_500_000, 900_000));
    assert_eq!(call(&m, "status", json!({}))["rate"], before);
}

#[test]
fn daily_copy_on_this_device_can_be_restored() {
    let dir = temp("daily");
    let a = app(48860, Config { backup_dir: Some(dir.clone()), ..Default::default() });
    call(&a, "setup_manager", json!({"shop_name": "محل", "name": "أحمد"}));
    sell_something(&a, "سكر");
    a.auto.local_backup(&a.store, false).unwrap();
    let file = dir.join(format!("auto-{}.mhb", mohasib_core::backup::date_string(mohasib_core::ops::now_ms())));
    let first = std::fs::read(&file).unwrap();
    sell_something(&a, "رز");
    a.auto.local_backup(&a.store, false).unwrap();
    assert_eq!(std::fs::read(&file).unwrap(), first, "ليس قبل ساعتين");
    let st = call(&a, "local_backup", json!({}));
    assert!(st["daily_backup"]["at"].is_i64() && st["daily_backup"]["error"].is_null(), "{st}");
    let second = std::fs::read(&file).unwrap();
    assert_ne!(second, first);
    let b = app(48870, Config::default());
    call(&b, "backup_import", json!({"data": B64.encode(second)}));
    assert_eq!(count(&b, "sales"), 2);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// ضاع جهاز المدير فاستُعيدت نسخة من ملف على جهاز جديد: يكمل الموظف معه بلا ربط جديد، ويصل إليه ما باعه بعد النسخة
#[test]
fn employee_continues_with_the_restored_manager() {
    let m = app(48790, Config::default());
    call(&m, "setup_manager", json!({"shop_name": "محل", "name": "مدير"}));
    sell_something(&m, "سكر");
    let e = app(0, Config::default());
    call(&e, "pair_join", json!({"code": call(&m, "pair_code", json!({}))["code"], "name": "سامر"}));
    let data = call(&m, "backup_export", json!({}))["data"].clone();
    let id = call(&e, "items", json!({}))[0]["id"].clone();
    call(&e, "sale", json!({"lines": [{"item": id, "qty": "1"}]}));
    assert_eq!(call(&e, "sync", json!({}))["pending"], 0);

    let n = app(48800, Config::default());
    call(&n, "backup_import", json!({"data": data}));
    assert_eq!(count(&n, "sales"), 1);
    m.store.lock().unwrap().set_meta("shop_id", "lost").unwrap(); // الجهاز الضائع لا يُعثر عليه على الشبكة
    e.store.lock().unwrap().set_meta("manager_addr", "127.0.0.1:48800").unwrap();
    assert_eq!(call(&e, "sync", json!({}))["pending"], 0);
    assert_eq!(count(&n, "sales"), 2, "ومنه بيع الموظف بعد النسخة");
}

/// لا أمر في النواة لحساب أو مزامنة عبر الإنترنت أو نسخ سحابي
#[test]
fn no_online_commands_exist() {
    let m = app(48876, Config::default());
    call(&m, "setup_manager", json!({"shop_name": "محل", "name": "مدير"}));
    for cmd in ["online_on", "online_now", "online_code", "online_list", "online_restore", "services", "services_save", "rate_mode"] {
        assert!(m.call(cmd, json!({"code": "x", "mode": "auto_new"})).is_err(), "{cmd}");
    }
    let st = call(&m, "status", json!({}));
    assert!(st["cloud"].is_null(), "{st}");
}
