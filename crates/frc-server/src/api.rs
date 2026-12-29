//! Every request. The first lines of each one say who may use it:
//!
//! - `admin(user)?` — administrators,
//! - `state.project(user, id, role)?` — people with at least this role in the project. A project without a role is "not
//!   found", so nobody learns that it exists.

use crate::http::Request;
use crate::store::{About, Accounts, Invite, Person, Project, Role, SESSION, Session, State, User, Version};
use crate::{Refusal, Result, Server, now, refuse, secret};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use frc_model::compare::{self, What};
use frc_model::{Document, Id};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};

const DAY: u64 = 86400;
const MOST_USERS: usize = 200;
const MOST_PROJECTS: usize = 1000;

/// Projects are examined one at a time, because a large one needs much memory
static EXAMINE: Mutex<()> = Mutex::new(());

fn arg<T: DeserializeOwned>(args: &Value, key: &str) -> Result<T> {
    T::deserialize(&args[key]).map_err(|_| Refusal { status: 400, code: "wrong", text: format!("the value {key} is wrong or missing") })
}

/// One line that a person wrote
fn line(args: &Value, key: &str, most: usize) -> Result<String> {
    let text: String = args[key].as_str().unwrap_or_default().chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    let text = text.trim();
    if text.chars().count() > most { refuse(400, "wrong", format!("the text {key} is too long")) } else { Ok(text.into()) }
}

fn admin(user: &User) -> Result<()> {
    if user.admin { Ok(()) } else { refuse(403, "not_allowed", "only an administrator can do this") }
}

impl State {
    fn project(&self, user: &User, id: Id, least: Role) -> Result<&Project> {
        let found = self.projects.get(&id).and_then(|p| Some((p, p.role(user)?)));
        let Some((project, role)) = found else { return refuse(404, "not_found", "this project does not exist on the server, or you are not a member") };
        if role >= least { Ok(project) } else { refuse(403, "not_allowed", "your role in this project does not allow this") }
    }
}

/// Opens an uploaded project and examines it. It is packed again, so only what this program understands is stored.
fn examine(data: &str) -> Result<(Document, Vec<u8>)> {
    let wrong = |text: String| Refusal { status: 400, code: "project", text };
    let data = STANDARD.decode(data).map_err(|_| wrong("the project did not arrive complete".into()))?;
    let document = frc_model::unpack(&data).map_err(|e| match e {
        frc_model::Error::NewerFormat { .. } => wrong("the server is older than this application; the administrator must update it".into()),
        e => wrong(format!("the project cannot be stored: {}", e.text())),
    })?;
    let pack = frc_model::pack(&document).map_err(|e| wrong(e.text()))?;
    Ok((document, pack))
}

fn version(n: u32, user: &User, note: String, pack: &[u8], before: &Document, now_is: &Document) -> Version {
    let changes = compare::compare(before, now_is);
    let of = |gone: bool| changes.iter().filter(|c| (c.what == What::Removed) == gone).filter_map(|c| c.id).collect();
    Version {
        n, at: now(), by: user.id, author: user.name.clone(), note, base: n - 1, bytes: pack.len() as u64, sha256: sha256(pack), changed: of(false), removed: of(true),
    }
}

fn sha256(data: &[u8]) -> String {
    use sha2::Digest;
    sha2::Sha256::digest(data).iter().map(|b| format!("{b:02x}")).collect()
}

fn person(u: &User) -> Value {
    json!({ "id": u.id, "login": u.login, "name": u.name, "admin": u.admin, "off": u.off, "created": u.created })
}

/// A version without the lists of items
fn short(v: &Version) -> Value {
    json!({ "n": v.n, "at": v.at, "author": v.author, "note": v.note })
}

fn project(p: &Project, user: &User) -> Value {
    json!({
        "id": p.about.id, "name": p.about.name, "role": p.role(user), "everyone": p.about.everyone, "newest": p.versions.last().map(short),
        "deleted": p.about.deleted,
    })
}

