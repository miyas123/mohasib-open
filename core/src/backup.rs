//! Backup: one compressed file with the whole log and the keys of paired devices. It is not encrypted.
//!
//! النسخة الاحتياطية: ملف واحد مضغوط فيه سجل العمليات كاملاً ومفاتيح الأجهزة المربوطة.

use std::io::{Read, Write};

use serde::{Deserialize, Serialize};

use crate::ops::{now_ms, Envelope};
use crate::store::{Role, Store};

type R<T> = Result<T, String>;

const FORMAT: &str = "mohasib-backup";

#[derive(Serialize, Deserialize)]
struct Device {
    id: String,
    name: String,
    key: String,
    revoked: bool,
    added: i64,
}

#[derive(Serialize, Deserialize)]
struct Backup {
    fmt: String,
    v: u32,
    at: i64,
    shop_id: String,
    device_id: String,
    device_name: String,
    devices: Vec<Device>,
    ops: Vec<Envelope>,
}

/// Date as `YYYY-MM-DD`, UTC+3.
///
/// تاريخ بصيغة YYYY-MM-DD (بتوقيت سوريا UTC+3).
pub fn date_string(ms: i64) -> String {
    let days = (ms + 3 * 3600 * 1000).div_euclid(86_400_000);
    // خوارزمية Howard Hinnant لتحويل الأيام إلى تاريخ
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{y:04}-{m:02}-{d:02}")
}

/// Makes a backup of the manager's device: a file name and its bytes.
pub fn export(store: &Store) -> R<(String, Vec<u8>)> {
    if store.role() != Some(Role::Manager) {
        return Err("النسخ الاحتياطي من جهاز المدير".into());
    }
    let mut st = store.conn.prepare("SELECT id,name,key,revoked,added FROM devices").map_err(|e| e.to_string())?;
    let devices = st
        .query_map([], |r| Ok(Device { id: r.get(0)?, name: r.get(1)?, key: r.get(2)?, revoked: r.get::<_, i64>(3)? != 0, added: r.get(4)? }))
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    let b = Backup {
        fmt: FORMAT.into(),
        v: 1,
        at: now_ms(),
        shop_id: store.meta("shop_id").unwrap_or_default(),
        device_id: store.device_id(),
        device_name: store.device_name(),
        devices,
        ops: store.all_ops()?,
    };
    let json = serde_json::to_vec(&b).map_err(|e| e.to_string())?;
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::best());
    gz.write_all(&json).map_err(|e| e.to_string())?;
    let data = gz.finish().map_err(|e| e.to_string())?;
    Ok((format!("mohasib-{}.mhb", date_string(b.at)), data))
}

/// Replaces all data of this device with a backup, and makes it the manager's device.
///
/// يستبدل كل بيانات هذا الجهاز بالنسخة، ويصبح هو جهاز المدير.
pub fn import(store: &Store, data: &[u8]) -> R<()> {
    if store.role() == Some(Role::Employee) {
        return Err("الاستعادة على جهاز المدير فقط".into());
    }
    let mut json = Vec::new();
    flate2::read::GzDecoder::new(data)
        .take(512 * 1024 * 1024)
        .read_to_end(&mut json)
        .map_err(|_| "الملف ليس نسخة احتياطية من محاسب")?;
    let b: Backup = serde_json::from_slice(&json).map_err(|_| "الملف ليس نسخة احتياطية من محاسب")?;
    if b.fmt != FORMAT {
        return Err("الملف ليس نسخة احتياطية من محاسب".into());
    }
    if b.v > 1 {
        return Err("هذه النسخة من إصدار أحدث. حدّث البرنامج أولاً".into());
    }
    store.tx(|s| {
        s.conn.execute_batch("DELETE FROM ops; DELETE FROM devices;").map_err(|e| e.to_string())?;
        s.set_meta("role", "manager")?;
        s.set_meta("shop_id", &b.shop_id)?;
        s.set_meta("device_id", &b.device_id)?;
        s.set_meta("device_name", &b.device_name)?;
        s.set_meta("epoch", &crate::sync::new_epoch())?; // يُعلم أجهزة الموظفين بإعادة المطابقة
        s.set_meta("last_backup", &b.at.to_string())?;
        s.del_meta("pair_key")?;
        for d in &b.devices {
            s.conn
                .execute(
                    "INSERT INTO devices(id,name,key,revoked,added) VALUES(?1,?2,?3,?4,?5)",
                    rusqlite::params![d.id, d.name, d.key, d.revoked as i64, d.added],
                )
                .map_err(|e| e.to_string())?;
        }
        for env in &b.ops {
            if !s.has_op(&env.id)? {
                s.insert(env, true)?;
            }
        }
        s.rebuild()
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn dates() {
        assert_eq!(super::date_string(0), "1970-01-01");
        assert_eq!(super::date_string(1_766_102_400_000), "2025-12-19"); // 00:00 UTC
        assert_eq!(super::date_string(1_766_163_600_000), "2025-12-19"); // 17:00 UTC = 20:00 دمشق
        assert_eq!(super::date_string(1_766_179_800_000), "2025-12-20"); // 21:30 UTC = 00:30 دمشق
    }
}
