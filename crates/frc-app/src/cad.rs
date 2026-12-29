//! Files of makers that the team has on this computer. The files are copied into the data directory; projects have only the
//! names of the components. A folder of the older application "FRC Tasarım" brings its list of parts, any other folder is
//! searched for STEP files whose names have the part number of a component.

use crate::{Answer, App, Reply, arg, lock, text};
use frc_engine::library::{Cad, Component, Status};
use frc_engine::{Library, orient};
use frc_geometry::bought;
use frc_model::math::Vec3;
use frc_model::{FeatureKind, Transform};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::f64::consts::FRAC_1_SQRT_2;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

const UP: Vec3 = [0.0, 0.0, 1.0];
/// Changes when `orient` or the translation gives another place, so the files are looked at again
const PLACES: u32 = 3;
/// Files that are drawn for another corner or lie on a side: measured against the shape of the library, with the rails of a chassis
const KNOWN: &[(&str, Vec3, [f64; 4])] = &[
    ("ee5e74af75e1b89fde94e37dbfbafc0b1e131a018c08cb906877d75cc1a34720", [66.675, 66.675, 0.0], [0.5, 0.5, 0.5, 0.5]), // SDS MK4i
    ("851d74862df53842ce5b504b82f471dd0b9d75ec64f40aa4bca930e444a5eb9a", [66.675, 66.675, 0.0565], [0.5, 0.5, 0.5, 0.5]), // SDS MK4n
    ("4a4e60917abe8e7fb617d1a0c2b2d4e2537af1b06d4df6fef7b3f14851c43b7c", [0.0, 0.127, 72.859], [FRAC_1_SQRT_2, 0.0, 0.0, FRAC_1_SQRT_2]), // MK battery
];

/// `parts.json` in the data directory
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Index {
    /// Files of components that the application knows
    files: BTreeMap<String, Cad>,
    /// Components that came with a folder
    components: BTreeMap<String, Component>,
    /// Files that were read before, by their path
    seen: BTreeMap<String, Seen>,
}

fn step(cad: &Cad) -> FeatureKind {
    FeatureKind::Step { sha256: cad.sha256.clone(), file_name: cad.file_name.clone(), place: Some(cad.place) }
}

/// A file that did not change since then needs no work
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Seen {
    bytes: u64,
    changed: u64,
    /// Everything else that decides the place
    how: (u32, String, Vec3),
    cad: Cad,
    size: Vec3,
}

impl Index {
    pub(crate) fn load(data: &Path) -> Result<Index, String> {
        match std::fs::read(data.join("parts.json")) {
            Ok(d) => serde_json::from_slice(&d).map_err(text),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Index::default()),
            Err(e) => Err(text(e)),
        }
    }

    pub(crate) fn add_to(&self, library: &mut Library) {
        for c in self.components.values() {
            library.put(c.clone());
        }
        // The files of an older folder have other names for some of our components, or came before the component
        let ours: Vec<(String, Cad)> = library.all().filter(|c| c.status != Status::Local && c.cad.is_none() && !c.has_length()).filter_map(|c| {
            let same = |t: &&Component| SAME.iter().any(|(ours, theirs)| c.id == *ours && t.id == *theirs) || c.part_number.as_ref().zip(t.part_number.as_ref()).is_some_and(|(a, b)| plain(a) == plain(b));
            Some((c.id.clone(), self.components.values().find(same)?.cad.clone()?))
        }).collect();
        for (id, cad) in ours.iter().map(|(id, cad)| (id, cad)).chain(&self.files) {
            if let Some(c) = library.get(id) {
                library.put(Component { cad: Some(cad.clone()), ..c.clone() });
            }
        }
    }
}

/// Work of one folder
#[derive(Default)]
pub(crate) struct Import {
    index: Mutex<Index>,
    running: AtomicBool,
    cancel: AtomicBool,
    total: AtomicUsize,
    done: AtomicUsize,
    failed: Mutex<Vec<(String, String)>>,
    now: Mutex<Vec<String>>,
}