impl Server {
    /// The account of a token. A wrong token is an error, no token is `None`.
    pub(crate) fn user_of(&self, request: &Request) -> Result<Option<Person>> {
        let Some(token) = &request.token else { return Ok(None) };
        let again = || refuse(401, "sign_in", "sign in again");
        let hash = secret::hash(token);
        let mut state = self.store.state();
        let Some(session) = state.accounts.sessions.get(&hash).cloned() else { return again() };
        let Some(user) = state.accounts.user(session.user).filter(|u| !u.off).cloned() else { return again() };
        let unused = now().saturating_sub(session.used);
        if unused >= SESSION {
            return again();
        }
        if unused > DAY {
            self.store.accounts(&mut state, |a| {
                a.sessions.entry(hash).and_modify(|s| s.used = now());
                Ok(())
            })?;
        }
        Ok(Some(Arc::new(user)))
    }

    /// Makes a session for an account, in a change of the accounts
    fn enter(a: &mut Accounts, user: Id) -> String {
        let token = secret::token();
        // The oldest sessions of an account end when it has too many
        let mut own: Vec<(u64, String)> = a.sessions.iter().filter(|(_, s)| s.user == user).map(|(k, s)| (s.used, k.clone())).collect();
        own.sort();
        own.iter().take(own.len().saturating_sub(19)).for_each(|(_, k)| drop(a.sessions.remove(k)));
        a.sessions.insert(secret::hash(&token), Session { user, created: now(), used: now() });
        token
    }

