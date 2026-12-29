//! Parts and robots from and to Onshape, with its REST API and the API key of the person. An address is a link that the person
//! copied; nothing is searched or read by itself, because Onshape forbids automated reading of its public documents.
//! Onshape counts the calls of a year, so each action needs only a few.

use crate::files::More;
use crate::{Answer, App, Reply, lock, now, secrets, text};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use frc_engine::Library;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const KEY: &str = "onshape";
/// Largest answer that is read
const LARGEST: u64 = 500 << 20;
/// A translation of a large robot needs minutes
const LONGEST: Duration = Duration::from_secs(1200);

static TEST: Mutex<Option<String>> = Mutex::new(None);

/// For tests: another server takes the place of Onshape
pub fn use_onshape_at(address: &str) {
    *lock(&TEST) = Some(address.into());
}

/// A key counts only for one address of Onshape; a company has its own
#[derive(Clone, Serialize, Deserialize)]
struct Key {
    host: String,
    access: String,
    secret: String,
}

fn right_host(host: &str) -> bool {
    host.strip_suffix(".onshape.com").is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'))
}

#[derive(Clone, Debug, PartialEq)]
struct Link {
    host: String,
    document: String,
    /// w, v or m, and its number
    version: Option<(char, String)>,
    element: Option<String>,
}

impl Link {
    fn of(address: &str) -> Option<Link> {
        let rest = address.trim().strip_prefix("https://")?;
        let mut parts = rest.split(['?', '#']).next()?.split('/').filter(|p| !p.is_empty());
        let id = |t: Option<&str>| t.filter(|t| t.len() == 24 && t.bytes().all(|b| b.is_ascii_hexdigit())).map(str::to_ascii_lowercase);
        let host = parts.next().filter(|h| right_host(h))?.to_owned();
        parts.next().filter(|p| *p == "documents")?;
        let mut link = Link { host, document: id(parts.next())?, version: None, element: None };
        while let Some(kind) = parts.next() {
            match kind {
                "w" | "v" | "m" => link.version = Some((kind.chars().next()?, id(parts.next())?)),
                "e" => link.element = Some(id(parts.next())?),
                _ => return None,
            }
        }
        Some(link)
    }

    /// The part of an address that chooses a version of the document
    fn place(&self) -> String {
        let (kind, id) = self.version.as_ref().expect("it is found before");
        format!("d/{}/{kind}/{id}", self.document)
    }
}

#[derive(Default)]
struct Job {
    kind: &'static str,
    /// What it does now, as a word for the window
    phase: &'static str,
    since: u64,
    error: Option<String>,
    /// Address of a new document, or the number of new items
    result: Option<Value>,
}

#[derive(Default)]
pub(crate) struct Onshape {
    job: Mutex<Job>,
    /// Number of the job; an older one stops
    turn: AtomicU64,
    /// Calls that count for Onshape since the start
    calls: AtomicU64,
}

struct Client<'a> {
    key: Key,
    agent: ureq::Agent,
    calls: &'a AtomicU64,
}

type Got = ureq::http::Response<ureq::Body>;

