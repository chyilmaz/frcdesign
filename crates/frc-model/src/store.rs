//! Loading and saving the `.frcdesign` folder, safely.
//!
//! The format is [D-05](../decisions/0005-project-format.md): a folder with `project.json`, a `parts/<id>.json` file for
//! each part, and a `.local/` directory for the journal. A save is one transaction over all these files:
//!
//! 1. The complete new content goes to `.local/journal`, atomically. **This is the commit point.**
//! 2. The files are written from the journal, each one atomically. Part files that the previous `project.json` listed and
//!    the new one does not are removed. Other files are never touched.
//! 3. The journal is removed.
//!
//! After an interruption before step 1 the project has the old state. After an interruption later, `load` finishes the
//! save from the journal, so the project has the new state and never a mixture.
//!
//! A project with a newer format is refused by `load` and by `save`.

use crate::{Document, Error, Id, Part, Result, document::Units, schema};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

/// `project.json`: the format, the units and the part order. The parts themselves are separate files.
#[derive(Serialize, Deserialize)]
struct ProjectFile {
    format: u32,
    units: Units,
    parts: Vec<Id>,
    #[serde(flatten)]
    extra: Map<String, Value>,
}

/// The content of one save. It has IDs and no paths, so a foreign journal cannot name a file outside the project.
#[derive(Serialize, Deserialize)]
struct Journal {
    project: String,
    parts: BTreeMap<Id, String>,
    remove: Vec<Id>,
}

/// The outcome of a load: the document, and whether an interrupted save was finished from its journal.
#[derive(Debug)]
pub struct Loaded {
    pub document: Document,
    pub recovered: bool,
}

fn project_path(dir: &Path) -> PathBuf {
    dir.join("project.json")
}

fn part_path(dir: &Path, id: Id) -> PathBuf {
    dir.join("parts").join(format!("{id}.json"))
}

fn journal_path(dir: &Path) -> PathBuf {
    dir.join(".local").join("journal")
}

/// Makes renames and removals in a directory durable. Windows has no such operation for directories.
fn sync_dir(dir: &Path) -> Result<()> {
    #[cfg(unix)]
    fs::File::open(dir)?.sync_all()?;
    #[cfg(not(unix))]
    let _ = dir;
    Ok(())
}

/// Writes `text` to `path` atomically: a temporary file in the same directory, flushed, then renamed over the target.
fn write_atomic(path: &Path, text: &str) -> Result<()> {
    let tmp = path.with_extension("json.tmp");
    let mut file = fs::File::create(&tmp)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()?;
    drop(file);
    fs::rename(&tmp, path)?;
    sync_dir(path.parent().expect("a project file has a parent directory"))
}

/// Removes a file; a file that is already gone is not an error.
fn remove(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
        _ => Ok(()),
    }
}

fn to_pretty<T: Serialize>(value: &T) -> Result<String> {
    Ok(serde_json::to_string_pretty(value)? + "\n")
}

/// Reads the text of a `project.json`. Refuses a newer format and migrates an older one.
fn parse_project(text: &str) -> Result<ProjectFile> {
    let value: Value = serde_json::from_str(text)?;
    let found = value
        .get("format")
        .and_then(Value::as_u64)
        .ok_or_else(|| Error::Parse("project.json has no numeric \"format\"".into()))?;
    let found = u32::try_from(found).unwrap_or(u32::MAX);
    if found > schema::FORMAT {
        return Err(Error::NewerFormat { found, supported: schema::FORMAT });
    }
    Ok(serde_json::from_value(schema::migrate(found, value)?)?)
}

/// One step of a save after the commit point.
enum Step<'a> {
    Write(PathBuf, &'a str),
    Remove(PathBuf),
}

impl Journal {
    fn steps(&self, dir: &Path) -> Vec<Step<'_>> {
        let parts = self.parts.iter().map(|(id, text)| Step::Write(part_path(dir, *id), text));
        let project = Step::Write(project_path(dir), &self.project);
        let removed = self.remove.iter().map(|id| Step::Remove(part_path(dir, *id)));
        parts.chain([project]).chain(removed).chain([Step::Remove(journal_path(dir))]).collect()
    }
}

impl Step<'_> {
    fn run(&self) -> Result<()> {
        match self {
            Step::Write(path, text) => write_atomic(path, text),
            Step::Remove(path) => remove(path),
        }
    }
}

