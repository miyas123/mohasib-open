//! خادم تجربة: يشغّل الواجهة في المتصفح مع النواة الحقيقية (للاختبارات الآلية والتطوير).
//! الاستخدام: devserver --dir DATA --port 8080 --ui ../ui [--sync-port 47321] [--auto]
//! `--auto`: الدورة التلقائية كما في البرنامج نفسه (بدونها لا تعمل إلا المزامنة المطلوبة، فلا تتأثر الاختبارات بتوقيتها)

fn arg(name: &str, default: &str) -> String {
    let args: Vec<String> = std::env::args().collect();
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1).cloned()).unwrap_or_else(|| default.to_string())
}

fn main() {
    let dir = arg("--dir", "./devdata");
    let port: u16 = arg("--port", "8080").parse().expect("port");
    let ui = std::path::PathBuf::from(arg("--ui", "ui"));
    let sync_port: u16 = arg("--sync-port", "47321").parse().expect("sync port");
    let cfg = mohasib_core::auto::Config { auto: std::env::args().any(|a| a == "--auto"), ..Default::default() };
    let app = mohasib_core::App::open_with(std::path::Path::new(&dir), sync_port, cfg).expect("open");
    let server = tiny_http::Server::http(("127.0.0.1", port)).expect("bind");
    println!("http://127.0.0.1:{port}");
    for mut req in server.incoming_requests() {
        let url = req.url().split('?').next().unwrap_or("/").to_string();
        if let Some(cmd) = url.strip_prefix("/api/") {
            let mut body = String::new();
            let _ = req.as_reader().read_to_string(&mut body);
            let args: serde_json::Value = serde_json::from_str(&body).unwrap_or(serde_json::json!({}));
            let (code, out) = match app.call(cmd, args) {
                Ok(v) => (200, v.to_string()),
                Err(e) => (400, serde_json::json!({ "error": e }).to_string()),
            };
            reply(req, code, "application/json; charset=utf-8", out.as_bytes());
            continue;
        }
        let rel = if url == "/" { "index.html".to_string() } else { url.trim_start_matches('/').replace("..", "") };
        let path = ui.join(&rel);
        match std::fs::read(&path) {
            Ok(bytes) => {
                let ct = match path.extension().and_then(|e| e.to_str()) {
                    Some("html") => "text/html; charset=utf-8",
                    Some("js") => "text/javascript; charset=utf-8",
                    Some("css") => "text/css; charset=utf-8",
                    Some("svg") => "image/svg+xml",
                    Some("png") => "image/png",
                    _ => "application/octet-stream",
                };
                reply(req, 200, ct, &bytes);
            }
            Err(_) => reply(req, 404, "text/plain", b"not found"),
        }
    }
}

/// رد يغلق الاتصال بعده. tiny_http تُبقي اتصالاً جديداً منتظراً أحياناً حتى يُغلق غيره، والمتصفح يُبقي اتصالاته مفتوحة:
/// فكانت الصفحة تتعلّق وهي تطلب ملفات الواجهة معاً
fn reply(req: tiny_http::Request, code: u16, ct: &str, body: &[u8]) {
    let mut w = req.into_writer();
    let head = format!("HTTP/1.1 {code} -\r\nContent-Type: {ct}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
    let _ = w.write_all(head.as_bytes()).and_then(|()| w.write_all(body)).and_then(|()| w.flush());
}
