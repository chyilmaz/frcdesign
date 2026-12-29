//! Connection for Claude and other programs that speak the Model Context Protocol (MCP).
//!
//! The client starts `<program> mcp <data directory>`, see [`stdio`]. That process speaks MCP and sends each call to the
//! running application over HTTP on 127.0.0.1. The port and a new random key of each run are in `mcp.json` in the data
//! directory, which only the user can read. The connection is off until the person switches it on.

pub mod stdio;
mod tools;

use crate::{Answer, App, Reply, lock, now};
use frc_model::Id;
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, Shutdown, TcpListener, TcpStream};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Largest head and largest body of a request
const HEAD: u64 = 16 << 10;
const BODY: usize = 4 << 20;
/// Most requests at the same time
const MOST: usize = 16;
const FILE: &str = "mcp.json";
const GUIDE: &str = "claude-guide.md";

struct Door {
    port: u16,
    key: String,
    closed: Arc<AtomicBool>,
    /// Waits for requests; the port is free when it ends
    porter: JoinHandle<()>,
}

#[derive(Default)]
struct Inner {
    door: Option<Door>,
    /// Why the connection could not start
    error: Option<String>,
    /// Goes up with everything that the window must see
    seq: u64,
    clients: Vec<String>,
    last: Value,
    /// The call that runs now
    active: Value,
    /// What the clients did, for the window
    changes: VecDeque<Value>,
    /// Work that only the window can do, and its results
    jobs: Vec<Value>,
    answers: HashMap<u64, Result<Value, String>>,
    /// Project and revision that each client saw last
    known: HashMap<String, (u64, u64)>,
}

#[derive(Default)]
pub(crate) struct Mcp {
    inner: Mutex<Inner>,
    bell: Condvar,
    /// One call at a time
    turn: Mutex<()>,
}

impl Mcp {
    fn tell(&self, change: impl FnOnce(&mut Inner)) {
        let mut m = lock(&self.inner);
        change(&mut m);
        m.seq += 1;
        self.bell.notify_all();
    }
}

/// Head of an HTTP message: the first line and the fields with small names
struct Head {
    first: String,
    fields: HashMap<String, String>,
}

impl Head {
    fn read(from: &mut impl BufRead) -> std::io::Result<Head> {
        let mut limited = from.take(HEAD);
        let mut line = || {
            let mut line = String::new();
            limited.read_line(&mut line)?;
            if line.ends_with('\n') { Ok(line.trim_end().to_owned()) } else { Err(std::io::Error::other("the head is not complete")) }
        };
        let first = line()?;
        let mut fields = HashMap::new();
        loop {
            let line = line()?;
            let Some((name, value)) = line.split_once(':') else { break };
            // A field that comes two times could show one value to us and another to somebody else
            if fields.insert(name.to_lowercase(), value.trim().to_owned()).is_some() {
                return Err(std::io::Error::other("a field comes two times"));
            }
        }
        Ok(Head { first, fields })
    }

    fn body(&self, from: &mut impl Read, most: usize) -> std::io::Result<Vec<u8>> {
        let size = self.fields.get("content-length").and_then(|v| v.parse().ok()).filter(|n| *n <= most);
        let mut body = vec![0; size.ok_or_else(|| std::io::Error::other("the size is wrong"))?];
        from.read_exact(&mut body)?;
        Ok(body)
    }
}

/// Compares in a time that does not depend on the place of the first difference
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |all, (x, y)| all | (x ^ y)) == 0
}

/// Only a program of this computer that can read the file may ask. A web page always sends its origin, and a page that
/// points its own name to 127.0.0.1 sends that name as the host.
fn may_enter(head: &Head, port: u16, key: &str) -> Result<(), (u16, &'static str)> {
    let host = head.fields.get("host").map_or("", |h| h);
    if ![format!("127.0.0.1:{port}"), format!("localhost:{port}"), format!("[::1]:{port}")].iter().any(|h| h.eq_ignore_ascii_case(host)) {
        return Err((403, "the host is not this computer"));
    }
    if head.fields.contains_key("origin") {
        return Err((403, "web pages may not use this connection"));
    }
    if !same(head.fields.get("authorization").map_or("", |v| v), &format!("Bearer {key}")) {
        return Err((401, "wrong key"));
    }
    if head.first.split(' ').next() != Some("POST") { Err((405, "use POST")) } else { Ok(()) }
}

