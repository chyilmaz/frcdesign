//! The application in a browser: `frc-devserver <port> <geometry program> <data directory> <built window>`.
//!
//! Only for development. It listens on 127.0.0.1, and every request needs the token that it prints, because a web page
//! that is open in the same browser could send requests to this port too.

use frc_app::{App, Places, Reply};
use serde_json::Value;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Component, Path};
use std::sync::Arc;

fn mime(path: &str) -> &'static str {
    match path.rsplit('.').next() {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript",
        Some("css") => "text/css",
        Some("svg") => "image/svg+xml",
        Some("json") => "application/json",
        _ => "application/octet-stream",
    }
}

fn serve(stream: TcpStream, app: &Arc<App>, window: &Path, token: &str) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut stream = stream;
    stream.set_nodelay(true)?;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line)? == 0 {
            return Ok(());
        }
        let mut words = line.split(' ');
        let (method, path) = (words.next().unwrap_or_default().to_owned(), words.next().unwrap_or("/").to_owned());
        let (mut size, mut given) = (0usize, String::new());
        loop {
            let mut header = String::new();
            reader.read_line(&mut header)?;
            let Some((name, value)) = header.trim_end().split_once(':') else { break };
            match &*name.to_lowercase() {
                "content-length" => size = value.trim().parse().unwrap_or(0),
                "x-token" => given = value.trim().to_owned(),
                _ => {}
            }
        }
        if size > 64 << 20 {
            return Ok(());
        }
        let mut body = vec![0; size];
        reader.read_exact(&mut body)?;
        let (status, kind, data) = match path.strip_prefix("/api/") {
            Some(_) if method != "POST" || given != token => (403, "text/plain", b"wrong token".to_vec()),
            Some(name) => match app.invoke(name, &serde_json::from_slice(&body).unwrap_or(Value::Null)) {
                Ok(Reply::Json(v)) => (200, "application/json", v.to_string().into_bytes()),
                Ok(Reply::Bytes(b)) => (200, "application/octet-stream", b),
                Err(e) => (400, "text/plain; charset=utf-8", e.into_bytes()),
            },
            None => {
                let name = path.split('?').next().unwrap_or_default().trim_start_matches('/');
                let name = if name.is_empty() { "index.html" } else { name };
                let inside = Path::new(name).components().all(|c| matches!(c, Component::Normal(_)));
                match std::fs::read(window.join(name)) {
                    Ok(data) if inside => (200, mime(name), data),
                    _ => (404, "text/plain", b"not found".to_vec()),
                }
            }
        };
        write!(stream, "HTTP/1.1 {status} X\r\ncontent-type: {kind}\r\ncontent-length: {}\r\ncache-control: no-store\r\n\r\n", data.len())?;
        stream.write_all(&data)?;
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let [mode, data] = &args[..] && mode == "mcp" {
        return frc_app::mcp::stdio::run(Path::new(data));
    }
    let [port, geometry, data, window] = &args[..] else {
        eprintln!("frc-devserver <port> <geometry program> <data directory> <built window>");
        std::process::exit(2);
    };
    if std::env::var_os("FRC_SECRETS").is_some_and(|v| v == "memory") {
        frc_app::keep_secrets_in_memory();
    }
    if let Ok(address) = std::env::var("FRC_DRIVE") {
        frc_app::use_drive_at(&address);
    }
    if let Ok(address) = std::env::var("FRC_ONSHAPE") {
        frc_app::use_onshape_at(&address);
    }
    let app = Arc::new(App::new(Places { geometry: geometry.into(), data: data.into() }).expect("the data directory can be used"));
    app.start();
    // The hasher of the standard library starts with random numbers of the system
    let random = || std::hash::BuildHasher::hash_one(&std::collections::hash_map::RandomState::new(), 0);
    let token: Arc<str> = format!("{:016x}{:016x}", random(), random()).into();
    let listener = TcpListener::bind(("127.0.0.1", port.parse().expect("a port number"))).expect("the port is free");
    println!("http://{}/?token={token}", listener.local_addr().expect("it listens"));
    let window: Arc<Path> = Path::new(window).into();
    for stream in listener.incoming().flatten() {
        let (app, token, window) = (app.clone(), token.clone(), window.clone());
        std::thread::spawn(move || serve(stream, &app, &window, &token));
    }
}
