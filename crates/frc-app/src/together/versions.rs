//! Versions of a project on this computer, in `.local/versions` of its folder. Each one is a complete pack `<id>.pack`
//! and a small file `<id>.json`, which is written last: a version exists only when both are complete.

use super::{keep, plain};
use crate::{Answer, App, Reply, arg, lock, now, text, write_whole};
use frc_model::{Document, Id};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};

/// Automatic versions that the settings do not keep stay one for each day
const DAYS: u64 = 60;
/// Seconds between two versions of saves without the person
const QUIET: u64 = 600;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Version {
    pub id: Id,
    pub at: u64,
    /// Written by a person; empty for a version that was made with a save
    #[serde(default)]
    pub note: String,
    pub auto: bool,
    /// The version from which the work went on
    #[serde(default)]
    pub parent: Option<Id>,
    pub items: usize,
}

fn dir(project: &Path) -> PathBuf {
    project.join(".local").join("versions")
}

fn info(project: &Path, id: Id) -> PathBuf {
    dir(project).join(format!("{id}.json"))
}

fn pack(project: &Path, id: Id) -> PathBuf {
    dir(project).join(format!("{id}.pack"))
}

/// Newest first
pub fn list(project: &Path) -> Vec<Version> {
    let files = fs::read_dir(dir(project)).into_iter().flatten().flatten().map(|f| f.path()).filter(|p| p.extension().is_some_and(|e| e == "json"));
    let read = |p: PathBuf| serde_json::from_str::<Version>(&fs::read_to_string(&p).ok()?).ok().filter(|v| p == info(project, v.id));
    let mut all: Vec<Version> = files.filter_map(read).collect();
    all.sort_by_key(|v| std::cmp::Reverse((v.at, v.id)));
    all
}

pub fn read(project: &Path, id: Id) -> Result<Document, String> {
    let data = fs::read(pack(project, id)).map_err(|_| "this version does not exist any more")?;
    frc_model::unpack(&data).map_err(text)
}

fn write_info(project: &Path, version: &Version) -> Result<(), String> {
    write_whole(&info(project, version.id), json!(version).to_string().as_bytes()).map_err(text)
}

/// Keeps the document as a version, if it is not the same as the last one. A note makes the last one a version by hand.
fn write(project: &Path, document: &Document, note: Option<&str>, parent: Option<Id>, last: usize) -> Result<Version, String> {
    fs::create_dir_all(dir(project)).map_err(text)?;
    let data = frc_model::pack(&plain(document)).map_err(text)?;
    let all = list(project);
    if let Some(last) = all.first().filter(|v| fs::read(pack(project, v.id)).is_ok_and(|old| old == data)) {
        let mut last = last.clone();
        if let Some(note) = note {
            (last.note, last.auto) = (note.into(), false);
            write_info(project, &last)?;
        }
        return Ok(last);
    }
    let parent = parent.filter(|p| all.iter().any(|v| v.id == *p)).or(all.first().map(|v| v.id));
    // A clock that was set back must not change the order
    let at = now().max(all.first().map_or(0, |v| v.at + 1));
    let items = document.assemblies.iter().map(|a| a.instances.len()).sum();
    let version = Version { id: Id::new(), at, note: note.unwrap_or_default().into(), auto: note.is_none(), parent, items };
    write_whole(&pack(project, version.id), &data).map_err(text)?;
    write_info(project, &version)?;
    prune(project, last)?;
    Ok(version)
}

/// Copies a version from another copy of the project
pub fn take_over(from: &Path, project: &Path, id: Id) -> Result<(), String> {
    let version = list(from).into_iter().find(|v| v.id == id).ok_or("this version does not exist any more")?;
    let data = fs::read(pack(from, id)).map_err(text)?;
    fs::create_dir_all(dir(project)).map_err(text)?;
    write_whole(&pack(project, id), &data).map_err(text)?;
    write_info(project, &version)
}

/// Deletes old automatic versions. The versions that came from a deleted one then come from its parent.
fn prune(project: &Path, last: usize) -> Result<(), String> {
    let mut all = list(project);
    let auto: Vec<usize> = (0..all.len()).filter(|i| all[*i].auto).collect();
    let stay = keep(&auto.iter().map(|i| all[*i].at).collect::<Vec<_>>(), now(), last, DAYS);
    for i in auto.iter().zip(stay).filter(|(_, stay)| !stay).map(|(i, _)| *i) {
        let gone = all[i].clone();
        for v in all.iter_mut().filter(|v| v.parent == Some(gone.id)) {
            v.parent = gone.parent;
            write_info(project, v)?;
        }
        fs::remove_file(info(project, gone.id)).and_then(|()| fs::remove_file(pack(project, gone.id))).map_err(text)?;
    }
    Ok(())
}

impl App {
    fn versions_kept(&self) -> usize {
        lock(&self.settings).versions
    }

    fn parent(&self, number: u64) -> Option<Id> {
        lock(&self.together.parent).filter(|(n, _)| *n == number).map(|(_, id)| id)
    }

    /// Before a save: a project without versions gets one of its old state, for example from before this function existed
    pub(crate) fn before_save(&self, project: &Path) {
        if project.join("project.json").exists() && list(project).is_empty() {
            let old = frc_model::load(project).map_err(text).and_then(|old| write(project, &old.document, None, None, self.versions_kept()));
            if let Err(e) = old {
                self.note("error", format!("version: {e}"));
            }
        }
    }

    /// After a save. The save is complete, so a problem here is only a line in the log.
    pub(crate) fn after_save(&self, project: &Path, document: &Document, number: u64, quiet: bool) {
        if quiet && list(project).first().is_some_and(|v| now().saturating_sub(v.at) < QUIET) {
            return self.backup_wanted();
        }
        match write(project, document, None, self.parent(number), self.versions_kept()) {
            Ok(v) => *lock(&self.together.parent) = Some((number, v.id)),
            Err(e) => self.note("error", format!("version: {e}")),
        }
        self.backup_wanted();
    }

    pub(super) fn versions(&self) -> Value {
        let (path, number) = {
            let p = self.project();
            (p.path.clone(), p.number)
        };
        let list = path.as_deref().map(list).unwrap_or_default();
        json!({ "saved": path.is_some(), "current": self.parent(number).or(list.first().map(|v| v.id)), "list": list })
    }

    pub(super) fn version_keep(&self, args: &Value) -> Answer {
        let note: String = arg(args, "note")?;
        let note = note.trim();
        if note.is_empty() || note.chars().count() > 500 {
            return Err("write a short note first".into());
        }
        let _alone = lock(&self.disk);
        let path = self.project_path()?;
        let (document, number) = {
            let p = self.project();
            (p.history.doc().clone(), p.number)
        };
        let version = write(&path, &document, Some(note), self.parent(number), self.versions_kept())?;
        *lock(&self.together.parent) = Some((number, version.id));
        Ok(Reply::Json(self.versions()))
    }

    /// The newest version from which both the open project and the version `id` come
    pub(super) fn common(&self, project: &Path, id: Id) -> Result<Option<Document>, String> {
        let all = list(project);
        let line = |start: Option<Id>| {
            let mut line = vec![];
            let mut at = start;
            while let Some(v) = at.and_then(|id| all.iter().find(|v| v.id == id)).filter(|v| !line.contains(&v.id)) {
                line.push(v.id);
                at = v.parent;
            }
            line
        };
        let ours = line(self.parent(self.project().number).or(all.first().map(|v| v.id)));
        line(Some(id)).into_iter().find(|v| ours.contains(v)).map(|v| read(project, v)).transpose()
    }
}
