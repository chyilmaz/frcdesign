//! Loading and saving the `.frcdesign` folder, safely.
//!
//! The format is D-05 (`docs/decisions/0005-project-format.md`): a folder with `project.json`, one small file for each
//! entity (`parts/<id>.json`, `assemblies/<id>.json`, ...) and a `.local/` directory for the journal and for backups. A
//! save is one transaction over all these files:
//!
//! 1. The complete new content goes to `.local/journal`, atomically. **This is the commit point.**
//! 2. The files are written from the journal, each one atomically. A file that already has the same content is not
//!    written again. Files that the previous `project.json` listed and the new one does not are removed. Other files are
//!    never touched.
//! 3. All written files are flushed to the disk together, and then the journal is removed.
//!
//! After an interruption before step 1 the project has the old state. After an interruption later, `load` finishes the
//! save from the journal, so the project has the new state and never a mixture.
//!
//! A project with a newer format is refused by `load` and by `save`. Before the first save over an older format the old
//! files are copied to `.local/backup-format-<n>/`.

use crate::{Assembly, Document, Error, Id, Instance, Mechanism, Note, Part, Result, Source, Transform, Wire, document::Units, schema};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The kinds of entity files. The name is also the name of the directory.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Kind {
    Parts,
    Assemblies,
    Mechanisms,
    Wires,
    Notes,
}

const KINDS: [(Kind, &str); 5] = [
    (Kind::Parts, "parts"),
    (Kind::Assemblies, "assemblies"),
    (Kind::Mechanisms, "mechanisms"),
    (Kind::Wires, "wires"),
    (Kind::Notes, "notes"),
];

/// `project.json`: the settings and the order of the entities
#[derive(Serialize, Deserialize)]
struct ProjectFile {
    format: u32,
    name: String,
    units: Units,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    season: Option<u16>,
    root: Id,
    #[serde(default)]
    parts: Vec<Id>,
    #[serde(default)]
    assemblies: Vec<Id>,
    #[serde(default)]
    mechanisms: Vec<Id>,
    #[serde(default)]
    wires: Vec<Id>,
    #[serde(default)]
    notes: Vec<Id>,
    #[serde(flatten)]
    extra: Map<String, Value>,
}

impl ProjectFile {
    fn list(&self, kind: Kind) -> &[Id] {
        match kind {
            Kind::Parts => &self.parts,
            Kind::Assemblies => &self.assemblies,
            Kind::Mechanisms => &self.mechanisms,
            Kind::Wires => &self.wires,
            Kind::Notes => &self.notes,
        }
    }
}

type Files = BTreeMap<Kind, BTreeMap<Id, String>>;

/// The content of one save. It has kinds and IDs and no paths, so a foreign journal cannot name a file outside the project.
#[derive(Serialize, Deserialize)]
struct Journal {
    project: String,
    files: Files,
    remove: BTreeMap<Kind, Vec<Id>>,
}

/// The outcome of a load
#[derive(Debug)]
pub struct Loaded {
    pub document: Document,
    /// An interrupted save was finished from its journal
    pub recovered: bool,
    /// The older format of the files; they change with the next save
    pub migrated_from: Option<u32>,
}

fn project_path(dir: &Path) -> PathBuf {
    dir.join("project.json")
}

fn directory(dir: &Path, kind: Kind) -> PathBuf {
    dir.join(KINDS.iter().find(|(k, _)| *k == kind).expect("every kind has a name").1)
}

