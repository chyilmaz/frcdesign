//! Application core. The window (Tauri) and the test server give every request to [`App::invoke`], so tests use exactly
//! the code of the application.

mod assistant;
mod files;
mod link;
mod places;
mod recovery;
mod secrets;
mod settings;
mod sim;

pub use settings::Settings;

use frc_engine::mechanism::{self, Motor};
use frc_engine::templates::Template;
use frc_engine::{Library, Scene, beam, bom, checks, lighten, mass, materials, overlap, season, templates, wires};
use frc_geometry::{Body, Engine, Failure};
use frc_model::sketch::Sketch;
use frc_model::{Command, Document, FeatureKind, History, Id, Mechanism, Transform};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, RwLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub enum Reply {
    Json(Value),
    Bytes(Vec<u8>),
}

type Answer = Result<Reply, String>;

/// Places on this computer
pub struct Places {
    /// Program of the geometry process
    pub geometry: PathBuf,
    /// Settings, imported files and recovery copies
    pub data: PathBuf,
}

pub(crate) struct Project {
    /// Different for every project that was open in this run
    number: u64,
    history: History,
    path: Option<PathBuf>,
    /// Revision of the last save
    saved: u64,
}

impl Project {
    fn new(document: Document, path: Option<PathBuf>, saved: u64) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        Project { number: NEXT.fetch_add(1, Ordering::Relaxed), history: History::new(document), path, saved }
    }
}

struct LogLine {
    at: u64,
    level: &'static str,
    text: String,
}

pub struct App {
    born: Instant,
    places: Places,
    engine: Engine,
    library: RwLock<Arc<Library>>,
    project: Mutex<Project>,
    /// Held while a project is read or written, so two saves cannot mix their files
    disk: Mutex<()>,
    /// Steps of the shapes that the window knows by key
    shapes: Mutex<HashMap<String, Vec<FeatureKind>>>,
    sim: Mutex<Option<Arc<sim::Running>>>,
    settings: Mutex<Settings>,
    recovery: recovery::Recovery,
    assistant: Mutex<assistant::Assistant>,
    cancel: AtomicBool,
    log: Mutex<VecDeque<LogLine>>,
}

