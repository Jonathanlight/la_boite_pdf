//! Client minimal d'Ollama (modèle de langage local). Uniquement
//! `localhost` : aucun texte ne quitte la machine. HTTP/1.1 écrit à la
//! main (réponses en longueur fixe ou découpées en blocs), sans dépendance.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::progress::CancelToken;

pub const DEFAULT_PORT: u16 = 11434;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Model {
    pub name: String,
    #[serde(default)]
    pub size: u64,
}

fn missing() -> Error {
    Error::MissingComponent("Ollama (modèle local) ne répond pas sur cet ordinateur".into())
}

fn request(
    port: u16,
    method: &str,
    path: &str,
    body: Option<&str>,
    timeout: Duration,
) -> Result<String> {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let mut s = TcpStream::connect_timeout(&addr, Duration::from_secs(2)).map_err(|_| missing())?;
    let _ = s.set_read_timeout(Some(timeout));
    let _ = s.set_write_timeout(Some(Duration::from_secs(30)));
    let body = body.unwrap_or("");
    let head = format!("{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
    s.write_all(head.as_bytes())
        .and_then(|()| s.write_all(body.as_bytes()))
        .map_err(|_| missing())?;
    let mut r = BufReader::new(s);
    let mut status = String::new();
    r.read_line(&mut status).map_err(|_| missing())?;
    let code: u16 = status
        .split_whitespace()
        .nth(1)
        .and_then(|c| c.parse().ok())
        .unwrap_or(0);
    let (mut length, mut chunked) = (None, false);
    loop {
        let mut line = String::new();
        if r.read_line(&mut line).map_err(|_| missing())? == 0 {
            break;
        }
        let l = line.trim_end();
        if l.is_empty() {
            break;
        }
        if let Some((k, v)) = l.split_once(':') {
            if k.eq_ignore_ascii_case("content-length") {
                length = v.trim().parse::<usize>().ok();
            } else if k.eq_ignore_ascii_case("transfer-encoding")
                && v.to_ascii_lowercase().contains("chunked")
            {
                chunked = true;
            }
        }
    }
    const MAX: usize = 32 * 1024 * 1024;
    let mut out = Vec::new();
    if chunked {
        loop {
            let mut size = String::new();
            r.read_line(&mut size).map_err(|_| missing())?;
            let n = usize::from_str_radix(size.trim().split(';').next().unwrap_or("0"), 16)
                .unwrap_or(0);
            if n == 0 || out.len() + n > MAX {
                break;
            }
            let mut chunk = vec![0; n];
            r.read_exact(&mut chunk).map_err(|_| missing())?;
            out.extend(chunk);
            let mut crlf = [0u8; 2];
            let _ = r.read_exact(&mut crlf);
        }
    } else if let Some(n) = length {
        if n > MAX {
            return Err(Error::Internal("réponse du modèle trop longue".into()));
        }
        out.resize(n, 0);
        r.read_exact(&mut out).map_err(|_| missing())?;
    } else {
        r.take(MAX as u64)
            .read_to_end(&mut out)
            .map_err(|_| missing())?;
    }
    let text = String::from_utf8_lossy(&out).into_owned();
    if !(200..300).contains(&code) {
        let msg = serde_json::from_str::<serde_json::Value>(&text)
            .ok()
            .and_then(|v| v.get("error").and_then(|e| e.as_str()).map(str::to_owned))
            .unwrap_or(text);
        return Err(Error::Internal(format!("Ollama : {msg}")));
    }
    Ok(text)
}

/// Modèles installés ; `MissingComponent` si Ollama ne répond pas.
pub fn models(port: u16) -> Result<Vec<Model>> {
    #[derive(Deserialize)]
    struct Tags {
        models: Vec<Model>,
    }
    let text = request(port, "GET", "/api/tags", None, Duration::from_secs(5))?;
    let tags: Tags =
        serde_json::from_str(&text).map_err(|e| Error::Internal(format!("Ollama : {e}")))?;
    Ok(tags.models)
}

/// Génère une réponse (sans flux). Le délai est long : un petit modèle
/// local peut mettre plusieurs minutes sur un long texte.
pub fn generate(
    port: u16,
    model: &str,
    system: &str,
    prompt: &str,
    cancel: &CancelToken,
) -> Result<String> {
    cancel.check()?;
    let body = serde_json::json!({
        "model": model,
        "system": system,
        "prompt": prompt,
        "stream": false,
        "options": { "temperature": 0.2 },
    })
    .to_string();
    let text = request(
        port,
        "POST",
        "/api/generate",
        Some(&body),
        Duration::from_secs(900),
    )?;
    cancel.check()?;
    let v: serde_json::Value =
        serde_json::from_str(&text).map_err(|e| Error::Internal(format!("Ollama : {e}")))?;
    Ok(v.get("response")
        .and_then(|r| r.as_str())
        .unwrap_or_default()
        .trim()
        .to_owned())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use std::net::TcpListener;

    /// Faux Ollama : répond une fois avec `body` (découpé en blocs ou non).
    fn fake(body: &'static str, chunked: bool) -> u16 {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            // Lit toute la requête (en-têtes puis corps) : sous Windows,
            // fermer un socket qui a encore des données non lues envoie un
            // RST, et le client croit le serveur absent.
            let mut req = Vec::new();
            let mut buf = [0u8; 4096];
            loop {
                let n = s.read(&mut buf).unwrap_or(0);
                if n == 0 {
                    break;
                }
                req.extend_from_slice(&buf[..n]);
                let text = String::from_utf8_lossy(&req);
                if let Some(end) = text.find("\r\n\r\n") {
                    let length = text[..end]
                        .lines()
                        .find_map(|l| {
                            let (k, v) = l.split_once(':')?;
                            k.eq_ignore_ascii_case("content-length")
                                .then(|| v.trim().parse::<usize>().ok())
                                .flatten()
                        })
                        .unwrap_or(0);
                    if req.len() >= end + 4 + length {
                        break;
                    }
                }
            }
            let resp = if chunked {
                let (a, b) = body.split_at(body.len() / 2);
                format!("HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n{:x}\r\n{a}\r\n{:x}\r\n{b}\r\n0\r\n\r\n", a.len(), b.len())
            } else {
                format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{body}",
                    body.len()
                )
            };
            s.write_all(resp.as_bytes()).unwrap();
        });
        port
    }

    #[test]
    fn parses_models_and_generations() {
        let port = fake(r#"{"models":[{"name":"llama3.2:3b","size":2000}]}"#, false);
        assert_eq!(models(port).unwrap()[0].name, "llama3.2:3b");
        let port = fake(r#"{"response":"  Bonjour le monde  ","done":true}"#, true);
        assert_eq!(
            generate(port, "m", "s", "p", &CancelToken::new()).unwrap(),
            "Bonjour le monde"
        );
    }

    #[test]
    fn absent_server_is_a_missing_component() {
        let free = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        assert!(matches!(models(free), Err(Error::MissingComponent(_))));
    }
}
