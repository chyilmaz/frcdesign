//! Backups in Google Drive without its program. The person enters the client ID of an own project in the Google Cloud. The
//! sign-in is in the browser (OAuth 2 for desktop applications: PKCE, answer on 127.0.0.1), and the scope `drive.file` gives
//! access only to files that this application made. The tokens are in the key store of the system.

use super::backup::{Config, DIR, clean, stamp, time_of};
use super::keep;
use crate::{App, lock, now, secrets};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use frc_model::Id;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const SCOPE: &str = "https://www.googleapis.com/auth/drive.file";
const TOKEN: &str = "google drive";
const SECRET: &str = "google drive client";
const LONGEST: Duration = Duration::from_secs(300);

static TEST: Mutex<Option<String>> = Mutex::new(None);

/// For tests: another server takes the place of Google
pub fn use_drive_at(address: &str) {
    *lock(&TEST) = Some(address.into());
}

fn place(google: &str, path: &str) -> String {
    format!("{}{path}", lock(&TEST).as_deref().unwrap_or(google))
}

#[derive(Default)]
pub(crate) struct Drive {
    /// Access token and its end
    token: Mutex<Option<(String, u64)>>,
    /// Number of the last sign-in that began; an older one stops
    turn: AtomicU64,
    waiting: Mutex<bool>,
    error: Mutex<Option<String>>,
}

impl Drive {
    pub(super) fn state(&self) -> Vec<(&'static str, Value)> {
        let mut state = vec![("connected", json!(secrets::get(TOKEN).is_some())), ("connecting", json!(*lock(&self.waiting))), ("secret", json!(secrets::get(SECRET).is_some()))];
        if let Some(e) = &*lock(&self.error) {
            state.push(("error", json!(e)));
        }
        state
    }
}

/// For values in an address and in a form
fn code(text: &str) -> String {
    text.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { char::from(b).to_string() } else { format!("%{b:02X}") }).collect()
}

fn form(values: &[(&str, &str)]) -> String {
    values.iter().map(|(k, v)| format!("{k}={}", code(v))).collect::<Vec<_>>().join("&")
}

fn plain(text: &str) -> String {
    let (b, mut out, mut i) = (text.as_bytes(), vec![], 0);
    while i < b.len() {
        let hex = (b[i] == b'%').then(|| u8::from_str_radix(text.get(i + 1..i + 3)?, 16).ok()).flatten();
        out.push(hex.unwrap_or(if b[i] == b'+' { b' ' } else { b[i] }));
        i += if hex.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(120))).timeout_connect(Some(Duration::from_secs(10))).http_status_as_error(false).max_redirects(0).build().into()
}

fn answer(r: Result<ureq::http::Response<ureq::Body>, ureq::Error>) -> Result<(u16, Vec<u8>), String> {
    let mut r = r.map_err(|_| "Google Drive cannot be reached")?;
    let status = r.status().as_u16();
    let data = r.body_mut().with_config().limit(100 << 20).read_to_vec().map_err(|_| "Google Drive cannot be reached")?;
    Ok((status, data))
}

fn read(r: Result<ureq::http::Response<ureq::Body>, ureq::Error>) -> Result<Value, String> {
    let (status, data) = answer(r)?;
    let v: Value = serde_json::from_slice(&data).unwrap_or_default();
    if (200..300).contains(&status) {
        return Ok(v);
    }
    // Google writes the reason in one of two forms
    let why = v["error"]["message"].as_str().or(v["error_description"].as_str()).or(v["error"].as_str()).unwrap_or_default();
    Err(format!("Google Drive refused ({status}): {}", why.chars().take(200).collect::<String>()))
}

/// Waits for the browser. The answer is the code, after the state is examined.
fn wait_for_code(listener: &TcpListener, state: &str, stop: impl Fn() -> bool) -> Result<String, String> {
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    let end = Instant::now() + LONGEST;
    let (send, found) = std::sync::mpsc::channel();
    while Instant::now() < end && !stop() {
        // A browser opens connections that it may never use, so one of them must not stop the others
        if let Ok((stream, _)) = listener.accept() {
            let (send, state) = (send.clone(), state.to_owned());
            std::thread::spawn(move || page(stream, &state).map(|r| send.send(r)));
        } else if let Ok(r) = found.recv_timeout(Duration::from_millis(50)) {
            return r;
        }
    }
    Err("the sign-in at Google was not completed".into())
}

