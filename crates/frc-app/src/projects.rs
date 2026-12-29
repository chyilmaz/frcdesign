//! The list of projects on this computer: pictures, new names, copies and the trash. A project in the trash is a folder in
//! the data directory with a note about its old place, so it can come back.

use crate::together::{clean, plain};
use crate::{Answer, App, Reply, arg, lock, now, text, write_whole};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use frc_model::Id;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// Projects in the list
const MOST: usize = 200;
/// Largest picture of a project
const PICTURE: usize = 2 << 20;

#[derive(Clone, Serialize, Deserialize)]
struct Known {
    path: PathBuf,
    /// Seconds of the last use
    at: u64,
}

/// A project in the trash
#[derive(Serialize, Deserialize)]
struct Gone {
    name: String,
    from: PathBuf,
    at: u64,
}

fn ok(v: Value) -> Answer {
    Ok(Reply::Json(v))
}

fn is_project(path: &Path) -> bool {
    path.join("project.json").is_file()
}

fn changed(path: &Path) -> u64 {
    fs::metadata(path.join("project.json")).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs())
}

/// Copies a folder; links are not followed
fn copy_folder(from: &Path, to: &Path) -> std::io::Result<()> {
    fs::create_dir_all(to)?;
    for f in fs::read_dir(from)? {
        let (f, place) = { let f = f?; let place = to.join(f.file_name()); (f, place) };
        if f.file_type()?.is_dir() {
            copy_folder(&f.path(), &place)?;
        } else if f.file_type()?.is_file() {
            fs::copy(f.path(), place)?;
        }
    }
    Ok(())
}

/// Moves a folder, also to another disk: then the old one goes only after the copy is complete
fn move_folder(from: &Path, to: &Path) -> Result<(), String> {
    if to.exists() {
        return Err("there is already something at this place".into());
    }
    if let Some(parent) = to.parent() {
        fs::create_dir_all(parent).map_err(text)?;
    }
    if fs::rename(from, to).is_ok() {
        return Ok(());
    }
    let half = to.with_extension("part");
    copy_folder(from, &half).and_then(|()| fs::rename(&half, to)).inspect_err(|_| drop(fs::remove_dir_all(&half))).map_err(text)?;
    fs::remove_dir_all(from).map_err(text)
}

/// `Robot.frcdesign`, or `Robot 2.frcdesign` if this one is there
fn free(folder: &Path, name: &str) -> PathBuf {
    let place = |n: usize| folder.join(if n < 2 { format!("{name}.frcdesign") } else { format!("{name} {n}.frcdesign") });
    (1..).map(place).find(|p| !p.exists()).expect("one of the numbers is free")
}

impl App {
    fn list_file(&self) -> PathBuf {
        self.places.data.join("projects.json")
    }

    fn known(&self) -> Vec<Known> {
        let read = || serde_json::from_slice::<Vec<Known>>(&fs::read(self.list_file()).ok()?).ok();
        read().unwrap_or_else(|| lock(&self.settings).recent.iter().map(|p| Known { path: p.clone(), at: changed(p) }).collect())
    }

    fn set_known(&self, change: impl FnOnce(&mut Vec<Known>)) -> Result<(), String> {
        let mut all = self.known();
        change(&mut all);
        all.truncate(MOST);
        write_whole(&self.list_file(), &serde_json::to_vec(&all).map_err(text)?).map_err(text)
    }

    /// Puts a path first in the lists of projects, if the person wants these lists
    pub(crate) fn remember(&self, path: &Path) {
        let _alone = lock(&self.shelf);
        if !lock(&self.settings).remember {
            return;
        }
        let list = self.set_known(|all| {
            all.retain(|k| k.path != path);
            all.insert(0, Known { path: path.into(), at: now() });
        });
        let mut s = lock(&self.settings);
        s.recent.retain(|p| p != path);
        s.recent.insert(0, path.into());
        s.recent.truncate(12);
        if let Err(e) = list.and(s.save(&self.places.data)) {
            drop(s);
            self.note("error", format!("list of projects: {e}"));
        }
    }