/// Everything before the commit point: checks the folder and returns the content of the save.
fn prepare(doc: &Document, dir: &Path) -> Result<Journal> {
    doc.validate()?;
    let previous = match fs::read_to_string(project_path(dir)) {
        Ok(text) => parse_project(&text)?.parts,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => vec![],
        Err(e) => return Err(e.into()),
    };
    let ids: Vec<Id> = doc.parts.iter().map(|p| p.id).collect();
    let remove = previous.into_iter().filter(|id| !ids.contains(id)).collect();
    let project = ProjectFile { format: schema::FORMAT, units: doc.units, parts: ids, extra: doc.extra.clone() };
    let parts = doc.parts.iter().map(|p| Ok((p.id, to_pretty(p)?))).collect::<Result<_>>()?;
    Ok(Journal { project: to_pretty(&project)?, parts, remove })
}

/// Saves the document into the `.frcdesign` folder at `dir`, creating it if needed.
pub fn save(doc: &Document, dir: &Path) -> Result<()> {
    let journal = prepare(doc, dir)?;
    fs::create_dir_all(dir.join("parts"))?;
    fs::create_dir_all(dir.join(".local"))?;
    write_atomic(&journal_path(dir), &serde_json::to_string(&journal)?)?;
    journal.steps(dir).iter().try_for_each(Step::run)
}

/// Finishes an interrupted save. Returns false if there was none.
fn recover(dir: &Path) -> Result<bool> {
    let text = match fs::read_to_string(journal_path(dir)) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        other => other?,
    };
    let journal: Journal =
        serde_json::from_str(&text).map_err(|e| Error::Parse(format!("the recovery file .local/journal is damaged: {e}")))?;
    parse_project(&journal.project)?;
    fs::create_dir_all(dir.join("parts"))?;
    journal.steps(dir).iter().try_for_each(Step::run)?;
    Ok(true)
}

/// Loads the `.frcdesign` folder at `dir`. Finishes an interrupted save first, refuses a newer format, migrates an older
/// one and validates the result.
pub fn load(dir: &Path) -> Result<Loaded> {
    // A newer project is refused before anything in the folder changes
    if let Ok(text) = fs::read_to_string(project_path(dir)) {
        parse_project(&text)?;
    }
    let recovered = recover(dir)?;
    let project = parse_project(&fs::read_to_string(project_path(dir))?)?;

    let mut parts = Vec::with_capacity(project.parts.len());
    for id in &project.parts {
        let text = fs::read_to_string(part_path(dir, *id))
            .map_err(|e| Error::Io(std::io::Error::new(e.kind(), format!("part {id}: {e}"))))?;
        let part: Part = serde_json::from_str(&text)?;
        if part.id != *id {
            return Err(Error::Validation(format!("part file {id}.json contains the id {}", part.id)));
        }
        parts.push(part);
    }

    let document = Document { units: project.units, parts, extra: project.extra };
    document.validate()?;
    Ok(Loaded { document, recovered })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Plate;

    fn folder() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("frc-store-{}", Id::new()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Two parts change, one is added and one is deleted. The save stops after each possible step.
    #[test]
    fn a_save_that_stops_anywhere_gives_the_old_or_the_new_state() {
        let part = |name: &str, w| Part::plate(name, Plate::new(w, 20.0, 3.0));
        let old = Document { parts: vec![part("a", 1.0), part("b", 2.0), part("c", 3.0)], ..Document::new() };
        let mut new = old.clone();
        new.parts[0].plate.width_mm = 10.0;
        new.parts[1].plate.width_mm = 20.0;
        new.parts.remove(2);
        new.parts.push(part("d", 40.0));

        let dir = folder();
        save(&old, &dir).unwrap();
        // Before the commit point: only the temporary journal exists
        fs::write(dir.join(".local/journal.json.tmp"), "{\"project\":").unwrap();
        let loaded = load(&dir).unwrap();
        assert!(!loaded.recovered);
        assert_eq!(loaded.document, old);

        let total = prepare(&new, &dir).unwrap().steps(&dir).len();
        assert_eq!(total, 6); // three parts, project.json, one removal, the journal
        for done in 0..total {
            let dir = folder();
            save(&old, &dir).unwrap();
            let journal = prepare(&new, &dir).unwrap();
            write_atomic(&journal_path(&dir), &serde_json::to_string(&journal).unwrap()).unwrap();
            journal.steps(&dir)[..done].iter().try_for_each(Step::run).unwrap();

            let loaded = load(&dir).unwrap();
            assert!(loaded.recovered, "stopped after {done} steps");
            assert_eq!(loaded.document, new, "stopped after {done} steps");
            assert!(!part_path(&dir, old.parts[2].id).exists());
            assert!(!load(&dir).unwrap().recovered);
        }
    }
}
