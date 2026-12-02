//! Mode « depuis le mobile » : serveur HTTP temporaire sur le réseau local,
//! le temps de recevoir des photos prises avec le téléphone (QR code).
//!
//! Sécurité : écoute sur l'adresse du réseau local uniquement, URL munie
//! d'un jeton aléatoire de 128 bits (sans lui : 403), images seulement
//! (octets d'en-tête vérifiés), 30 Mo par fichier, 300 fichiers par
//! session, arrêt à la fermeture de l'écran ou après 30 minutes sans envoi.
//! Pas de HTTPS : le réseau local doit être de confiance, l'écran le dit.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use pdf_core::Error;
use serde::Serialize;
use tauri::{AppHandle, Emitter, State};

use crate::commands::{CmdError, CmdResult};
use crate::grants::Grants;
use crate::state::AppState;

const MAX_FILE: usize = 30 * 1024 * 1024;
const MAX_FILES: usize = 300;
const IDLE: Duration = Duration::from_secs(30 * 60);
pub const UPLOAD_EVENT: &str = "mobile-upload";

struct Session {
    stop: Arc<AtomicBool>,
}

#[derive(Default)]
pub struct MobileState {
    session: Mutex<Option<Session>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MobileInfo {
    pub url: String,
    /// QR code de l'URL, en SVG.
    pub qr_svg: String,
}

/// Adresse de l'interface du réseau local. `connect` sur une socket UDP
/// n'émet aucun paquet : il choisit seulement l'interface de sortie.
fn lan_ip() -> Option<IpAddr> {
    let s = UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("192.0.2.1:9").ok()?;
    let ip = s.local_addr().ok()?.ip();
    (!ip.is_loopback() && !ip.is_unspecified()).then_some(ip)
}

fn qr_svg(text: &str) -> String {
    use qrcodegen::{QrCode, QrCodeEcc};
    let Ok(qr) = QrCode::encode_text(text, QrCodeEcc::Medium) else {
        return String::new();
    };
    let n = qr.size();
    let border = 2;
    let mut path = String::new();
    for y in 0..n {
        for x in 0..n {
            if qr.get_module(x, y) {
                path.push_str(&format!("M{},{}h1v1h-1z", x + border, y + border));
            }
        }
    }
    let dim = n + 2 * border;
    format!("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {dim} {dim}\" shape-rendering=\"crispEdges\"><rect width=\"100%\" height=\"100%\" fill=\"#fff\"/><path d=\"{path}\" fill=\"#000\"/></svg>")
}

fn image_ext(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("jpg")
    } else if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        Some("png")
    } else if bytes.len() > 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("webp")
    } else if bytes.len() > 12
        && &bytes[4..8] == b"ftyp"
        && [&b"heic"[..], b"heix", b"mif1", b"msf1", b"hevc"].contains(&&bytes[8..12])
    {
        Some("heic")
    } else {
        None
    }
}

/// Comparaison en temps constant (jeton).
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len()
        && a.bytes()
            .zip(b.bytes())
            .fold(0u8, |acc, (x, y)| acc | (x ^ y))
            == 0
}

fn respond(stream: &mut TcpStream, status: &str, kind: &str, body: &[u8]) {
    let head = format!("HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n", body.len());
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(body);
}

type OnUpload = Box<dyn Fn(PathBuf) + Send + Sync>;

struct Ctx {
    token: String,
    dir: PathBuf,
    count: AtomicUsize,
    last: Mutex<Instant>,
    on_upload: OnUpload,
}

