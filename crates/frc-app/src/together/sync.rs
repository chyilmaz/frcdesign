//! Work with the server of the team. The project has the link `{ server, project, base }`: `base` is the version of the
//! server from which the present work comes. The link is a part of each step of the history, so undo, saves and copies keep
//! it correct. The password is never stored; the token is in the key store of the system.
//!
//! `team/<project>/` in the data directory has copies of versions (`<n>.pack`), the history (`history.json`) and what
//! waits to be sent (`waiting.pack` with `waiting.json`).

use super::net::{self, Trouble};
use super::{LINK, Merging, plain};
use crate::{Answer, App, Reply, arg, lock, secrets, text, write_whole};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use frc_model::merge::merge;
use frc_model::{Document, FeatureKind, Id, Source, compare};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const EVERY: Duration = Duration::from_secs(30);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Link {
    pub server: String,
    pub project: Id,
    pub base: u32,
}

impl Link {
    pub fn of(d: &Document) -> Option<Link> {
        Link::deserialize(d.extra.get(LINK)?).ok()
    }

    pub fn put(&self, d: &mut Document) {
        d.extra.insert(LINK.into(), json!(self));
    }
}

/// `team.json` in the data directory
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Account {
    server: String,
    user: Id,
    login: String,
    name: String,
    admin: bool,
}