fn file_path(dir: &Path, kind: Kind, id: Id) -> PathBuf {
    directory(dir, kind).join(format!("{id}.json"))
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

/// Writes `text` to `path` as a whole: a temporary file in the same directory, renamed over the target. The journal makes
/// it safe until `flush`. False if the file has this content already.
fn write(path: &Path, text: &str, durable: bool) -> Result<bool> {
    if fs::read(path).is_ok_and(|now| now == text.as_bytes()) {
        return Ok(false);
    }
    let tmp = path.with_extension("json.tmp");
    let mut file = fs::File::create(&tmp)?;
    file.write_all(text.as_bytes())?;
    if durable {
        file.sync_all()?;
    }
    drop(file);
    fs::rename(&tmp, path)?;
    Ok(true)
}

/// Writes the file that makes a save count
fn commit(path: &Path, text: &str) -> Result<()> {
    write(path, text, true)?;
    sync_dir(path.parent().expect("a project file has a parent directory"))
}

/// Brings files and their directories to the disk. One flush takes some milliseconds, so many run at the same time.
fn flush(files: &[PathBuf]) -> Result<()> {
    let sync = |path: &PathBuf| fs::OpenOptions::new().write(true).open(path)?.sync_all();
    let each = files.len().div_ceil(16).max(1);
    std::thread::scope(|s| {
        let work: Vec<_> = files.chunks(each).map(|some| s.spawn(move || some.iter().try_for_each(sync))).collect();
        work.into_iter().try_for_each(|w| w.join().expect("a flush does not panic"))
    })?;
    let directories: std::collections::BTreeSet<&Path> = files.iter().filter_map(|f| f.parent()).collect();
    directories.into_iter().try_for_each(sync_dir)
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

/// Reads the text of a `project.json` and the format it had. Refuses a newer format and migrates an older one.
fn parse_project(text: &str) -> Result<(ProjectFile, u32)> {
    let value: Value = serde_json::from_str(text)?;
    let found = value
        .get("format")
        .and_then(Value::as_u64)
        .ok_or_else(|| Error::Parse("project.json has no numeric \"format\"".into()))?;
    let found = u32::try_from(found).unwrap_or(u32::MAX);
    Ok((serde_json::from_value(schema::migrate_project(found, value)?)?, found))
}

/// One step of a save after the commit point.
enum Step<'a> {
    Write(PathBuf, &'a str),
    Remove(PathBuf),
}

impl Journal {
    fn steps(&self, dir: &Path) -> Vec<Step<'_>> {
        let files = self.files.iter().flat_map(|(k, list)| list.iter().map(|(id, text)| Step::Write(file_path(dir, *k, *id), text)));
        let project = Step::Write(project_path(dir), &self.project);
        let removed = self.remove.iter().flat_map(|(k, ids)| ids.iter().map(|id| Step::Remove(file_path(dir, *k, *id))));
        files.chain([project]).chain(removed).chain([Step::Remove(journal_path(dir))]).collect()
    }

    fn make_directories(&self, dir: &Path) -> Result<()> {
        self.files.keys().try_for_each(|k| Ok(fs::create_dir_all(directory(dir, *k))?))
    }
}

impl Step<'_> {
    /// True if a file was written
    fn run(&self) -> Result<bool> {
        match self {
            Step::Write(path, text) => write(path, text, false),
            Step::Remove(path) => remove(path).map(|_| false),
        }
    }
}

/// Everything after the commit point
fn finish(journal: &Journal, dir: &Path) -> Result<()> {
    let steps = journal.steps(dir);
    let (last, work) = steps.split_last().expect("the journal is always removed");
    let mut written = vec![];
    for step in work {
        match step {
            Step::Write(path, _) if step.run()? => written.push(path.clone()),
            Step::Write(..) => {}
            Step::Remove(_) => drop(step.run()?),
        }
    }
    flush(&written)?;
    last.run()?;
    sync_dir(&dir.join(".local"))
}

fn texts<T: Serialize>(list: &[Arc<T>], id: impl Fn(&T) -> Id) -> Result<BTreeMap<Id, String>> {
    list.iter().map(|x| Ok((id(x), to_pretty(&**x)?))).collect()
}

/// The text of `project.json` and of every entity file
fn content(doc: &Document) -> Result<(String, Files)> {
    doc.validate()?;
    let project = ProjectFile {
        format: schema::FORMAT,
        name: doc.name.clone(),
        units: doc.units,
        season: doc.season,
        root: doc.root,
        parts: doc.parts.iter().map(|x| x.id).collect(),
        assemblies: doc.assemblies.iter().map(|x| x.id).collect(),
        mechanisms: doc.mechanisms.iter().map(|x| x.id).collect(),
        wires: doc.wires.iter().map(|x| x.id).collect(),
        notes: doc.notes.iter().map(|x| x.id).collect(),
        extra: doc.extra.clone(),
    };
    let mut files = Files::from([
        (Kind::Parts, texts(&doc.parts, |x| x.id)?),
        (Kind::Assemblies, texts(&doc.assemblies, |x| x.id)?),
        (Kind::Mechanisms, texts(&doc.mechanisms, |x| x.id)?),
        (Kind::Wires, texts(&doc.wires, |x| x.id)?),
        (Kind::Notes, texts(&doc.notes, |x| x.id)?),
    ]);
    files.retain(|_, list| !list.is_empty());
    Ok((to_pretty(&project)?, files))
}

