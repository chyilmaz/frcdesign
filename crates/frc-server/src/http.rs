//! Connections. A request is refused before its body is read when the token or the size is wrong. Encryption is the task
//! of the proxy in front of this server.

use crate::{Refusal, Result, Server, refuse};
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::net::{IpAddr, Shutdown, TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

const HEAD: usize = 16 << 10;
/// Body of a request without an account
const SMALL: usize = 16 << 10;
/// Body of a request with a project
const LARGE: usize = 40 << 20;
const CONNECTIONS: usize = 64;

pub struct Request {
    /// Last part of the path: small letters and lines
    pub name: String,
    pub token: Option<String>,
    /// Address of the person, for the limits and the log
    pub from: IpAddr,
}

struct Head {
    request: Request,
    size: usize,
    wait: bool,
}

/// Reads until the data is complete, the time is over or the other side closes
fn fill(stream: &mut TcpStream, buffer: &mut [u8], end: Instant) -> std::io::Result<usize> {
    let left = end.saturating_duration_since(Instant::now());
    if left.is_zero() {
        return Err(std::io::ErrorKind::TimedOut.into());
    }
    stream.set_read_timeout(Some(left.min(Duration::from_secs(20))))?;
    stream.read(buffer)
}

fn parse(head: &[u8], from: IpAddr, proxy: Option<IpAddr>) -> Result<Head> {
    let mut headers = [httparse::EMPTY_HEADER; 64];
    let mut parsed = httparse::Request::new(&mut headers);
    let wrong = || Refusal { status: 400, code: "wrong", text: "this is not a correct request".into() };
    parsed.parse(head).map_err(|_| wrong())?;
    let path = parsed.path.unwrap_or_default();
    let name = path.strip_prefix("/api/1/").filter(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_lowercase() || b == b'_'));
    let Some(name) = name else { return refuse(404, "not_found", "this is the server of FRCDesign; use its address in the settings of the application") };
    if parsed.method != Some("POST") {
        return refuse(405, "wrong", "only POST is possible");
    }
    let of = |name: &str| parsed.headers.iter().filter(|h| h.name.eq_ignore_ascii_case(name)).map(|h| std::str::from_utf8(h.value).unwrap_or("?")).collect::<Vec<_>>();
    // One clear length: a proxy and this server must never see different ends of a request
    let size = match of("content-length")[..] {
        [one] if one.len() < 12 && one.bytes().all(|b| b.is_ascii_digit()) => one.parse().map_err(|_| wrong())?,
        _ => return Err(wrong()),
    };
    if !of("transfer-encoding").is_empty() {
        return Err(wrong());
    }
    // A web page cannot send this type to another address without a question that this server never answers
    if !of("content-type").first().is_some_and(|t| t.starts_with("application/json")) {
        return refuse(415, "wrong", "the content must be JSON");
    }
    // Only a proxy that we know can tell another address. It adds the last one itself.
    let trusted = from.is_loopback() || proxy == Some(from);
    let told = of("x-forwarded-for").last().and_then(|l| l.rsplit(',').next()?.trim().parse().ok());
    let token = of("authorization").first().and_then(|a| a.strip_prefix("Bearer ")).map(|t| t.trim().to_owned());
    let request = Request { name: name.into(), token, from: told.filter(|_| trusted).unwrap_or(from) };
    Ok(Head { request, size, wait: of("expect").iter().any(|e| e.eq_ignore_ascii_case("100-continue")) })
}

fn answer(server: &Server, stream: &mut TcpStream) -> Result<Value> {
    let from = stream.peer_addr()?.ip();
    let end = Instant::now() + Duration::from_secs(15);
    let mut data = Vec::with_capacity(2048);
    let at = loop {
        if let Some(i) = data.windows(4).position(|w| w == b"\r\n\r\n") {
            break i + 4;
        }
        if data.len() > HEAD {
            return refuse(431, "too_large", "the head of the request is too large");
        }
        let mut part = [0; 2048];
        match fill(stream, &mut part, end)? {
            0 => return refuse(400, "wrong", "the request is not complete"),
            n => data.extend_from_slice(&part[..n]),
        }
    };
    let head = parse(&data[..at], from, server.options.proxy)?;
    let user = server.user_of(&head.request)?;
    let limit = if user.is_some() { LARGE } else { SMALL };
    if head.size > limit {
        return refuse(413, "too_large", "the project is too large for this server");
    }
    if head.wait {
        stream.write_all(b"HTTP/1.1 100 Continue\r\n\r\n")?;
    }
    let mut body = data.split_off(at);
    body.truncate(head.size);
    // A school connection can be slow
    let end = Instant::now() + Duration::from_secs(if user.is_some() { 300 } else { 20 });
    let mut have = body.len();
    while have < head.size {
        // The memory grows with the data that really comes
        body.resize((have + (1 << 16)).min(head.size), 0);
        match fill(stream, &mut body[have..], end)? {
            0 => return refuse(400, "wrong", "the request is not complete"),
            n => have += n,
        }
        body.truncate(have);
    }
    let args: Value = serde_json::from_slice(&body).map_err(|_| Refusal { status: 400, code: "wrong", text: "the content is not JSON".into() })?;
    drop(body);
    server.answer(&head.request, user, &args)
}

fn connection(server: &Server, mut stream: TcpStream) {
    let _ = stream.set_write_timeout(Some(Duration::from_secs(60)));
    let (status, value) = match answer(server, &mut stream) {
        Ok(v) => (200, v),
        Err(e) => (e.status, json!({ "error": e.code, "text": e.text })),
    };
    let data = value.to_string();
    let head = format!(
        "HTTP/1.1 {status} {}\r\ncontent-type: application/json\r\ncontent-length: {}\r\ncache-control: no-store\r\nx-content-type-options: nosniff\r\nconnection: close\r\n\r\n",
        if status == 200 { "OK" } else { "Refused" },
        data.len()
    );
    if stream.write_all(head.as_bytes()).and_then(|()| stream.write_all(data.as_bytes())).is_err() {
        return;
    }
    // The other side reads the answer before the connection ends, also when a part of its request was not read
    let _ = stream.shutdown(Shutdown::Write);
    let (end, mut rest, mut most) = (Instant::now() + Duration::from_secs(3), [0; 1 << 14], 4 << 20);
    while let Ok(n) = fill(&mut stream, &mut rest, end) {
        if n == 0 || n > most {
            break;
        }
        most -= n;
    }
}

pub fn serve(server: &Arc<Server>, listener: TcpListener) {
    let open = Arc::new(AtomicUsize::new(0));
    for stream in listener.incoming() {
        let Ok(stream) = stream else {
            // For example too many open files
            std::thread::sleep(Duration::from_millis(50));
            continue;
        };
        if open.fetch_add(1, Ordering::Relaxed) >= CONNECTIONS {
            open.fetch_sub(1, Ordering::Relaxed);
            continue;
        }
        let (server, open) = (server.clone(), open.clone());
        let work = std::thread::Builder::new().stack_size(8 << 20);
        let place = Place(open);
        let _ = work.spawn(move || {
            let _place = place;
            connection(&server, stream);
        });
    }
}

/// Counts one connection down, also after a panic
struct Place(Arc<AtomicUsize>);

impl Drop for Place {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}