fn serve(stream: TcpStream, app: &Arc<App>, port: u16, key: &str) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(10)))?;
    stream.set_write_timeout(Some(Duration::from_secs(30)))?;
    let mut reader = BufReader::new(stream.try_clone()?);
    let head = Head::read(&mut reader)?;
    let (status, answer) = match may_enter(&head, port, key) {
        Err((status, text)) => {
            app.note("warning", format!("connection for MCP: a request was refused, {text}"));
            (status, json!({ "error": text }))
        }
        Ok(()) => match serde_json::from_slice(&head.body(&mut reader, BODY)?) {
            Ok(body) => match app.receive(head.first.split(' ').nth(1).unwrap_or_default(), &body) {
                Ok(v) => (200, v),
                Err(e) => (404, json!({ "error": e })),
            },
            Err(e) => (400, json!({ "error": e.to_string() })),
        },
    };
    let answer = answer.to_string();
    let mut stream = stream;
    write!(stream, "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{answer}", answer.len())
}

/// Writes a file that only the user can read. On Windows the data directory is in the profile of the user, which has
/// this protection already.
fn write_private(path: &Path, text: &str) -> std::io::Result<()> {
    let new = path.with_extension("new");
    let _ = std::fs::remove_file(&new);
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(&new)?.write_all(text.as_bytes())?;
    std::fs::rename(&new, path)
}

fn read_file(data: &Path) -> Option<Value> {
    serde_json::from_str(&std::fs::read_to_string(data.join(FILE)).ok()?).ok()
}

impl App {
    /// Opens or closes the connection as the settings say
    pub(crate) fn mcp_switch(self: &Arc<Self>) {
        let on = lock(&self.settings).mcp;
        if lock(&self.mcp.inner).door.is_some() == on {
            return;
        }
        if !on {
            self.disconnect();
            return self.note("info", "connection for MCP: off");
        }
        let door = self.open_door();
        // A client that is not connected yet can read the map as a file
        let _ = crate::write_whole(&self.places.data.join(GUIDE), self.guide().as_bytes());
        match &door {
            Ok(d) => self.note("info", format!("connection for MCP: on, port {}", d.port)),
            Err(e) => self.note("error", format!("connection for MCP: {e}")),
        }
        self.mcp.tell(|m| match door {
            Ok(d) => (m.door, m.error) = (Some(d), None),
            Err(e) => m.error = Some(e),
        });
    }

