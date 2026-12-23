//! What the manager's device does by itself every minute: currency rates, and the daily copy in a folder of the device (Windows).
//! The network and files run while the database is unlocked.
//!
//! ما يعمل وحده على جهاز المدير كل دقيقة: أسعار العملات، والنسخة اليومية في مجلد هذا الجهاز (ويندوز).
//!
//! **أسعار العملات:** سعر كل عملة مقابل الدولار من ملف عام مفتوح يتحدّث كل يوم (fawazahmed0/currency-api، ترخيص CC0، بلا مفتاح ولا حساب).
//! طلب تنزيل فقط، لا يُرسل معه شيء. يُحفظ آخر ملف على الجهاز، وما يستعمله المحل منها وهو «مربوط بالدولار» يُسجَّل سعره الجديد عملية.
//! سعر الليرة السورية لا يؤخذ منه أبداً: فيه السعر الرسمي لا سعر السوق. يكتبه المدير.
//!
//! الشبكة والملفات تعمل دون قفل قاعدة البيانات، فلا تتجمّد الواجهة أثناءها.

use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use serde_json::{json, Value};

use crate::backup;
use crate::ops::{now_ms, Cur, Op, Rates};
use crate::store::{Role, Store};

type R<T> = Result<T, String>;

/// أسعار العملات (الملف نفسه على خادمين)
const FX_URLS: &[&str] =
    &["https://cdn.jsdelivr.net/npm/@fawazahmed0/currency-api@latest/v1/currencies/usd.min.json", "https://latest.currency-api.pages.dev/v1/currencies/usd.min.json"];
/// المصدر يتحدّث مرة كل يوم
const FX_EVERY_MS: i64 = 6 * 3_600_000;
/// وإن فشل: بعد دقيقتين
const RETRY_MS: i64 = 2 * 60_000;
const LOCAL_EVERY_MS: i64 = 2 * 60 * 60_000;
const LOCAL_KEEP: usize = 14;
/// الدورة التلقائية تستيقظ كل دقيقة (وفور أي تغيير)
pub(crate) const TICK: Duration = Duration::from_secs(60);

/// Settings of the background work.
pub struct Config {
    /// Where rates are downloaded from, tried in order.
    pub fx_urls: Vec<String>,
    /// Folder of the daily copy; `None` turns it off.
    ///
    /// مجلد النسخة اليومية على هذا الجهاز (ويندوز)
    pub backup_dir: Option<std::path::PathBuf>,
    /// Runs the work on a timer. Tests turn it off.
    ///
    /// تشغيل الدورة التلقائية في الخلفية (الاختبارات تطفئها لتتحكم بالتوقيت)
    pub auto: bool,
}

impl Default for Config {
    fn default() -> Self {
        // `MOHASIB_FX_URL`: مصدر أسعار آخر (للاختبارات)
        let fx_urls = std::env::var("MOHASIB_FX_URL").map(|u| vec![u]).unwrap_or_else(|_| FX_URLS.iter().map(|u| u.to_string()).collect());
        Config { fx_urls, backup_dir: None, auto: true }
    }
}

#[derive(Default)]
struct State {
    fx_tried: i64,
    /// آخر حالة حُفظت في مجلد هذا الجهاز ووقتها
    local: (String, i64),
    local_error: Option<String>,
}

/// The background work and its state.
pub struct Auto {
    pub cfg: Config,
    state: Mutex<State>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

impl Auto {
    /// Prepares the work; `App` runs it.
    pub fn new(cfg: Config) -> Arc<Auto> {
        Arc::new(Auto { cfg, state: Mutex::new(State::default()) })
    }

    /// حالة النسخة اليومية للواجهة
    pub(crate) fn status(&self) -> Value {
        let s = lock(&self.state);
        json!({
            "dir": self.cfg.backup_dir.as_ref().map(|d| d.display().to_string()),
            "at": Some(s.local.1).filter(|t| *t > 0),
            "error": s.local_error,
        })
    }

    /// Downloads the rates of all currencies, and records the new rate of those the shop set to follow the internet.
    ///
    /// يجلب سعر كل العملات ويحدّث المربوط منها بالدولار
    pub fn update_fx(&self, store: &Mutex<Store>) -> R<()> {
        lock(&self.state).fx_tried = now_ms();
        let agent = agent(Duration::from_secs(30));
        let get = |url: &String| -> Option<Rates> {
            let body = agent.get(url).call().ok()?.body_mut().read_to_vec().ok()?;
            let v: Value = serde_json::from_slice(&body).ok()?;
            let mut out = Rates::default();
            for (code, ..) in crate::currencies::ALL.iter().filter(|c| c.0 != "SYP" && c.0 != "USD") {
                if let Some(x) = v["usd"][code.to_lowercase()].as_f64().filter(|x| *x > 0.0 && *x < 1e9) {
                    out = out.with(Cur::parse(code).ok()?, ((x * 1e6).round() as i64).max(1));
                }
            }
            Some(out).filter(|r| !r.0.is_empty())
        };
        let Some(rates) = self.cfg.fx_urls.iter().find_map(get) else {
            lock(&self.state).fx_tried -= FX_EVERY_MS - RETRY_MS;
            return Err("تعذر الاتصال بالإنترنت. ستُعاد المحاولة تلقائياً".into());
        };
        let s = lock(store);
        s.set_meta("fx", &serde_json::to_string(&rates).map_err(|e| e.to_string())?)?;
        s.set_meta("fx_at", &now_ms().to_string())?;
        apply_fx(&s)
    }