impl Client<'_> {
    fn url(&self, path: &str) -> String {
        let base = lock(&TEST).clone().unwrap_or_else(|| format!("https://{}", self.key.host));
        format!("{base}/api/v17{path}")
    }

    fn ours(&self, url: &str) -> bool {
        match &*lock(&TEST) {
            Some(test) => url.strip_prefix(&**test).is_some_and(|r| r.starts_with('/')),
            None => url.strip_prefix("https://").and_then(|r| r.split(['/', '?', '#']).next()).is_some_and(right_host),
        }
    }

    /// The key goes only to Onshape, also when an answer names another place for the file
    fn sent(&self, url: &str, body: Option<(&str, &[u8])>) -> Result<Got, String> {
        let login = self.ours(url).then(|| format!("Basic {}", STANDARD.encode(format!("{}:{}", self.key.access, self.key.secret))));
        let accept = "application/json;charset=UTF-8; qs=0.09, application/octet-stream";
        let result = match body {
            Some((kind, data)) => {
                let r = self.agent.post(url).header("accept", accept).content_type(kind);
                login.iter().fold(r, |r, l| r.header("authorization", l)).send(data)
            }
            None => {
                let r = self.agent.get(url).header("accept", accept);
                login.iter().fold(r, |r, l| r.header("authorization", l)).call()
            }
        };
        let r = result.map_err(|_| "Onshape cannot be reached")?;
        if login.is_some() && r.status().as_u16() < 400 {
            self.calls.fetch_add(1, Ordering::Relaxed);
        }
        Ok(r)
    }

    fn ask(&self, path: &str, body: Option<(&str, &[u8])>) -> Result<Vec<u8>, String> {
        let (mut url, mut waited) = (self.url(path), false);
        for _ in 0..6 {
            let mut r = self.sent(&url, body)?;
            let status = r.status().as_u16();
            let header = |name: &str| r.headers().get(name).and_then(|v| v.to_str().ok()).map(str::to_owned);
            match status {
                200..=299 => {
                    let mut data = vec![];
                    r.body_mut().as_reader().take(LARGEST + 1).read_to_end(&mut data).map_err(|_| "Onshape cannot be reached")?;
                    return if data.len() as u64 > LARGEST { Err("the file is larger than 500 MB".into()) } else { Ok(data) };
                }
                301 | 302 | 303 | 307 | 308 if body.is_none() => {
                    let to = header("location").ok_or("Onshape gave a strange answer")?;
                    let safe = to.starts_with("https://") || lock(&TEST).is_some();
                    url = if to.starts_with('/') { self.url("").trim_end_matches("/api/v17").to_owned() + &to } else if safe { to } else { return Err("Onshape gave a strange answer".into()) };
                }
                429 if !waited => {
                    waited = true;
                    let wait = header("retry-after").and_then(|s| s.parse().ok()).unwrap_or(5u64);
                    if wait > 60 {
                        return Err("Onshape is asked too often; try again later".into());
                    }
                    std::thread::sleep(Duration::from_secs(wait));
                }
                _ => {
                    let said = r.body_mut().with_config().limit(100_000).read_to_vec().unwrap_or_default();
                    let said: Value = serde_json::from_slice(&said).unwrap_or_default();
                    let why: String = said["message"].as_str().unwrap_or_default().chars().filter(|c| !c.is_control()).take(200).collect();
                    return Err(match status {
                        401 => "Onshape does not accept the API key".into(),
                        402 => "the yearly number of API calls of this Onshape account is used".into(),
                        403 => format!("Onshape does not allow this: {why}"),
                        404 => "Onshape does not have this document, or your account cannot see it".into(),
                        429 => "Onshape is asked too often; try again later".into(),
                        _ => format!("Onshape refused ({status}): {why}"),
                    });
                }
            }
        }
        Err("Onshape gave a strange answer".into())
    }

    fn json(&self, path: &str, body: Option<&Value>) -> Result<Value, String> {
        let body = body.map(|b| b.to_string());
        let data = self.ask(path, body.as_ref().map(|b| ("application/json;charset=UTF-8; qs=0.09", b.as_bytes())))?;
        serde_json::from_slice(&data).map_err(|_| "Onshape gave a strange answer".into())
    }

    /// Asks more and more slowly, because each question counts
    fn translated(&self, id: &str, stop: &dyn Fn() -> bool) -> Result<Value, String> {
        let begin = Instant::now();
        let mut pause = if lock(&TEST).is_some() { 0.05 } else { 1.5 };
        while begin.elapsed() < LONGEST {
            let next = Instant::now() + Duration::from_secs_f64(pause);
            while Instant::now() < next {
                if stop() {
                    return Err("stopped".into());
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            pause = (pause * 1.6_f64).min(30.0);
            let r = self.json(&format!("/translations/{}", word(id)?), None)?;
            match r["requestState"].as_str() {
                Some("DONE") => return Ok(r),
                Some("FAILED") => return Err(format!("Onshape could not translate it: {}", r["failureReason"].as_str().unwrap_or("?").chars().take(200).collect::<String>())),
                _ => {}
            }
        }
        Err("the translation at Onshape takes too long".into())
    }
}

/// A number from an answer that goes into an address
fn word(id: &str) -> Result<&str, String> {
    if !id.is_empty() && id.len() < 100 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') { Ok(id) } else { Err("Onshape gave a strange answer".into()) }
}

fn kind_of(element: &Value) -> Option<&'static str> {
    match element["elementType"].as_str()? {
        "PARTSTUDIO" => Some("parts"),
        "ASSEMBLY" => Some("assembly"),
        _ => None,
    }
}