/// Answers one request of the browser. `None` if it is not the answer of the sign-in.
fn page(mut stream: TcpStream, state: &str) -> Option<Result<String, String>> {
    stream.set_nonblocking(false).and_then(|()| stream.set_read_timeout(Some(Duration::from_secs(20)))).ok()?;
    let mut head = [0; 8192];
    let n = stream.read(&mut head).ok().filter(|n| *n > 0)?;
    let line = String::from_utf8_lossy(&head[..n]).lines().next().unwrap_or_default().to_owned();
    let query = line.strip_prefix("GET /?").and_then(|l| l.split(' ').next()).unwrap_or_default();
    let get = |k: &str| query.split('&').find_map(|p| p.split_once('=').filter(|(n, _)| *n == k)).map(|(_, v)| plain(v));
    // Another page or a request for an icon is not the answer
    let result = (get("state").as_deref() == Some(state)).then(|| get("code").ok_or_else(|| "the access to Google Drive was not allowed".to_owned()));
    let text = match &result {
        Some(Ok(_)) => "FRCDesign is connected. You can close this page.",
        Some(Err(_)) => "FRCDesign is not connected. You can close this page.",
        None => "Not found",
    };
    let _ = write!(
        stream, "HTTP/1.1 {}\r\ncontent-type: text/html; charset=utf-8\r\ncontent-length: {}\r\ncache-control: no-store\r\nconnection: close\r\n\r\n{text}",
        if result.is_some() { "200 OK" } else { "404 Not Found" }, text.len()
    );
    result
}

impl App {
    /// Begins the sign-in; the window opens the address in the browser
    pub(super) fn drive_connect(self: &Arc<Self>, args: &Value) -> Result<Value, String> {
        let config = self.backup_config();
        let client = config.drive_client.trim().to_owned();
        if client.is_empty() {
            return Err("enter the client ID first".into());
        }
        if !secrets::available() {
            return Err("this system has no supported key store".into());
        }
        // Google calls it a secret, but for a desktop application it is only a second part of the ID
        if let Some(secret) = args["secret"].as_str().filter(|s| !s.trim().is_empty()) {
            secrets::set(SECRET, secret.trim())?;
        }
        let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
        let back = format!("http://127.0.0.1:{}", listener.local_addr().map_err(|e| e.to_string())?.port());
        let random = || {
            let mut b = [0; 32];
            getrandom::getrandom(&mut b).map(|()| URL_SAFE_NO_PAD.encode(b)).map_err(|e| e.to_string())
        };
        let (verifier, state) = (random()?, random()?);
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
        let url = place("https://accounts.google.com", "/o/oauth2/v2/auth?") + &form(&[
            ("client_id", &client), ("redirect_uri", &back), ("response_type", "code"), ("scope", SCOPE), ("state", &state), ("code_challenge", &challenge),
            ("code_challenge_method", "S256"), ("access_type", "offline"), ("prompt", "consent"),
        ]);
        let turn = self.together.backup.account.turn.fetch_add(1, Ordering::Relaxed) + 1;
        *lock(&self.together.backup.account.waiting) = true;
        *lock(&self.together.backup.account.error) = None;
        let app = self.clone();
        std::thread::spawn(move || {
            let drive = &app.together.backup.account;
            let other = || drive.turn.load(Ordering::Relaxed) != turn;
            let result = wait_for_code(&listener, &state, other).and_then(|code| {
                let secret = secrets::get(SECRET).unwrap_or_default();
                let mut values = vec![("client_id", &*client), ("code", &code), ("code_verifier", &verifier), ("grant_type", "authorization_code"), ("redirect_uri", &back)];
                if !secret.is_empty() {
                    values.push(("client_secret", &secret));
                }
                let r = read(agent().post(place("https://oauth2.googleapis.com", "/token")).content_type("application/x-www-form-urlencoded").send(form(&values)))?;
                let refresh = r["refresh_token"].as_str().ok_or("Google gave no lasting access; remove FRCDesign from the connected applications of your Google account and try again")?;
                secrets::set(TOKEN, refresh)?;
                *lock(&drive.token) = None;
                Ok(())
            });
            if other() {
                return;
            }
            match result {
                Ok(()) => app.drive_ready(),
                Err(e) => {
                    app.note("error", format!("backup: {e}"));
                    *lock(&drive.error) = Some(e);
                }
            }
            *lock(&drive.waiting) = false;
        });
        Ok(json!({ "url": url }))
    }

