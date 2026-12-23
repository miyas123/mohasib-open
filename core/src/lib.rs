//! Mohasib core: an offline, double-entry accounting library with stock, permissions, Wi-Fi sync and file backup.
//!
//! Everything goes through one function, [`App::call`]: a command name and JSON in, JSON out.
//!
//! ```no_run
//! use mohasib_core::App;
//! use serde_json::json;
//!
//! # fn main() -> Result<(), String> {
//! let app = App::open(std::path::Path::new("data"), 47321)?;
//! app.call("setup_manager", json!({"shop_name": "My shop", "name": "Owner"}))?;
//! let tea = app.call("item_save", json!({"name": "Tea", "cur": "USD", "price": "3", "cost": "2", "qty": "10"}))?;
//! app.call("sale", json!({"lines": [{"item": tea["id"], "qty": "4"}]}))?;
//! # Ok(())
//! # }
//! ```
//!
//! - Commands: `docs/API.md`. Design: `docs/ARCHITECTURE.md`.
//! - [`ops`] defines the operations in the log, [`store`] keeps the log, and [`post`] turns it into stock and journal entries.
//! - [`reports`] and [`views`] read the result; [`sync`] exchanges operations between devices.
//!
//! محاسب: نواة البرنامج (البيانات، القواعد، المزامنة على الواي فاي، النسخ الاحتياطي في ملف).

pub mod api;
pub mod chart;
pub mod auto;
pub mod backup;
pub mod crypto;
pub mod currencies;
mod demo;
pub mod money;
pub mod ops;
pub mod post;
pub mod reports;
pub mod store;
pub mod sync;
pub mod trade;
pub mod users;
pub mod views;

pub use api::App;
