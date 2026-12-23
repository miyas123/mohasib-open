//! Use the accounting core as a library, without the UI:  cargo run -p mohasib-core --example quickstart
//! استعمال نواة المحاسبة مكتبةً في برنامجك، بلا الواجهة.
use mohasib_core::App;
use serde_json::json;

fn main() -> Result<(), String> {
    let dir = std::env::temp_dir().join(format!("mohasib-quickstart-{}", mohasib_core::ops::new_id()));
    // Everything lives in one SQLite file in this folder. The second argument is the local sync port.
    let app = App::open(&dir, 47999)?;
    app.call("setup_manager", json!({"shop_name": "My shop", "name": "Owner"}))?;
    app.call("settings", json!({"rate": "13000"}))?; // pounds per dollar

    // Each call is the same command the UI sends. Amounts are text: "1.5" and "١٫٥" both work.
    let tea = app.call("item_save", json!({"name": "Tea", "cur": "USD", "price": "3", "cost": "2", "qty": "10"}))?;
    let ali = app.call("customer_save", json!({"name": "Ali"}))?;
    app.call("sale", json!({"customer": ali["id"], "debt": true, "lines": [{"item": tea["id"], "qty": "4"}]}))?;

    let left = app.call("items", json!({}))?[0]["qty"].as_i64().unwrap_or(0);
    let trial = app.call("report", json!({"name": "trial"}))?;
    println!("tea left: {}", left / 1000); // quantities are stored ×1000, amounts ×100
    println!("books balanced: {}", trial["report"]["balanced"]);
    assert_eq!((left, &trial["report"]["balanced"]), (6_000, &json!(true)));
    std::fs::remove_dir_all(&dir).map_err(|e| e.to_string())
}