    pub(super) fn drive_disconnect(&self) -> Result<(), String> {
        let drive = &self.together.backup.account;
        drive.turn.fetch_add(1, Ordering::Relaxed);
        if let Some(token) = secrets::get(TOKEN) {
            // Without a connection the person can still remove the access in the Google account
            let _ = agent().post(place("https://oauth2.googleapis.com", "/revoke")).content_type("application/x-www-form-urlencoded").send(form(&[("token", &token)]));
        }
        (*lock(&drive.token), *lock(&drive.waiting), *lock(&drive.error)) = (None, false, None);
        secrets::set(TOKEN, "")?;
        secrets::set(SECRET, "")
    }

    fn drive_token(&self, config: &Config) -> Result<String, String> {
        let drive = &self.together.backup.account;
        let mut kept = lock(&drive.token);
        if let Some((t, end)) = &*kept
            && now() + 60 < *end
        {
            return Ok(t.clone());
        }
        let refresh = secrets::get(TOKEN).ok_or("connect Google Drive again")?;
        let secret = secrets::get(SECRET).unwrap_or_default();
        let mut values = vec![("client_id", config.drive_client.trim()), ("grant_type", "refresh_token"), ("refresh_token", &*refresh)];
        if !secret.is_empty() {
            values.push(("client_secret", &secret));
        }
        let (status, data) = answer(agent().post(place("https://oauth2.googleapis.com", "/token")).content_type("application/x-www-form-urlencoded").send(form(&values)))?;
        let v: Value = serde_json::from_slice(&data).unwrap_or_default();
        if v["error"] == "invalid_grant" {
            // The person removed the access, or it is too old
            secrets::set(TOKEN, "")?;
            return Err("connect Google Drive again".into());
        }
        let token = v["access_token"].as_str().filter(|_| status == 200).ok_or_else(|| format!("Google Drive refused ({status}): {}", v["error"].as_str().unwrap_or_default()))?;
        *kept = Some((token.into(), now() + v["expires_in"].as_u64().unwrap_or(0)));
        Ok(token.into())
    }

    fn drive_find(&self, token: &str, query: &str) -> Result<Vec<Value>, String> {
        let (mut all, mut page) = (vec![], String::new());
        loop {
            let url = place("https://www.googleapis.com", "/drive/v3/files?") + &form(&[
                ("q", query), ("fields", "nextPageToken,files(id,name,size,appProperties)"), ("pageSize", "1000"), ("spaces", "drive"), ("pageToken", &page),
            ]);
            let url = if page.is_empty() { url.trim_end_matches("&pageToken=").to_owned() } else { url };
            let v = read(agent().get(url).header("authorization", format!("Bearer {token}")).call())?;
            all.extend(v["files"].as_array().cloned().unwrap_or_default());
            match v["nextPageToken"].as_str() {
                Some(next) if all.len() < 20_000 => page = next.into(),
                _ => return Ok(all),
            }
        }
    }

    /// The folder in Google Drive; the application sees only the one that it made
    fn drive_folder(&self, token: &str, make: bool) -> Result<Option<String>, String> {
        const KIND: &str = "application/vnd.google-apps.folder";
        let found = self.drive_find(token, &format!("name = '{DIR}' and mimeType = '{KIND}' and trashed = false"))?;
        if let Some(id) = found.first().and_then(|f| f["id"].as_str()) {
            return Ok(Some(id.into()));
        }
        if !make {
            return Ok(None);
        }
        let request = agent().post(place("https://www.googleapis.com", "/drive/v3/files?fields=id")).header("authorization", format!("Bearer {token}")).content_type("application/json");
        let made = read(request.send(json!({ "name": DIR, "mimeType": KIND }).to_string()))?;
        Ok(Some(made["id"].as_str().ok_or("Google Drive gave a strange answer")?.into()))
    }