fn handle(mut stream: TcpStream, ctx: &Ctx) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(60)));
    let Ok(clone) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(clone);
    let mut request = String::new();
    if reader.by_ref().take(4096).read_line(&mut request).is_err() {
        return;
    }
    let mut length = 0usize;
    let mut header_bytes = 0;
    loop {
        let mut line = String::new();
        match reader.by_ref().take(8192).read_line(&mut line) {
            Ok(0) | Err(_) => return,
            Ok(n) => header_bytes += n,
        }
        if header_bytes > 16 * 1024 {
            return respond(
                &mut stream,
                "431 Request Header Fields Too Large",
                "text/plain",
                b"",
            );
        }
        let l = line.trim_end();
        if l.is_empty() {
            break;
        }
        if let Some((k, v)) = l.split_once(':') {
            if k.eq_ignore_ascii_case("content-length") {
                length = v.trim().parse().unwrap_or(usize::MAX);
            }
        }
    }
    let mut parts = request.split_whitespace();
    let (method, target) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let token = query
        .split('&')
        .find_map(|kv| kv.strip_prefix("t="))
        .unwrap_or("");
    if !same(token, &ctx.token) {
        return respond(
            &mut stream,
            "403 Forbidden",
            "text/plain; charset=utf-8",
            "Lien expiré ou invalide.".as_bytes(),
        );
    }
    match (method, path) {
        ("GET", "/") => respond(
            &mut stream,
            "200 OK",
            "text/html; charset=utf-8",
            PAGE.replace("{{TOKEN}}", &ctx.token).as_bytes(),
        ),
        ("POST", "/upload") => {
            if length == 0 || length > MAX_FILE {
                return respond(&mut stream, "413 Payload Too Large", "text/plain", b"");
            }
            if ctx.count.load(Ordering::SeqCst) >= MAX_FILES {
                return respond(&mut stream, "429 Too Many Requests", "text/plain", b"");
            }
            let mut body = vec![0u8; length];
            if reader.read_exact(&mut body).is_err() {
                return;
            }
            let Some(ext) = image_ext(&body) else {
                return respond(&mut stream, "415 Unsupported Media Type", "text/plain", b"");
            };
            let n = ctx.count.fetch_add(1, Ordering::SeqCst) + 1;
            let file = ctx.dir.join(format!("photo-{n:03}.{ext}"));
            if std::fs::write(&file, &body).is_err() {
                return respond(&mut stream, "500 Internal Server Error", "text/plain", b"");
            }
            *ctx.last.lock() = Instant::now();
            (ctx.on_upload)(file);
            respond(&mut stream, "200 OK", "application/json", b"{\"ok\":true}");
        }
        _ => respond(&mut stream, "404 Not Found", "text/plain", b""),
    }
}

/// Boucle d'acceptation (fil dédié), jusqu'à l'arrêt ou l'inactivité.
fn serve(listener: TcpListener, ctx: Arc<Ctx>, stop: Arc<AtomicBool>) {
    std::thread::spawn(move || {
        while !stop.load(Ordering::SeqCst) {
            if ctx.last.lock().elapsed() > IDLE {
                tracing::info!("réception mobile arrêtée (inactivité)");
                break;
            }
            match listener.accept() {
                Ok((stream, _)) => {
                    let _ = stream.set_nonblocking(false);
                    let ctx = Arc::clone(&ctx);
                    std::thread::spawn(move || handle(stream, &ctx));
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(100))
                }
                Err(_) => std::thread::sleep(Duration::from_millis(250)),
            }
        }
    });
}