    /// Writes today's copy: every two hours when something changed, or now with `force`.
    ///
    /// نسخة اليوم في مجلد هذا الجهاز: كل ساعتين إن تغيّر شيء، أو الآن (`force`)
    pub fn local_backup(&self, store: &Mutex<Store>, force: bool) -> R<()> {
        let Some(dir) = &self.cfg.backup_dir else { return Ok(()) };
        let data = {
            let st = lock(store);
            let now = mark(&st);
            let mut s = lock(&self.state);
            if st.role() != Some(Role::Manager) || !force && (s.local.0 == now || now_ms() - s.local.1 < LOCAL_EVERY_MS) {
                return Ok(());
            }
            s.local = (now, now_ms());
            backup::export(&st)?.1
        };
        let res = write_daily(dir, &data).map_err(|e| format!("تعذر الحفظ في مجلد النسخ: {e}"));
        lock(&self.state).local_error = res.as_ref().err().cloned();
        res
    }

    /// دورة واحدة على جهاز المدير. الأخطاء تظهر في الحالة.
    pub(crate) fn tick(&self, store: &Mutex<Store>) {
        if lock(store).role() != Some(Role::Manager) {
            return;
        }
        let tried = lock(&self.state).fx_tried;
        if now_ms() - tried >= FX_EVERY_MS {
            let _ = self.update_fx(store);
        }
        let _ = self.local_backup(store, false);
    }
}

// ring بدل aws-lc-rs: يُبنى لأندرويد وويندوز دون cmake. (مهمل في rustls لأنه بلا خوارزميات ما بعد الكم)
#[allow(deprecated)]
fn agent(timeout: Duration) -> ureq::Agent {
    let tls = ureq::tls::TlsConfig::builder()
        .unversioned_rustls_crypto_provider(Arc::new(rustls::crypto::ring::default_provider()))
        .build();
    ureq::Agent::config_builder().tls_config(tls).timeout_global(Some(timeout)).build().into()
}

/// يتغيّر بأي عملية جديدة أو جهاز جديد
fn mark(st: &Store) -> String {
    let n = |sql: &str| st.int(sql, []).unwrap_or(0);
    format!("{}-{}-{}", n("SELECT COUNT(*) FROM ops"), n("SELECT COUNT(*) FROM devices"), n("SELECT COUNT(*) FROM devices WHERE revoked=1"))
}

/// يكتب الملف كاملاً باسم مؤقت ثم يسمّيه، فلا تفسد نسخة سابقة إن انقطعت الكهرباء. ويحذف نسخه التلقائية القديمة وحدها
fn write_daily(dir: &Path, data: &[u8]) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let tmp = dir.join("auto.tmp");
    {
        let mut f = std::fs::File::create(&tmp)?;
        std::io::Write::write_all(&mut f, data)?;
        f.sync_all()?;
    }
    std::fs::rename(&tmp, dir.join(format!("auto-{}.mhb", backup::date_string(now_ms()))))?;
    let mut old: Vec<String> = std::fs::read_dir(dir)?
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| n.len() == "auto-2026-01-01.mhb".len() && n.starts_with("auto-") && n.ends_with(".mhb"))
        .collect();
    old.sort();
    for n in old.iter().rev().skip(LOCAL_KEEP) {
        std::fs::remove_file(dir.join(n))?;
    }
    Ok(())
}

/// The last rates downloaded, for all currencies.
///
/// آخر أسعار وصلت من الإنترنت لكل العملات
pub fn live_rates(s: &Store) -> Rates {
    s.meta("fx").and_then(|v| serde_json::from_str(&v).ok()).unwrap_or_default()
}

/// يسجّل السعر الجديد للعملات المربوطة بالدولار، إن تغيّر
fn apply_fx(s: &Store) -> R<()> {
    if s.role() != Some(Role::Manager) {
        return Ok(());
    }
    let live = live_rates(s);
    let mut new = Rates::default();
    for c in s.rows("SELECT code, per FROM currencies WHERE auto=1", [])? {
        if let Ok(cur) = Cur::parse(c["code"].as_str().unwrap_or_default()) {
            let per = live.per(cur);
            if per > 0 && c["per"].as_i64() != Some(per) {
                new = new.with(cur, per);
            }
        }
    }
    if !new.0.is_empty() {
        s.record(Op::RatesUpdate { rates: new })?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failed_download_is_retried_soon() {
        let a = Auto::new(Config { fx_urls: vec!["http://127.0.0.1:1/".into()], backup_dir: None, auto: false });
        assert!(a.update_fx(&Mutex::new(Store::open_memory().unwrap())).is_err());
        let left = lock(&a.state).fx_tried + FX_EVERY_MS - now_ms();
        assert!(left <= RETRY_MS, "{left}");
    }

    #[test]
    fn old_daily_copies_are_removed() {
        let dir = std::env::temp_dir().join(format!("mohasib-daily-{}", crate::ops::new_id()));
        std::fs::create_dir_all(&dir).unwrap();
        for d in 1..=20 {
            std::fs::write(dir.join(format!("auto-2020-01-{d:02}.mhb")), "x").unwrap();
        }
        std::fs::write(dir.join("mohasib-2020-01-01.mhb"), "حفظها المستخدم").unwrap();
        write_daily(&dir, b"new").unwrap();
        let left = std::fs::read_dir(&dir).unwrap().count();
        assert_eq!(left, LOCAL_KEEP + 1, "14 تلقائية وملف المستخدم");
        assert!(dir.join("mohasib-2020-01-01.mhb").exists() && dir.join("auto-2020-01-20.mhb").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