impl Import {
    pub(crate) fn new(index: Index) -> Import {
        Import { index: Mutex::new(index), ..Default::default() }
    }
}

/// One file and the components that get it
struct Job {
    path: PathBuf,
    /// Its place in the internet when it is not on this computer
    link: Option<String>,
    up: Vec3,
    /// Known components
    known: Vec<String>,
    /// Or a new one
    new: Option<Component>,
}

impl Job {
    fn name(&self) -> String {
        self.new.as_ref().map(|c| c.name.clone()).or_else(|| self.known.first().cloned()).unwrap_or_default()
    }
}

pub(crate) fn plain(s: &str) -> String {
    s.chars().filter(char::is_ascii_alphanumeric).collect::<String>().to_lowercase()
}

/// Entry in `library/catalog.json` of the older application
#[derive(Deserialize)]
struct OldEntry {
    id: String,
    ad: String,
    marka: String,
    #[serde(rename = "urunKodu")]
    code: Option<String>,
    kategori: String,
    #[serde(rename = "agirlik_g")]
    grams: Option<f64>,
    #[serde(rename = "agirlikKaynagi")]
    mass_source: Option<String>,
    #[serde(rename = "kaynakURL")]
    url: Option<String>,
    #[serde(rename = "kontrolTarihi")]
    checked: Option<String>,
    yukari: Option<String>,
    basit: Option<String>,
    dosya: String,
}

/// Names of the older application for components that have another number or none here
pub(crate) const SAME: &[(&str, &str)] = &[
    ("ni-roborio-2", "NI-roboRIO-2"), ("sds-mk4i", "SDS-MK4I-NEO"), ("sds-mk4n", "SDS-MK4N-A"), ("sds-mk5i", "SDS-MK5I"), ("sds-mk5n", "SDS-MK5N-A"),
    ("ttb-thrifty-swerve", "TTB-1706-KRAKEN"), ("ttb-thrifty-swerve-narrow", "TTB-1706N-A"), ("ctre-minion", "WCP-1691"), ("ctre-talon-fxs", "WCP-1692"),
    ("ctre-cancoder", "WCP-1484"), ("ctre-pigeon-2", "WCP-1521"), ("ctre-canivore", "WCP-1522"), ("ctre-candle", "WCP-1523"), ("ctre-pdp-2", "WCP-1690"), ("limelight-systemcore", "SYSTEMCORE"),
    ("ttb-l-gusset", "TTB-GUS-L"), ("gobilda-servo-2000-torque", "GB-2000-TQ"), ("mk-es17-12", "WCP-1492"), ("wcp-planetaryx", "PlanetaryX"), ("rev-maxplanetary", "MAXPlanetary_203-Stage"),
];

fn category(kind: &str, name: &str) -> &'static str {
    let name = name.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| name.contains(w));
    match kind {
        "motor" => "motor",
        _ if has(&["swerve"]) && !has(&["teker", "wheel"]) => "swerve_module",
        _ if has(&["rulman", "bearing"]) => "bearing",
        _ if has(&["redüktör", "gearbox", "planetary"]) => "gearbox",
        _ if has(&["dişli", "kayış", "kasnak", "zincir", "gear", "belt", "pulley", "sprocket"]) => "power_transmission",
        _ if has(&["teker", "wheel", "roller", "silindir"]) => "wheel",
        "mil" => "shaft",
        _ if has(&["spark", "talon", "victor", "nova", "sürücü"]) => "motor_controller",
        _ if has(&["sensör", "encoder", "kodlayıcı", "kamera", "limelight", "pigeon", "cancoder", "canrange", "gyro"]) => "sensor",
        _ if has(&["akü", "sigorta", "pdh", "pdp", "güç", "breaker"]) => "power",
        "elektronik" => "electronics",
        _ => "structure",
    }
}