    fn open_door(self: &Arc<Self>) -> Result<Door, String> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(crate::text)?;
        let port = listener.local_addr().map_err(crate::text)?.port();
        let key = format!("{}{}", Id::new(), Id::new());
        write_private(&self.places.data.join(FILE), &json!({ "port": port, "key": key }).to_string()).map_err(crate::text)?;
        let closed = Arc::new(AtomicBool::new(false));
        let (app, words, busy) = (Arc::downgrade(self), Arc::<str>::from(&*key), Arc::new(AtomicUsize::new(0)));
        let end = closed.clone();
        let porter = std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Some(app) = app.upgrade().filter(|_| !end.load(Ordering::Relaxed)) else { break };
                let Ok(stream) = stream else { continue };
                if busy.load(Ordering::Relaxed) >= MOST {
                    continue;
                }
                busy.fetch_add(1, Ordering::Relaxed);
                let (key, busy) = (words.clone(), busy.clone());
                std::thread::spawn(move || {
                    // A fault in one call must not use up a place for ever
                    let end = stream.try_clone();
                    let work = std::panic::AssertUnwindSafe(|| serve(stream, &app, port, &key));
                    let _ = std::panic::catch_unwind(work);
                    // On Windows a geometry process that starts now inherits the socket, and then closing it here does not end it
                    let _ = end.and_then(|s| s.shutdown(Shutdown::Both));
                    busy.fetch_sub(1, Ordering::Relaxed);
                });
            }
        });
        Ok(Door { port, key, closed, porter })
    }

    /// Closes the connection, also before the application ends
    pub fn disconnect(&self) {
        let mut door = None;
        self.mcp.tell(|m| {
            door = m.door.take();
            m.clients.clear();
            m.jobs.clear();
        });
        let Some(door) = door else { return };
        door.closed.store(true, Ordering::Relaxed);
        // Another window can have its own connection in the file now
        if read_file(&self.places.data).is_some_and(|f| f["key"] == *door.key) {
            let _ = std::fs::remove_file(self.places.data.join(FILE));
        }
        // Wakes the thread that waits for a request
        if TcpStream::connect_timeout(&(Ipv4Addr::LOCALHOST, door.port).into(), Duration::from_secs(1)).is_ok() {
            let _ = door.porter.join();
        }
    }

    /// One request of the process that speaks with the client
    fn receive(&self, path: &str, v: &Value) -> Result<Value, String> {
        if lock(&self.mcp.inner).door.is_none() {
            return Err("the connection is off".into());
        }
        let client = tools::name_of(v["client"].as_str().unwrap_or_default());
        if path != "/bye" && !lock(&self.mcp.inner).clients.contains(&client) {
            self.note("info", format!("{client}: connected"));
            self.mcp.tell(|m| m.clients.push(client.clone()));
        }
        match path {
            "/hello" => Ok(Value::Null),
            "/bye" => {
                self.mcp.tell(|m| m.clients.retain(|c| *c != client));
                Ok(Value::Null)
            }
            "/call" => {
                let (content, failed) = self.mcp_call(&client, v["tool"].as_str().unwrap_or_default(), &v["arguments"]);
                Ok(json!({ "content": content, "failed": failed }))
            }
            "/resource" => Ok(json!({ "text": self.mcp_resource(v["uri"].as_str().unwrap_or_default())? })),
            _ => Err("unknown request".into()),
        }
    }

    /// For the window: the state of the connection
    pub(crate) fn mcp_state(&self) -> Value {
        let (project, revision) = self.at();
        let m = lock(&self.mcp.inner);
        json!({ "on": m.door.is_some(), "error": m.error, "clients": m.clients, "last": m.last, "active": m.active, "changes": m.changes, "seq": m.seq, "project": project, "revision": revision })
    }

    /// For the window: waits for something new, at most 20 s, and gives the work for it. A page that is not visible gets
    /// this answer at once, but its timers are slow.
    pub(crate) fn mcp_wait(&self, args: &Value) -> Answer {
        let seen = args["seen"].as_u64();
        let end = Instant::now() + Duration::from_secs(20);
        let mut m = lock(&self.mcp.inner);
        while Some(m.seq) == seen && m.jobs.is_empty() {
            let Some(left) = end.checked_duration_since(Instant::now()) else { break };
            m = self.mcp.bell.wait_timeout(m, left).unwrap_or_else(|e| e.into_inner()).0;
        }
        let jobs = std::mem::take(&mut m.jobs);
        drop(m);
        let mut state = self.mcp_state();
        state["jobs"] = json!(jobs);
        Ok(Reply::Json(state))
    }

    pub(crate) fn mcp_answer(&self, args: &Value) -> Answer {
        let answer = args["error"].as_str().map_or_else(|| Ok(args["answer"].clone()), |e| Err(e.to_owned()));
        lock(&self.mcp.inner).answers.insert(crate::arg(args, "id")?, answer);
        self.mcp.bell.notify_all();
        Ok(Reply::Json(Value::Null))
    }

    /// Lets the window do something and waits for the result
    fn ask_window(&self, mut job: Value) -> Result<Value, String> {
        let mut m = lock(&self.mcp.inner);
        m.seq += 1;
        let id = m.seq;
        // Only one call runs at a time, so an older answer came too late
        m.answers.clear();
        job["id"] = json!(id);
        m.jobs.push(job);
        self.mcp.bell.notify_all();
        let end = Instant::now() + Duration::from_secs(20);
        loop {
            if let Some(answer) = m.answers.remove(&id) {
                return answer;
            }
            let Some(left) = end.checked_duration_since(Instant::now()) else { break };
            m = self.mcp.bell.wait_timeout(m, left).unwrap_or_else(|e| e.into_inner()).0;
        }
        m.jobs.retain(|j| j["id"] != id);
        Err("the window of FRCDesign did not answer in 20 s; ask the person to bring it to the front".into())
    }

    /// For the settings: how a client starts the connection
    pub(crate) fn mcp_setup(&self) -> Answer {
        let program = std::env::current_exe().map_err(crate::text)?.to_string_lossy().into_owned();
        let data = self.places.data.to_string_lossy().into_owned();
        let words: Vec<String> = ["claude", "mcp", "add", "--scope", "user", "frcdesign", "--", &program, "mcp", &data].map(quoted).into();
        let desktop = json!({ "mcpServers": { "frcdesign": { "command": program, "args": ["mcp", data] } } });
        // macOS runs a program from a random place until the person moves it to another folder
        let moves = program.starts_with("/Volumes/") || program.contains("/AppTranslocation/");
        Ok(Reply::Json(json!({ "command": words.join(" "), "guide": self.places.data.join(GUIDE), "desktop": serde_json::to_string_pretty(&desktop).map_err(crate::text)?, "moves": moves })))
    }

    fn mcp_note(&self, client: &str, text: &str, kind: &str) {
        self.mcp.tell(|m| {
            m.changes.push_back(json!({ "seq": m.seq + 1, "at": now(), "who": client, "text": text, "kind": kind }));
            if m.changes.len() > 20 {
                m.changes.pop_front();
            }
        });
    }
}

/// A word for the command line of the system
fn quoted(word: &str) -> String {
    if word.chars().all(|c| c.is_alphanumeric() || "-_./:\\".contains(c)) && !(cfg!(unix) && word.contains('\\')) {
        word.into()
    } else if cfg!(windows) {
        format!("\"{word}\"")
    } else {
        format!("'{}'", word.replace('\'', r"'\''"))
    }
}