    pub(crate) fn answer(&self, request: &Request, user: Option<Person>, args: &Value) -> Result<Value> {
        match &*request.name {
            "hello" => return Ok(json!({ "server": "frcdesign", "api": 1, "version": env!("CARGO_PKG_VERSION"), "ready": !self.store.state().accounts.users.is_empty() })),
            "login" => return self.login(request, args),
            "register" => return self.register(request, args),
            _ => {}
        }
        // Everything below needs an account
        let Some(user) = user else { return refuse(401, "sign_in", "sign in first") };
        let mut state = self.store.state();
        match &*request.name {
            "me" => Ok(json!({ "user": person(&user), "sessions": state.accounts.sessions.values().filter(|s| s.user == user.id).count() })),
            "logout" => {
                let hash = secret::hash(request.token.as_deref().unwrap_or_default());
                self.store.accounts(&mut state, |a| Ok(drop(a.sessions.remove(&hash))))?;
                Ok(Value::Null)
            }
            "logout_everywhere" => {
                self.store.accounts(&mut state, |a| Ok(a.sessions.retain(|_, s| s.user != user.id)))?;
                self.log(&format!("{} signed out everywhere", user.login));
                Ok(Value::Null)
            }
            "password" => {
                drop(state);
                self.password(request, &user, args)
            }

            // Administrators
            "users" => {
                admin(&user)?;
                let mut invites: Vec<_> = state.accounts.invites.iter().collect();
                invites.sort_by_key(|(k, i)| (std::cmp::Reverse(i.until), *k));
                let codes: Vec<Value> = invites.into_iter().map(|(k, i)| json!({ "id": &k[..16], "note": i.note, "reset": i.reset.is_some(), "admin": i.admin, "until": i.until })).collect();
                Ok(json!({ "users": state.accounts.users.iter().map(person).collect::<Vec<_>>(), "codes": codes }))
            }
            "invite" => {
                admin(&user)?;
                let note = line(args, "note", 100)?;
                let code = self.store.invite(&mut state, Invite { reset: None, admin: args["admin"] == true, note, until: now() + 14 * DAY })?;
                self.log(&format!("{} made an invitation", user.login));
                Ok(json!({ "code": code }))
            }
            "invite_reset" => {
                admin(&user)?;
                let id: Id = arg(args, "user")?;
                let Some(login) = state.accounts.user(id).map(|u| u.login.clone()) else { return refuse(404, "not_found", "this account does not exist") };
                let code = self.store.invite(&mut state, Invite { reset: Some(id), admin: false, note: login.clone(), until: now() + DAY })?;
                self.log(&format!("{} made a code for a new password of {login}", user.login));
                Ok(json!({ "code": code }))
            }
            "uninvite" => {
                admin(&user)?;
                let id: String = arg(args, "id")?;
                self.store.accounts(&mut state, |a| Ok(a.invites.retain(|k, _| k[..16] != id)))?;
                Ok(Value::Null)
            }
            "user_set" => {
                admin(&user)?;
                let id: Id = arg(args, "user")?;
                if id == user.id {
                    return refuse(400, "wrong", "another administrator must change your account");
                }
                let (off, is_admin) = (args["off"].as_bool(), args["admin"].as_bool());
                self.store.accounts(&mut state, |a| {
                    let Some(u) = a.users.iter_mut().find(|u| u.id == id) else { return refuse(404, "not_found", "this account does not exist") };
                    (u.off, u.admin) = (off.unwrap_or(u.off), is_admin.unwrap_or(u.admin));
                    if u.off {
                        a.sessions.retain(|_, s| s.user != id);
                        a.invites.retain(|_, i| i.reset != Some(id));
                    }
                    Ok(())
                })?;
                self.log(&format!("{} changed the account {id}", user.login));
                Ok(Value::Null)
            }

            // Projects
            "projects" => {
                let mine = |all: &std::collections::BTreeMap<Id, Project>, least| all.values().filter(|p| p.role(&user) >= Some(least)).map(|p| project(p, &user)).collect::<Vec<_>>();
                Ok(json!({ "projects": mine(&state.projects, Role::Read), "trash": mine(&state.trash, Role::Manage) }))
            }
            "project" => {
                let id: Id = arg(args, "project")?;
                let after = args["after"].as_u64().unwrap_or(0) as usize;
                let p = state.project(&user, id, Role::Read)?;
                let name = |id: &Id| state.accounts.user(*id).map_or("?", |u| &u.name);
                let members: Vec<Value> = p.about.members.iter().map(|(id, role)| json!({ "id": id, "name": name(id), "role": role })).collect();
                let versions: Vec<Value> = p.versions.iter().skip(after).map(|v| json!({ "n": v.n, "at": v.at, "author": v.author, "note": v.note, "changed": v.changed, "removed": v.removed })).collect();
                let mut answer = project(p, &user);
                (answer["members"], answer["versions"]) = (json!(members), json!(versions));
                Ok(answer)
            }
            "people" => {
                // Names for the list of members; only a person who can add members needs them
                state.project(&user, arg(args, "project")?, Role::Manage)?;
                Ok(json!(state.accounts.users.iter().filter(|u| !u.off).map(|u| json!({ "id": u.id, "name": u.name, "login": u.login })).collect::<Vec<_>>()))
            }
            "member_set" => {
                let id: Id = arg(args, "project")?;
                state.project(&user, id, Role::Manage)?;
                if args.get("user").is_none() || args.get("role").is_none() {
                    return refuse(400, "wrong", "the account or the role is missing");
                }
                let role: Option<Role> = arg(args, "role")?;
                // Without an account the role is for everyone of the team
                let member: Option<Id> = arg(args, "user")?;
                if member.is_some_and(|m| state.accounts.user(m).is_none()) {
                    return refuse(404, "not_found", "this account does not exist");
                }
                if member.is_none() && role == Some(Role::Manage) {
                    return refuse(400, "wrong", "not everyone can manage a project");
                }
                self.store.change_about(&mut state, id, |about| match (member, role) {
                    (None, role) => about.everyone = role,
                    (Some(m), Some(role)) => drop(about.members.insert(m, role)),
                    (Some(m), None) => drop(about.members.remove(&m)),
                })?;
                Ok(Value::Null)
            }
            "project_create" => {
                drop(state);
                self.create(&user, args)
            }
            "upload" => {
                state.project(&user, arg(args, "project")?, Role::Edit)?;
                drop(state);
                self.upload(&user, args)
            }
            "download" => {
                let (id, n): (Id, u32) = (arg(args, "project")?, arg(args, "version")?);
                let p = state.project(&user, id, Role::Read)?;
                let Some(v) = p.versions.get((n as usize).wrapping_sub(1)).cloned() else { return refuse(404, "not_found", "this version does not exist") };
                drop(state);
                let pack = self.store.pack(id, n)?;
                if sha256(&pack) != v.sha256 {
                    self.log(&format!("version {n} of the project {id} is damaged on the disk"));
                    return refuse(500, "disk", "this version is damaged on the server; the administrator needs the backup");
                }
                Ok(json!({ "version": short(&v), "data": STANDARD.encode(pack) }))
            }
            "project_delete" => {
                let id: Id = arg(args, "project")?;
                state.project(&user, id, Role::Manage)?;
                self.store.change_about(&mut state, id, |a| a.deleted = Some(now()))?;
                self.store.trash(&mut state, id, true)?;
                self.log(&format!("{} moved the project {id} to the trash", user.login));
                Ok(Value::Null)
            }
            "project_restore" => {
                let id: Id = arg(args, "project")?;
                if state.trash.get(&id).and_then(|p| p.role(&user)) < Some(Role::Manage) {
                    return refuse(404, "not_found", "this project is not in the trash");
                }
                self.store.trash(&mut state, id, false)?;
                self.store.change_about(&mut state, id, |a| a.deleted = None)?;
                self.log(&format!("{} brought the project {id} back", user.login));
                Ok(Value::Null)
            }
            _ => refuse(404, "not_found", "this server does not know the request; it can be older than the application"),
        }
    }