impl OldEntry {
    fn component(&self) -> Component {
        let note = [self.mass_source.as_deref().map(|s| format!("Ağırlık: {s}.")), self.basit.clone()].into_iter().flatten().collect::<Vec<_>>().join(" ");
        let link = self.url.iter().filter(|u| u.starts_with("https://"));
        Component {
            id: self.id.clone(), name: self.ad.clone(), manufacturer: self.marka.clone(), part_number: self.code.clone(),
            category: category(&self.kategori, &self.ad).into(), mass_kg: self.grams.map(|g| g / 1000.0), envelope_mm: None, shape: None, specs: Map::new(), ports: vec![],
            sources: link.map(|u| frc_engine::library::SourceLink { url: u.clone(), what: String::new(), retrieved: self.checked.clone() }).collect(),
            verified: None, status: Status::Local, data_licence: String::new(), cad_url: None, cad_file: None, cad: None,
            description_en: "From the parts folder of the team.".into(), description_tr: note,
        }
    }
}

fn old_folder(folder: &Path) -> Option<PathBuf> {
    [folder.to_path_buf(), folder.join("library"), folder.join("program/library")].into_iter().find(|p| p.join("catalog.json").is_file())
}

/// STEP files below a folder, not deeper than `depth`
fn step_files(folder: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        if entry.file_type().is_ok_and(|t| t.is_dir()) {
            if depth > 0 {
                step_files(&path, depth - 1, out);
            }
        } else if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("step") || e.eq_ignore_ascii_case("stp")) && out.len() < 5000 {
            out.push(path);
        }
    }
}

fn plan(folder: &Path, library: &Library) -> Result<Vec<Job>, String> {
    // A length of stock is cut in the project, so its shape stays our own
    let fits = |c: &&Component| !c.has_length() && c.category != "fastener";
    if let Some(old) = old_folder(folder) {
        let list = std::fs::read_to_string(old.join("catalog.json")).map_err(text)?;
        let list: Vec<OldEntry> = serde_json::from_str(&list).map_err(|e| format!("catalog.json: {e}"))?;
        let jobs = list.iter().filter(|e| !e.dosya.contains("..")).map(|e| {
            let same = |c: &&Component| {
                let number = |n: &String| [Some(&e.id), e.code.as_ref()].into_iter().flatten().any(|m| plain(m) == plain(n));
                SAME.iter().any(|(ours, theirs)| c.id == *ours && e.id.eq_ignore_ascii_case(theirs)) || c.part_number.as_ref().is_some_and(number)
            };
            let known: Vec<String> = library.all().filter(|c| c.status != Status::Local).filter(fits).filter(same).map(|c| c.id.clone()).collect();
            Job {
                path: old.join(&e.dosya), link: None, up: if e.yukari.as_deref() == Some("y") { [0.0, 1.0, 0.0] } else { UP },
                new: known.is_empty().then(|| e.component()), known,
            }
        });
        return Ok(jobs.filter(|j| j.path.is_file()).collect());
    }
    let mut files = vec![];
    step_files(folder, 6, &mut files);
    files.sort();
    let jobs = files.into_iter().map(|path| {
        let stem = path.file_stem().map_or_else(String::new, |s| s.to_string_lossy().into_owned());
        let has = |c: &&Component| c.part_number.as_ref().is_some_and(|n| plain(n).len() >= 5 && plain(&stem).contains(&plain(n)));
        let known: Vec<String> = library.all().filter(fits).filter(has).map(|c| c.id.clone()).collect();
        let new = known.is_empty().then(|| Component {
            id: format!("team-{}", plain(&stem)), name: stem.clone(), manufacturer: String::new(), part_number: None, category: category("", &stem).into(), mass_kg: None,
            envelope_mm: None, shape: None, specs: Map::new(), ports: vec![], sources: vec![], verified: None, status: Status::Local, data_licence: String::new(),
            cad_url: None, cad_file: None, cad: None, description_en: "From the parts folder of the team.".into(), description_tr: "Takımın parça klasöründen.".into(),
        });
        Job { path, link: None, up: UP, known, new }
    });
    Ok(jobs.collect())
}