fn arg<T: DeserializeOwned>(args: &Value, key: &str) -> Result<T, String> {
    T::deserialize(&args[key]).map_err(|e| format!("{key}: {e}"))
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    // A panic in another request must not stop the application; the data is only replaced as a whole
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn text(e: impl std::fmt::Display) -> String {
    e.to_string()
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn shape_key(steps: &[FeatureKind]) -> String {
    let text = serde_json::to_string(steps).expect("steps are plain data");
    let half = |salt: u8| {
        let mut h = DefaultHasher::new();
        (salt, &text).hash(&mut h);
        h.finish()
    };
    format!("{:016x}{:016x}", half(0), half(1))
}

/// Keeps a file that cannot be read, so the next save does not overwrite it. The answer is a text for the log.
fn set_aside(path: &Path) -> String {
    let kept = path.with_extension(format!("damaged-{}", now()));
    match std::fs::rename(path, &kept) {
        Ok(()) => format!("the old file is now {}", kept.display()),
        Err(e) => format!("the old file could not be kept: {e}"),
    }
}

/// Writes a file completely or not at all
fn write_whole(path: &Path, data: &[u8]) -> std::io::Result<()> {
    let part = path.with_extension("part");
    let mut file = std::fs::File::create(&part)?;
    file.write_all(data)?;
    file.sync_all()?;
    std::fs::rename(&part, path)
}

/// Columns of a 4 x 4 matrix, as WebGL wants it
fn matrix(t: &Transform) -> [f64; 16] {
    let (x, y, z) = (t.direction([1.0, 0.0, 0.0]), t.direction([0.0, 1.0, 0.0]), t.direction([0.0, 0.0, 1.0]));
    [x[0], x[1], x[2], 0.0, y[0], y[1], y[2], 0.0, z[0], z[1], z[2], 0.0, t.at[0], t.at[1], t.at[2], 1.0]
}

/// Length of the JSON, the JSON padded to 4 bytes, then the raw data
fn packed(head: Value, data: &[u8]) -> Vec<u8> {
    let mut head = head.to_string();
    head.push_str(&" ".repeat(head.len().next_multiple_of(4) - head.len()));
    let mut out = Vec::with_capacity(4 + head.len() + data.len());
    out.extend((head.len() as u32).to_le_bytes());
    out.extend(head.as_bytes());
    out.extend(data);
    out
}

impl App {
    pub fn new(places: Places) -> Result<App, String> {
        let assets = places.data.join("assets");
        std::fs::create_dir_all(&assets).map_err(|e| format!("{}: {e}", assets.display()))?;
        let mut library = Library::builtin();
        let mut notes = vec![];
        match std::fs::read_to_string(places.data.join("library.json")).map_err(|e| (e.kind() == ErrorKind::NotFound, text(e))) {
            Ok(own) => match library.add(&own) {
                Ok(n) => notes.push(("info", format!("{n} own components"))),
                Err(e) => notes.push(("error", format!("{e}; {}", set_aside(&places.data.join("library.json"))))),
            },
            Err((true, _)) => {}
            Err((_, e)) => notes.push(("error", format!("library: {e}; {}", set_aside(&places.data.join("library.json"))))),
        }
        let settings = Settings::load(&places.data).unwrap_or_else(|e| {
            notes.push(("error", format!("settings: {e}; the standard ones are used; {}", set_aside(&places.data.join("settings.json")))));
            Settings::default()
        });
        let app = App {
            engine: Engine::new(places.geometry.clone(), assets, 3, Duration::from_secs(60)),
            library: RwLock::new(Arc::new(library)),
            project: Mutex::new(Project::new(Document::new("Robot"), None, 0)),
            disk: Default::default(),
            shapes: Default::default(),
            sim: Default::default(),
            settings: Mutex::new(settings),
            recovery: recovery::Recovery::new(&places.data),
            assistant: Default::default(),
            cancel: AtomicBool::new(false),
            log: Default::default(),
            born: Instant::now(),
            places,
        };
        for (level, text) in notes {
            app.note(level, text);
        }
        Ok(app)
    }

    /// Starts the geometry process early and saves recovery copies. Both threads end with the application.
    pub fn start(self: &Arc<Self>) {
        let app = self.clone();
        std::thread::spawn(move || {
            if let Err(e) = app.engine.warm_up() {
                app.note("error", e.to_string());
            }
        });
        let app = Arc::downgrade(self);
        std::thread::spawn(move || {
            loop {
                std::thread::sleep(Duration::from_secs(3));
                let Some(app) = app.upgrade() else { break };
                app.autosave();
            }
        });
    }

    fn note(&self, level: &'static str, text: impl Into<String>) {
        let mut log = lock(&self.log);
        log.push_back(LogLine { at: now(), level, text: text.into() });
        while log.len() > 500 {
            log.pop_front();
        }
    }

    fn project(&self) -> MutexGuard<'_, Project> {
        lock(&self.project)
    }

    fn document(&self) -> Document {
        self.project().history.doc().clone()
    }

    /// The library as it is now. A long task keeps its own one and does not stop an import.
    fn library(&self) -> Arc<Library> {
        self.library.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Writes a recovery copy when there are changes that are not saved
    pub fn autosave(&self) {
        let (document, path, state, dirty) = {
            let p = self.project();
            (p.history.doc().clone(), p.path.clone(), (p.number, p.history.revision()), p.history.revision() != p.saved)
        };
        let result = if dirty { self.recovery.write(&document, path.as_deref(), state) } else { self.recovery.clear() };
        if let Err(e) = result {
            self.note("error", format!("recovery copy: {e}"));
        }
    }

    /// Everything that the window shows about the document
    fn state(&self) -> Value {
        let p = self.project();
        let (undo, redo) = p.history.labels();
        json!({
            "document": p.history.doc(), "path": p.path, "dirty": p.history.revision() != p.saved, "revision": p.history.revision(),
            "undo": undo.iter().rev().take(50).collect::<Vec<_>>(), "redo": redo.iter().take(50).collect::<Vec<_>>(),
        })
    }

    fn run(&self, command: &Command) -> Answer {
        let touched = self.project().history.run(command).map_err(text)?;
        Ok(Reply::Json(json!({ "touched": touched, "state": self.state() })))
    }

    fn open_document(&self, document: Document, path: Option<PathBuf>, saved: u64) {
        *self.project() = Project::new(document, path, saved);
        *lock(&self.sim) = None;
        lock(&self.assistant).forget();
    }

    fn open(&self, path: &Path) -> Answer {
        let loaded = {
            let _alone = lock(&self.disk);
            frc_model::load(path).map_err(text)?
        };
        if loaded.recovered {
            self.note("warning", "an interrupted save was completed");
        }
        if let Some(n) = loaded.migrated_from {
            self.note("info", format!("the project has the older format {n}; the next save writes format {} and keeps a copy", frc_model::FORMAT));
        }
        self.open_document(loaded.document, Some(path.into()), 0);
        self.remember(path);
        Ok(Reply::Json(json!({ "recovered": loaded.recovered, "migrated_from": loaded.migrated_from, "state": self.state() })))
    }

    /// Puts a path first in the list of recent projects
    fn remember(&self, path: &Path) {
        let mut s = lock(&self.settings);
        s.recent.retain(|p| p != path);
        s.recent.insert(0, path.into());
        s.recent.truncate(12);
        if let Err(e) = s.save(&self.places.data) {
            self.note("error", format!("settings: {e}"));
        }
    }

    fn save(&self, path: Option<PathBuf>) -> Answer {
        let alone = lock(&self.disk);
        let (document, old, number, revision) = {
            let p = self.project();
            (p.history.doc().clone(), p.path.clone(), p.number, p.history.revision())
        };
        let mut path = path.or(old).ok_or("choose a place for the project")?;
        if path.extension().is_none_or(|e| e != "frcdesign") {
            path.as_mut_os_string().push(".frcdesign");
        }
        frc_model::save(&document, &path).map_err(text)?;
        {
            let mut p = self.project();
            // Another project can be open now
            if p.number == number {
                p.path = Some(path.clone());
                p.saved = revision;
            }
        }
        drop(alone);
        self.remember(&path);
        self.autosave();
        Ok(Reply::Json(self.state()))
    }

    /// The list of shapes and of their uses. The window asks for each shape that it does not have with `body`.
    fn scene_of(&self, document: &Document, values: &HashMap<Id, f64>) -> Value {
        let scene = Scene::of(document, &self.library(), values);
        let mut known = lock(&self.shapes);
        let shapes: Vec<Value> = scene
            .shapes
            .iter()
            .map(|s| {
                let origin = match &s.origin {
                    frc_engine::scene::Origin::Part(id) => json!({ "part": id }),
                    frc_engine::scene::Origin::Component(k) => json!({ "component": k }),
                    frc_engine::scene::Origin::Missing(k) => json!({ "missing": k }),
                };
                let key = (!s.steps.is_empty()).then(|| {
                    let key = shape_key(&s.steps);
                    known.entry(key.clone()).or_insert_with(|| s.steps.clone());
                    key
                });
                json!({ "origin": origin, "key": key, "features": s.features })
            })
            .collect();
        let leaves: Vec<Value> = scene
            .leaves
            .iter()
            .map(|l| json!({ "path": l.path, "name": l.name, "shape": l.shape, "matrix": matrix(&l.transform), "color": l.color, "hidden": l.hidden }))
            .collect();
        // Places in the assembly of each instance, with the joints where the person sees them
        let places: HashMap<Id, Transform> = document.assemblies.iter().flat_map(|a| a.poses(values)).collect();
        json!({ "shapes": shapes, "leaves": leaves, "places": places })
    }

    fn values(args: &Value) -> Result<HashMap<Id, f64>, String> {
        if args["values"].is_null() { Ok(HashMap::new()) } else { arg(args, "values") }
    }

    fn body(&self, key: &str) -> Answer {
        let steps = lock(&self.shapes).get(key).cloned().ok_or("the shape is not known any more; load the scene again")?;
        let head = |v: Value, data: &[u8]| Ok(Reply::Bytes(packed(v, data)));
        match self.engine.body(&steps) {
            Ok(body) => head(json!({ "solid": body.solid }), &body.mesh),
            // The failed step is data and not an error of this request: the window shows it at the feature
            Err(e) => {
                let step = if let Failure::Operation(f) = &e { f.step } else { self.note("error", e.to_string()); None };
                head(json!({ "error": e.to_string(), "step": step }), &[])
            }
        }
    }

    fn whole(&self, document: &Document, values: &HashMap<Id, f64>) -> (Scene, Vec<Option<Arc<Body>>>) {
        let scene = Scene::of(document, &self.library(), values);
        let bodies = scene.bodies(&self.engine);
        (scene, bodies)
    }

    fn analysis(&self) -> Answer {
        let document = self.document();
        let (scene, bodies) = self.whole(&document, &HashMap::new());
        let library = self.library();
        let season = document.season.and_then(season::season);
        let started = Instant::now();
        let findings = checks::check(&document, &library, &scene, &bodies, season.as_ref());
        let ms = started.elapsed().as_secs_f64() * 1e3;
        let zone = season.as_ref().and_then(|s| s.bumper_zone_in).map(|z| z.map(|v| v * 25.4));
        Ok(Reply::Json(json!({
            "mass": mass::report(&document, &library, &scene, &bodies), "extent": checks::extent(&scene, &bodies, zone),
            "findings": findings, "bom": bom::lines(&document, &library, &scene, &bodies), "check_ms": ms, "wires": wires::lengths(&document, &library), "parts": scene.leaves.len(),
        })))
    }

    fn motor_of(&self, m: &Mechanism) -> Result<Motor, String> {
        self.library().get(&m.motor).and_then(Motor::of).ok_or_else(|| format!("the motor {:?} has no complete data in the library", m.motor))
    }

    /// Runs one request. Unknown names and wrong arguments are errors, never a panic.
    pub fn invoke(self: &Arc<Self>, name: &str, args: &Value) -> Answer {
        let result = self.answer(name, args);
        if let Err(e) = &result {
            self.note("error", format!("{name}: {e}"));
        }
        result
    }

    fn answer(self: &Arc<Self>, name: &str, args: &Value) -> Answer {
        let ok = |v: Value| Ok(Reply::Json(v));
        match name {
            "state" => ok(self.state()),
            "new" => {
                let name = args["name"].as_str().filter(|n| !n.trim().is_empty()).unwrap_or("Robot");
                let mut document = Document::new(name);
                document.season = args["season"].as_u64().and_then(|y| u16::try_from(y).ok());
                document.validate().map_err(text)?;
                self.open_document(document, None, 0);
                ok(self.state())
            }
            "open" => self.open(&arg::<PathBuf>(args, "path")?),
            "save" => self.save(arg(args, "path")?),
            "run" => self.run(&arg(args, "command")?),
            "move" => self.move_items(args),
            "mate" => self.mate_faces(args),
            "add_screws" => self.add_screws(args),
            "mate_holes" => self.mate_holes(args),
            "lighten" => {
                let id: Id = arg(args, "part")?;
                let document = self.document();
                let part = document.part(id).ok_or("the part does not exist")?;
                let (steps, _) = frc_geometry::canonical(&part.features);
                let body = self.engine.body(&steps).map_err(text)?;
                let (kind, count) = lighten::lighten(&body, arg(args, "face")?, &arg(args, "pattern")?)?;
                let feature = frc_model::Feature::new(args["name"].as_str().unwrap_or("Pockets"), kind);
                let (steps, _) = frc_geometry::canonical(&[part.features.clone(), vec![feature.clone()]].concat());
                let lighter = self.engine.body(&steps).map_err(text)?;
                if lighter.solid.bodies != body.solid.bodies {
                    return Err("the pockets would cut the part in pieces".into());
                }
                let touched = self.project().history.run(&Command::PutFeature { part: id, feature, at: None }).map_err(text)?;
                ok(json!({ "touched": touched, "state": self.state(), "count": count, "volume": [body.solid.volume, lighter.solid.volume] }))
            }
            "undo" => {
                self.project().history.undo();
                ok(self.state())
            }
            "redo" => {
                self.project().history.redo();
                ok(self.state())
            }
            "template" => {
                let template: Template = arg(args, "template")?;
                let command = templates::build(&self.document(), &self.library(), &template)?;
                self.run(&command)
            }
            "sketch_solve" => {
                let mut sketch: Sketch = arg(args, "sketch")?;
                let free = sketch.solve().map_err(|e| e.text())?.free;
                let closed = sketch.regions().map(|r| r.len()).map_err(|e| e.text());
                ok(json!({ "sketch": sketch, "free": free, "regions": closed.as_ref().ok(), "open": closed.err() }))
            }
            "scene" => ok(self.scene_of(&self.document(), &Self::values(args)?)),
            "poses" => {
                let scene = Scene::of(&self.document(), &self.library(), &Self::values(args)?);
                Ok(Reply::Bytes(scene.leaves.iter().flat_map(|l| matrix(&l.transform)).flat_map(|v| (v as f32).to_le_bytes()).collect()))
            }
            "body" => self.body(args["key"].as_str().unwrap_or_default()),
            "library" => {
                let library = self.library();
                let category = args["category"].as_str().filter(|c| !c.is_empty());
                ok(json!(library.search(args["text"].as_str().unwrap_or_default(), category).collect::<Vec<_>>()))
            }
            "materials" => ok(json!(materials::MATERIALS)),
            "seasons" => ok(json!(season::seasons())),
            "analysis" => self.analysis(),
            "overlaps" => {
                let scene = Scene::of(&self.document(), &self.library(), &Self::values(args)?);
                ok(json!(overlap::find(&scene, &scene.bodies(&self.engine), &self.engine)))
            }
            "strength" => {
                let id: Id = arg(args, "part")?;
                let document = self.document();
                let part = document.part(id).ok_or("the part does not exist")?;
                let material = materials::material_of(&part.material).ok_or("choose a material first")?;
                let step = part.features.iter().find(|f| f.enabled).ok_or("the part has no active step")?;
                let length = args["length"].as_f64();
                ok(json!(beam::bend(&step.kind, material, arg(args, "support")?, arg(args, "force_n")?, length)?))
            }
            "mechanism_run" => {
                let m: Mechanism = arg(args, "mechanism")?;
                m.validate().map_err(text)?;
                let motor = self.motor_of(&m)?;
                ok(json!({ "run": mechanism::run(&m, &motor), "ratios": mechanism::ratios(&m, &motor) }))
            }
            "export" => self.export(args),
            "import_step" => self.import_step(&arg::<PathBuf>(args, "path")?),
            "import_library" => self.import_library(&arg::<PathBuf>(args, "path")?),
            "recovery" => ok(json!(self.recovery.list())),
            "recover" => {
                let id = args["id"].as_str().unwrap_or_default();
                let (document, path) = self.recovery.open(id)?;
                // It is not saved yet, also when nothing changes after this
                self.open_document(document, path, u64::MAX);
                // This run has its own copy now. An old one could overwrite newer work later.
                self.autosave();
                if self.recovery.written() {
                    self.recovery.discard(id)?;
                }
                ok(self.state())
            }
            "forget_recovery" => {
                self.recovery.discard(args["id"].as_str().unwrap_or_default())?;
                ok(json!(self.recovery.list()))
            }
            "settings" => {
                let s = lock(&self.settings).clone();
                let keys: HashMap<&str, bool> = s.providers.iter().map(|p| (&*p.id, secrets::get(&p.id).is_some())).collect();
                ok(json!({ "settings": s, "keys": keys, "secure_store": secrets::AVAILABLE }))
            }
            "set_settings" => {
                let mut new: Settings = arg(args, "settings")?;
                let mut s = lock(&self.settings);
                // The window does not know the projects that were opened after it read the settings
                new.recent = s.recent.clone();
                new.save(&self.places.data)?;
                *s = new;
                ok(Value::Null)
            }
            "set_key" => {
                secrets::set(&arg::<String>(args, "provider")?, args["key"].as_str().unwrap_or_default())?;
                ok(Value::Null)
            }
            "provider_models" => {
                let p: frc_ai::Provider = arg(args, "provider")?;
                ok(json!(p.models(secrets::get(&p.id).as_deref()).map_err(text)?))
            }
            "assistant" => ok(self.assistant_state()),
            "ask" => self.ask(args),
            "stop" => {
                self.cancel.store(true, Ordering::Relaxed);
                ok(Value::Null)
            }
            "proposal_scene" => {
                let draft = lock(&self.assistant).draft().ok_or("there is no proposal")?;
                ok(json!({ "scene": self.scene_of(&draft, &HashMap::new()), "document": draft }))
            }
            "accept" => self.accept(),
            "reject" => {
                lock(&self.assistant).reject();
                ok(self.assistant_state())
            }
            "log" => ok(json!(lock(&self.log).iter().map(|l| json!({ "at": l.at, "level": l.level, "text": l.text })).collect::<Vec<_>>())),
            "started" => {
                // The last start, for error reports and for the test of the package. It stays on this computer.
                let start = json!({ "window": args, "core_ms": self.born.elapsed().as_millis() as u64, "version": env!("CARGO_PKG_VERSION") });
                std::fs::write(self.places.data.join("start.json"), start.to_string()).map_err(|e| e.to_string())?;
                ok(Value::Null)
            }
            "about" => ok(json!({ "version": env!("CARGO_PKG_VERSION"), "format": frc_model::FORMAT, "data": self.places.data })),
            _ if name.starts_with("sim_") => self.sim_answer(name, args),
            _ => Err(format!("unknown request {name:?}")),
        }
    }
}