    fn login(&self, request: &Request, args: &Value) -> Result<Value> {
        let (login, password): (String, String) = (arg(args, "login")?, arg(args, "password")?);
        let login = login.trim().to_lowercase();
        // Hashed, so a very long name or a password in the wrong field does not stay in memory
        let name = &secret::hash(&login)[..16];
        let limits = [(format!("{name} {}", request.from), 6), (format!("from {}", request.from), 40), (format!("login {name}"), 100)];
        self.limiter.attempt(&limits)?;
        let user = self.store.state().accounts.users.iter().find(|u| u.login == login).cloned();
        let right = secret::right_password(&password, user.as_ref().map(|u| &*u.password));
        let Some(user) = user.filter(|u| right && !u.off) else {
            self.log(&format!("a sign-in from {} was wrong", request.from));
            return refuse(401, "wrong_login", "the name or the password is wrong");
        };
        self.limiter.right(&limits);
        let mut state = self.store.state();
        let token = self.store.accounts(&mut state, |a| match a.user(user.id) {
            // The password could change while this one was examined
            Some(u) if u.password == user.password && !u.off => Ok(Self::enter(a, user.id)),
            _ => refuse(401, "wrong_login", "the name or the password is wrong"),
        })?;
        self.log(&format!("{} signed in from {}", user.login, request.from));
        Ok(json!({ "token": token, "user": person(&user) }))
    }