/// Runs a program of the system, which is on all computers that we support
fn system(program: &str, args: &[&std::ffi::OsStr]) -> Result<(), String> {
    let mut command = std::process::Command::new(program);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000); // no console window
    let out = command.args(args).stdin(std::process::Stdio::null()).output().map_err(|e| format!("{program}: {e}"))?;
    if out.status.success() { Ok(()) } else { Err(format!("{program}: {}", String::from_utf8_lossy(&out.stderr).trim())) }
}

/// The STEP file behind a link, in a directory of its own
fn download(link: &str, folder: &Path) -> Result<PathBuf, String> {
    std::fs::create_dir_all(folder).map_err(text)?;
    let last = link.split('?').next().unwrap_or(link).rsplit('/').next().unwrap_or_default().replace("%20", " ");
    let name: String = last.chars().filter(|c| c.is_ascii_alphanumeric() || " ._-".contains(*c)).collect();
    let file = folder.join(name.trim_start_matches('.'));
    let options = ["--proto", "=https", "--proto-redir", "=https", "-fsSL", "--retry", "2", "--max-time", "600", "--max-filesize", "300000000", "-A", "FRCDesign", "-o"];
    let mut args: Vec<&std::ffi::OsStr> = options.iter().map(std::ffi::OsStr::new).collect();
    args.extend([file.as_os_str(), "--".as_ref(), link.as_ref()]);
    system("curl", &args)?;
    if !file.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip")) {
        return Ok(file);
    }
    let inside = folder.join("inside");
    std::fs::create_dir_all(&inside).map_err(text)?;
    // The tar of macOS and Windows reads ZIP files too
    let unpacked = system("tar", &["-xf".as_ref(), file.as_os_str(), "-C".as_ref(), inside.as_os_str()]);
    unpacked.or_else(|_| system("unzip", &["-qo".as_ref(), file.as_os_str(), "-d".as_ref(), inside.as_os_str()]))?;
    let mut files = vec![];
    step_files(&inside, 4, &mut files);
    files.into_iter().max_by_key(|f| std::fs::metadata(f).map_or(0, |m| m.len())).ok_or_else(|| "there is no STEP file in this folder".into())
}

