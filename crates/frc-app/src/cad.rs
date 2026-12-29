//! Files of makers that the team has on this computer. The files are copied into the data directory; projects have only the
//! names of the components. A folder of the older application "FRC Tasarım" brings its list of parts, any other folder is
//! searched for STEP files whose names have the part number of a component.

use crate::{Answer, App, Reply, arg, lock, text};
use frc_engine::library::{Cad, Component, Point, Shape, Status};
use frc_engine::mounts::Kind;
use frc_engine::{Library, orient};
use frc_geometry::bought;
use frc_model::math::Vec3;
use frc_model::{FeatureKind, Transform};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::f64::consts::FRAC_1_SQRT_2;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

const UP: Vec3 = [0.0, 0.0, 1.0];
/// Changes when `orient` or the translation gives another place, so the files are looked at again
const PLACES: u32 = 4;
/// Changes when more is read from the list of the older application
const LIST: u32 = 1;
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
    /// What the list of a folder knows about components of the application
    more: BTreeMap<String, More>,
    /// Files that were read before, by their path
    seen: BTreeMap<String, Seen>,
    /// The last folder that was read completely, and the versions of the rules for it
    folder: Option<PathBuf>,
    version: [u32; 2],
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct More {
    aliases: Vec<String>,
    programs: Vec<String>,
    points: Vec<Point>,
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
        for (id, cad) in &self.files {
            if let Some(c) = library.get(id) {
                library.put(Component { cad: Some(cad.clone()), ..c.clone() });
            }
        }
        for (id, more) in &self.more {
            if let Some(c) = library.get(id) {
                let mut c = c.clone();
                c.aliases.extend(more.aliases.iter().filter(|a| !c.aliases.contains(a)).cloned().collect::<Vec<_>>());
                if c.programs.is_empty() {
                    c.programs = more.programs.clone();
                }
                c.points = if c.points.is_empty() { more.points.clone() } else { c.points };
                library.put(c);
            }
        }
    }

    /// The folder must be read again to get everything
    fn is_old(&self) -> bool {
        !self.seen.is_empty() && self.version != [PLACES, LIST]
    }

    /// Where the files came from; an older index has only their paths
    fn from(&self) -> Option<PathBuf> {
        let list = || Path::new(self.seen.keys().next()?).ancestors().find(|p| p.join("catalog.json").is_file()).map(Path::to_path_buf);
        self.folder.clone().or_else(list).filter(|f| f.is_dir())
    }

    /// Bodies that are still in use
    pub(crate) fn used(&self) -> impl Iterator<Item = &Cad> {
        self.files.values().chain(self.components.values().filter_map(|c| c.cad.as_ref())).chain(self.seen.values().map(|s| &s.cad))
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
    up: Vec3,
    /// Known components
    known: Vec<String>,
    /// Or a new one
    new: Option<Component>,
    /// In the coordinates of the file
    more: More,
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
    #[serde(default, rename = "program")]
    programs: Vec<String>,
    #[serde(default, rename = "eksen")]
    axes: Option<Vec<OldAxis>>,
    #[serde(default, alias = "noktalar", rename = "delik")]
    holes: Option<Vec<OldHole>>,
}

/// Bore or shaft along an axis of the file
#[derive(Deserialize)]
struct OldAxis {
    tip: String,
    size: String,
    eksen: usize,
    aralik: [f64; 2],
    merkez: Option<Vec3>,
}

#[derive(Deserialize)]
struct OldHole {
    key: String,
    center: Vec3,
    normal: Vec3,
    diameter: f64,
    thickness: f64,
    tap: Option<String>,
}

/// Names of the older application for components that have another number or none here
pub(crate) const SAME: &[(&str, &str)] = &[
    ("ni-roborio-2", "NI-roboRIO-2"), ("sds-mk4i", "SDS-MK4I-NEO"), ("sds-mk4n", "SDS-MK4N-A"), ("sds-mk5i", "SDS-MK5I"), ("sds-mk5n", "SDS-MK5N-A"),
    ("ttb-thrifty-swerve", "TTB-1706-KRAKEN"), ("ttb-thrifty-swerve-narrow", "TTB-1706N-A"), ("ctre-minion", "WCP-1691"), ("ctre-talon-fxs", "WCP-1692"),
    ("mk-es17-12", "WCP-1492"), ("wcp-planetaryx", "PlanetaryX"), ("rev-maxplanetary", "MAXPlanetary_203-Stage"),
];