    /// Makes an account, or sets a new password, with a code
    fn register(&self, request: &Request, args: &Value) -> Result<Value> {
        let (code, password): (String, String) = (arg(args, "code")?, arg(args, "password")?);
        let limits = [(format!("from {}", request.from), 40)];
        self.limiter.attempt(&limits)?;
        let hash = secret::hash_code(&code);
        let find = |state: &State| match state.accounts.invites.get(&hash).filter(|i| i.until > now()) {
            Some(i) => Ok(i.clone()),
            None if state.accounts.users.is_empty() && self.store.is_setup_code(&code) => Ok(Invite { reset: None, admin: true, note: String::new(), until: 0 }),
            None => refuse(403, "wrong_code", "this code is wrong, used or too old"),
        };
        let invite = find(&self.store.state())?;
        self.limiter.right(&limits);
        secret::check_new_password(&password)?;
        let (login, name) = (line(args, "login", 32)?.to_lowercase(), line(args, "name", 60)?);
        let letters = login.bytes().all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'.' | b'_' | b'-'));
        if invite.reset.is_none() && (login.len() < 2 || !letters) {
            return refuse(400, "login", "the name for signing in needs 2 to 32 letters a to z, digits, points or lines");
        }
        let password = secret::hash_password(&password);
        let mut state = self.store.state();
        // Another request could use the code while the password was hashed
        let invite = find(&state)?;
        let (token, user) = self.store.accounts(&mut state, |a| {
            a.invites.remove(&hash);
            let id = if let Some(id) = invite.reset {
                let Some(u) = a.users.iter_mut().find(|u| u.id == id && !u.off) else { return refuse(404, "not_found", "this account does not exist") };
                u.password = password;
                a.sessions.retain(|_, s| s.user != id);
                id
            } else {
                if a.users.iter().any(|u| u.login == login) {
                    return refuse(409, "taken", "this name for signing in is taken");
                }
                if a.users.len() >= MOST_USERS {
                    return refuse(400, "wrong", "the server has too many accounts");
                }
                let name = if name.is_empty() { login.clone() } else { name };
                a.users.push(User { id: Id::new(), login, name, password, admin: invite.admin, off: false, created: now() });
                a.users.last().expect("it was added").id
            };
            Ok((Self::enter(a, id), a.user(id).expect("it exists").clone()))
        })?;
        self.log(&format!("{} {} with a code from {}", user.login, if invite.reset.is_some() { "has a new password" } else { "joined" }, request.from));
        Ok(json!({ "token": token, "user": person(&user) }))
    }

    fn password(&self, request: &Request, user: &User, args: &Value) -> Result<Value> {
        let (old, new): (String, String) = (arg(args, "old")?, arg(args, "new")?);
        let limits = [(format!("password {}", user.id), 10)];
        self.limiter.attempt(&limits)?;
        if !secret::right_password(&old, Some(&user.password)) {
            return refuse(403, "wrong_login", "the old password is wrong");
        }
        self.limiter.right(&limits);
        secret::check_new_password(&new)?;
        let new = secret::hash_password(&new);
        let here = secret::hash(request.token.as_deref().unwrap_or_default());
        let mut state = self.store.state();
        self.store.accounts(&mut state, |a| {
            if let Some(u) = a.users.iter_mut().find(|u| u.id == user.id) {
                u.password = new;
            }
            Ok(a.sessions.retain(|k, s| s.user != user.id || *k == here))
        })?;
        self.log(&format!("{} has a new password", user.login));
        Ok(Value::Null)
    }

    fn room(&self, state: &State, more: usize) -> Result<()> {
        if state.bytes + more as u64 > self.options.limit_bytes { refuse(507, "full", "the server has no space for more versions; tell the administrator") } else { Ok(()) }
    }

    fn create(&self, user: &User, args: &Value) -> Result<Value> {
        let note = line(args, "note", 500)?;
        let _one = EXAMINE.lock().unwrap_or_else(|e| e.into_inner());
        let (document, pack) = examine(args["data"].as_str().unwrap_or_default())?;
        let mut empty = Document::new(&document.name);
        // Everything in the first version is new
        (empty.root, empty.assemblies) = (document.root, vec![]);
        let first = version(1, user, note, &pack, &empty, &document);
        let about = About {
            id: Id::new(), name: document.name.clone(), root: document.root, created: now(), everyone: None, members: [(user.id, Role::Manage)].into(), deleted: None,
        };
        let id = about.id;
        let mut state = self.store.state();
        if state.projects.len() + state.trash.len() >= MOST_PROJECTS {
            return refuse(400, "wrong", "the server has too many projects");
        }
        self.room(&state, pack.len())?;
        self.store.create(&mut state, about, first, &pack)?;
        self.log(&format!("{} shared the project {id}", user.login));
        Ok(project(&state.projects[&id], user))
    }

    /// The caller examined the role. It is examined again after the slow part.
    fn upload(&self, user: &User, args: &Value) -> Result<Value> {
        let (id, base): (Id, u32) = (arg(args, "project")?, arg(args, "base")?);
        let note = line(args, "note", 500)?;
        let not_newest = |p: &Project| {
            let by = p.versions.last().map_or("?", |v| &v.author);
            refuse(409, "not_newest", format!("{by} sent version {} before you; get the changes first", p.newest()))
        };
        let _one = EXAMINE.lock().unwrap_or_else(|e| e.into_inner());
        {
            let state = self.store.state();
            let p = state.project(user, id, Role::Edit)?;
            if p.newest() != base {
                return not_newest(p);
            }
        }
        let (document, pack) = examine(args["data"].as_str().unwrap_or_default())?;
        let before = frc_model::unpack(&self.store.pack(id, base)?).map_err(|_| Refusal { status: 500, code: "disk", text: "the newest version is damaged on the server".into() })?;
        let next = version(base + 1, user, note, &pack, &before, &document);
        let mut state = self.store.state();
        // The account or the role could end while the project was examined
        if state.accounts.user(user.id).is_none_or(|u| u.off) {
            return refuse(401, "sign_in", "sign in again");
        }
        let p = state.project(user, id, Role::Edit)?;
        if p.newest() != base {
            return not_newest(p);
        }
        if p.about.root != document.root {
            return refuse(400, "project", "this is another project");
        }
        self.room(&state, pack.len())?;
        let answer = short(&next);
        self.store.add(&mut state, id, next, &pack)?;
        if state.projects[&id].about.name != document.name {
            self.store.change_about(&mut state, id, |a| a.name = document.name.clone())?;
        }
        self.log(&format!("{} sent version {} of the project {id}", user.login, base + 1));
        Ok(answer)
    }
}
