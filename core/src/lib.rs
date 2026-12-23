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
