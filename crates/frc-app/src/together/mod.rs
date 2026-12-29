//! Versions, comparison and merge, work with a team, and backups. The other files of the application know only
//! [`App::together`], [`start`], and the two calls around a save.

mod backup;
mod drive;
mod net;
mod sync;
mod versions;

use crate::{Answer, App, Project, Reply, arg, lock, text};
use frc_model::merge::{Merged, Side, merge};
use frc_model::{Document, Id, compare};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub(crate) use backup::clean;
pub use drive::use_drive_at;

/// Field of a project that links it with the server of the team. It is not a part of the design.
pub(crate) const LINK: &str = "team";

/// Two versions that the person puts together now. Our side is always the project as it is.
struct Merging {
    project: u64,
    base: Option<Document>,
    theirs: Document,
    /// What the window shows for the other side
    label: String,
    /// Another copy of the project folder with its newest version, which becomes a common version
    copy: Option<(PathBuf, Id)>,
    /// The link after the merge, when the other side is the newest version of the server
    link: Option<sync::Link>,
}

#[derive(Default)]
pub(crate) struct Together {
    /// Number of the open project, and the version from which it comes
    parent: Mutex<Option<(u64, Id)>>,
    merging: Mutex<Option<Merging>>,
    team: sync::Team,
    backup: backup::Backup,
}

/// Work without the person: it ends with the application
pub(crate) fn start(app: &Arc<App>) {
    let app = Arc::downgrade(app);
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(Duration::from_secs(2));
            let Some(app) = app.upgrade() else { break };
            app.team_tick();
            app.backup_tick();
        }
    });
}

/// The design without the link to a server
pub(crate) fn plain(document: &Document) -> Document {
    let mut d = document.clone();
    d.extra.remove(LINK);
    d
}

/// The same design with the link of another document
fn linked_as(mut document: Document, like: &Document) -> Document {
    document.extra.remove(LINK);
    if let Some(link) = like.extra.get(LINK) {
        document.extra.insert(LINK.into(), link.clone());
    }
    document
}

/// Keeps the newest `last` and the newest one of each of the `days` last days. Times are seconds, newest first.
pub(crate) fn keep(times: &[u64], now: u64, last: usize, days: u64) -> Vec<bool> {
    let mut day_before = u64::MAX;
    let one = |(i, t): (usize, &u64)| {
        let day = t / 86400;
        let first = day != day_before;
        day_before = day;
        i < last || (first && now.saturating_sub(*t) < days * 86400)
    };
    times.iter().enumerate().map(one).collect()
}

impl App {
    /// Requests of this directory
    pub(crate) fn together(self: &Arc<Self>, name: &str, args: &Value) -> Answer {
        let ok = |v: Value| Ok(Reply::Json(v));
        match name {
            "versions" => ok(self.versions()),
            "version_keep" => self.version_keep(args),
            "version_restore" => {
                let id: Id = arg(args, "id")?;
                let version = versions::read(&self.project_path()?, id)?;
                self.take_design("Restore version", version, |p| *lock(&self.together.parent) = Some((p.number, id)))
            }
            // An older version of the server; it is a change that can be sent
            "shared_restore" => self.take_design("Restore version", self.named(args)?, |_| ()),
            "compare" => self.compare(args),
            "merge_start" => {
                let merging = self.merge_with(args)?;
                *lock(&self.together.merging) = Some(merging);
                self.merge_report(&BTreeMap::new())
            }
            "merge_report" => self.merge_report(&arg(args, "choices")?),
            "merge_apply" => self.merge_apply(&arg(args, "choices")?),
            "merge_cancel" => {
                *lock(&self.together.merging) = None;
                ok(Value::Null)
            }
            _ if name.starts_with("backup") || name.starts_with("drive_") => self.backup(name, args),
            _ => self.team(name, args),
        }
    }

    pub(crate) fn project_path(&self) -> Result<PathBuf, String> {
        self.project().path.clone().ok_or_else(|| "save the project first".into())
    }

    /// Puts another design into the open project as one step of the history. The link to the server stays.
    fn take_design(&self, label: &str, design: Document, and: impl FnOnce(&mut Project)) -> Answer {
        {
            let mut p = self.project();
            let next = linked_as(design, p.history.doc());
            p.history.commit(label.into(), next).map_err(text)?;
            and(&mut p);
        }
        Ok(Reply::Json(self.state()))
    }

    /// The document that the window names: `"now"`, `{ "version": id }` or `{ "merge": choices }`
    fn named(&self, name: &Value) -> Result<Document, String> {
        if name == "now" {
            Ok(plain(&self.document()))
        } else if !name["version"].is_null() {
            Ok(plain(&versions::read(&self.project_path()?, arg(name, "version")?)?))
        } else if !name["shared"].is_null() {
            let link = sync::Link::of(&self.document()).ok_or("this project is not shared")?;
            Ok(self.team_version(link.project, arg(name, "shared")?, false)?)
        } else if !name["merge"].is_null() {
            Ok(plain(&self.merged(&arg(name, "merge")?)?.0.document))
        } else {
            Err("this version does not exist".into())
        }
    }