/// Démarre (ou redémarre) la réception depuis le mobile.
#[tauri::command]
pub fn mobile_start(
    app: AppHandle,
    mobile: State<'_, Arc<MobileState>>,
    state: State<'_, AppState>,
    grants: State<'_, Arc<Grants>>,
) -> CmdResult<MobileInfo> {
    mobile_stop(mobile.clone());
    let ip =
        lan_ip().ok_or_else(|| CmdError::new("network", "aucun réseau local détecté".into()))?;
    let listener = TcpListener::bind(SocketAddr::new(ip, 0))
        .map_err(|e| CmdError::from(Error::Internal(e.to_string())))?;
    listener
        .set_nonblocking(true)
        .map_err(|e| CmdError::from(Error::Internal(e.to_string())))?;
    let port = listener
        .local_addr()
        .map_err(|e| CmdError::from(Error::Internal(e.to_string())))?
        .port();
    let token = uuid::Uuid::new_v4().simple().to_string();
    let dir = state
        .queue()?
        .workspace()
        .join(format!("mobile-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).map_err(|e| CmdError::from(Error::io(&dir, e)))?;
    let host = match ip {
        IpAddr::V4(v4) => v4.to_string(),
        IpAddr::V6(v6) => format!("[{v6}]"),
    };
    let url = format!("http://{host}:{port}/?t={token}");
    let stop = Arc::new(AtomicBool::new(false));
    let grants = Arc::clone(&grants);
    let on_upload: OnUpload = Box::new(move |file: PathBuf| {
        grants.grant([file.clone()]);
        let _ = app.emit(UPLOAD_EVENT, &file);
    });
    let ctx = Arc::new(Ctx {
        token,
        dir,
        count: AtomicUsize::new(0),
        last: Mutex::new(Instant::now()),
        on_upload,
    });
    serve(listener, ctx, Arc::clone(&stop));
    *mobile.session.lock() = Some(Session { stop });
    Ok(MobileInfo {
        qr_svg: qr_svg(&url),
        url,
    })
}

#[tauri::command]
pub fn mobile_stop(mobile: State<'_, Arc<MobileState>>) {
    if let Some(s) = mobile.session.lock().take() {
        s.stop.store(true, Ordering::SeqCst);
    }
}

const PAGE: &str = r#"<!doctype html><html lang="fr"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>La Boîte PDF</title>
<style>body{font-family:-apple-system,system-ui,sans-serif;margin:0;padding:24px;background:#f3f4f7;color:#17181c}h1{font-size:20px}label{display:block;background:#3346d3;color:#fff;text-align:center;padding:18px;border-radius:14px;font-size:17px;font-weight:600;margin:20px 0}input{display:none}li{padding:6px 0;font-size:15px}.ok{color:#2e8b57}.ko{color:#c0392b}p{color:#555;font-size:14px}</style></head>
<body><h1>La Boîte PDF</h1><p>Photographiez vos pages : elles arrivent sur l'ordinateur. / Take photos of your pages: they go to your computer.</p>
<label>📷 Prendre ou choisir des photos<input id="f" type="file" accept="image/*" capture="environment" multiple></label><ul id="l"></ul>
<script>
const t=new URLSearchParams(location.search).get("t");
document.getElementById("f").addEventListener("change",async e=>{for(const file of e.target.files){const li=document.createElement("li");li.textContent="… "+file.name;document.getElementById("l").appendChild(li);
try{const r=await fetch("/upload?t="+encodeURIComponent(t),{method:"POST",body:file});li.textContent=(r.ok?"✓ ":"✗ ")+file.name;li.className=r.ok?"ok":"ko";}catch(_){li.textContent="✗ "+file.name;li.className="ko";}}e.target.value="";});
</script></body></html>"#;

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn request(port: u16, raw: &[u8]) -> String {
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        s.write_all(raw).unwrap();
        let mut out = String::new();
        let _ = s.read_to_string(&mut out);
        out
    }

    #[test]
    fn only_tokened_image_uploads_are_accepted() {
        let dir = tempfile::tempdir().unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let port = listener.local_addr().unwrap().port();
        let received = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&received);
        let ctx = Arc::new(Ctx {
            token: "abc123".into(),
            dir: dir.path().to_path_buf(),
            count: AtomicUsize::new(0),
            last: Mutex::new(Instant::now()),
            on_upload: Box::new(move |p| sink.lock().push(p)),
        });
        let stop = Arc::new(AtomicBool::new(false));
        serve(listener, ctx, Arc::clone(&stop));

        assert!(request(port, b"GET / HTTP/1.1\r\n\r\n").starts_with("HTTP/1.1 403"));
        assert!(request(port, b"GET /?t=abc124 HTTP/1.1\r\n\r\n").starts_with("HTTP/1.1 403"));
        let page = request(port, b"GET /?t=abc123 HTTP/1.1\r\n\r\n");
        assert!(page.starts_with("HTTP/1.1 200") && page.contains("La Boîte PDF"));

        let png = [&[0x89u8, b'P', b'N', b'G', 13, 10, 26, 10][..], &[0u8; 32]].concat();
        let mut up = format!(
            "POST /upload?t=abc123 HTTP/1.1\r\nContent-Length: {}\r\n\r\n",
            png.len()
        )
        .into_bytes();
        up.extend(&png);
        assert!(request(port, &up).starts_with("HTTP/1.1 200"));
        let mut text = b"POST /upload?t=abc123 HTTP/1.1\r\nContent-Length: 5\r\n\r\nhello".to_vec();
        assert!(request(port, &text).starts_with("HTTP/1.1 415"));
        text = format!(
            "POST /upload?t=abc123 HTTP/1.1\r\nContent-Length: {}\r\n\r\n",
            MAX_FILE + 1
        )
        .into_bytes();
        assert!(request(port, &text).starts_with("HTTP/1.1 413"));

        let got = received.lock().clone();
        assert_eq!(got.len(), 1);
        assert_eq!(std::fs::read(&got[0]).unwrap(), png);
        assert!(got[0].starts_with(dir.path()) && got[0].extension().unwrap() == "png");
        stop.store(true, Ordering::SeqCst);
    }

    #[test]
    fn qr_code_and_image_sniffing() {
        assert!(qr_svg("http://192.168.1.2:5000/?t=x").starts_with("<svg"));
        assert_eq!(image_ext(&[0xFF, 0xD8, 0xFF, 0xE0]), Some("jpg"));
        assert_eq!(image_ext(b"<html>"), None);
    }
}