/// Part number and density of each part of a part studio, by its name. A name that is there twice with other values is left out.
fn about(parts: &Value) -> HashMap<String, More> {
    let mut all: HashMap<String, Option<More>> = HashMap::new();
    for p in parts.as_array().into_iter().flatten() {
        let Some(name) = p["name"].as_str() else { continue };
        let property = |v: &Value| v["name"] == "DENS";
        let density = p["material"]["properties"].as_array().into_iter().flatten().find(|v| property(v));
        let density = density.filter(|v| v["units"].as_str().is_none_or(|u| u.is_empty() || u == "kg/m^3"));
        let density = density.and_then(|v| v["value"].as_f64().or_else(|| v["value"].as_str()?.trim().parse().ok())).filter(|d: &f64| *d > 0.0 && d.is_finite());
        let more = More { number: p["partNumber"].as_str().unwrap_or_default().chars().take(100).collect(), density_kg_m3: density };
        all.entry(name.trim().to_owned()).and_modify(|o| if o.as_ref() != Some(&more) { *o = None }).or_insert(Some(more.clone()));
    }
    all.into_iter().filter_map(|(k, v)| Some((k, v?))).collect()
}

fn multipart(name: &str, data: &[u8]) -> (String, Vec<u8>) {
    let line = format!("frc{}", frc_model::Id::new());
    let mut body = vec![];
    let fields = [
        ("formatName", ""), ("translate", "true"), ("storeInDocument", "true"), ("flattenAssemblies", "false"), ("allowFaultyParts", "true"), ("createComposite", "false"),
        ("splitAssembliesIntoMultipleDocuments", "false"), ("importWithinDocument", "true"), ("yAxisIsUp", "false"), ("importAppearances", "true"), ("notifyUser", "false"),
        ("encodedFilename", name),
    ];
    for (k, v) in fields {
        let _ = write!(body, "--{line}\r\ncontent-disposition: form-data; name=\"{k}\"\r\n\r\n{v}\r\n");
    }
    let _ = write!(body, "--{line}\r\ncontent-disposition: form-data; name=\"file\"; filename=\"robot.step\"\r\ncontent-type: application/octet-stream\r\n\r\n");
    body.extend_from_slice(data);
    let _ = write!(body, "\r\n--{line}--\r\n");
    (format!("multipart/form-data; boundary={line}"), body)
}

impl App {
    pub(crate) fn onshape(&self) -> Value {
        let key = secrets::get(KEY).and_then(|k| serde_json::from_str::<Key>(&k).ok());
        let job = lock(&self.onshape.job);
        json!({
            "host": key.map(|k| k.host), "secure_store": secrets::available(), "calls": self.onshape.calls.load(Ordering::Relaxed),
            "job": { "kind": job.kind, "phase": job.phase, "seconds": now().saturating_sub(job.since), "error": job.error, "result": job.result },
        })
    }

    /// Without a key the present one is deleted
    pub(crate) fn onshape_key(&self, args: &Value) -> Answer {
        let get = |k: &str| args[k].as_str().unwrap_or_default().trim().to_owned();
        let key = Key { host: get("host").trim_start_matches("https://").trim_end_matches('/').to_ascii_lowercase(), access: get("access"), secret: get("secret") };
        if key.access.is_empty() && key.secret.is_empty() {
            secrets::set(KEY, "")?;
        } else if !right_host(&key.host) {
            return Err("the address must be like cad.onshape.com".into());
        } else if key.access.is_empty() || key.secret.is_empty() || (key.access.clone() + &key.secret).contains(|c: char| !c.is_ascii_graphic() || c == ':') {
            return Err("both parts of the API key are necessary".into());
        } else {
            secrets::set(KEY, &serde_json::to_string(&key).map_err(text)?)?;
        }
        Ok(Reply::Json(self.onshape()))
    }

