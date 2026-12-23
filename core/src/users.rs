//! Who is working on the device now, and what they may do.
//!
//! من يعمل على الجهاز الآن وما يُسمح له به.
//! جهاز المدير: صاحب المحل بكل الصلاحيات (ورمز دخول اختياري يبقى على الجهاز وحده)، أو موظف داخل برمزه.
//! جهاز الموظف: صلاحيات الموظف الداخل برمزه، وإلا البيع والقبض فقط. والمدير يفحصها ثانيةً عند الاستلام (sync.rs).

use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::ops::random_bytes;
use crate::store::{Role, Store, R};

/// Permissions the manager can give to a staff member.
///
/// الصلاحيات التي يمنحها المدير للموظف
pub const PERMS: &[&str] = &["price", "discount", "purchase", "return", "edit", "delete", "expense", "reports"];

const ROUNDS: usize = 20_000;

/// The current user. `manager`: all commands. `boss`: sees costs and profits.
#[derive(Clone, Default)]
pub struct User {
    /// صاحب المحل أو مدير على جهاز المدير: كل الأوامر
    pub manager: bool,
    /// يرى التكلفة والربح
    pub boss: bool,
    /// (معرّف، اسم) الموظف الداخل برمزه
    pub staff: Option<(String, String)>,
    pub perms: Vec<String>,
    /// مستودعه وصندوقه الافتراضيان
    pub wh: String,
    pub cash: String,
}

impl User {
    /// Whether the user has a permission; an empty one is always allowed.
    pub fn can(&self, perm: &str) -> bool {
        self.manager || self.boss || perm.is_empty() || self.perms.iter().any(|p| p == perm)
    }
    /// Like [`User::can`], with an error text for the user.
    pub fn need(&self, perm: &str) -> R<()> {
        if self.can(perm) {
            Ok(())
        } else {
            Err(match perm {
                "price" => "لا تملك صلاحية تعديل السعر",
                "discount" => "لا تملك صلاحية الخصم",
                _ => "لا تملك صلاحية هذا الإجراء. اطلبها من المدير",
            }
            .into())
        }
    }
}

fn digest(pin: &str, salt: &str) -> String {
    let mut h = Sha256::digest(format!("mohasib-pin|{salt}|{pin}"));
    for _ in 0..ROUNDS {
        h = Sha256::digest(h);
    }
    h.iter().map(|b| format!("{b:02x}")).collect()
}

/// Checks a PIN of 4 to 8 digits and returns it as `salt$hash`.
///
/// رمز من 4 إلى 8 أرقام، يُحفظ مجزّأً
pub fn hash_pin(pin: &str) -> R<String> {
    let pin = crate::money::normalize(pin.trim());
    if !(4..=8).contains(&pin.len()) || !pin.bytes().all(|b| b.is_ascii_digit()) {
        return Err("الرمز من 4 إلى 8 أرقام".into());
    }
    let salt: String = random_bytes::<8>().iter().map(|b| format!("{b:02x}")).collect();
    Ok(format!("{salt}${}", digest(&pin, &salt)))
}

/// Compares a PIN with its stored hash.
pub fn check_pin(pin: &str, stored: &str) -> bool {
    stored.split_once('$').is_some_and(|(salt, h)| digest(&crate::money::normalize(pin.trim()), salt) == h)
}

fn staff_row(s: &Store, id: &str) -> R<Option<Value>> {
    s.row("SELECT id,name,manager,perms,wh,cash,pin FROM staff WHERE id=?1 AND active=1 AND pin<>''", [id])
}

/// Permission of an active staff member, for checking what arrives from their device.
///
/// صلاحيات موظف فعّال (للمدير عند استلام عملياته)
pub fn staff_can(s: &Store, id: &str, perm: &str) -> bool {
    staff_row(s, id).ok().flatten().is_some_and(|r| {
        perm.is_empty() || r["manager"].as_i64() == Some(1) || r["perms"].as_str().unwrap_or_default().split(',').any(|p| p == perm)
    })
}

/// The current user. `session`: the signed-in staff id. `locked`: the owner's PIN has not been entered.
///
/// المستخدم الحالي. session: معرّف الموظف الداخل على هذا الجهاز، locked: الجهاز مقفل برمز المدير
pub fn current(s: &Store, session: Option<&str>, locked: bool) -> R<User> {
    let on_manager = match s.role() {
        None => return Err("أكمل إعداد البرنامج أولاً".into()),
        Some(r) => r == Role::Manager,
    };
    if let Some(r) = session.map(|id| staff_row(s, id)).transpose()?.flatten() {
        let t = |k: &str| r[k].as_str().unwrap_or_default().to_string();
        let boss = r["manager"].as_i64() == Some(1);
        return Ok(User {
            manager: boss && on_manager,
            boss,
            staff: Some((t("id"), t("name"))),
            perms: t("perms").split(',').filter(|x| !x.is_empty()).map(String::from).collect(),
            wh: t("wh"),
            cash: t("cash"),
        });
    }
    if on_manager && locked {
        return Err("اختر اسمك وأدخل رمز الدخول".into());
    }
    Ok(User { manager: on_manager, boss: on_manager, ..Default::default() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pins() {
        let h = hash_pin("١٢٣٤").unwrap();
        assert!(check_pin("1234", &h) && !check_pin("1235", &h) && !check_pin("1234", ""));
        assert_ne!(h, hash_pin("1234").unwrap());
        assert!(hash_pin("123").is_err() && hash_pin("12a4").is_err());
    }
}
