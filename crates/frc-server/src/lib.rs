//! Server for one team. See `docs/server.md` for its use.
//!
//! | File | Content |
//! |---|---|
//! | `http.rs` | Connections, limits and the form of a request |
//! | `secret.rs` | Passwords, tokens, codes and the limit for wrong ones |
//! | `store.rs` | Accounts, projects and versions in memory and on the disk |
//! | `api.rs` | Every request with its check of rights |
//!
//! Each request is `POST /api/1/<name>` with JSON. There is one connection for each request.

mod api;
mod http;
mod secret;
mod store;

pub use store::Role;

use std::net::{IpAddr, TcpListener};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

pub struct Options {
    pub data: PathBuf,
    /// Another computer that sends requests of others, like a reverse proxy. This computer is always one.
    pub proxy: Option<IpAddr>,
    /// Largest size of all versions together
    pub limit_bytes: u64,
    /// Lines for the administrator. They have no passwords, tokens, codes or content of projects.
    pub log: fn(&str),
}

impl Options {
    pub fn new(data: impl Into<PathBuf>) -> Options {
        Options { data: data.into(), proxy: None, limit_bytes: 10 << 30, log: |line| eprintln!("{line}") }
    }
}

pub struct Server {
    pub(crate) options: Options,
    pub(crate) store: store::Store,
    pub(crate) limiter: secret::Limiter,
}

/// Answer to a request that is not done
#[derive(Debug)]
pub(crate) struct Refusal {
    pub status: u16,
    /// For the program
    pub code: &'static str,
    /// For the person
    pub text: String,
}

pub(crate) type Result<T> = std::result::Result<T, Refusal>;

pub(crate) fn refuse<T>(status: u16, code: &'static str, text: impl Into<String>) -> Result<T> {
    Err(Refusal { status, code, text: text.into() })
}

impl From<std::io::Error> for Refusal {
    /// The person gets no path of the server
    fn from(e: std::io::Error) -> Self {
        Refusal { status: 500, code: "disk", text: format!("the server could not use its disk: {}", e.kind()) }
    }
}

pub(crate) fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

impl Server {
    /// Opens the data directory. Two servers cannot use the same one.
    pub fn open(options: Options) -> std::result::Result<Arc<Server>, String> {
        let store = store::Store::open(&options.data)?;
        if let Some(path) = store.setup_code_file() {
            (options.log)(&format!("there is no account yet; the code for the first one is in the file {}", path.display()));
        }
        Ok(Arc::new(Server { options, store, limiter: Default::default() }))
    }

    /// Answers requests until the program ends
    pub fn serve(self: &Arc<Self>, listener: TcpListener) {
        http::serve(self, listener);
    }

    /// A code with which a person sets a new password, for an administrator who cannot sign in any more
    pub fn reset_code(&self, login: &str) -> std::result::Result<String, String> {
        self.store.reset_code(login).map_err(|e| e.text)
    }

    pub(crate) fn log(&self, line: &str) {
        (self.options.log)(&format!("{} {line}", now()));
    }
}
