//! Recovery copies. Every few seconds the changes that are not saved go into a complete project in the data directory. It
//! is deleted when the project is saved; after a crash the next start offers it.

use crate::{lock, now};
use frc_model::{Document, Id};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Info {
    pub id: String,
    pub name: String,
    /// Where the project was opened, if it was saved before
    pub path: Option<PathBuf>,
    pub at: u64,
    pub instances: usize,
}

pub struct Recovery {
    dir: PathBuf,
    /// Name of the copy of this run
    id: String,
    /// Project and revision in it
    written: Mutex<Option<(u64, u64)>>,
}

fn text(e: impl std::fmt::Display) -> String {
    e.to_string()
}

impl Recovery {
    pub fn new(data: &Path) -> Self {
        Recovery { dir: data.join("recovery"), id: Id::new().to_string(), written: Mutex::new(None) }
    }

    pub fn write(&self, document: &Document, path: Option<&Path>, state: (u64, u64)) -> Result<(), String> {
        let mut written = lock(&self.written);
        if *written == Some(state) {
            return Ok(());
        }
        let place = self.dir.join(&self.id);
        frc_model::save(document, &place.join("project.frcdesign")).map_err(text)?;
        let instances = document.assemblies.iter().map(|a| a.instances.len()).sum();
        let info = Info { id: self.id.clone(), name: document.name.clone(), path: path.map(Into::into), at: now(), instances };
        // The copy counts only when this file exists
        let part = place.join("info.json.tmp");
        fs::write(&part, serde_json::to_string(&info).map_err(text)?).and_then(|_| fs::rename(&part, place.join("info.json"))).map_err(text)?;
        *written = Some(state);
        Ok(())
    }

    /// True if this run has a copy
    pub fn written(&self) -> bool {
        lock(&self.written).is_some()
    }

    /// Forgets the copy of this run
    pub fn clear(&self) -> Result<(), String> {
        let mut written = lock(&self.written);
        if written.is_some() {
            self.remove(&self.id)?;
            *written = None;
        }
        Ok(())
    }

    /// Copies of earlier runs, newest first
    pub fn list(&self) -> Vec<Info> {
        let dirs = fs::read_dir(&self.dir).into_iter().flatten().flatten();
        let read = |p: PathBuf| serde_json::from_str::<Info>(&fs::read_to_string(p.join("info.json")).ok()?).ok();
        let mut list: Vec<Info> = dirs.filter_map(|d| read(d.path()).filter(|i| d.file_name() == *i.id && i.id != self.id)).collect();
        list.sort_by_key(|i| std::cmp::Reverse(i.at));
        list
    }

    pub fn open(&self, id: &str) -> Result<(Document, Option<PathBuf>), String> {
        let info = self.list().into_iter().find(|i| i.id == id).ok_or("this recovery copy does not exist")?;
        let loaded = frc_model::load(&self.dir.join(id).join("project.frcdesign")).map_err(text)?;
        Ok((loaded.document, info.path))
    }

    pub fn discard(&self, id: &str) -> Result<(), String> {
        if self.list().iter().any(|i| i.id == id) { self.remove(id) } else { Err("this recovery copy does not exist".into()) }
    }

    /// Removes one copy. The name is an ID made by this program, so it cannot lead out of the directory.
    fn remove(&self, id: &str) -> Result<(), String> {
        id.parse::<Id>().map_err(text)?;
        let place = self.dir.join(id);
        let _ = fs::remove_file(place.join("info.json"));
        match fs::remove_dir_all(&place) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
            _ => Ok(()),
        }
    }
}