    /// Another place for a project, or no place any more
    fn replace(&self, old: &Path, new: Option<&Path>) -> Result<(), String> {
        self.set_known(|all| {
            match (new, all.iter_mut().find(|k| k.path == old)) {
                (Some(new), Some(k)) => k.path = new.into(),
                _ => all.retain(|k| k.path != old),
            }
        })?;
        let mut s = lock(&self.settings);
        match (new, s.recent.iter_mut().find(|p| *p == old)) {
            (Some(new), Some(p)) => *p = new.into(),
            _ => s.recent.retain(|p| p != old),
        }
        s.save(&self.places.data)
    }

    fn picture_file(&self, root: &str) -> PathBuf {
        self.places.data.join("pictures").join(format!("{root}.png"))
    }

    /// Only `project.json` is read, so a long list appears at once
    fn projects(&self) -> Value {
        let open = self.project().path.clone();
        let one = |k: &Known| {
            let file: Option<Value> = fs::read(k.path.join("project.json")).ok().and_then(|t| serde_json::from_slice(&t).ok());
            let there = file.is_some();
            let file = file.unwrap_or_default();
            let root = file["root"].as_str().filter(|r| r.parse::<Id>().is_ok());
            let picture = root.and_then(|r| fs::read(self.picture_file(r)).ok()).map(|p| STANDARD.encode(p));
            let name = file["name"].as_str().map_or_else(|| k.path.file_stem().unwrap_or_default().to_string_lossy().into_owned(), str::to_owned);
            json!({
                "path": k.path, "name": name, "there": there, "used": k.at, "changed": changed(&k.path), "parts": file["parts"].as_array().map_or(0, Vec::len),
                "season": file["season"], "picture": picture, "open": open.as_ref() == Some(&k.path),
            })
        };
        let trash = fs::read_dir(self.trash()).into_iter().flatten().flatten();
        let read = |d: fs::DirEntry| {
            let gone: Gone = serde_json::from_slice(&fs::read(d.path().join("trash.json")).ok()?).ok()?;
            Some(json!({ "id": d.file_name().to_string_lossy(), "name": gone.name, "from": gone.from, "at": gone.at }))
        };
        let mut trash: Vec<Value> = trash.filter_map(read).collect();
        trash.sort_by_key(|t| std::cmp::Reverse(t["at"].as_u64()));
        json!({ "projects": self.known().iter().map(one).collect::<Vec<_>>(), "trash": trash })
    }

    fn trash(&self) -> PathBuf {
        self.places.data.join("trash")
    }

    /// The folder of one project in the trash
    fn gone(&self, args: &Value) -> Result<(PathBuf, Gone), String> {
        let id: Id = arg(args, "id")?;
        let dir = self.trash().join(id.to_string());
        let gone = fs::read(dir.join("trash.json")).map_err(|_| "this project is not in the trash any more")?;
        Ok((dir, serde_json::from_slice(&gone).map_err(text)?))
    }

    /// The path of a project of the list. The window cannot name another folder.
    fn chosen(&self, args: &Value) -> Result<PathBuf, String> {
        let path: PathBuf = arg(args, "path")?;
        if !self.known().iter().any(|k| k.path == path) {
            return Err("this project is not in the list".into());
        }
        Ok(path)
    }

