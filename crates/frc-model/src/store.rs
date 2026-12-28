//! Loading and saving the `.frcdesign` folder, safely.
//!
//! The format is [D-05](../decisions/0005-project-format.md): a folder with `project.json`, a `parts/<id>.json` file for
//! each part, and a `.local/` directory for the journal. Saves are atomic and crash-consistent:
//!
//! 1. A journal marker is written.
//! 2. Every current part file is written with a temporary name and renamed into place.
//! 3. `project.json` is written **last**, so a crash before it leaves the previous, consistent project.
//! 4. Part files no longer referenced are removed.
//! 5. The journal marker is removed.
//!
//! A project with a newer format is refused and never written, so an older application cannot overwrite a newer project.

use crate::{Document, Error, Id, Part, Result, document::Units, schema};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

/// `project.json`: the format, the units and the part order. The parts themselves are separate files.
#[derive(Serialize, Deserialize)]
struct ProjectFile {
    format: u32,
    units: Units,
    parts: Vec<Id>,
}

/// The outcome of a load: the document, and whether a journal from an interrupted save was found and cleared.
#[derive(Debug)]
pub struct Loaded {
    pub document: Document,
    pub recovered: bool,
}

fn project_path(dir: &Path) -> PathBuf {
    dir.join("project.json")
}

fn parts_dir(dir: &Path) -> PathBuf {
    dir.join("parts")
}

fn part_path(dir: &Path, id: Id) -> PathBuf {
    parts_dir(dir).join(format!("{id}.json"))
}

fn journal_path(dir: &Path) -> PathBuf {
    dir.join(".local").join("journal")
}

/// Writes bytes to `path` atomically: a temporary file in the same directory, flushed, then renamed over the target.
fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let tmp = path.with_extension("json.tmp");
    {
        let mut file = fs::File::create(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
    }
    fs::rename(&tmp, path)?;
    Ok(())
}

fn to_pretty<T: Serialize>(value: &T) -> Result<Vec<u8>> {
    let mut bytes = serde_json::to_vec_pretty(value)?;
    bytes.push(b'\n');
    Ok(bytes)
}

/// Saves the document into the `.frcdesign` folder at `dir`, creating it if needed.
pub fn save(doc: &Document, dir: &Path) -> Result<()> {
    doc.validate()?;
    fs::create_dir_all(parts_dir(dir))?;
    fs::create_dir_all(dir.join(".local"))?;

    // 1. Journal marker: a save is in progress.
    fs::write(journal_path(dir), b"saving")?;

    // 2. Write every current part file.
    for part in &doc.parts {
        write_atomic(&part_path(dir, part.id), &to_pretty(part)?)?;
    }

    // 3. project.json last, so a crash before it keeps the previous project.
    let project = ProjectFile { format: schema::FORMAT, units: doc.units, parts: doc.parts.iter().map(|p| p.id).collect() };
    write_atomic(&project_path(dir), &to_pretty(&project)?)?;

    // 4. Remove part files that are no longer referenced.
    let keep: HashSet<String> = doc.parts.iter().map(|p| format!("{}.json", p.id)).collect();
    if let Ok(entries) = fs::read_dir(parts_dir(dir)) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.ends_with(".json") && !keep.contains(&name) {
                let _ = fs::remove_file(entry.path());
            }
        }
    }

    // 5. Done.
    let _ = fs::remove_file(journal_path(dir));
    Ok(())
}

/// Loads the `.frcdesign` folder at `dir`. Refuses a newer format, migrates an older one, validates the result, and
/// reports whether an interrupted save was recovered.
pub fn load(dir: &Path) -> Result<Loaded> {
    let text = fs::read_to_string(project_path(dir))?;
    let value: serde_json::Value = serde_json::from_str(&text)?;
    let found = value
        .get("format")
        .and_then(|v| v.as_u64())
        .ok_or_else(|| Error::Parse("project.json has no numeric \"format\"".into()))? as u32;

    if found > schema::FORMAT {
        return Err(Error::NewerFormat { found, supported: schema::FORMAT });
    }
    let value = schema::migrate(found, value)?;
    let project: ProjectFile = serde_json::from_value(value)?;

    let mut parts = Vec::with_capacity(project.parts.len());
    for id in &project.parts {
        let part_text = fs::read_to_string(part_path(dir, *id))
            .map_err(|e| Error::Io(std::io::Error::new(e.kind(), format!("part {id}: {e}"))))?;
        let part: Part = serde_json::from_str(&part_text)?;
        if part.id != *id {
            return Err(Error::Validation(format!("part file {id}.json contains the id {}", part.id)));
        }
        parts.push(part);
    }

    let document = Document { units: project.units, parts };
    document.validate()?;

    let recovered = journal_path(dir).exists();
    if recovered {
        let _ = fs::remove_file(journal_path(dir));
    }

    Ok(Loaded { document, recovered })
}
