//! Application core. The window (Tauri) and the test server give every request to [`App::invoke`], so tests use exactly
//! the code of the application.

mod assistant;
mod cad;
mod building;
mod exercises;
mod files;
mod fitting;
mod legacy;
mod lighter;
pub mod mcp;
mod moving;
mod onshape;
mod places;
mod recovery;
mod secrets;
mod settings;
mod strong;
mod together;
mod wiring;
mod working;

pub use onshape::use_onshape_at;
pub use secrets::keep_in_memory as keep_secrets_in_memory;
pub use settings::Settings;
pub use together::use_drive_at;

use frc_engine::drive::{self, Drive};
use frc_engine::mechanism::{self, Motor};
use frc_engine::templates::Template;
use frc_engine::{Library, Scene, beam, bom, checks, holes, mass, materials, overlap, rules, season, templates};
use frc_geometry::{Body, Engine, Failure};
use frc_model::sketch::Sketch;
use frc_model::{Command, Document, FeatureKind, History, Id, Mechanism, MechanismKind, Transform};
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
    drive: Mutex<Option<Drive>>,
    /// What a project of the older application lost, until the window shows it
    imported: Mutex<Value>,
    settings: Mutex<Settings>,
    recovery: recovery::Recovery,
    parts: cad::Import,
    mounts: fitting::Known,
    motion: moving::Last,
    routes: frc_engine::wiring::Cache,
    assistant: Mutex<assistant::Assistant>,
    together: together::Together,
    cancel: AtomicBool,
    mcp: mcp::Mcp,
    onshape: onshape::Onshape,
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
        let index = cad::Index::load(&places.data).unwrap_or_else(|e| {
            notes.push(("error", format!("parts: {e}; {}", set_aside(&places.data.join("parts.json")))));
            Default::default()
        });
        index.add_to(&mut library);
        let settings = Settings::load(&places.data).unwrap_or_else(|e| {
            notes.push(("error", format!("settings: {e}; the standard ones are used; {}", set_aside(&places.data.join("settings.json")))));
            Settings::default()
        });
        let app = App {
            engine: Engine::new(places.geometry.clone(), assets, settings.processes(), Duration::from_secs(60)),
            library: RwLock::new(Arc::new(library)),
            project: Mutex::new(Project::new(Document::new("Robot"), None, 0)),
            disk: Default::default(),
            shapes: Default::default(),
            drive: Default::default(),
            onshape: Default::default(),
            settings: Mutex::new(settings),
            imported: Mutex::default(),
            recovery: recovery::Recovery::new(&places.data),
            parts: cad::Import::new(index),
            mounts: Default::default(),
            motion: Default::default(),
            routes: Default::default(),
            assistant: Default::default(),
            together: Default::default(),
            cancel: AtomicBool::new(false),
            mcp: Default::default(),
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
        self.mcp_switch();
        let app = self.clone();
        std::thread::spawn(move || {
            if let Err(e) = app.engine.warm_up() {
                app.note("error", e.to_string());
            }
        });
        let app = Arc::downgrade(self);
        std::thread::spawn(move || {
            let mut last = Instant::now();
            loop {
                std::thread::sleep(Duration::from_secs(1));
                let Some(app) = app.upgrade() else { break };
                if last.elapsed().as_secs() + 1 > lock(&app.settings).autosave_s.clamp(1, 600) {
                    app.autosave();
                    last = Instant::now();
                }
            }
        });
        together::start(self);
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
            "document": p.history.doc(), "path": p.path, "dirty": p.history.revision() != p.saved, "revision": p.history.revision(), "project": p.number,
            "undo": undo.iter().rev().take(50).collect::<Vec<_>>(), "redo": redo.iter().take(50).collect::<Vec<_>>(),
        })
    }

    fn run(&self, command: &Command) -> Answer {
        let touched = self.project().history.run(command).map_err(text)?;
        Ok(Reply::Json(json!({ "touched": touched, "state": self.state() })))
    }

    fn open_document(&self, document: Document, path: Option<PathBuf>, saved: u64) {
        *self.project() = Project::new(document, path, saved);
        *lock(&self.drive) = None;
        lock(&self.assistant).forget();
    }

    fn open(&self, path: &Path) -> Answer {
        if let Some(file) = legacy::file(path) {
            return self.open_legacy(&file);
        }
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

    /// A project of the older application. The next save asks for a new place, so the old file never changes.
    fn open_legacy(&self, file: &Path) -> Answer {
        let library = self.library();
        let known: Mutex<HashMap<String, Option<Arc<Vec<holes::Rim>>>>> = Default::default();
        let rims = |key: &str| {
            if let Some(found) = lock(&known).get(key) {
                return found.clone();
            }
            let steps = library.get(key).filter(|c| c.cad.is_some()).and_then(|c| c.features(None));
            let found = steps.and_then(|f| self.engine.body(&frc_geometry::canonical(&f).0).ok()).map(|b| Arc::new(holes::rims(&b.solid)));
            lock(&known).insert(key.into(), found.clone());
            found
        };
        let import = legacy::read(&files::read(file)?, &library, &rims)?;
        self.note("info", format!("{} was opened as a new project", file.display()));
        self.open_document(import.document, None, u64::MAX);
        let notes: Vec<Value> = import.notes.iter().map(|(what, left)| json!({ "what": what, "count": left.count, "names": left.names })).collect();
        *lock(&self.imported) = json!(notes);
        Ok(Reply::Json(json!({ "legacy": { "notes": notes, "places": import.places, "moves": import.moves }, "state": self.state() })))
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
        self.before_save(&path);
        frc_model::save(&document, &path).map_err(text)?;
        self.after_save(&path, &document, number);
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
        let mut scene = Scene::of(document, &self.library(), values);
        let bodies = scene.bodies(&self.engine);
        self.add_wires(document, &mut scene, &bodies);
        (scene, bodies)
    }

    fn analysis(&self, document: &Document) -> Value {
        let (scene, bodies) = self.whole(document, &HashMap::new());
        let library = self.library();
        let season = document.season.and_then(season::season);
        let started = Instant::now();
        let known = (mass::report(document, &library, &scene, &bodies), checks::extent_in(&scene, &bodies, season.as_ref()));
        let mut findings = checks::check_with(document, &library, &scene, &bodies, season.as_ref(), &known);
        let (mass, extent) = known;
        if !scene.leaves.is_empty() {
            findings.extend(rules::check(&lock(&self.settings).rules, document, &mass, &extent));
        }
        let (wires, more) = self.wire_checks(document, &scene, &bodies, season.as_ref());
        findings.extend(more);
        findings.sort_by_key(|f| f.level);
        let ms = started.elapsed().as_secs_f64() * 1e3;
        json!({
            "mass": mass, "extent": extent,
            "findings": findings, "bom": bom::lines(document, &library, &scene, &bodies), "check_ms": ms, "wires": wires, "parts": scene.leaves.len(),
        })
    }

    fn motor_of(&self, m: &Mechanism) -> Result<Motor, String> {
        self.library().get(&m.motor).and_then(Motor::of).ok_or_else(|| format!("the motor {:?} has no complete data in the library", m.motor))
    }

    fn drive_start(&self, args: &Value) -> Answer {
        let document = self.document();
        let m = match args["mechanism"].as_str() {
            Some(id) => document.mechanisms.iter().find(|m| m.id.to_string() == id).cloned(),
            None => document.mechanisms.iter().find(|m| matches!(m.kind, MechanismKind::Drivetrain { .. })).cloned(),
        };
        let m = m.ok_or("add a drivetrain first")?;
        let MechanismKind::Drivetrain { wheel_diameter_mm, robot_mass_kg, friction, wheel_base_mm, track_width_mm, cg_height_mm } = m.kind else {
            return Err("this mechanism is not a drivetrain".into());
        };
        let (scene, bodies) = self.whole(&document, &HashMap::new());
        let zone = document.season.and_then(season::season).and_then(|s| s.bumper_zone_in).unwrap_or([2.5, 5.75]).map(|v| v * 25.4);
        let extent = checks::extent(&scene, &bodies, Some(zone));
        let drawn = mass::report(&document, &self.library(), &scene, &bodies);
        let mut size = [0, 1, 2].map(|i| (extent.high[i] - extent.low[i]) / 1000.0);
        if scene.leaves.is_empty() || size.iter().any(|v| *v < 0.05) {
            size = [(wheel_base_mm + 150.0) / 1000.0, (track_width_mm + 150.0) / 1000.0, (2.0 * cg_height_mm / 1000.0).max(0.2)];
        }
        // The size on the floor is the frame; an arm that reaches out does not touch the walls first in this model
        let span = |i: usize| extent.frame.iter().fold([f64::MAX, f64::MIN], |[a, b], p| [a.min(p[i]), b.max(p[i])]);
        let sides = if extent.frame.len() > 2 { [span(0), span(1)] } else { [0, 1].map(|i| [extent.low[i], extent.high[i]]) };
        if extent.frame.len() > 2 {
            (size[0], size[1]) = ((sides[0][1] - sides[0][0]) / 1000.0, (sides[1][1] - sides[1][0]) / 1000.0);
        }
        let middle = sides.map(|[a, b]| (a + b) / 2.0);
        // The person can use the numbers of the drawing or the ones of the mechanism
        let from_drawing = args["from_drawing"].as_bool().unwrap_or(false) && drawn.mass_kg > 1.0;
        let (mass_kg, center, inertia) = if from_drawing {
            let c = [drawn.center[0] - middle[0], drawn.center[1] - middle[1], drawn.center[2] - extent.low[2]].map(|v| v / 1000.0);
            (drawn.mass_kg, c, drawn.inertia)
        } else {
            let [x, y, z] = size.map(|v| robot_mass_kg / 12.0 * v * v);
            (robot_mass_kg, [0.0, 0.0, cg_height_mm / 1000.0], [y + z, x + z, x + y])
        };
        let field = document.season.and_then(season::season).and_then(|s| s.field_m).unwrap_or([16.5, 8.0]);
        let setup = drive::Setup {
            mass_kg, center, inertia, frame: [size[0], size[1]], height: size[2], wheel_base: wheel_base_mm / 1000.0, track_width: track_width_mm / 1000.0,
            wheel_radius: wheel_diameter_mm / 2000.0, friction, swerve: args["swerve"].as_bool().unwrap_or(true), motors: m.motors, ratio: m.ratio,
            efficiency: m.efficiency, current_limit_a: m.current_limit_a, field, blocks: vec![([2.0, 0.0], 0.3, 2.0), ([3.0, 1.2], 0.3, 2.0), ([-2.5, -1.0], 0.4, 5.0)],
        };
        let started = Drive::new(setup.clone(), self.motor_of(&m)?)?;
        let state = started.state();
        *lock(&self.drive) = Some(started);
        // Moves the drawing so that the middle of the frame on the floor is the origin
        let origin = if scene.leaves.is_empty() { [0.0; 3] } else { [middle[0], middle[1], extent.low[2]] };
        Ok(Reply::Json(json!({ "setup": setup, "state": state, "origin_mm": origin, "tip_limit_g": drive::tip_limit(&setup) })))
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
            // The window asks after each project that it did not open itself, so the answer comes only once
            "import_notes" => ok(std::mem::take(&mut *lock(&self.imported))),
            "save" => self.save(arg(args, "path")?),
            "run" => self.run(&arg(args, "command")?),
            "move" => self.move_items(args),
            "mate" => self.mate_faces(args),
            "add_screws" => self.add_screws(args),
            "fits" => self.fits(args),
            "works" => self.works(args),
            "collisions" => self.collisions(args),
            "plate_strength" => self.plate_strength(args),
            "frame_strength" => self.frame_strength(args),
            "shaft_strength" => self.shaft_strength(args),
            "targets" => self.targets(args),
            "why" => self.why(args),
            "suggest_joints" => self.suggest_joints(args),
            "place_fit" => self.place_fit(args),
            "snap_points" => self.snap_points(args),
            "mate_holes" => self.mate_holes(args),
            "lighten" => self.lighten(args),
            "pockets" => self.pockets(args),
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
            "analysis" => ok(self.analysis(&self.document())),
            "building_start" => self.building_start(),
            "building_state" => self.building_state(),
            "building_put" => self.building_put(args["exact"].as_bool().unwrap_or(false)),
            "building_drive" => self.building_drive(),
            "exercises" => self.exercises(),
            "exercise_start" => self.exercise_start(args["id"].as_str().unwrap_or_default()),
            "exercise_state" => self.exercise_state(),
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
            "wires" => self.wires(args),
            "wires_propose" => self.propose_wires(),
            "drive_start" => self.drive_start(args),
            "drive_step" => {
                let (input, seconds): (drive::Input, f64) = (arg(args, "input")?, arg(args, "seconds")?);
                let state = lock(&self.drive).as_mut().ok_or("the simulation is not running")?.step(&input, seconds);
                ok(json!(state))
            }
            "drive_stop" => {
                *lock(&self.drive) = None;
                ok(Value::Null)
            }
            "export" => self.export(args),
            "import_step" => self.import_step(&arg::<PathBuf>(args, "path")?),
            "onshape" => ok(self.onshape()),
            "onshape_key" => self.onshape_key(args),
            "onshape_open" => self.onshape_open(args),
            "onshape_import" => self.onshape_import(args),
            "onshape_export" => self.onshape_export(args),
            "onshape_stop" => ok(self.onshape_stop()),
            "import_library" => self.import_library(&arg::<PathBuf>(args, "path")?),
            "connect_parts" => self.connect_parts(args),
            "parts_state" => ok(self.parts_state()),
            "stop_parts" => ok(self.stop_parts()),
            "component_file" => self.component_file(args),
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
                ok(json!({ "settings": s, "keys": keys, "secure_store": secrets::available() }))
            }
            "set_settings" => {
                let mut new: Settings = arg(args, "settings")?;
                let mut s = lock(&self.settings);
                // The window does not know the projects that were opened after it read the settings
                new.recent = s.recent.clone();
                new.save(&self.places.data)?;
                *s = new;
                drop(s);
                self.mcp_switch();
                ok(Value::Null)
            }
            // The copy is a file, so another window or a later start can paste it
            "copy" => {
                let clip = frc_model::Clip::of(&self.document(), arg(args, "assembly")?, &arg::<Vec<Id>>(args, "ids")?).map_err(text)?;
                write_whole(&self.places.data.join("copied.json"), &serde_json::to_vec(&clip).map_err(text)?).map_err(text)?;
                ok(json!(clip.instances.len()))
            }
            "paste" => {
                let clip = std::fs::read(self.places.data.join("copied.json")).map_err(|_| "nothing was copied")?;
                let clip: frc_model::Clip = serde_json::from_slice(&clip).map_err(text)?;
                let by = if args["by"].is_null() { Transform::default() } else { arg(args, "by")? };
                self.run(&Command::Paste { assembly: arg(args, "assembly")?, clip, by })
            }
            "storage" => {
                let sizes = std::fs::read_dir(self.places.data.join("assets")).map_err(text)?.flatten().filter_map(|e| Some((e.path(), e.metadata().ok()?.len())));
                let (mut files, mut ready) = (0, 0);
                for (path, size) in sizes {
                    *if path.extension().is_some_and(|e| e == "step") { &mut files } else { &mut ready } += size;
                }
                ok(json!({ "path": self.places.data, "files": files, "ready": ready, "processes": lock(&self.settings).processes(), "version": env!("CARGO_PKG_VERSION") }))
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
            "mcp" => ok(self.mcp_state()),
            "mcp_setup" => self.mcp_setup(),
            "mcp_wait" => self.mcp_wait(args),
            "mcp_answer" => self.mcp_answer(args),
            "log" => ok(json!(lock(&self.log).iter().map(|l| json!({ "at": l.at, "level": l.level, "text": l.text })).collect::<Vec<_>>())),
            "started" => {
                // The last start, for error reports and for the test of the package. It stays on this computer.
                let start = json!({ "window": args, "core_ms": self.born.elapsed().as_millis() as u64, "version": env!("CARGO_PKG_VERSION") });
                std::fs::write(self.places.data.join("start.json"), start.to_string()).map_err(|e| e.to_string())?;
                ok(Value::Null)
            }
            "about" => ok(json!({ "version": env!("CARGO_PKG_VERSION"), "format": frc_model::FORMAT, "data": self.places.data })),
            _ => self.together(name, args),
        }
    }
}