impl App {
    /// Like `take_file`, but at once for a file that is known. The answer has the size of the body.
    fn take(&self, path: &Path, category: &str, up: Vec3) -> Result<(Cad, Vec3), String> {
        let meta = std::fs::metadata(path).map_err(text)?;
        let changed = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis() as u64);
        let (key, how) = (path.to_string_lossy().into_owned(), (PLACES, category.to_owned(), up));
        let known = lock(&self.parts.index).seen.get(&key).filter(|s| (s.bytes, s.changed, &s.how) == (meta.len(), changed, &how)).cloned();
        if let Some(s) = known {
            if self.engine.is_stored(&[step(&s.cad)]) && self.places.data.join("assets").join(format!("{}.step", s.cad.sha256)).exists() {
                return Ok((s.cad, s.size));
            }
        }
        let (cad, solid) = self.take_file(path, category, up)?;
        let size = std::array::from_fn(|i| solid.high[i] - solid.low[i]);
        lock(&self.parts.index).seen.insert(key, Seen { bytes: meta.len(), changed, how, cad: cad.clone(), size });
        Ok((cad, size))
    }

    /// Copies a file into the data directory, translates it and finds its place in the coordinates of the component
    fn take_file(&self, path: &Path, category: &str, up: Vec3) -> Result<(Cad, frc_geometry::protocol::Solid), String> {
        let data = crate::files::read(path)?;
        if !data.starts_with(b"ISO-10303-21") {
            return Err("this is not a STEP file".into());
        }
        let sha256 = Sha256::digest(&data).iter().map(|b| format!("{b:02x}")).collect::<String>();
        let copy = self.places.data.join("assets").join(format!("{sha256}.step"));
        if !copy.exists() {
            // A copy on the same disk takes no space on macOS
            let part = copy.with_extension(format!("part{:?}", std::thread::current().id()).replace(['(', ')'], ""));
            std::fs::copy(path, &part).and_then(|_| std::fs::rename(&part, &copy)).map_err(text)?;
        }
        drop(data);
        let file_name = path.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        let step = |place| [FeatureKind::Step { sha256: sha256.clone(), file_name: file_name.clone(), place: Some(place) }];
        let raw = self.engine.describe(&step(Transform::default())).map_err(text)?;
        let known = KNOWN.iter().find(|k| k.0 == sha256).map(|k| Transform { at: k.1, rotation: k.2 });
        let place = known.unwrap_or_else(|| orient::place(category, &raw, up));
        let steps = step(place);
        debug_assert!(bought(&steps));
        let body = self.engine.body(&steps).map_err(text)?;
        Ok((Cad { sha256, file_name, place }, body.solid.clone()))
    }

    fn save_parts(&self, index: &Index) -> Result<(), String> {
        crate::write_whole(&self.places.data.join("parts.json"), &serde_json::to_vec(index).map_err(text)?).map_err(text)
    }

    /// Writes the index and gives the library the new files
    fn publish(&self) -> Result<(), String> {
        let index = lock(&self.parts.index);
        self.save_parts(&index)?;
        let mut library = self.library.write().unwrap_or_else(|e| e.into_inner());
        let mut all = (**library).clone();
        index.add_to(&mut all);
        *library = Arc::new(all);
        Ok(())
    }

    fn put_file(&self, known: &[String], new: Option<Component>, cad: Cad, size: Vec3) {
        let mut index = lock(&self.parts.index);
        for id in known {
            index.files.insert(id.clone(), cad.clone());
        }
        if let Some(c) = new {
            index.components.insert(c.id.clone(), Component { cad: Some(cad), envelope_mm: Some(size.map(|v| (v * 100.0).round() / 100.0)), ..c });
        }
    }

    /// Starts the work for a folder. `parts_state` tells how far it is.
    pub(crate) fn connect_parts(self: &Arc<Self>, args: &Value) -> Answer {
        let folder: PathBuf = arg(args, "path")?;
        let jobs = plan(&folder, &self.library())?;
        if jobs.is_empty() {
            return Err("there is no STEP file in this folder".into());
        }
        self.start_parts(jobs)
    }

    /// Gets the files that the makers offer for the components that have none. Each one comes from its maker to this computer.
    pub(crate) fn fetch_parts(self: &Arc<Self>) -> Answer {
        let mut links: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for c in self.library().all().filter(|c| c.cad.is_none() && !c.has_length()) {
            links.entry(c.cad_file.clone().unwrap_or_default()).or_default().push(c.id.clone());
        }
        links.remove("");
        if links.is_empty() {
            return Err("all components with a link have a file already".into());
        }
        let folder = self.places.data.join("downloads");
        let jobs = links.into_iter().map(|(link, known)| Job { path: folder.join(&known[0]), link: Some(link), up: UP, known, new: None });
        self.start_parts(jobs.collect())
    }

    fn start_parts(self: &Arc<Self>, jobs: Vec<Job>) -> Answer {
        let p = &self.parts;
        if p.running.swap(true, Ordering::AcqRel) {
            return Err("another folder is being read".into());
        }
        p.cancel.store(false, Ordering::Relaxed);
        p.total.store(jobs.len(), Ordering::Relaxed);
        p.done.store(0, Ordering::Relaxed);
        lock(&p.failed).clear();
        let app = self.clone();
        std::thread::spawn(move || app.read_parts(jobs));
        Ok(Reply::Json(self.parts_state()))
    }

    fn read_parts(&self, jobs: Vec<Job>) {
        let (p, next) = (&self.parts, AtomicUsize::new(0));
        std::thread::scope(|s| {
            // One process stays free for the person
            for _ in 0..(lock(&self.settings).processes() - 1).clamp(1, jobs.len()) {
                s.spawn(|| {
                    while let Some(job) = jobs.get(next.fetch_add(1, Ordering::Relaxed)).filter(|_| !p.cancel.load(Ordering::Relaxed)) {
                        lock(&p.now).push(job.name());
                        let library = self.library();
                        let category = job.new.as_ref().map(|c| &*c.category).or_else(|| Some(&*library.get(job.known.first()?)?.category)).unwrap_or("structure");
                        let taken = match &job.link {
                            Some(link) => {
                                let taken = download(link, &job.path).and_then(|file| self.take_file(&file, category, job.up));
                                // The data directory has its own copy now
                                _ = std::fs::remove_dir_all(&job.path);
                                taken.map(|(cad, s)| (cad, std::array::from_fn(|i| s.high[i] - s.low[i])))
                            }
                            None => self.take(&job.path, category, job.up),
                        };
                        let result = taken.and_then(|(cad, size)| {
                            // The library changes in groups, because the window reads all of it again
                            self.put_file(&job.known, job.new.clone(), cad, size);
                            if p.done.load(Ordering::Relaxed) % 20 == 0 { self.publish() } else { Ok(()) }
                        });
                        if let Err(e) = result {
                            self.note("warning", format!("{}: {e}", job.path.display()));
                            lock(&p.failed).push((job.name(), e));
                        }
                        lock(&p.now).retain(|n| *n != job.name());
                        p.done.fetch_add(1, Ordering::Relaxed);
                    }
                });
            }
        });
        if let Err(e) = self.publish() {
            self.note("error", format!("parts: {e}"));
        }
        {
            // Bodies of an older place or mesh are not used any more
            let index = lock(&p.index);
            let used: Vec<FeatureKind> = index.files.values().chain(index.components.values().filter_map(|c| c.cad.as_ref())).chain(index.seen.values().map(|s| &s.cad)).map(step).collect();
            self.engine.forget_others(used.iter());
        }
        self.note("info", format!("{} of {} part files read, {} failed", p.done.load(Ordering::Relaxed), jobs.len(), lock(&p.failed).len()));
        p.running.store(false, Ordering::Release);
    }

    pub(crate) fn parts_state(&self) -> Value {
        let p = &self.parts;
        let index = lock(&p.index);
        json!({
            "running": p.running.load(Ordering::Acquire), "total": p.total.load(Ordering::Relaxed), "done": p.done.load(Ordering::Relaxed), "now": *lock(&p.now),
            "failed": *lock(&p.failed), "files": index.files.len() + index.components.len(),
        })
    }

    pub(crate) fn stop_parts(&self) -> Value {
        self.parts.cancel.store(true, Ordering::Relaxed);
        self.parts_state()
    }

    /// One file for one component, or back to the simple shape without a `path`
    pub(crate) fn component_file(&self, args: &Value) -> Answer {
        let id: String = arg(args, "component")?;
        let library = self.library();
        let c = library.get(&id).ok_or("the component is not in the library")?;
        if c.has_length() {
            return Err("this is stock that is cut to a length; it keeps its own shape".into());
        }
        match args["path"].as_str() {
            Some(path) => {
                let up = if args["up"] == "y" { [0.0, 1.0, 0.0] } else { UP };
                let (cad, size) = self.take(Path::new(path), &c.category, up)?;
                self.put_file(&[id.clone()], None, cad, size);
                self.publish()?;
            }
            None => {
                let mut index = lock(&self.parts.index);
                index.files.remove(&id);
                index.components.remove(&id);
                self.save_parts(&index)?;
                let mut library = self.library.write().unwrap_or_else(|e| e.into_inner());
                let mut all = (**library).clone();
                all.put(Component { cad: None, ..c.clone() });
                *library = Arc::new(all);
            }
        }
        Ok(Reply::Json(json!(self.library().get(&id))))
    }
}