/// Everything before the commit point: checks the folder and returns the content of the save, and the format of the old one
fn prepare(doc: &Document, dir: &Path) -> Result<(Journal, u32)> {
    let (project, files) = content(doc)?;
    let previous = match fs::read_to_string(project_path(dir)) {
        Ok(text) => Some(parse_project(&text)?),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(e.into()),
    };
    let mut remove = BTreeMap::new();
    if let Some((old, _)) = &previous {
        for (kind, _) in KINDS {
            let gone: Vec<Id> = old.list(kind).iter().filter(|id| !files.get(&kind).is_some_and(|f| f.contains_key(id))).copied().collect();
            if !gone.is_empty() {
                remove.insert(kind, gone);
            }
        }
    }
    let format = previous.map_or(schema::FORMAT, |(_, found)| found);
    Ok((Journal { project, files, remove }, format))
}

/// Copies the files of an older format. An existing backup is kept.
fn back_up(dir: &Path, format: u32) -> Result<()> {
    let backup = dir.join(".local").join(format!("backup-format-{format}"));
    if backup.exists() {
        return Ok(());
    }
    let (project, _) = parse_project(&fs::read_to_string(project_path(dir))?)?;
    let part_done = backup.with_extension("part");
    fs::create_dir_all(part_done.join("parts"))?;
    for id in &project.parts {
        fs::copy(file_path(dir, Kind::Parts, *id), file_path(&part_done, Kind::Parts, *id))?;
    }
    fs::copy(project_path(dir), project_path(&part_done))?;
    fs::rename(part_done, backup)?;
    Ok(())
}

/// Saves the document into the `.frcdesign` folder at `dir`, creating it if needed.
pub fn save(doc: &Document, dir: &Path) -> Result<()> {
    let (journal, format) = prepare(doc, dir)?;
    fs::create_dir_all(dir.join(".local"))?;
    if format != schema::FORMAT {
        back_up(dir, format)?;
    }
    journal.make_directories(dir)?;
    commit(&journal_path(dir), &serde_json::to_string(&journal)?)?;
    finish(&journal, dir)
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
    journal.make_directories(dir)?;
    // Files of the interrupted save can look complete and not be on the disk yet
    let files: Vec<PathBuf> = journal.steps(dir).iter().filter_map(|s| match s { Step::Write(p, _) if p.exists() => Some(p.clone()), _ => None }).collect();
    flush(&files)?;
    finish(&journal, dir)?;
    Ok(true)
}

/// Reads the files of one kind in the order of the project
fn read<T: DeserializeOwned>(get: Get, kind: Kind, ids: &[Id], change: impl Fn(Value) -> Result<Value>) -> Result<Vec<Arc<T>>> {
    ids.iter()
        .map(|id| {
            let name = file_path(Path::new(""), kind, *id);
            let named = |text: String| Error::Parse(format!("{}: {text}", name.display()));
            let value: Value = serde_json::from_str(&get(kind, *id)?).map_err(|e| named(e.to_string()))?;
            if value.get("id").and_then(Value::as_str) != Some(&id.to_string()) {
                return Err(Error::Validation(format!("the file {} contains another id", name.display())));
            }
            Ok(Arc::new(serde_json::from_value(change(value)?).map_err(|e| named(e.to_string()))?))
        })
        .collect()
}

/// Gives the text of one entity file
type Get<'a> = &'a dyn Fn(Kind, Id) -> Result<String>;

/// The document from the text of `project.json` and of the entity files, and the format that they had
fn assemble(project: &str, get: Get) -> Result<(Document, u32)> {
    let (project, format) = parse_project(project)?;
    let mut document = Document {
        name: project.name,
        units: project.units,
        season: project.season,
        root: project.root,
        parts: read::<Part>(get, Kind::Parts, &project.parts, |v| schema::migrate_part(format, v))?,
        assemblies: read::<Assembly>(get, Kind::Assemblies, &project.assemblies, Ok)?,
        mechanisms: read::<Mechanism>(get, Kind::Mechanisms, &project.mechanisms, Ok)?,
        wires: read::<Wire>(get, Kind::Wires, &project.wires, Ok)?,
        notes: read::<Note>(get, Kind::Notes, &project.notes, Ok)?,
        extra: project.extra,
    };
    if format == 2 {
        // The window of format 2 showed every part at the origin
        let mut robot = Assembly { id: document.root, ..Assembly::new("Robot") };
        robot.instances =
            document.parts.iter().map(|p| Arc::new(Instance::new(&p.name, Source::Part { id: p.id }, Transform::default()))).collect();
        document.assemblies.push(Arc::new(robot));
    }
    document.validate()?;
    Ok((document, format))
}