    /// The changes from `a` to `b`, and a scene of `b` that also has what is only in `a`
    fn compare(&self, args: &Value) -> Answer {
        let (a, b) = (self.named(&args["a"])?, self.named(&args["b"])?);
        let none = HashMap::new();
        let (mut old, mut new) = (self.scene_of(&a, &none), self.scene_of(&b, &none));
        let path = |l: &Value| l["path"].to_string();
        let shape = |scene: &Value, l: &Value| scene["shapes"][l["shape"].as_u64().unwrap_or(0) as usize].clone();
        let leaves = |scene: &Value| scene["leaves"].as_array().cloned().unwrap_or_default();
        let known: HashMap<String, Value> = leaves(&old).into_iter().map(|l| (path(&l), l)).collect();
        let near = |x: &Value, y: &Value| {
            let numbers = |v: &Value| v["matrix"].as_array().into_iter().flatten().map(|n| n.as_f64().unwrap_or(0.0)).collect::<Vec<_>>();
            numbers(x).iter().zip(numbers(y)).all(|(x, y)| (x - y).abs() < 1e-6)
        };
        let mut marks: Vec<Value> = leaves(&new)
            .iter()
            .map(|l| match known.get(&path(l)) {
                None => json!("added"),
                Some(o) if near(o, l) && shape(&old, o)["key"] == shape(&new, l)["key"] => Value::Null,
                Some(_) => json!("changed"),
            })
            .collect();
        let here: std::collections::HashSet<String> = leaves(&new).iter().map(path).collect();
        let first = new["shapes"].as_array().map_or(0, Vec::len);
        for mut l in leaves(&old).into_iter().filter(|l| !here.contains(&path(l))) {
            l["shape"] = json!(l["shape"].as_u64().unwrap_or(0) as usize + first);
            new["leaves"].as_array_mut().expect("a scene has leaves").push(l);
            marks.push(json!("removed"));
        }
        if let (Some(all), Some(more)) = (new["shapes"].as_array_mut(), old["shapes"].as_array_mut()) {
            all.append(more);
        }
        Ok(Reply::Json(json!({ "changes": compare::compare(&a, &b), "scene": new, "marks": marks, "document": b })))
    }

    fn merge_with(&self, args: &Value) -> Result<Merging, String> {
        let project = self.project().number;
        let here = self.project_path()?;
        if !args["version"].is_null() {
            let id: Id = arg(args, "version")?;
            let (base, theirs) = (self.common(&here, id)?, versions::read(&here, id)?);
            return Ok(Merging { project, base: base.map(|d| plain(&d)), theirs: plain(&theirs), label: String::new(), copy: None, link: None });
        }
        // Another copy of the project folder, for example from a memory stick
        let path: PathBuf = arg(args, "path")?;
        let theirs = frc_model::load(&path).map_err(text)?.document;
        let there = versions::list(&path);
        let both = versions::list(&here).into_iter().find(|v| there.iter().any(|t| t.id == v.id));
        let base = both.map(|v| versions::read(&here, v.id).or_else(|_| versions::read(&path, v.id))).transpose()?;
        let label = path.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        let copy = there.first().map(|v| (path, v.id));
        Ok(Merging { project, base: base.map(|d| plain(&d)), theirs: plain(&theirs), label, copy, link: None })
    }

    /// The result of the merge as it is now, the name of the other side, and if a common version is known
    fn merged(&self, choices: &BTreeMap<String, Side>) -> Result<(Merged, String, bool), String> {
        let ours = plain(&self.document());
        let number = self.project().number;
        let merging = lock(&self.together.merging);
        let m = merging.as_ref().filter(|m| m.project == number).ok_or("there is nothing to merge")?;
        Ok((merge(m.base.as_ref(), &ours, &m.theirs, choices).map_err(text)?, m.label.clone(), m.base.is_some()))
    }

    fn merge_report(&self, choices: &BTreeMap<String, Side>) -> Answer {
        let (m, label, common) = self.merged(choices)?;
        Ok(Reply::Json(json!({ "label": label, "common": common, "conflicts": m.conflicts, "theirs": m.theirs, "notices": m.notices })))
    }

    fn merge_apply(&self, choices: &BTreeMap<String, Side>) -> Answer {
        let (m, ..) = self.merged(choices)?;
        if m.conflicts.iter().any(|c| c.chosen.is_none()) {
            return Err("choose a side for each question first".into());
        }
        let merging = lock(&self.together.merging).take();
        let (copy, link) = merging.map_or((None, None), |m| (m.copy, m.link));
        let state = match link {
            Some(link) => {
                let mut document = m.document;
                link.put(&mut document);
                self.project().history.commit("Get changes".into(), document).map_err(text)?;
                Reply::Json(self.state())
            }
            None => self.take_design("Merge", m.document, |_| ())?,
        };
        if let Some((from, id)) = copy {
            // The next merge with this copy starts here
            versions::take_over(&from, &self.project_path()?, id)?;
        }
        Ok(state)
    }
}
