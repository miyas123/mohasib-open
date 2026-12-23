//! غلاف Tauri: نافذة الواجهة + جسر إلى نواة محاسب. كل المنطق في mohasib-core.

use std::io::Write;
use std::sync::Arc;

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use mohasib_core::App;
use tauri::{Manager, State};
use tauri_plugin_fs::{FilePath, FsExt, OpenOptions};

struct Core(Arc<App>);

/// كل أوامر الواجهة تمر من هنا إلى النواة.
#[tauri::command]
async fn call(core: State<'_, Core>, cmd: String, args: serde_json::Value) -> Result<serde_json::Value, String> {
    let app = core.0.clone();
    tauri::async_runtime::spawn_blocking(move || app.call(&cmd, args)).await.map_err(|e| e.to_string())?
}

#[tauri::command]
fn os() -> &'static str {
    std::env::consts::OS
}

/// يكتب ملفاً في المكان الذي اختاره المستخدم (على أندرويد قد يكون في الهاتف أو في خدمة ملفات مثل Google Drive).
#[tauri::command]
async fn write_file(app: tauri::AppHandle, path: String, data: String) -> Result<(), String> {
    let bytes = B64.decode(data).map_err(|e| e.to_string())?;
    let fp: FilePath = path.parse().unwrap();
    let mut opts = OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    let mut f = app.fs().open(fp, opts).map_err(|e| format!("تعذر حفظ الملف: {e}"))?;
    f.write_all(&bytes).map_err(|e| format!("تعذر حفظ الملف: {e}"))?;
    f.flush().map_err(|e| format!("تعذر حفظ الملف: {e}"))
}

#[tauri::command]
async fn read_file(app: tauri::AppHandle, path: String) -> Result<String, String> {
    let fp: FilePath = path.parse().unwrap();
    let bytes = app.fs().read(fp).map_err(|e| format!("تعذر فتح الملف: {e}"))?;
    Ok(B64.encode(bytes))
}

/// يفتح رابطاً (واتساب) في متصفح الجهاز. على أندرويد يتولاه MainActivity.kt
#[tauri::command]
fn open_url(url: String) -> Result<(), String> {
    if !url.starts_with("https://") {
        return Err("رابط غير مسموح".into());
    }
    #[cfg(windows)]
    let run = std::process::Command::new("rundll32").args(["url.dll,FileProtocolHandler", &url]).spawn();
    #[cfg(not(windows))]
    let run = std::process::Command::new("xdg-open").arg(&url).spawn();
    run.map(|_| ()).map_err(|e| format!("تعذر فتح الرابط: {e}"))
}

/// يطبع إيصال 80 مم على الطابعة الافتراضية بلا نافذة. `height`: طول الإيصال بالمليمتر
#[cfg(windows)]
#[tauri::command]
async fn print_silent(window: tauri::WebviewWindow, height: f64) -> Result<(), String> {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2Environment6, ICoreWebView2_16, COREWEBVIEW2_PRINT_STATUS_SUCCEEDED,
    };
    use webview2_com::PrintCompletedHandler;
    use windows_core::Interface;

    let (tx, rx) = std::sync::mpsc::channel::<Result<(), String>>();
    window
        .with_webview(move |view| {
            let done = tx.clone();
            let print = || -> windows_core::Result<()> {
                // SAFETY: استدعاءات COM من خيط النافذة، وهو ما يضمنه with_webview
                unsafe {
                    let page: ICoreWebView2_16 = view.controller().CoreWebView2()?.cast()?;
                    let set = view.environment().cast::<ICoreWebView2Environment6>()?.CreatePrintSettings()?;
                    set.SetShouldPrintHeaderAndFooter(false)?;
                    set.SetShouldPrintBackgrounds(true)?;
                    set.SetPageWidth(80.0 / 25.4)?;
                    set.SetPageHeight(height.clamp(40.0, 3000.0) / 25.4)?;
                    let ended = PrintCompletedHandler::create(Box::new(move |res, status| {
                        let ok = res.is_ok() && status == COREWEBVIEW2_PRINT_STATUS_SUCCEEDED;
                        let _ = done.send(if ok { Ok(()) } else { Err("الطابعة لم تطبع. تأكد أنها موصولة وأنها الطابعة الافتراضية".into()) });
                        Ok(())
                    }));
                    page.Print(&set, &ended)
                }
            };
            if let Err(e) = print() {
                let _ = tx.send(Err(format!("تعذرت الطباعة: {e}")));
            }
        })
        .map_err(|e| e.to_string())?;
    tauri::async_runtime::spawn_blocking(move || rx.recv_timeout(std::time::Duration::from_secs(60)).unwrap_or_else(|_| Err("الطابعة لم تجب".into())))
        .await
        .map_err(|e| e.to_string())?
}

#[cfg(not(windows))]
#[tauri::command]
fn print_silent() -> Result<(), String> {
    Err("الطباعة المباشرة على ويندوز فقط".into())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init());
    #[cfg(mobile)]
    let builder = builder.plugin(tauri_plugin_barcode_scanner::init());
    builder
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            let mut cfg = mohasib_core::auto::Config::default();
            // نسخة يومية في مجلد يراه المستخدم (المستندات\Mohasib Open). على أندرويد لا مجلد كهذا بلا إذن، فالنسخ إلى ملف يختار المستخدم مكانه
            if cfg!(windows) {
                cfg.backup_dir = app.path().document_dir().ok().map(|d| d.join("Mohasib Open"));
            }
            let core = App::open_with(&dir, mohasib_core::sync::DEFAULT_PORT, cfg)?;
            app.manage(Core(core));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![call, os, write_file, read_file, open_url, print_silent])
        .run(tauri::generate_context!())
        .expect("تعذر تشغيل محاسب");
}