/// Loads the `.frcdesign` folder at `dir`. Finishes an interrupted save first, refuses a newer format, migrates an older
/// one and validates the result.
pub fn load(dir: &Path) -> Result<Loaded> {
    // A newer project is refused before anything in the folder changes
    if let Ok(text) = fs::read_to_string(project_path(dir)) {
        parse_project(&text)?;
    }
    let recovered = recover(dir)?;
    let get = |kind, id| {
        let path = file_path(dir, kind, id);
        fs::read_to_string(&path).map_err(|e| Error::Io(std::io::Error::new(e.kind(), format!("{}: {e}", path.display()))))
    };
    let (document, format) = assemble(&fs::read_to_string(project_path(dir))?, &get)?;
    Ok(Loaded { document, recovered, migrated_from: (format != schema::FORMAT).then_some(format) })
}

/// Largest size of an opened pack
const LARGEST_PACK: u64 = 100 << 20;

/// The complete project in one compressed piece, for versions, backups and the server of the team. It has the same content
/// as the files of the folder, so it has only references to files of makers.
pub fn pack(doc: &Document) -> Result<Vec<u8>> {
    let (project, files) = content(doc)?;
    let mut out = flate2::write::GzEncoder::new(vec![], flate2::Compression::default());
    serde_json::to_writer(&mut out, &Journal { project, files, remove: BTreeMap::new() })?;
    Ok(out.finish()?)
}

/// Opens a pack. Its content is not trusted: the size is limited and the result is validated like a project folder.
pub fn unpack(data: &[u8]) -> Result<Document> {
    let mut text = String::new();
    flate2::read::GzDecoder::new(data).take(LARGEST_PACK + 1).read_to_string(&mut text)?;
    if text.len() as u64 > LARGEST_PACK {
        return Err(Error::Validation("the project is too large".into()));
    }
    let pack: Journal = serde_json::from_str(&text)?;
    let get = |kind, id| pack.files.get(&kind).and_then(|f| f.get(&id)).cloned().ok_or(Error::NotFound(id));
    Ok(assemble(&pack.project, &get)?.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("frc-store-{}", Id::new()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Two parts change, one is added and one is deleted. The save stops after each possible step.
    #[test]
    fn a_save_that_stops_anywhere_gives_the_old_or_the_new_state() {
        let part = |name: &str, w| Arc::new(Part::plate(name, w, 20.0, 3.0));
        let old = Document { parts: vec![part("a", 1.0), part("b", 2.0), part("c", 3.0)], ..Document::new("R") };
        let mut new = old.clone();
        Arc::make_mut(&mut new.parts[0]).name = "a2".into();
        Arc::make_mut(&mut new.parts[1]).name = "b2".into();
        new.parts.remove(2);
        new.parts.push(part("d", 40.0));

        let dir = folder();
        save(&old, &dir).unwrap();
        // Before the commit point: only the temporary journal exists
        fs::write(dir.join(".local/journal.json.tmp"), "{\"project\":").unwrap();
        let loaded = load(&dir).unwrap();
        assert!(!loaded.recovered);
        assert_eq!(loaded.document, old);

        let total = prepare(&new, &dir).unwrap().0.steps(&dir).len();
        assert_eq!(total, 7); // three parts, one assembly, project.json, one removal, the journal
        for done in 0..total {
            let dir = folder();
            save(&old, &dir).unwrap();
            let (journal, _) = prepare(&new, &dir).unwrap();
            commit(&journal_path(&dir), &serde_json::to_string(&journal).unwrap()).unwrap();
            journal.steps(&dir)[..done].iter().try_for_each(|s| s.run().map(drop)).unwrap();

            let loaded = load(&dir).unwrap();
            assert!(loaded.recovered, "stopped after {done} steps");
            assert_eq!(loaded.document, new, "stopped after {done} steps");
            assert!(!file_path(&dir, Kind::Parts, old.parts[2].id).exists());
            assert!(!load(&dir).unwrap().recovered);
        }
    }
}