    pub(crate) fn project_request(&self, name: &str, args: &Value) -> Answer {
        let _alone = lock(&self.shelf);
        match name {
            "projects" => {}
            "project_picture" => {
                let data = STANDARD.decode(args["png"].as_str().unwrap_or_default()).ok().filter(|d| d.starts_with(b"\x89PNG") && d.len() <= PICTURE).ok_or("this is not a picture")?;
                let file = self.picture_file(&self.project().history.doc().root.to_string());
                fs::create_dir_all(file.parent().expect("it is in a folder")).and_then(|()| write_whole(&file, &data)).map_err(text)?;
                return ok(Value::Null);
            }
            "project_rename" => {
                let (path, new) = (self.chosen(args)?, arg::<String>(args, "name")?);
                let new = new.trim();
                if new.is_empty() || new.chars().count() > 100 {
                    return Err("write a name first".into());
                }
                let _disk = lock(&self.disk);
                let folder = path.parent().ok_or("this project has no folder")?;
                let same = path.file_stem().is_some_and(|s| s.to_string_lossy() == clean(new));
                let place = if same { path.clone() } else { free(folder, &clean(new)) };
                let mut document = frc_model::load(&path).map_err(text)?.document;
                document.name = new.into();
                document.validate().map_err(text)?;
                frc_model::save(&document, &path).map_err(text)?;
                if place != path {
                    fs::rename(&path, &place).map_err(text)?;
                }
                let mut p = self.project();
                if p.path.as_ref() == Some(&path) {
                    p.path = Some(place.clone());
                    // The present work stays not saved; only its name is new
                    let saved = p.saved == p.history.revision();
                    p.history.run(&frc_model::Command::SetProject { name: Some(new.into()), season: None }).map_err(text)?;
                    if saved {
                        p.saved = p.history.revision();
                    }
                }
                drop(p);
                self.replace(&path, Some(&place))?;
            }
            "project_copy" => {
                let path = self.chosen(args)?;
                let mut document = plain(&frc_model::load(&path).map_err(text)?.document);
                document.name = format!("{} {}", document.name, args["word"].as_str().unwrap_or("copy"));
                let place = free(path.parent().ok_or("this project has no folder")?, &clean(&document.name));
                frc_model::save(&document, &place).map_err(text)?;
                self.set_known(|all| {
                    let at = all.iter().position(|k| k.path == path).map_or(0, |i| i + 1);
                    all.insert(at, Known { path: place, at: now() });
                })?;
            }
            "project_trash" => {
                let path = self.chosen(args)?;
                if self.project().path.as_ref() == Some(&path) {
                    return Err("this project is open; open another one first".into());
                }
                if !is_project(&path) {
                    return Err("there is no project at this place any more".into());
                }
                let title = fs::read(path.join("project.json")).ok().and_then(|t| serde_json::from_slice::<Value>(&t).ok()).and_then(|v| v["name"].as_str().map(str::to_owned));
                let dir = self.trash().join(Id::new().to_string());
                fs::create_dir_all(&dir).map_err(text)?;
                // The note is first: a folder without it would not be in the list of the trash
                let gone = Gone { name: title.unwrap_or_else(|| "?".into()), from: path.clone(), at: now() };
                write_whole(&dir.join("trash.json"), &serde_json::to_vec(&gone).map_err(text)?).map_err(text)?;
                if let Err(e) = move_folder(&path, &dir.join("project.frcdesign")) {
                    let _ = fs::remove_file(dir.join("trash.json")).and_then(|()| fs::remove_dir(&dir));
                    return Err(e);
                }
                self.replace(&path, None)?;
            }
            "trash_restore" => {
                let (dir, gone) = self.gone(args)?;
                let folder = gone.from.parent().ok_or("this project has no folder")?;
                let place = if gone.from.exists() { free(folder, &gone.from.file_stem().unwrap_or_default().to_string_lossy()) } else { gone.from.clone() };
                move_folder(&dir.join("project.frcdesign"), &place)?;
                fs::remove_dir_all(&dir).map_err(text)?;
                self.set_known(|all| all.insert(0, Known { path: place, at: now() }))?;
            }
            // The window asks first
            "trash_delete" => {
                let (dir, _) = self.gone(args)?;
                fs::remove_dir_all(dir).map_err(text)?;
            }
            "project_forget" => {
                let path = self.chosen(args)?;
                self.replace(&path, None)?;
            }
            // The projects stay where they are
            "projects_forget" => {
                self.set_known(Vec::clear)?;
                let mut s = lock(&self.settings);
                s.recent.clear();
                s.save(&self.places.data)?;
            }
            other => return Err(format!("unknown request {other:?}")),
        }
        ok(self.projects())
    }
}
