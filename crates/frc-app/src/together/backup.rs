//! Backups: complete copies of a project in a folder that the person chooses, for example the one of Google Drive for
//! desktop, and in Google Drive itself (`drive.rs`). A copy is a compressed file without CAD files. It is written under
//! another name and then renamed.
//!
//! `backup.json` in the data directory has the choices, `backup-done.json` the last copy of each project.

use super::drive;
use super::keep;
use crate::{Answer, App, Reply, arg, lock, now, text, write_whole};
use frc_model::Id;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Directory that the application makes in the chosen folder; nothing outside of it is changed
pub(super) const DIR: &str = "FRCDesign backups";
const END: &str = ".frcbackup";
/// One copy for each day stays so long
const DAYS: u64 = 30;
const AGAIN: Duration = Duration::from_secs(120);

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Config {
    folder: Option<PathBuf>,
    /// Minutes between copies of work that is not saved
    every_min: u32,
    /// Copies that stay in any case
    pub(super) keep: usize,
    /// A warning comes when changes are without a copy for so long
    warn_hours: u32,
    pub(super) drive_client: String,
    drive: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config { folder: None, every_min: 15, keep: 20, warn_hours: 24, drive_client: String::new(), drive: false }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Target {
    Folder,
    Drive,
}

const TARGETS: [Target; 2] = [Target::Folder, Target::Drive];

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Done {
    at: u64,
    sha256: String,
}

#[derive(Default)]
struct Progress {
    /// A save asks for a copy now
    wanted: bool,
    tried: Option<Instant>,
    error: Option<String>,
    /// Project and revision whose content is in the last copy
    seen: Option<(u64, u64)>,
    /// Since when there are changes without a copy
    behind: Option<u64>,
}

#[derive(Default)]
pub(crate) struct Backup {
    /// Held while a copy is written
    alone: Mutex<()>,
    folder: Mutex<Progress>,
    drive: Mutex<Progress>,
    pub(super) account: drive::Drive,
}

impl Backup {
    fn progress(&self, target: Target) -> &Mutex<Progress> {
        match target {
            Target::Folder => &self.folder,
            Target::Drive => &self.drive,
        }
    }
}

/// `2026-12-29 08.35.10 UTC`: it can be a file name everywhere, and names sort like times
pub(super) fn stamp(at: u64) -> String {
    let (days, s) = ((at / 86400) as i64, at % 86400);
    // Days since 0000-03-01 in the Gregorian calendar, in cycles of 400 years
    let z = days + 719_468;
    let (cycle, day) = (z / 146_097, z % 146_097);
    let year = (day - day / 1460 + day / 36_524 - day / 146_096) / 365;
    let day = day - (365 * year + year / 4 - year / 100);
    let m = (5 * day + 2) / 153;
    let month = if m < 10 { m + 3 } else { m - 9 };
    let year = year + cycle * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{:02} {:02}.{:02}.{:02} UTC", day - (153 * m + 2) / 5 + 1, s / 3600, s / 60 % 60, s % 60)
}

/// The time in a name that [`stamp`] made; anything else is not one of our files
pub(super) fn time_of(text: &str) -> Option<u64> {
    let n = |r: std::ops::Range<usize>| text.get(r).filter(|t| t.bytes().all(|b| b.is_ascii_digit()))?.parse::<i64>().ok();
    let (year, month, day, h, m, s) = (n(0..4)?, n(5..7)?, n(8..10)?, n(11..13)?, n(14..16)?, n(17..19)?);
    let (y, shifted) = if month > 2 { (year, month - 3) } else { (year - 1, month + 9) };
    let days = y * 365 + y / 4 - y / 100 + y / 400 + (153 * shifted + 2) / 5 + day - 1 - 719_468;
    let at = u64::try_from(days * 86400 + h * 3600 + m * 60 + s).ok()?;
    (stamp(at) == text).then_some(at)
}

/// Name of a project without signs that a file system refuses
pub(crate) fn clean(name: &str) -> String {
    let text: String = name.chars().map(|c| if c.is_control() || "/\\:*?\"<>|'".contains(c) { '_' } else { c }).take(60).collect();
    let text = text.trim().trim_matches('.').trim();
    if text.is_empty() { "Project".into() } else { text.into() }
}

/// The end of a directory name that is the same after the project gets another name
fn tail(root: Id) -> String {
    let id = root.to_string();
    format!(" {}", &id[id.len() - 8..])
}

fn directory(folder: &Path, root: Id, name: &str) -> Result<PathBuf, String> {
    if !folder.is_dir() {
        return Err("the folder for backups is not there".into());
    }
    let all = folder.join(DIR);
    let known = fs::read_dir(&all).into_iter().flatten().flatten().find(|d| d.file_name().to_string_lossy().ends_with(&tail(root)));
    let dir = known.map_or_else(|| all.join(format!("{}{}", clean(name), tail(root))), |d| d.path());
    fs::create_dir_all(&dir).map_err(text)?;
    Ok(dir)
}

/// Copies in one directory, newest first
fn copies(dir: &Path) -> Vec<(u64, PathBuf)> {
    let files = fs::read_dir(dir).into_iter().flatten().flatten();
    let mut all: Vec<(u64, PathBuf)> = files.filter_map(|f| Some((time_of(f.file_name().to_str()?.strip_suffix(END)?)?, f.path()))).collect();
    all.sort_by(|a, b| b.cmp(a));
    all
}

fn to_folder(folder: &Path, root: Id, name: &str, at: u64, data: &[u8], last: usize) -> Result<(), String> {
    let dir = directory(folder, root, name)?;
    let file = dir.join(format!("{}{END}", stamp(at)));
    write_whole(&file, data).map_err(text)?;
    if fs::metadata(&file).map_err(text)?.len() != data.len() as u64 {
        return Err("the backup is not complete".into());
    }
    let all = copies(&dir);
    let stay = keep(&all.iter().map(|(at, _)| *at).collect::<Vec<_>>(), at, last, DAYS);
    for ((_, path), _) in all.iter().zip(stay).filter(|(_, stay)| !stay) {
        fs::remove_file(path).map_err(text)?;
    }
    Ok(())
}

/// The folder "My Drive" below places where Google Drive for desktop puts it. It looks only at names.
fn my_drives(places: impl Iterator<Item = PathBuf>) -> Vec<PathBuf> {
    places.flat_map(|p| ["My Drive", "Drive'ım", "Drive’ım"].map(|n| p.join(n))).filter(|p| p.is_dir()).collect()
}

fn google_places() -> Vec<PathBuf> {
    if cfg!(windows) {
        return my_drives((b'D'..=b'Z').map(|l| PathBuf::from(format!("{}:\\", l as char))));
    }
    let Some(home) = std::env::var_os("HOME") else { return vec![] };
    let entries = fs::read_dir(PathBuf::from(home).join("Library/CloudStorage")).into_iter().flatten().flatten();
    my_drives(entries.filter(|e| e.file_name().to_string_lossy().starts_with("GoogleDrive-")).map(|e| e.path()))
}

impl App {
    fn backup_file(&self) -> PathBuf {
        self.places.data.join("backup.json")
    }

    pub(super) fn backup_config(&self) -> Config {
        fs::read(self.backup_file()).ok().and_then(|d| serde_json::from_slice(&d).ok()).unwrap_or_default()
    }

    fn done(&self) -> HashMap<String, Done> {
        fs::read(self.places.data.join("backup-done.json")).ok().and_then(|d| serde_json::from_slice(&d).ok()).unwrap_or_default()
    }

    fn on(config: &Config, target: Target) -> bool {
        match target {
            Target::Folder => config.folder.is_some(),
            Target::Drive => config.drive,
        }
    }

    /// Called after a save. The copy is made by the other thread, because a folder of a cloud can be slow.
    pub(crate) fn backup_wanted(&self) {
        for t in TARGETS {
            let mut p = lock(self.together.backup.progress(t));
            (p.wanted, p.tried) = (true, None);
        }
    }

    pub(super) fn backup_tick(&self) {
        let config = self.backup_config();
        for t in TARGETS.into_iter().filter(|t| App::on(&config, *t)) {
            let _ = self.back_up(&config, t, false);
        }
    }

    /// Writes a copy if there is something new and it is time for it
    fn back_up(&self, config: &Config, target: Target, at_once: bool) -> Result<(), String> {
        let progress = self.together.backup.progress(target);
        let (document, state) = {
            let p = self.project();
            (p.history.doc().clone(), (p.number, p.history.revision()))
        };
        let (wanted, tried, seen) = {
            let p = lock(progress);
            (p.wanted, p.tried, p.seen)
        };
        let empty = document.parts.is_empty() && document.assemblies.iter().all(|a| a.instances.is_empty());
        if (seen == Some(state) || empty) && !at_once {
            lock(progress).wanted = false;
            return Ok(());
        }
        if !at_once && tried.is_some_and(|t| t.elapsed() < AGAIN) {
            return Ok(());
        }
        let key = format!("{target:?} {}", document.root);
        let last = self.done().remove(&key);
        let behind = *lock(progress).behind.get_or_insert_with(now);
        let due = now().saturating_sub(behind) >= u64::from(config.every_min) * 60;
        if !(wanted || due || at_once) {
            return Ok(());
        }
        let _alone = lock(&self.together.backup.alone);
        let data = frc_model::pack(&document).map_err(text)?;
        let sha256: String = Sha256::digest(&data).iter().map(|b| format!("{b:02x}")).collect();
        let at = now();
        let same = last.is_some_and(|d| d.sha256 == sha256) && !at_once;
        let result = match target {
            _ if same => Ok(()),
            Target::Folder => config.folder.as_deref().ok_or_else(|| "choose a folder first".to_owned()).and_then(|f| to_folder(f, document.root, &document.name, at, &data, config.keep)),
            Target::Drive => self.to_drive(config, document.root, &document.name, at, &data),
        };
        if result.is_ok() && !same {
            let mut done = self.done();
            done.insert(key, Done { at, sha256 });
            write_whole(&self.places.data.join("backup-done.json"), json!(done).to_string().as_bytes()).map_err(text)?;
        }
        let mut p = lock(progress);
        p.tried = Some(Instant::now());
        match &result {
            Ok(()) => (p.wanted, p.error, p.seen, p.behind) = (false, None, Some(state), None),
            Err(e) => {
                if p.error.as_ref() != Some(e) {
                    self.note("error", format!("backup: {e}"));
                }
                p.error = Some(e.clone());
            }
        }
        result
    }

    fn backup_state(&self) -> Value {
        let config = self.backup_config();
        let (root, state) = {
            let p = self.project();
            (p.history.doc().root, (p.number, p.history.revision()))
        };
        let done = self.done();
        let of = |t: Target| {
            let p = lock(self.together.backup.progress(t));
            let last = done.get(&format!("{t:?} {root}")).map(|d| d.at);
            let old = p.seen != Some(state) && p.behind.is_some_and(|b| now().saturating_sub(b) >= u64::from(config.warn_hours) * 3600);
            let warn = if !App::on(&config, t) { None } else if p.error.is_some() { Some("failed") } else { old.then_some("old") };
            json!({ "last": last, "error": p.error, "warn": warn })
        };
        let (folder, mut drive) = (of(Target::Folder), of(Target::Drive));
        let warn = [&folder, &drive].iter().map(|t| &t["warn"]).find(|w| !w.is_null()).cloned();
        for (k, v) in self.together.backup.account.state() {
            drive[k] = v;
        }
        json!({ "config": config, "folder": folder, "drive": drive, "warn": warn })
    }

    /// Copies in the chosen folder, for each project
    fn backup_list(&self) -> Result<Value, String> {
        let config = self.backup_config();
        let mut all: BTreeMap<String, Vec<Value>> = BTreeMap::new();
        if let Some(folder) = &config.folder {
            for dir in fs::read_dir(folder.join(DIR)).into_iter().flatten().flatten().filter(|d| d.path().is_dir()) {
                let name = dir.file_name().to_string_lossy().into_owned();
                let list = copies(&dir.path());
                if !list.is_empty() {
                    all.insert(name, list.into_iter().map(|(at, p)| json!({ "at": at, "bytes": fs::metadata(&p).map_or(0, |m| m.len()) })).collect());
                }
            }
        }
        let folder: Vec<Value> = all.into_iter().map(|(dir, copies)| json!({ "dir": dir, "name": dir.rsplit_once(' ').map_or(&*dir, |(n, _)| n), "copies": copies })).collect();
        let drive = if config.drive { self.drive_list(&config)? } else { vec![] };
        Ok(json!({ "folder": folder, "drive": drive }))
    }

    /// Opens a copy as a project that is not saved, so no other file is replaced
    fn backup_restore(&self, args: &Value) -> Answer {
        let data = if let Some(id) = args["drive"].as_str() {
            self.from_drive(&self.backup_config(), id)?
        } else {
            let (dir, at): (String, u64) = (arg(args, "dir")?, arg(args, "at")?);
            if dir.contains(['/', '\\']) || dir.starts_with('.') {
                return Err("this backup does not exist".into());
            }
            let folder = self.backup_config().folder.ok_or("choose a folder first")?;
            fs::read(folder.join(DIR).join(dir).join(format!("{}{END}", stamp(at)))).map_err(|_| "this backup does not exist")?
        };
        let document = frc_model::unpack(&data).map_err(text)?;
        self.open_document(document, None, u64::MAX);
        Ok(Reply::Json(self.state()))
    }

    pub(super) fn backup(self: &Arc<Self>, name: &str, args: &Value) -> Answer {
        let ok = |v: Value| Ok(Reply::Json(v));
        match name {
            "backup" => ok(self.backup_state()),
            "backup_places" => ok(json!(google_places())),
            "backup_set" => {
                let config: Config = arg(args, "config")?;
                if config.folder.as_ref().is_some_and(|f| !f.is_dir()) {
                    return Err("the folder for backups is not there".into());
                }
                if !(1..=1440).contains(&config.every_min) || !(1..=1000).contains(&config.keep) || !(1..=8760).contains(&config.warn_hours) {
                    return Err("this number is not possible".into());
                }
                let old = self.backup_config();
                write_whole(&self.backup_file(), json!(config).to_string().as_bytes()).map_err(text)?;
                for (t, other) in [(Target::Folder, old.folder != config.folder), (Target::Drive, old.drive != config.drive || old.drive_client != config.drive_client)] {
                    if other {
                        // A new place has no copy yet
                        *lock(self.together.backup.progress(t)) = Progress { wanted: true, ..Default::default() };
                        let mut done = self.done();
                        done.retain(|k, _| !k.starts_with(&format!("{t:?} ")));
                        write_whole(&self.places.data.join("backup-done.json"), json!(done).to_string().as_bytes()).map_err(text)?;
                    }
                }
                ok(self.backup_state())
            }
            "backup_now" => {
                let config = self.backup_config();
                if !TARGETS.iter().any(|t| App::on(&config, *t)) {
                    return Err("choose a folder first".into());
                }
                for t in TARGETS.into_iter().filter(|t| App::on(&config, *t)) {
                    self.back_up(&config, t, true)?;
                }
                ok(self.backup_state())
            }
            "backup_list" => ok(self.backup_list()?),
            "backup_restore" => self.backup_restore(args),
            "drive_connect" => ok(self.drive_connect(args)?),
            "drive_disconnect" => {
                self.drive_disconnect()?;
                let config = Config { drive: false, ..self.backup_config() };
                self.backup("backup_set", &json!({ "config": config }))
            }
            _ => Err(format!("unknown request {name:?}")),
        }
    }

    /// The person allowed the access in the browser
    pub(super) fn drive_ready(self: &Arc<Self>) {
        let config = Config { drive: true, ..self.backup_config() };
        if let Err(e) = self.backup("backup_set", &json!({ "config": config })) {
            self.note("error", format!("backup: {e}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("frc-backup-{}", Id::new()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn times_in_names() {
        // Compared with `date -u -d @…`
        for (at, name) in [(0, "1970-01-01 00.00.00 UTC"), (951_782_400, "2000-02-29 00.00.00 UTC"), (1_798_531_199, "2026-12-29 07.59.59 UTC"), (4_102_444_800, "2100-01-01 00.00.00 UTC")] {
            assert_eq!((stamp(at), time_of(name)), (name.into(), Some(at)));
        }
        for day in 0..40_000 {
            assert_eq!(time_of(&stamp(day * 86400 + 3661)), Some(day * 86400 + 3661));
        }
        for bad in ["", "2026-02-30 00.00.00 UTC", "2026-12-29 08.35.10", "holiday picture 2026", "2026-12-29 08.35.10 UTC (1)", "ığüşöçığüşöçığüşöçığü"] {
            assert_eq!(time_of(bad), None, "{bad}");
        }
    }

    #[test]
    fn old_copies_go_and_other_files_stay() {
        let dir = folder();
        let (root, day) = (Id::new(), 86400);
        let start = 1_700_000_000 / day * day;
        // Four copies on each of 60 days
        for i in 0..240 {
            to_folder(&dir, root, "Robot: \"A/B\"", start + i * day / 4, b"data", 10).unwrap();
        }
        let place = directory(&dir, root, "Another name").unwrap();
        assert!(place.file_name().unwrap().to_str().unwrap().starts_with("Robot_ _A_B_ "));
        fs::write(place.join("my notes.txt"), "x").unwrap();
        fs::write(place.join("2020-01-01.frcbackup"), "x").unwrap();
        to_folder(&dir, root, "Robot", start + 60 * day, b"data", 10).unwrap();
        let left = copies(&place);
        let days: std::collections::BTreeSet<u64> = left.iter().map(|(at, _)| at / day).collect();
        // The ten newest are from four days. With them, a copy of today and of each day that ends in the last 30 days stays.
        assert_eq!((left.len(), days.len()), (10 + 27, 4 + 27));
        assert!(place.join("my notes.txt").exists() && place.join("2020-01-01.frcbackup").exists());
        assert!(fs::read_dir(&place).unwrap().flatten().all(|f| f.path().extension().is_none_or(|e| e != "part")));
        assert!(to_folder(&dir.join("not there"), root, "Robot", start, b"", 1).unwrap_err().contains("not there"));
        assert!(!dir.join("not there").exists());
    }

    #[test]
    fn the_folder_of_google_drive() {
        let dir = folder();
        for p in ["GoogleDrive-a@example.org/My Drive", "GoogleDrive-b@example.org/Drive’ım", "Dropbox"] {
            fs::create_dir_all(dir.join(p)).unwrap();
        }
        let places = my_drives(["GoogleDrive-a@example.org", "GoogleDrive-b@example.org", "Dropbox"].iter().map(|p| dir.join(p)));
        assert_eq!(places, [dir.join("GoogleDrive-a@example.org/My Drive"), dir.join("GoogleDrive-b@example.org/Drive’ım")]);
    }
}
