//! `keegan-serve` : passerelle HTTP locale vers l'API de l'interface.
//!
//! Permet d'utiliser l'interface dans un navigateur ordinaire (développement,
//! tests automatisés, machines sans webview) :
//!
//! ```text
//! keegan-serve [--port 7878] [--static app/dist]
//! ```
//!
//! * `POST /api/<appel>` avec un corps JSON (arguments) → octets de la réponse
//!   (`200`), ou message d'erreur en texte (`400`).
//! * `GET /…` sert les fichiers du dossier `--static` s'il est donné.
//!
//! Le serveur n'écoute que sur `127.0.0.1`.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use keegan_view::api::Api;

const MAX_BODY: usize = 16 * 1024 * 1024;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut port = 7878u16;
    let mut root: Option<PathBuf> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--port" => {
                port = args
                    .get(i + 1)
                    .and_then(|s| s.parse().ok())
                    .expect("--port attend un numéro");
                i += 1;
            }
            "--static" => {
                root = Some(PathBuf::from(
                    args.get(i + 1).expect("--static attend un dossier"),
                ));
                i += 1;
            }
            "-h" | "--help" => {
                println!("Usage : keegan-serve [--port 7878] [--static DOSSIER]");
                return;
            }
            other => {
                eprintln!("option inconnue : {other}");
                std::process::exit(2);
            }
        }
        i += 1;
    }
    let listener = TcpListener::bind(("127.0.0.1", port)).expect("ouverture du port");
    println!("keegan-serve : http://127.0.0.1:{port}/");
    let api = Arc::new(Api::new());
    let root = Arc::new(root);
    for stream in listener.incoming().flatten() {
        let api = Arc::clone(&api);
        let root = Arc::clone(&root);
        std::thread::spawn(move || {
            let _ = serve(stream, &api, root.as_deref());
        });
    }
}

struct Request {
    method: String,
    path: String,
    body: Vec<u8>,
    keep_alive: bool,
}

fn read_request(reader: &mut BufReader<TcpStream>) -> std::io::Result<Option<Request>> {
    let mut line = String::new();
    if reader.read_line(&mut line)? == 0 {
        return Ok(None);
    }
    let mut parts = line.split_whitespace();
    let method = parts.next().unwrap_or("").to_string();
    let path = parts.next().unwrap_or("/").to_string();
    let mut length = 0usize;
    let mut keep_alive = true;
    loop {
        let mut h = String::new();
        if reader.read_line(&mut h)? == 0 || h == "\r\n" || h == "\n" {
            break;
        }
        let lower = h.to_ascii_lowercase();
        if let Some(v) = lower.strip_prefix("content-length:") {
            length = v.trim().parse().unwrap_or(0);
        } else if let Some(v) = lower.strip_prefix("connection:") {
            keep_alive = !v.trim().eq_ignore_ascii_case("close");
        }
    }
    if length > MAX_BODY {
        return Err(std::io::Error::other("corps trop grand"));
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body)?;
    Ok(Some(Request {
        method,
        path,
        body,
        keep_alive,
    }))
}

fn respond(
    out: &mut TcpStream,
    status: &str,
    content_type: &str,
    body: &[u8],
) -> std::io::Result<()> {
    write!(
        out,
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\n\
         Access-Control-Allow-Origin: *\r\nAccess-Control-Allow-Headers: content-type\r\n\
         Access-Control-Allow-Methods: GET, POST, OPTIONS\r\nCache-Control: no-store\r\n\r\n",
        body.len()
    )?;
    out.write_all(body)
}

fn content_type(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()) {
        Some("html") => "text/html; charset=utf-8",
        Some("js") | Some("mjs") => "text/javascript",
        Some("css") => "text/css",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("json") => "application/json",
        Some("wasm") => "application/wasm",
        _ => "application/octet-stream",
    }
}

fn serve(stream: TcpStream, api: &Api, root: Option<&Path>) -> std::io::Result<()> {
    let mut out = stream.try_clone()?;
    let mut reader = BufReader::new(stream);
    while let Some(req) = read_request(&mut reader)? {
        let path = req.path.split('?').next().unwrap_or("/").to_string();
        match (req.method.as_str(), path.strip_prefix("/api/")) {
            ("OPTIONS", _) => respond(&mut out, "204 No Content", "text/plain", b"")?,
            ("POST", Some(name)) => {
                let args = if req.body.is_empty() {
                    serde_json::Value::Null
                } else {
                    match serde_json::from_slice(&req.body) {
                        Ok(v) => v,
                        Err(e) => {
                            respond(
                                &mut out,
                                "400 Bad Request",
                                "text/plain; charset=utf-8",
                                format!("JSON invalide : {e}").as_bytes(),
                            )?;
                            continue;
                        }
                    }
                };
                match api.call(name, &args) {
                    Ok(bytes) => respond(&mut out, "200 OK", "application/octet-stream", &bytes)?,
                    Err(e) => respond(
                        &mut out,
                        "400 Bad Request",
                        "text/plain; charset=utf-8",
                        e.as_bytes(),
                    )?,
                }
            }
            ("GET", None) => match root {
                Some(root) => {
                    let rel = Path::new(path.trim_start_matches('/'));
                    let safe = rel.components().all(|c| matches!(c, Component::Normal(_)));
                    let mut file = root.join(rel);
                    if path == "/" || file.is_dir() {
                        file = root.join("index.html");
                    }
                    match std::fs::read(&file) {
                        Ok(bytes) if safe || path == "/" => {
                            respond(&mut out, "200 OK", content_type(&file), &bytes)?
                        }
                        _ => respond(&mut out, "404 Not Found", "text/plain", b"introuvable")?,
                    }
                }
                None => respond(
                    &mut out,
                    "200 OK",
                    "text/plain; charset=utf-8",
                    b"keegan-serve : API sur /api/<appel>",
                )?,
            },
            _ => respond(&mut out, "404 Not Found", "text/plain", b"introuvable")?,
        }
        if !req.keep_alive {
            break;
        }
    }
    Ok(())
}