    pub(super) fn to_drive(&self, config: &Config, root: Id, name: &str, at: u64, data: &[u8]) -> Result<(), String> {
        let result = self.send_to_drive(config, root, name, at, data);
        if result.is_err() {
            // The next attempt gets a new access token, because this one can be the reason
            *lock(&self.together.backup.account.token) = None;
        }
        result
    }

    fn send_to_drive(&self, config: &Config, root: Id, name: &str, at: u64, data: &[u8]) -> Result<(), String> {
        let token = self.drive_token(config)?;
        let bearer = format!("Bearer {token}");
        let folder = self.drive_folder(&token, true)?.unwrap_or_default();
        let about = json!({ "name": format!("{} {}.frcbackup", clean(name), stamp(at)), "parents": [folder], "appProperties": { "project": root, "time": stamp(at) } });
        let line = format!("frc{}", Id::new());
        let mut body = format!("--{line}\r\ncontent-type: application/json; charset=UTF-8\r\n\r\n{about}\r\n--{line}\r\ncontent-type: application/octet-stream\r\n\r\n").into_bytes();
        body.extend(data);
        body.extend(format!("\r\n--{line}--").as_bytes());
        // A file appears in Google Drive only after the complete upload
        let request = agent().post(place("https://www.googleapis.com", "/upload/drive/v3/files?uploadType=multipart&fields=id,size")).header("authorization", &bearer);
        let made = read(request.content_type(format!("multipart/related; boundary={line}")).send(&body[..]))?;
        if made["size"].as_str().is_some_and(|s| s != data.len().to_string()) {
            return Err("the backup is not complete".into());
        }
        let query = format!("'{folder}' in parents and trashed = false and appProperties has {{ key='project' and value='{root}' }}");
        let mut all: Vec<(u64, String)> = self.drive_find(&token, &query)?.iter().filter_map(|f| Some((time_of(f["appProperties"]["time"].as_str()?)?, f["id"].as_str()?.into()))).collect();
        all.sort_by(|a, b| b.cmp(a));
        let stay = keep(&all.iter().map(|(at, _)| *at).collect::<Vec<_>>(), at, config.keep, 30);
        for ((_, id), _) in all.iter().zip(stay).filter(|(_, stay)| !stay) {
            let request = agent().patch(place("https://www.googleapis.com", &format!("/drive/v3/files/{}", code(id)))).header("authorization", &bearer).content_type("application/json");
            read(request.send(json!({ "trashed": true }).to_string()))?;
        }
        Ok(())
    }

    pub(super) fn drive_list(&self, config: &Config) -> Result<Vec<Value>, String> {
        let token = self.drive_token(config)?;
        let Some(folder) = self.drive_folder(&token, false)? else { return Ok(vec![]) };
        let files = self.drive_find(&token, &format!("'{folder}' in parents and trashed = false"))?;
        let one = |f: &Value| {
            let time = f["appProperties"]["time"].as_str()?;
            let name = f["name"].as_str()?.strip_suffix(&format!(" {time}.frcbackup")).unwrap_or(f["name"].as_str()?);
            Some(json!({ "drive": f["id"], "name": name, "at": time_of(time)?, "bytes": f["size"].as_str().and_then(|s| s.parse::<u64>().ok()) }))
        };
        let mut all: Vec<Value> = files.iter().filter_map(one).collect();
        all.sort_by_key(|f| std::cmp::Reverse(f["at"].as_u64()));
        Ok(all)
    }

    pub(super) fn from_drive(&self, config: &Config, id: &str) -> Result<Vec<u8>, String> {
        let token = self.drive_token(config)?;
        let url = place("https://www.googleapis.com", &format!("/drive/v3/files/{}?alt=media", code(id)));
        match answer(agent().get(url).header("authorization", format!("Bearer {token}")).call())? {
            (200, data) => Ok(data),
            (status, _) => Err(format!("Google Drive refused ({status}): ")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_in_addresses() {
        let text = "a b&c=d/ğ+'";
        assert_eq!(code(text), "a%20b%26c%3Dd%2F%C4%9F%2B%27");
        assert_eq!(plain(&code(text)), text);
        assert_eq!(plain("a+b%2"), "a b%2");
        // The example of RFC 7636, appendix B
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        assert_eq!(URL_SAFE_NO_PAD.encode(Sha256::digest(verifier)), "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
    }
}