impl Account {
    fn key(&self) -> String {
        format!("team {} {}", self.server, self.login)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Version {
    n: u32,
    at: u64,
    author: String,
    note: String,
    #[serde(default)]
    changed: Vec<Id>,
    #[serde(default)]
    removed: Vec<Id>,
}

/// What the server said last about a project
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct Shared {
    name: String,
    role: String,
    everyone: Option<String>,
    members: Vec<Value>,
    versions: Vec<Version>,
}

#[derive(Serialize, Deserialize)]
struct Waiting {
    base: u32,
    note: String,
}

#[derive(Default)]
pub(crate) struct Team {
    /// Held during work that changes the link, so the automatic check and the person do not mix
    alone: Mutex<()>,
    checked: Mutex<Option<Instant>>,
    /// Result of the last connection
    trouble: Mutex<Option<Trouble>>,
    /// A project that is deleted on the server, or that the person may not see any more
    gone: Mutex<Option<Id>>,
    shared: Mutex<Option<(Id, Shared)>>,
    /// The version from which the work comes
    base: Mutex<Option<(Id, u32, Arc<Document>)>>,
    /// If the revision of a project has changes to send
    changed: Mutex<Option<((u64, u64), bool)>>,
}

impl App {
    fn account_file(&self) -> PathBuf {
        self.places.data.join("team.json")
    }

    fn account(&self) -> Option<Account> {
        serde_json::from_slice(&fs::read(self.account_file()).ok()?).ok()
    }

    fn link(&self) -> Option<Link> {
        Link::of(self.project().history.doc())
    }

    fn cache(&self, project: Id) -> PathBuf {
        self.places.data.join("team").join(project.to_string())
    }

    /// A request with the session of the person
    fn team_call(&self, name: &str, args: &Value, slow: bool) -> Result<Value, Trouble> {
        let sign_in = || Trouble::Refused("sign_in".into(), "sign in first".into());
        let account = self.account().ok_or_else(sign_in)?;
        let token = secrets::get(&account.key()).ok_or_else(sign_in)?;
        let result = net::call(&account.server, Some(&token), name, args, slow);
        if result.as_ref().is_err_and(|t| t.is("sign_in")) {
            // The session ended, so the token has no use any more
            let _ = secrets::set(&account.key(), "");
        }
        *lock(&self.together.team.trouble) = match &result {
            Err(t) if *t == Trouble::Offline || t.is("sign_in") => Some(t.clone()),
            _ => None,
        };
        result
    }

    // ---- account ----------------------------------------------------------------------------------------------------

    /// `login` with a password, or `register` with a code
    fn enter(&self, request: &str, args: &Value) -> Answer {
        let (server, _) = net::address(args["server"].as_str().unwrap_or_default())?;
        net::hello(&server)?;
        let answer = net::call(&server, None, request, args, false)?;
        let user = &answer["user"];
        let account = Account { server, user: arg(user, "id")?, login: arg(user, "login")?, name: arg(user, "name")?, admin: user["admin"] == true };
        secrets::set(&account.key(), answer["token"].as_str().unwrap_or_default())?;
        write_whole(&self.account_file(), json!(account).to_string().as_bytes()).map_err(text)?;
        *lock(&self.together.team.trouble) = None;
        self.team_check();
        Ok(Reply::Json(self.team_state()))
    }

    fn leave(&self, everywhere: bool) -> Answer {
        let result = self.team_call(if everywhere { "logout_everywhere" } else { "logout" }, &json!({}), false);
        if everywhere {
            // The person must know if the other computers still have a session
            result?;
        }
        if let Some(account) = self.account() {
            secrets::set(&account.key(), "")?;
            fs::remove_file(self.account_file()).map_err(text)?;
        }
        *lock(&self.together.team.trouble) = None;
        Ok(Reply::Json(self.team_state()))
    }

    // ---- what is known about the project -----------------------------------------------------------------------------

    fn shared(&self, project: Id) -> Shared {
        let mut shared = lock(&self.together.team.shared);
        if shared.as_ref().is_none_or(|(id, _)| *id != project) {
            let file = fs::read(self.cache(project).join("history.json")).ok();
            *shared = Some((project, file.and_then(|f| serde_json::from_slice(&f).ok()).unwrap_or_default()));
        }
        shared.as_ref().map(|(_, s)| s.clone()).unwrap_or_default()
    }

    /// Asks the server for the versions that are not known here
    fn refresh(&self, project: Id) -> Result<Shared, Trouble> {
        let old = self.shared(project);
        let mut known = old.versions.clone();
        let wrong = |e: String| Trouble::Refused("strange".into(), e);
        let ask = |known: &[Version]| self.team_call("project", &json!({ "project": project, "after": known.len().saturating_sub(1) }), false);
        let first = ask(&known);
        *lock(&self.together.team.gone) = first.as_ref().is_err_and(|t| t.is("not_found")).then_some(project);
        let mut answer = first?;
        let mut new: Vec<Version> = arg(&answer, "versions").map_err(wrong)?;
        // The last known version comes again. If it is another one, the server was set back to an old backup.
        if let Some(last) = known.last()
            && new.first().is_none_or(|v| (v.n, v.at) != (last.n, last.at))
        {
            known.clear();
            self.forget(project);
            answer = ask(&known)?;
            new = arg(&answer, "versions").map_err(wrong)?;
        }
        known.pop();
        known.extend(new);
        let get = |k: &str| answer[k].as_str().unwrap_or_default().to_owned();
        let next = Shared {
            name: get("name"), role: get("role"), everyone: answer["everyone"].as_str().map(Into::into), members: answer["members"].as_array().cloned().unwrap_or_default(), versions: known,
        };
        let file = self.cache(project).join("history.json");
        if let Err(e) = fs::create_dir_all(self.cache(project)).and_then(|()| write_whole(&file, json!(next).to_string().as_bytes())) {
            self.note("error", format!("team: {e}"));
        }
        *lock(&self.together.team.shared) = Some((project, next.clone()));
        Ok(next)
    }

    /// Removes the copies of versions
    fn forget(&self, project: Id) {
        for f in fs::read_dir(self.cache(project)).into_iter().flatten().flatten().map(|f| f.path()) {
            let number = f.file_stem().is_some_and(|n| n.to_string_lossy().parse::<u32>().is_ok());
            if number && f.extension().is_some_and(|e| e == "pack") {
                let _ = fs::remove_file(f);
            }
        }
        *lock(&self.together.team.base) = None;
    }

    /// A version of the server, from the copy here or from the server
    pub(super) fn team_version(&self, project: Id, n: u32, only_here: bool) -> Result<Document, Trouble> {
        let file = self.cache(project).join(format!("{n}.pack"));
        if let Some(d) = fs::read(&file).ok().and_then(|data| frc_model::unpack(&data).ok()) {
            return Ok(plain(&d));
        }
        if only_here {
            return Err(Trouble::Offline);
        }
        let answer = self.team_call("download", &json!({ "project": project, "version": n }), true)?;
        let strange = |e: String| Trouble::Refused("strange".into(), e);
        let data = STANDARD.decode(answer["data"].as_str().unwrap_or_default()).map_err(|e| strange(text(e)))?;
        let document = frc_model::unpack(&data).map_err(|e| strange(e.text()))?;
        self.keep_version(project, n, &data);
        Ok(plain(&document))
    }

    fn keep_version(&self, project: Id, n: u32, data: &[u8]) {
        let dir = self.cache(project);
        let result = fs::create_dir_all(&dir).and_then(|()| write_whole(&dir.join(format!("{n}.pack")), data));
        if let Err(e) = result {
            self.note("error", format!("team: {e}"));
        }
        // Only the newest ones are needed often; the others come from the server again
        for old in 1..n.saturating_sub(12) {
            let _ = fs::remove_file(dir.join(format!("{old}.pack")));
        }
    }

    /// If the project has changes that are not on the server; `None` if the version of the server is not on this computer
    fn to_send(&self, link: &Link) -> Option<bool> {
        let (document, state) = {
            let p = self.project();
            (p.history.doc().clone(), (p.number, p.history.revision()))
        };
        if let Some((s, changed)) = *lock(&self.together.team.changed)
            && s == state
        {
            return Some(changed);
        }
        let mut base = lock(&self.together.team.base);
        if base.as_ref().is_none_or(|(p, n, _)| (*p, *n) != (link.project, link.base)) {
            *base = Some((link.project, link.base, Arc::new(self.team_version(link.project, link.base, true).ok()?)));
        }
        let changed = !compare::same(&base.as_ref()?.2, &plain(&document));
        *lock(&self.together.team.changed) = Some((state, changed));
        Some(changed)
    }

    /// What the window shows. It uses no connection.
    fn team_state(&self) -> Value {
        let (account, link) = (self.account(), self.link());
        let trouble = lock(&self.together.team.trouble).clone();
        let signed_in = account.as_ref().is_some_and(|a| secrets::get(&a.key()).is_some());
        let mut v = json!({ "account": account, "signed_in": signed_in, "secure_store": secrets::available(), "link": link, "offline": trouble == Some(Trouble::Offline) });
        let Some(link) = link else {
            v["state"] = json!("none");
            return v;
        };
        let shared = self.shared(link.project);
        let newest = shared.versions.last().map_or(0, |v| v.n);
        let changed = self.to_send(&link);
        let state = match (&account, changed, newest > link.base) {
            (Some(a), ..) if a.server != link.server => "other_server",
            _ if !signed_in => "sign_in",
            _ if *lock(&self.together.team.gone) == Some(link.project) => "gone",
            _ if newest < link.base && newest > 0 => "set_back",
            (_, Some(true), true) => "both",
            (_, _, true) => "newer",
            (_, Some(true), _) => "to_send",
            _ => "up_to_date",
        };
        v["state"] = json!(state);
        v["waiting"] = json!(self.waiting(&link).is_some());
        v["project"] = json!({ "name": shared.name, "role": shared.role, "everyone": shared.everyone, "members": shared.members });
        v["newest"] = json!(shared.versions.last());
        v["versions"] = json!(shared.versions.iter().rev().map(|v| json!({ "n": v.n, "at": v.at, "author": v.author, "note": v.note })).collect::<Vec<_>>());
        v["missing"] = json!(self.missing_files());
        v
    }

    // ---- send ----------------------------------------------------------------------------------------------------------

    /// Changes the link in all steps that have the version `from`
    fn move_link(&self, number: u64, from: Option<&Link>, to: Option<&Link>, save: bool) {
        let mut p = self.project();
        if p.number != number {
            return;
        }
        let clean = p.history.revision() == p.saved;
        p.history.relabel(|d| {
            if Link::of(d).as_ref() == from {
                match to {
                    Some(l) => l.put(d),
                    None => drop(d.extra.remove(LINK)),
                }
            }
        });
        let on_disk = p.path.is_some();
        drop(p);
        if on_disk && (clean || save)
            && let Err(e) = self.save(None, false)
        {
            self.note("error", format!("save: {e}"));
        }
    }

    fn waiting(&self, link: &Link) -> Option<(Waiting, Vec<u8>)> {
        let dir = self.cache(link.project);
        let w: Waiting = serde_json::from_slice(&fs::read(dir.join("waiting.json")).ok()?).ok()?;
        (w.base == link.base).then_some(())?;
        Some((w, fs::read(dir.join("waiting.pack")).ok()?))
    }

    fn no_waiting(&self, project: Id) {
        let dir = self.cache(project);
        let _ = fs::remove_file(dir.join("waiting.json")).and_then(|()| fs::remove_file(dir.join("waiting.pack")));
    }

    /// Sends what waits. If an answer was lost before, the server has it already and only the link changes.
    fn send_waiting(&self, number: u64, link: &Link, by_hand: bool) -> Result<(), Trouble> {
        let Some((waiting, pack)) = self.waiting(link) else { return Ok(()) };
        let args = json!({ "project": link.project, "base": link.base, "note": waiting.note, "data": STANDARD.encode(&pack) });
        match self.team_call("upload", &args, true) {
            Ok(_) => self.keep_version(link.project, link.base + 1, &pack),
            Err(t) if t.is("not_newest") => {
                let there = self.team_version(link.project, link.base + 1, false)?;
                if !frc_model::unpack(&pack).is_ok_and(|ours| compare::same(&ours, &there)) {
                    self.no_waiting(link.project);
                    let _ = self.refresh(link.project);
                    return Err(t);
                }
            }
            Err(t) => {
                if t != Trouble::Offline {
                    self.no_waiting(link.project);
                }
                return Err(t);
            }
        }
        self.no_waiting(link.project);
        self.move_link(number, Some(link), Some(&Link { base: link.base + 1, ..link.clone() }), by_hand);
        self.note("info", format!("version {} is on the server of the team", link.base + 1));
        self.refresh(link.project).map(drop)
    }

    fn send(&self, args: &Value) -> Answer {
        let note = args["note"].as_str().unwrap_or_default().trim().to_owned();
        let _alone = lock(&self.together.team.alone);
        let link = self.own_link()?;
        let (document, number) = {
            let p = self.project();
            (plain(p.history.doc()), p.number)
        };
        let dir = self.cache(link.project);
        let pack = frc_model::pack(&document).map_err(text)?;
        fs::create_dir_all(&dir).map_err(text)?;
        // It waits on the disk first, so nothing is lost when the connection or the application ends
        write_whole(&dir.join("waiting.pack"), &pack).map_err(text)?;
        write_whole(&dir.join("waiting.json"), json!(Waiting { base: link.base, note }).to_string().as_bytes()).map_err(text)?;
        match self.send_waiting(number, &link, true) {
            Ok(()) | Err(Trouble::Offline) => Ok(Reply::Json(json!({ "team": self.team_state(), "state": self.state() }))),
            Err(t) => Err(t.into()),
        }
    }

    /// The link, if the person is signed in to its server
    fn own_link(&self) -> Result<Link, String> {
        let link = self.link().ok_or("this project is not shared")?;
        let account = self.account().ok_or("sign in first")?;
        if account.server != link.server { Err(format!("this project is on another server: {}", link.server)) } else { Ok(link) }
    }

    fn share(&self, args: &Value) -> Answer {
        let _alone = lock(&self.together.team.alone);
        let account = self.account().ok_or("sign in first")?;
        let (document, number) = {
            let p = self.project();
            (plain(p.history.doc()), p.number)
        };
        if self.link().is_some() {
            return Err("this project is shared already".into());
        }
        let pack = frc_model::pack(&document).map_err(text)?;
        let answer = self.team_call("project_create", &json!({ "note": args["note"], "data": STANDARD.encode(&pack) }), true)?;
        let link = Link { server: account.server, project: arg(&answer, "id")?, base: 1 };
        self.keep_version(link.project, 1, &pack);
        self.move_link(number, None, Some(&link), true);
        if args["everyone"].is_string() {
            self.team_call("member_set", &json!({ "project": link.project, "user": null, "role": args["everyone"] }), false)?;
        }
        self.refresh(link.project)?;
        Ok(Reply::Json(json!({ "team": self.team_state(), "state": self.state() })))
    }

    // ---- get -----------------------------------------------------------------------------------------------------------

    /// Opens a project of the server as a new one on this computer
    fn open_shared(&self, args: &Value) -> Answer {
        let project: Id = arg(args, "project")?;
        let _alone = lock(&self.together.team.alone);
        let account = self.account().ok_or("sign in first")?;
        let shared = self.refresh(project)?;
        let base = shared.versions.last().map_or(0, |v| v.n);
        let mut document = self.team_version(project, base, false)?;
        Link { server: account.server, project, base }.put(&mut document);
        self.open_document(document, None, u64::MAX);
        Ok(Reply::Json(self.state()))
    }

    /// Takes the newest version. The answer has the new state, or a merge with questions for the person.
    fn get(&self) -> Answer {
        let _alone = lock(&self.together.team.alone);
        let link = self.own_link()?;
        let shared = self.refresh(link.project)?;
        let Some(newest) = shared.versions.last().filter(|v| v.n > link.base) else {
            return Ok(Reply::Json(json!({ "team": self.team_state() })));
        };
        let base = self.team_version(link.project, link.base, false)?;
        let theirs = self.team_version(link.project, newest.n, false)?;
        let (ours, number) = {
            let p = self.project();
            (plain(p.history.doc()), p.number)
        };
        let next = Link { base: newest.n, ..link.clone() };
        if compare::same(&ours, &theirs) {
            self.move_link(number, Some(&link), Some(&next), false);
            return Ok(Reply::Json(json!({ "team": self.team_state(), "state": self.state(), "changes": [] })));
        }
        let m = merge(Some(&base), &ours, &theirs, &BTreeMap::new()).map_err(text)?;
        if m.conflicts.is_empty() && m.notices.is_empty() {
            let mut document = m.document;
            next.put(&mut document);
            self.project().history.commit("Get changes".into(), document).map_err(text)?;
            return Ok(Reply::Json(json!({ "team": self.team_state(), "state": self.state(), "changes": m.theirs })));
        }
        let label = format!("{} ({})", newest.author, newest.n);
        *lock(&self.together.merging) = Some(Merging { project: number, base: Some(base), theirs, label, copy: None, link: Some(next) });
        let Reply::Json(report) = self.merge_report(&BTreeMap::new())? else { unreachable!("a report is JSON") };
        Ok(Reply::Json(json!({ "report": report })))
    }

    // ---- files ---------------------------------------------------------------------------------------------------------

    /// Files and components that the project names and this computer does not have. Files never go to the server.
    fn missing_files(&self) -> Vec<Value> {
        let (document, library) = (self.document(), self.library());
        let mut found: BTreeMap<String, Value> = BTreeMap::new();
        for p in &document.parts {
            for f in &p.features {
                if let FeatureKind::Step { sha256, file_name, .. } = &f.kind
                    && !self.places.data.join("assets").join(format!("{sha256}.step")).exists()
                {
                    found.insert(sha256.clone(), json!({ "sha256": sha256, "name": file_name, "part": p.name }));
                }
            }
        }
        for i in document.assemblies.iter().flat_map(|a| &a.instances) {
            if let Source::Component { key, .. } = &i.source
                && library.get(key).is_none()
            {
                found.insert(key.clone(), json!({ "component": key, "name": i.name }));
            }
        }
        found.into_values().collect()
    }

    /// The person has the file from the teammate, for example from a memory stick
    fn provide_file(&self, args: &Value) -> Answer {
        let path: PathBuf = arg(args, "path")?;
        let data = crate::files::read(&path)?;
        let sha256: String = Sha256::digest(&data).iter().map(|b| format!("{b:02x}")).collect();
        if !self.missing_files().iter().any(|m| m["sha256"] == *sha256) {
            return Err("this is another file or another version of it; the project needs exactly the same one".into());
        }
        write_whole(&self.places.data.join("assets").join(format!("{sha256}.step")), &data).map_err(text)?;
        Ok(Reply::Json(json!({ "team": self.team_state(), "state": self.state() })))
    }

    // ---- requests ------------------------------------------------------------------------------------------------------

    /// Looks for newer versions and sends what waits
    fn team_check(&self) {
        *lock(&self.together.team.checked) = Some(Instant::now());
        let Ok(_alone) = self.together.team.alone.try_lock() else { return };
        let number = self.project().number;
        let Ok(link) = self.own_link() else {
            // Without a project it is still good to know if the session is correct
            if self.account().is_some() {
                let _ = self.team_call("me", &json!({}), false);
            }
            return;
        };
        let result = self.send_waiting(number, &link, false).and_then(|()| self.refresh(link.project).map(drop));
        let base = Link { base: self.link().map_or(link.base, |l| l.base), ..link };
        if result.is_ok() && !self.cache(base.project).join(format!("{}.pack", base.base)).exists() {
            // For the comparison without a connection
            let _ = self.team_version(base.project, base.base, false);
        }
        if let Err(t @ Trouble::Refused(..)) = result {
            self.note("warning", format!("team: {}", String::from(t)));
        }
    }

    pub(super) fn team_tick(&self) {
        let due = lock(&self.together.team.checked).is_none_or(|t| t.elapsed() >= EVERY);
        if due && self.account().is_some_and(|a| secrets::get(&a.key()).is_some()) {
            self.team_check();
        }
    }

    pub(super) fn team(&self, name: &str, args: &Value) -> Answer {
        let ok = |v: Value| Ok(Reply::Json(v));
        match name {
            "team" => ok(self.team_state()),
            "team_check" => {
                self.team_check();
                ok(self.team_state())
            }
            // Tells before the password is typed if the address is correct
            "team_server" => {
                let (server, open) = net::address(args["server"].as_str().unwrap_or_default())?;
                let ready = net::hello(&server)?["ready"].clone();
                ok(json!({ "server": server, "open": open, "ready": ready }))
            }
            "team_login" => self.enter("login", args),
            "team_register" => self.enter("register", args),
            "team_logout" => self.leave(args["everywhere"] == true),
            "team_password" => ok(self.team_call("password", args, false)?),
            "team_projects" => ok(self.team_call("projects", args, false)?),
            "team_share" => self.share(args),
            "team_open" => self.open_shared(args),
            "team_send" => self.send(args),
            "team_get" => self.get(),
            "team_unlink" => {
                let _alone = lock(&self.together.team.alone);
                if let Some(link) = self.link() {
                    self.no_waiting(link.project);
                    let number = self.project().number;
                    let mut p = self.project();
                    p.history.relabel(|d| drop(d.extra.remove(LINK)));
                    drop(p);
                    self.move_link(number, None, None, true);
                }
                ok(json!({ "team": self.team_state(), "state": self.state() }))
            }
            "team_admin" => {
                let request: String = arg(args, "name")?;
                const ALL: &[&str] =
                    &["users", "invite", "invite_reset", "uninvite", "user_set", "people", "member_set", "project_delete", "project_restore"];
                if !ALL.contains(&&*request) {
                    return Err(format!("unknown request {request:?}"));
                }
                let result = self.team_call(&request, &args["args"], false)?;
                if request == "member_set" {
                    self.team_check();
                }
                ok(result)
            }
            // Who changed one of these items, newest first; it needs no connection
            "team_who" => {
                let ids: Vec<Id> = arg(args, "ids")?;
                let Some(link) = self.link() else { return ok(json!([])) };
                let shared = self.shared(link.project);
                let all = shared.versions.iter().rev().filter(|v| v.changed.iter().any(|c| ids.contains(c)));
                ok(json!(all.take(5).map(|v| json!({ "n": v.n, "at": v.at, "author": v.author, "note": v.note })).collect::<Vec<_>>()))
            }
            "team_file" => self.provide_file(args),
            _ => Err(format!("unknown request {name:?}")),
        }
    }
}