    fn onshape_client(&self) -> Result<Client<'_>, String> {
        let key = secrets::get(KEY).and_then(|k| serde_json::from_str(&k).ok()).ok_or("enter the API key of Onshape first")?;
        let agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(900))).timeout_connect(Some(Duration::from_secs(10))).http_status_as_error(false).max_redirects(0).build();
        Ok(Client { key, agent: agent.into(), calls: &self.onshape.calls })
    }

    /// The name of the document and its tabs that can be read
    pub(crate) fn onshape_open(&self, args: &Value) -> Answer {
        let mut link = Link::of(args["link"].as_str().unwrap_or_default()).ok_or("this is not a link to an Onshape document")?;
        let client = self.onshape_client()?;
        if client.key.host != link.host {
            return Err(format!("the API key is for {}, and the link is for {}", client.key.host, link.host));
        }
        let document = client.json(&format!("/documents/{}", link.document), None)?;
        if link.version.is_none() {
            link.version = Some(('w', word(document["defaultWorkspace"]["id"].as_str().unwrap_or_default())?.into()));
        }
        let elements = client.json(&format!("/documents/{}/elements", link.place()), None)?;
        let tabs = elements.as_array().into_iter().flatten().filter_map(|e| Some(json!({ "id": word(e["id"].as_str()?).ok()?, "name": e["name"], "kind": kind_of(e)? })));
        let tabs: Vec<Value> = tabs.collect();
        if tabs.is_empty() {
            return Err("this document has no parts and no assembly".into());
        }
        let chosen = link.element.as_ref().filter(|e| tabs.iter().any(|t| t["id"] == ***e)).cloned();
        let chosen = chosen.map_or_else(|| tabs.iter().find(|t| t["kind"] == "assembly").unwrap_or(&tabs[0])["id"].clone(), |e| json!(e));
        Ok(Reply::Json(json!({ "name": document["name"], "place": link.place(), "tabs": tabs, "chosen": chosen })))
    }

    fn onshape_job(self: &Arc<Self>, kind: &'static str, work: impl FnOnce(&App, &Client, &dyn Fn(&'static str) -> Result<(), String>, &dyn Fn() -> bool) -> Result<Value, String> + Send + 'static) -> Answer {
        self.onshape_client()?;
        let turn = {
            let mut job = lock(&self.onshape.job);
            if !job.phase.is_empty() {
                return Err("Onshape is busy; wait or stop it".into());
            }
            *job = Job { kind, phase: "asks", since: now(), ..Job::default() };
            self.onshape.turn.fetch_add(1, Ordering::Relaxed) + 1
        };
        let app = self.clone();
        std::thread::spawn(move || {
            let stop = || app.onshape.turn.load(Ordering::Relaxed) != turn;
            let phase = |name| if stop() { Err("stopped".to_owned()) } else { Ok(lock(&app.onshape.job).phase = name) };
            let result = app.onshape_client().and_then(|client| work(&app, &client, &phase, &stop));
            let mut job = lock(&app.onshape.job);
            if stop() {
                return;
            }
            job.phase = "";
            match result {
                Ok(r) => job.result = Some(r),
                Err(e) => {
                    app.note("error", format!("Onshape: {e}"));
                    job.error = Some(e);
                }
            }
        });
        Ok(Reply::Json(self.onshape()))
    }

    pub(crate) fn onshape_stop(&self) -> Value {
        let mut job = lock(&self.onshape.job);
        self.onshape.turn.fetch_add(1, Ordering::Relaxed);
        *job = Job::default();
        drop(job);
        self.onshape()
    }

    pub(crate) fn onshape_import(self: &Arc<Self>, args: &Value) -> Answer {
        let get = |k: &str| args[k].as_str().unwrap_or_default().to_owned();
        let (place, tab, name, parts) = (get("place"), word(&get("tab"))?.to_owned(), get("name"), args["kind"] == "parts");
        if !place.split('/').all(|p| word(p).is_ok()) {
            return Err("this is not a link to an Onshape document".into());
        }
        let project = self.project().number;
        self.onshape_job("import", move |app, client, phase, stop| {
            let known = if parts { about(&client.json(&format!("/parts/{place}/e/{tab}"), None)?) } else { HashMap::new() };
            let kind = if parts { "partstudios" } else { "assemblies" };
            let wanted = json!({ "storeInDocument": false, "notifyUser": false, "stepVersionString": "AP242", "stepUnit": "MILLIMETER", "grouping": true });
            phase("translates")?;
            let begun = client.json(&format!("/{kind}/{place}/e/{tab}/export/step"), Some(&wanted))?;
            let done = client.translated(begun["id"].as_str().unwrap_or_default(), stop)?;
            let file = done["resultExternalDataIds"][0].as_str().ok_or("Onshape gave no file")?;
            let document = place.split('/').nth(1).unwrap_or_default();
            phase("loads")?;
            let data = client.ask(&format!("/documents/d/{document}/externaldata/{}", word(file)?), None)?;
            phase("reads")?;
            let command = app.step_command(&data, &format!("{name}.step"), &|part| known.get(part).cloned())?;
            // After a stop, or in another project, nothing is added
            phase("reads")?;
            let mut present = app.project();
            if present.number != project {
                return Err("another project was opened, so nothing was added".into());
            }
            let touched = present.history.run(&command).map_err(text)?;
            Ok(json!({ "items": touched.len() }))
        })
    }

    pub(crate) fn onshape_export(self: &Arc<Self>, args: &Value) -> Answer {
        let name: String = args["name"].as_str().unwrap_or_default().trim().chars().take(200).collect();
        if name.is_empty() {
            return Err("the document needs a name".into());
        }
        let (public, makers) = (args["public"] == true, args["makers"] == true);
        self.onshape_job("export", move |app, client, phase, stop| {
            phase("writes")?;
            let document = app.document();
            let library = app.library();
            // The files of makers stay here unless the person wants them there
            let simple = |library: &Library| {
                let mut simple = library.clone();
                for c in library.all().filter(|c| c.cad.is_some()) {
                    simple.put(frc_engine::library::Component { cad: None, ..c.clone() });
                }
                simple
            };
            let data = if makers { app.robot_step(&document, &library)? } else { app.robot_step(&document, &simple(&library))? };
            phase("sends")?;
            let made = client.json("/documents", Some(&json!({ "name": name, "isPublic": public })))?;
            let id = word(made["id"].as_str().unwrap_or_default())?.to_owned();
            let space = word(made["defaultWorkspace"]["id"].as_str().unwrap_or_default())?.to_owned();
            let link = format!("https://{}/documents/{id}/w/{space}", client.key.host);
            let send = || {
                let (kind, body) = multipart(&name, &data);
                let begun = client.ask(&format!("/translations/d/{id}/w/{space}"), Some((&kind, &body)))?;
                let begun: Value = serde_json::from_slice(&begun).map_err(|_| "Onshape gave a strange answer")?;
                phase("translates")?;
                client.translated(begun["id"].as_str().unwrap_or_default(), stop)
            };
            let done = send().map_err(|e| format!("{e} (the new document stays empty: {link})"))?;
            let tab = done["resultElementIds"][0].as_str().and_then(|e| word(e).ok()).map_or_else(String::new, |e| format!("/e/{e}"));
            Ok(json!({ "link": link + &tab }))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const D: &str = "0123456789abcdef01234567";

    #[test]
    fn links() {
        let link = Link::of(&format!(" https://cad.onshape.com/documents/{D}/w/{D}/e/{D}?renderMode=0 ")).unwrap();
        assert_eq!((link.place(), link.element.as_deref()), (format!("d/{D}/w/{D}"), Some(D)));
        assert_eq!(Link::of(&format!("https://team.onshape.com/documents/{D}")).unwrap().version, None);
        for wrong in [
            format!("http://cad.onshape.com/documents/{D}"), format!("https://cad.onshape.com.evil.org/documents/{D}"), format!("https://evilonshape.com/documents/{D}"),
            format!("https://a@cad.onshape.com/documents/{D}"), "https://cad.onshape.com/documents/12".into(), format!("https://cad.onshape.com/documents/{D}/w/../e/{D}"),
        ] {
            assert_eq!(Link::of(&wrong), None, "{wrong}");
        }
    }

    #[test]
    fn density_by_name() {
        let part = |name: &str, d: &str, unit: &str| json!({ "name": name, "partNumber": "P1", "material": { "properties": [{ "name": "DENS", "value": d, "units": unit }] } });
        let all = about(&json!([part("Plate", "2700", "kg/m^3"), part("Two", "1", "kg/m^3"), part("Two", "2", "kg/m^3"), part("Odd", "0.1", "lb/in^3"), { "name": "None" }]));
        assert_eq!((all["Plate"].density_kg_m3, &*all["Plate"].number, all["Odd"].density_kg_m3, all["None"].density_kg_m3), (Some(2700.0), "P1", None, None));
        assert!(!all.contains_key("Two"));
    }
}
