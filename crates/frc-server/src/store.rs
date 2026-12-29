//! Accounts, projects and versions. Everything is in memory; each change goes to the disk first.
//!
//! ```text
//! lock                       held while a server runs
//! setup-code.txt             only until the first account exists
//! accounts.json              accounts, sessions and codes, with hashes only
//! projects/<id>/project.json name and members
//! projects/<id>/<n>.pack     a version; `<n>.json` with author, time and note is written last
//! trash/<id>/                a deleted project, complete
//! ```
//!
//! A file is written completely under another name and then renamed. A version exists when its `.json` exists, so an
//! interruption leaves the old or the new state.

use crate::secret;
use crate::{Result, now, refuse};
use frc_model::Id;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::{BTreeMap, HashMap};
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

/// Later ones can do everything that the earlier ones can
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Read,
    Edit,
    Manage,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct User {
    pub id: Id,
    /// Small letters, for signing in
    pub login: String,
    pub name: String,
    pub password: String,
    pub admin: bool,
    /// Cannot sign in; the versions keep the name
    #[serde(default)]
    pub off: bool,
    pub created: u64,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Session {
    pub user: Id,
    pub created: u64,
    pub used: u64,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Invite {
    /// Set for a new password of this account; otherwise the code makes a new account
    #[serde(default)]
    pub reset: Option<Id>,
    #[serde(default)]
    pub admin: bool,
    pub note: String,
    pub until: u64,
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Accounts {
    pub users: Vec<User>,
    /// By the hash of the token
    pub sessions: HashMap<String, Session>,
    /// By the hash of the code
    pub invites: HashMap<String, Invite>,
}

impl Accounts {
    pub fn user(&self, id: Id) -> Option<&User> {
        self.users.iter().find(|u| u.id == id)
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct About {
    pub id: Id,
    pub name: String,
    /// The robot assembly; every version must have the same one
    pub root: Id,
    pub created: u64,
    /// Role of each account of the team
    #[serde(default)]
    pub everyone: Option<Role>,
    #[serde(default)]
    pub members: BTreeMap<Id, Role>,
    #[serde(default)]
    pub deleted: Option<u64>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Version {
    pub n: u32,
    pub at: u64,
    pub by: Id,
    /// The name at that time
    pub author: String,
    pub note: String,
    pub base: u32,
    pub bytes: u64,
    pub sha256: String,
    /// Items that are new or different in this version
    pub changed: Vec<Id>,
    pub removed: Vec<Id>,
}

pub struct Project {
    pub about: About,
    /// Version 1 first
    pub versions: Vec<Version>,
}

impl Project {
    pub fn newest(&self) -> u32 {
        self.versions.len() as u32
    }

    pub fn role(&self, user: &User) -> Option<Role> {
        if user.admin {
            return Some(Role::Manage);
        }
        self.about.members.get(&user.id).copied().max(self.about.everyone)
    }
}

#[derive(Default)]
pub struct State {
    pub accounts: Accounts,
    pub projects: BTreeMap<Id, Project>,
    pub trash: BTreeMap<Id, Project>,
    pub bytes: u64,
}

pub struct Store {
    dir: PathBuf,
    /// Keeps other servers out of the directory
    _lock: File,
    state: Mutex<State>,
}

const SETUP: &str = "setup-code.txt";

/// Only the account that runs the server can read the files
fn private(path: &Path) -> std::io::Result<File> {
    let mut options = File::options();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)
}

fn write(path: &Path, data: &[u8]) -> std::io::Result<()> {
    let part = path.with_extension("part");
    let mut file = private(&part)?;
    file.write_all(data)?;
    file.sync_all()?;
    drop(file);
    fs::rename(&part, path)?;
    #[cfg(unix)]
    File::open(path.parent().expect("a file has a directory"))?.sync_all()?;
    Ok(())
}

fn read<T: DeserializeOwned>(path: &Path) -> std::result::Result<T, String> {
    let data = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    serde_json::from_slice(&data).map_err(|e| format!("{}: {e}", path.display()))
}

/// All complete projects of a directory. A damaged one stops the start, so nobody works on with a part of the data.
fn projects(dir: &Path) -> std::result::Result<BTreeMap<Id, Project>, String> {
    let mut all = BTreeMap::new();
    for entry in fs::read_dir(dir).map_err(|e| e.to_string())?.flatten() {
        let Ok(id) = entry.file_name().to_string_lossy().parse::<Id>() else { continue };
        let place = entry.path();
        // A new project counts when its first version is complete
        if !place.join("1.json").exists() || !place.join("project.json").exists() {
            continue;
        }
        let about: About = read(&place.join("project.json"))?;
        let mut versions = vec![];
        while place.join(format!("{}.json", versions.len() + 1)).exists() {
            versions.push(read::<Version>(&place.join(format!("{}.json", versions.len() + 1)))?);
        }
        all.insert(id, Project { about, versions });
    }
    Ok(all)
}

impl Store {
    pub fn open(dir: &Path) -> std::result::Result<Store, String> {
        let text = |e: std::io::Error| format!("{}: {e}", dir.display());
        for part in ["projects", "trash"] {
            fs::create_dir_all(dir.join(part)).map_err(text)?;
        }
        #[cfg(unix)]
        fs::set_permissions(dir, std::os::unix::fs::PermissionsExt::from_mode(0o700)).map_err(text)?;
        let lock = private(&dir.join("lock")).map_err(text)?;
        lock.try_lock().map_err(|_| format!("{}: another server uses this directory", dir.display()))?;
        let accounts: Accounts = if dir.join("accounts.json").exists() { read(&dir.join("accounts.json"))? } else { Accounts::default() };
        let (projects, trash) = (projects(&dir.join("projects"))?, projects(&dir.join("trash"))?);
        let bytes = projects.values().chain(trash.values()).flat_map(|p| &p.versions).map(|v| v.bytes).sum();
        if accounts.users.is_empty() && !dir.join(SETUP).exists() {
            write(&dir.join(SETUP), format!("{}\n", secret::code()).as_bytes()).map_err(text)?;
        }
        Ok(Store { dir: dir.into(), _lock: lock, state: Mutex::new(State { accounts, projects, trash, bytes }) })
    }

    pub fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The file with the code of the first account, while there is no account
    pub fn setup_code_file(&self) -> Option<PathBuf> {
        self.state().accounts.users.is_empty().then(|| self.dir.join(SETUP))
    }

    pub fn is_setup_code(&self, code: &str) -> bool {
        let file = fs::read_to_string(self.dir.join(SETUP)).unwrap_or_default();
        !file.trim().is_empty() && secret::hash_code(&file) == secret::hash_code(code)
    }

    /// Changes the accounts on the disk and then in memory. On an error nothing changes.
    pub fn accounts<T>(&self, state: &mut State, change: impl FnOnce(&mut Accounts) -> Result<T>) -> Result<T> {
        let mut next = state.accounts.clone();
        let result = change(&mut next)?;
        next.sessions.retain(|_, s| now().saturating_sub(s.used) < SESSION);
        next.invites.retain(|_, i| i.until > now());
        write(&self.dir.join("accounts.json"), json!(next).to_string().as_bytes())?;
        if state.accounts.users.is_empty() && !next.users.is_empty() {
            let _ = fs::remove_file(self.dir.join(SETUP));
        }
        state.accounts = next;
        Ok(result)
    }

    fn place(&self, id: Id) -> PathBuf {
        self.dir.join("projects").join(id.to_string())
    }

    fn write_version(&self, project: Id, version: &Version, pack: &[u8]) -> Result<()> {
        write(&self.place(project).join(format!("{}.pack", version.n)), pack)?;
        Ok(write(&self.place(project).join(format!("{}.json", version.n)), json!(version).to_string().as_bytes())?)
    }

    pub fn create(&self, state: &mut State, about: About, first: Version, pack: &[u8]) -> Result<()> {
        fs::create_dir_all(self.place(about.id))?;
        write(&self.place(about.id).join("project.json"), json!(about).to_string().as_bytes())?;
        self.write_version(about.id, &first, pack)?;
        state.bytes += first.bytes;
        state.projects.insert(about.id, Project { about, versions: vec![first] });
        Ok(())
    }

    /// The caller examined that the version follows the newest one
    pub fn add(&self, state: &mut State, project: Id, version: Version, pack: &[u8]) -> Result<()> {
        self.write_version(project, &version, pack)?;
        state.bytes += version.bytes;
        state.projects.get_mut(&project).expect("the caller has it").versions.push(version);
        Ok(())
    }

    pub fn change_about(&self, state: &mut State, project: Id, change: impl FnOnce(&mut About)) -> Result<()> {
        let p = state.projects.get_mut(&project).expect("the caller has it");
        let mut next = p.about.clone();
        change(&mut next);
        write(&self.place(project).join("project.json"), json!(next).to_string().as_bytes())?;
        p.about = next;
        Ok(())
    }

    pub fn pack(&self, project: Id, n: u32) -> Result<Vec<u8>> {
        Ok(fs::read(self.place(project).join(format!("{n}.pack")))?)
    }

    /// Moves a project to the trash or back
    pub fn trash(&self, state: &mut State, id: Id, away: bool) -> Result<()> {
        let (here, there) = (self.place(id), self.dir.join("trash").join(id.to_string()));
        let (from, to) = if away { (here, there) } else { (there, here) };
        fs::rename(from, to)?;
        let State { projects, trash, .. } = state;
        let (from, to) = if away { (projects, trash) } else { (trash, projects) };
        to.insert(id, from.remove(&id).expect("the caller has it"));
        Ok(())
    }

    pub fn reset_code(&self, login: &str) -> Result<String> {
        let mut state = self.state();
        let Some(id) = state.accounts.users.iter().find(|u| u.login == login).map(|u| u.id) else { return refuse(404, "not_found", "there is no account with this name") };
        self.invite(&mut state, Invite { reset: Some(id), admin: false, note: login.into(), until: now() + 86400 })
    }

    /// Stores the hash and returns the code, which nobody can read again later
    pub fn invite(&self, state: &mut State, invite: Invite) -> Result<String> {
        let code = secret::code();
        self.accounts(state, |a| {
            if a.invites.len() >= 200 {
                return refuse(400, "wrong", "there are too many open codes");
            }
            a.invites.insert(secret::hash_code(&code), invite);
            Ok(())
        })?;
        Ok(code)
    }
}

/// A session that nobody uses ends after 90 days
pub const SESSION: u64 = 90 * 86400;

pub type Person = Arc<User>;