fn category(kind: &str, name: &str) -> &'static str {
    let name = name.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| name.contains(w));
    match kind {
        "motor" => "motor",
        _ if has(&["swerve"]) && !has(&["teker", "wheel"]) => "swerve_module",
        _ if has(&["megaplate"]) => "structure",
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

impl OldAxis {
    fn points(&self) -> Vec<Point> {
        let [low, high] = self.aralik;
        let (hex, spline, size) = match &*self.size {
            "splinexs" => (false, true, 8.0),
            // Hexagon with corners on a circle of 8 mm
            "rex-8" => (true, false, 7.0),
            s => match s.split_once('-').and_then(|(kind, size)| Some((kind, size.parse().ok()?))) {
                Some(("altigen", size)) => (true, false, size),
                Some(("spline", size)) => (false, true, size),
                // The seat of a bearing is a round face that is found in the file
                _ => return vec![],
            },
        };
        if self.eksen > 2 || high - low < 0.5 {
            return vec![];
        }
        let end = |along: f64, way: f64| {
            let mut at = self.merkez.unwrap_or_default();
            at[self.eksen] = along;
            Point {
                name: String::new(), kind: if self.tip == "shaft" { Kind::Shaft } else { Kind::Hole }, hex, spline, size, at,
                z: std::array::from_fn(|i| if i == self.eksen { way } else { 0.0 }), depth: high - low, thread: None,
            }
        };
        vec![end(high, 1.0), end(low, -1.0)]
    }
}

impl OldHole {
    fn point(&self) -> Point {
        let thread = self.tap.as_deref().map(|t| match t {
            "frc10" => "10-32".into(),
            "q20" => "1/4-20".into(),
            t => t.to_uppercase(),
        });
        Point { name: self.key.clone(), kind: Kind::Hole, hex: false, spline: false, size: self.diameter, at: self.center, z: self.normal, depth: self.thickness, thread }
    }
}

impl OldEntry {
    fn more(&self) -> More {
        let names = [Some(&self.id), Some(&self.ad), self.code.as_ref()].into_iter().flatten();
        let mut aliases: Vec<String> = vec![];
        for n in names {
            if !aliases.contains(n) {
                aliases.push(n.clone());
            }
        }
        let points = self.axes.iter().flatten().flat_map(OldAxis::points).chain(self.holes.iter().flatten().map(OldHole::point));
        More { aliases, programs: self.programs.clone(), points: points.filter(|p| p.validate().is_ok()).collect() }
    }

    fn component(&self) -> Component {
        let note = [self.mass_source.as_deref().map(|s| format!("Ağırlık: {s}.")), self.basit.clone()].into_iter().flatten().collect::<Vec<_>>().join(" ");
        let link = self.url.iter().filter(|u| u.starts_with("https://"));
        Component {
            id: self.id.clone(), name: self.ad.clone(), manufacturer: self.marka.clone(), part_number: self.code.clone(),
            category: category(&self.kategori, &self.ad).into(), mass_kg: self.grams.map(|g| g / 1000.0),
            sources: link.map(|u| frc_engine::library::SourceLink { url: u.clone(), what: String::new(), retrieved: self.checked.clone() }).collect(),
            description_en: "From the parts folder of the team.".into(), description_tr: note, programs: self.programs.clone(), ..Default::default()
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
    let fits = |c: &&Component| !c.has_length() && !matches!(c.shape, Some(Shape::Screw { .. } | Shape::Nut { .. }));
    if let Some(old) = old_folder(folder) {
        let list = std::fs::read_to_string(old.join("catalog.json")).map_err(text)?;
        let list: Vec<OldEntry> = serde_json::from_str(&list).map_err(|e| format!("catalog.json: {e}"))?;
        // Two files can have the number of one component, for example the left and the right one. The first file gets it, and the others stay on their own.
        let mut taken = std::collections::HashSet::new();
        let jobs = list.iter().filter(|e| !e.dosya.contains("..") && old.join(&e.dosya).is_file()).map(|e| {
            let same = |c: &&Component| {
                let number = |n: &String| [Some(&e.id), e.code.as_ref()].into_iter().flatten().any(|m| plain(m) == plain(n));
                SAME.iter().any(|(ours, theirs)| c.id == *ours && e.id.eq_ignore_ascii_case(theirs)) || c.part_number.as_ref().is_some_and(number)
            };
            let known: Vec<String> = library.all().filter(|c| c.status != Status::Local).filter(fits).filter(same).map(|c| c.id.clone()).filter(|id| !taken.contains(id)).collect();
            taken.extend(known.iter().cloned());
            Job {
                more: e.more(), path: old.join(&e.dosya), up: if e.yukari.as_deref() == Some("y") { [0.0, 1.0, 0.0] } else { UP },
                new: known.is_empty().then(|| e.component()), known,
            }
        });
        return Ok(jobs.collect());
    }
    let mut files = vec![];
    step_files(folder, 6, &mut files);
    files.sort();
    let jobs = files.into_iter().map(|path| {
        let stem = path.file_stem().map_or_else(String::new, |s| s.to_string_lossy().into_owned());
        let has = |c: &&Component| c.part_number.as_ref().is_some_and(|n| plain(n).len() >= 5 && plain(&stem).contains(&plain(n)));
        let known: Vec<String> = library.all().filter(fits).filter(has).map(|c| c.id.clone()).collect();
        let new = known.is_empty().then(|| Component {
            id: format!("team-{}", plain(&stem)), name: stem.clone(), category: category("", &stem).into(),
            description_en: "From the parts folder of the team.".into(), description_tr: "Takımın parça klasöründen.".into(), ..Default::default()
        });
        Job { path, up: UP, known, new, more: More::default() }
    });
    Ok(jobs.collect())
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
        lock(&self.mounts).clear();
        Ok(())
    }

    fn put_file(&self, known: &[String], new: Option<Component>, more: More, cad: Cad, size: Vec3) {
        let mut index = lock(&self.parts.index);
        let points: Vec<Point> = more.points.iter().map(|p| p.placed(&cad.place)).collect();
        for id in known {
            index.files.insert(id.clone(), cad.clone());
            if !more.aliases.is_empty() {
                index.more.insert(id.clone(), More { points: points.clone(), ..more.clone() });
            }
        }
        if let Some(c) = new {
            let aliases = more.aliases.into_iter().filter(|a| *a != c.id && *a != c.name && Some(a) != c.part_number.as_ref()).collect();
            index.components.insert(c.id.clone(), Component { cad: Some(cad), envelope_mm: Some(size.map(|v| (v * 100.0).round() / 100.0)), points, aliases, ..c });
        }
    }

    /// Starts the work for a folder. `parts_state` tells how far it is.
    pub(crate) fn connect_parts(self: &Arc<Self>, args: &Value) -> Answer {
        let folder: PathBuf = arg(args, "path")?;
        let jobs = plan(&folder, &self.library())?;
        if jobs.is_empty() {
            return Err("there is no STEP file in this folder".into());
        }
        let p = &self.parts;
        if p.running.swap(true, Ordering::AcqRel) {
            return Err("another folder is being read".into());
        }
        p.cancel.store(false, Ordering::Relaxed);
        p.total.store(jobs.len(), Ordering::Relaxed);
        p.done.store(0, Ordering::Relaxed);
        lock(&p.failed).clear();
        let app = self.clone();
        std::thread::spawn(move || app.read_parts(folder, jobs));
        Ok(Reply::Json(self.parts_state()))
    }

    fn read_parts(&self, folder: PathBuf, jobs: Vec<Job>) {
        let (p, next) = (&self.parts, AtomicUsize::new(0));
        std::thread::scope(|s| {
            // One process stays free for the person
            for _ in 0..(lock(&self.settings).processes() - 1).clamp(1, jobs.len()) {
                s.spawn(|| {
                    while let Some(job) = jobs.get(next.fetch_add(1, Ordering::Relaxed)).filter(|_| !p.cancel.load(Ordering::Relaxed)) {
                        lock(&p.now).push(job.name());
                        let library = self.library();
                        let category = job.new.as_ref().map(|c| &*c.category).or_else(|| Some(&*library.get(job.known.first()?)?.category)).unwrap_or("structure");
                        let result = self.take(&job.path, category, job.up).and_then(|(cad, size)| {
                            // The library changes in groups, because the window reads all of it again
                            self.put_file(&job.known, job.new.clone(), job.more.clone(), cad, size);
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
        if !p.cancel.load(Ordering::Relaxed) {
            let mut index = lock(&p.index);
            (index.folder, index.version) = (Some(folder), [PLACES, LIST]);
        }
        if let Err(e) = self.publish() {
            self.note("error", format!("parts: {e}"));
        }
        {
            // Bodies of an older place or mesh are not used any more
            let index = lock(&p.index);
            let used: Vec<FeatureKind> = index.used().map(step).collect();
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
            // The folder can be read again for what this version knows and the last one did not
            "again": index.is_old().then(|| index.from()).flatten(),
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
                self.put_file(&[id.clone()], None, More::default(), cad, size);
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
