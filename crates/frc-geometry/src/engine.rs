//! Owner of the geometry processes. A crash or an endless calculation in OCCT ends only such a process, never the
//! application. After that the request is not repeated by itself; the next request gets a new process.

use crate::protocol::{Body, Fault, Node, Product, Request, Solid, Split, View};
use crate::step::{Merge, Root};
use frc_model::math::Vec3;
use frc_model::{FeatureKind, Transform};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::fmt;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::sync::{Arc, Condvar, Mutex};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::{Duration, Instant, SystemTime};

/// Why there is no answer from the geometry process
#[derive(Clone, Debug, PartialEq)]
pub enum Failure {
    Start(String),
    Stopped,
    TimeLimit,
    /// The process works, but the operation failed
    Operation(Fault),
    /// The answer does not agree with the request or with itself
    BadAnswer(String),
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Failure::Start(e) => write!(f, "the geometry process did not start: {e}"),
            Failure::Stopped => write!(f, "the geometry process stopped during this step"),
            Failure::TimeLimit => write!(f, "the geometry took too long"),
            Failure::Operation(fault) => write!(f, "{}", fault.message),
            Failure::BadAnswer(e) => write!(f, "the geometry process gave a wrong answer: {e}"),
        }
    }
}

/// Largest answer that is accepted, so a damaged one cannot ask for all memory
const MAX_PAYLOAD: u64 = 1 << 30;
/// Bodies that are remembered, also for undo
const CACHE: usize = 1000;
/// Bytes of them, if nobody sets another limit. A body of a maker comes from the disk again in some milliseconds.
const CACHE_BYTES: usize = 300 << 20;
/// Time for a large file of a maker
const IMPORT_LIMIT: Duration = Duration::from_secs(900);
/// Changes when the same steps give another mesh, so old files on the disk are not used
const MESH: u32 = 1;
/// Bytes of finished own parts on the disk; the ones that were not used for the longest time go first
const MADE_BYTES: u64 = 256 << 20;
/// A process that built large parts keeps some hundred MB for the next change of them
const REST: Duration = Duration::from_secs(120);

type Reply = (Value, Vec<u8>);

struct Host {
    child: Child,
    input: ChildStdin,
    answers: Receiver<Reply>,
    next: u64,
    worked: Instant,
}

impl Host {
    fn start(program: &Path, assets: &Path) -> std::io::Result<Host> {
        let mut command = Command::new(program);
        command.arg(assets).stdin(Stdio::piped()).stdout(Stdio::piped());
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000); // no console window
        let mut child = command.spawn()?;
        let mut output = BufReader::with_capacity(1 << 20, child.stdout.take().expect("stdout is a pipe"));
        let (send, answers) = channel();
        std::thread::spawn(move || {
            let mut line = String::new();
            while matches!(output.read_line(&mut line), Ok(n) if n > 0) {
                let Ok(v) = serde_json::from_str::<Value>(&line) else { break };
                let Some(bytes) = v["bytes"].as_u64().filter(|&n| n <= MAX_PAYLOAD) else { break };
                let mut payload = vec![0; bytes as usize];
                if output.read_exact(&mut payload).is_err() || send.send((v, payload)).is_err() {
                    break;
                }
                line.clear();
            }
        });
        Ok(Host { input: child.stdin.take().expect("stdin is a pipe"), child, answers, next: 0, worked: Instant::now() })
    }

    /// After any failure except `Operation` the process must be replaced
    fn ask(&mut self, request: &Request, limit: Duration) -> Result<Reply, Failure> {
        self.next += 1;
        self.worked = Instant::now();
        let _ = writeln!(self.input, "{}", json!({ "id": self.next, "request": request })); // a dead process is reported below
        match self.answers.recv_timeout(limit) {
            Ok((v, _)) if v["id"] != self.next => Err(Failure::BadAnswer("it is for another request".into())),
            Ok((v, _)) if !v["error"].is_null() => {
                Err(Failure::Operation(Fault::deserialize(&v["error"]).unwrap_or_else(|_| Fault::new(None, "unknown error"))))
            }
            Ok((mut v, bytes)) => Ok((v["ok"].take(), bytes)),
            Err(RecvTimeoutError::Timeout) => Err(Failure::TimeLimit),
            Err(RecvTimeoutError::Disconnected) => Err(Failure::Stopped),
        }
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[derive(Default)]
struct Cache {
    bodies: HashMap<String, Result<Arc<Body>, Failure>>,
    /// Oldest first
    order: VecDeque<String>,
    bytes: usize,
}

impl Cache {
    fn fit(&mut self, limit: usize) {
        while self.order.len() > CACHE || self.bytes > limit && self.order.len() > 1 {
            if let Some(old) = self.order.pop_front().and_then(|k| self.bodies.remove(&k)) {
                self.bytes -= bytes(&old);
            }
        }
    }
}

fn bytes(r: &Result<Arc<Body>, Failure>) -> usize {
    // The description of a face or an edge takes about 200 bytes
    r.as_ref().map_or(0, |b| b.mesh.len() + 200 * (b.solid.faces.len() + b.solid.edges.len()))
}

/// The steps are the file of a maker and nothing else
pub fn bought(steps: &[FeatureKind]) -> bool {
    matches!(steps, [FeatureKind::Step { place: Some(_), .. }])
}

pub struct Engine {
    program: PathBuf,
    /// Directory with imported STEP files
    assets: PathBuf,
    limit: Duration,
    /// Processes without work, and the number that may still start. Below zero that many must end after their work.
    idle: Mutex<(Vec<Host>, isize)>,
    /// The present limits: processes, and bytes of remembered bodies
    most: Mutex<usize>,
    cache_bytes: AtomicUsize,
    freed: Condvar,
    cache: Mutex<Cache>,
    shared: Mutex<HashMap<Placed, f64>>,
    /// Another geometry program can make another mesh, so its size and date are in the names of finished own parts
    program_mark: (u64, Option<SystemTime>),
    /// Written since the last look at the limit
    written: AtomicU64,
}

/// Two shapes and the place of the second one in the axes of the first one, rounded
pub type Placed = (u64, u64, [i64; 12]);
/// Known shared volumes; a pair has about 120 bytes
const MOST_SHARED: usize = 100_000;

impl Engine {
    pub fn new(program: PathBuf, assets: PathBuf, processes: usize, limit: Duration) -> Self {
        let program_mark = std::fs::metadata(&program).map_or((0, None), |m| (m.len(), m.modified().ok()));
        Engine { program_mark, written: AtomicU64::new(MADE_BYTES), program, assets, limit, idle: Mutex::new((vec![], processes.max(1) as isize)), most: Mutex::new(processes.max(1)), cache_bytes: AtomicUsize::new(CACHE_BYTES), freed: Condvar::new(), cache: Default::default(), shared: Default::default() }
    }

    /// Other limits while the application runs. A process that works ends after its answer if there are too many.
    pub fn limits(&self, processes: usize, cache_bytes: usize) {
        self.cache_bytes.store(cache_bytes, Ordering::Relaxed);
        self.cache.lock().unwrap().fit(cache_bytes);
        let mut most = self.most.lock().unwrap();
        let mut idle = self.idle.lock().unwrap();
        idle.1 += processes.max(1) as isize - *most as isize;
        *most = processes.max(1);
        while idle.1 < 0 && idle.0.pop().is_some() {
            idle.1 += 1;
        }
        self.freed.notify_all();
    }

    /// Present processes and bytes of remembered bodies
    pub fn usage(&self) -> (usize, usize) {
        let most = *self.most.lock().unwrap() as isize;
        let left = self.idle.lock().unwrap().1;
        ((most - left).max(0) as usize, self.cache.lock().unwrap().bytes)
    }

    fn ask(&self, request: &Request) -> Result<Reply, Failure> {
        let mut idle = self.idle.lock().unwrap();
        let ready = loop {
            // The process that worked last has the steps of the part that is edited now
            if let Some(host) = idle.0.pop() {
                break Some(host);
            }
            if idle.1 > 0 {
                idle.1 -= 1;
                break None;
            }
            idle = self.freed.wait(idle).unwrap();
        };
        drop(idle);
        let started = ready.map_or_else(|| Host::start(&self.program, &self.assets), Ok);
        let (host, reply) = match started {
            Err(e) => (None, Err(Failure::Start(format!("{}: {e}", self.program.display())))),
            Ok(mut host) => {
                let imports = matches!(request, Request::Build { steps, .. } | Request::Describe { steps } if bought(steps)) || matches!(request, Request::Step { .. } | Request::Split { .. });
                let reply = host.ask(request, if imports { self.limit.max(IMPORT_LIMIT) } else { self.limit });
                (matches!(reply, Ok(_) | Err(Failure::Operation(_))).then_some(host), reply)
            }
        };
        let mut idle = self.idle.lock().unwrap();
        match host {
            Some(host) if idle.1 >= 0 => idle.0.push(host),
            _ => idle.1 += 1,
        }
        self.freed.notify_one();
        reply
    }

    /// Starts a process, so the first part does not wait for it
    pub fn warm_up(&self) -> Result<(), Failure> {
        self.ask(&Request::Ready).map(|_| ())
    }

    /// Ends the processes without work for some time and starts one small one again. Gives the number of ended ones.
    pub fn rest(&self) -> usize {
        let tired: Vec<Host> = {
            let mut idle = self.idle.lock().unwrap();
            let (stay, go) = std::mem::take(&mut idle.0).into_iter().partition(|h: &Host| h.next <= 1 || h.worked.elapsed() < REST);
            idle.0 = stay;
            idle.1 += Vec::len(&go) as isize;
            go
        };
        let ended = tired.len();
        drop(tired);
        if ended > 0 && self.idle.lock().unwrap().0.is_empty() {
            let _ = self.warm_up();
        }
        ended
    }

    fn build(&self, steps: &[FeatureKind], fine: bool) -> Result<Body, Failure> {
        let (answer, mesh) = self.ask(&Request::Build { steps: steps.to_vec(), fine })?;
        let solid = Solid::deserialize(answer).map_err(|e| Failure::BadAnswer(e.to_string()))?;
        let body = Body::new(solid, mesh);
        body.check(bought(steps)).map_err(Failure::BadAnswer)?;
        Ok(body)
    }

    /// Place of the finished body of a file of a maker, beside the file. The name has everything that changes the mesh.
    fn stored(&self, steps: &[FeatureKind]) -> Option<PathBuf> {
        let [FeatureKind::Step { sha256, place: Some(place), .. }] = steps else { return None };
        let mut hash = std::hash::DefaultHasher::new();
        std::hash::Hash::hash(&(MESH, place.at.map(f64::to_bits), place.rotation.map(f64::to_bits)), &mut hash);
        Some(self.assets.join(format!("{sha256}-{:016x}.body", std::hash::Hasher::finish(&hash))))
    }

    /// Reads a stored body: the length of the description, the description, the mesh
    fn load(path: &Path) -> Option<Body> {
        let mut data = std::fs::read(path).ok()?;
        let size = u32::from_le_bytes(data.get(..4)?.try_into().ok()?) as usize;
        let solid: Solid = serde_json::from_slice(data.get(4..4 + size)?).ok()?;
        data.drain(..4 + size);
        let body = Body::new(solid, data);
        body.check(true).ok().map(|_| body)
    }

    fn store(path: &Path, body: &Body) -> std::io::Result<()> {
        let head = serde_json::to_vec(&body.solid)?;
        let part = path.with_extension(format!("part{:?}", std::thread::current().id()).replace(['(', ')'], ""));
        let mut file = std::fs::File::create(&part)?;
        file.write_all(&(head.len() as u32).to_le_bytes())?;
        file.write_all(&head)?;
        file.write_all(&body.mesh)?;
        drop(file);
        std::fs::rename(&part, path)
    }

    /// Place of a finished own part. `None` if a file that it needs is not there, because then the person must know it.
    fn made(&self, steps: &[FeatureKind], key: &str) -> Option<PathBuf> {
        let there = |s: &FeatureKind| !matches!(s, FeatureKind::Step { sha256, .. } if !self.assets.join(format!("{sha256}.step")).exists());
        if bought(steps) || !steps.iter().all(there) {
            return None;
        }
        let mut hash = std::hash::DefaultHasher::new();
        std::hash::Hash::hash(&(MESH, self.program_mark, key), &mut hash);
        Some(self.assets.join(format!("{:016x}.made", std::hash::Hasher::finish(&hash))))
    }

    /// The steps are in the file too, so two parts with the same name of the file cannot be mixed up
    fn load_made(path: &Path, key: &str) -> Option<Body> {
        let file = std::fs::File::options().read(true).write(true).open(path).ok()?;
        let mut data = vec![];
        (&file).read_to_end(&mut data).ok()?;
        let _ = file.set_modified(SystemTime::now()); // used now, so it stays
        let rest = data.strip_prefix(&(key.len() as u32).to_le_bytes())?.strip_prefix(key.as_bytes())?;
        let (size, rest) = rest.split_at_checked(4)?;
        let (head, mesh) = rest.split_at_checked(u32::from_le_bytes(size.try_into().ok()?) as usize)?;
        let body = Body::new(serde_json::from_slice(head).ok()?, mesh.to_vec());
        body.check(false).ok().map(|_| body)
    }

    fn store_made(&self, path: &Path, key: &str, body: &Body) -> std::io::Result<()> {
        let head = serde_json::to_vec(&body.solid)?;
        let data = [&(key.len() as u32).to_le_bytes(), key.as_bytes(), &(head.len() as u32).to_le_bytes(), &head, &body.mesh].concat();
        let part = path.with_extension(format!("part{:?}", std::thread::current().id()).replace(['(', ')'], ""));
        std::fs::write(&part, &data)?;
        std::fs::rename(&part, path)?;
        if self.written.fetch_add(data.len() as u64, Ordering::Relaxed) >= MADE_BYTES / 4 {
            self.written.store(0, Ordering::Relaxed);
            let mut all: Vec<(SystemTime, u64, PathBuf)> = std::fs::read_dir(&self.assets)?.flatten().map(|e| (e.path(), e.metadata()))
                .filter(|(p, _)| p.extension().is_some_and(|e| e == "made")).filter_map(|(p, m)| m.ok().and_then(|m| Some((m.modified().ok()?, m.len(), p)))).collect();
            all.sort();
            let mut size: u64 = all.iter().map(|a| a.1).sum();
            for (_, bytes, old) in all {
                if size <= MADE_BYTES {
                    break;
                }
                if std::fs::remove_file(old).is_ok() {
                    size -= bytes;
                }
            }
        }
        Ok(())
    }

    /// Deletes the finished bodies of files of makers that none of `used` has; they come again when they are necessary
    pub fn forget_others<'a>(&self, used: impl Iterator<Item = &'a FeatureKind>) -> usize {
        let used: std::collections::HashSet<PathBuf> = used.filter_map(|s| self.stored(std::slice::from_ref(s))).collect();
        let all = std::fs::read_dir(&self.assets).into_iter().flatten().flatten().map(|e| e.path());
        all.filter(|p| p.extension().is_some_and(|e| e == "body") && !used.contains(p)).filter(|p| std::fs::remove_file(p).is_ok()).count()
    }

    /// A shared volume that was calculated before, so a robot with one moved item needs only the pairs of this item again
    pub fn known_overlap(&self, pair: Placed, calculate: impl FnOnce() -> Option<f64>) -> Option<f64> {
        if let Some(v) = self.shared.lock().unwrap().get(&pair) {
            return Some(*v);
        }
        let v = calculate()?;
        let mut shared = self.shared.lock().unwrap();
        if shared.len() >= MOST_SHARED {
            shared.clear();
        }
        shared.insert(pair, v);
        Some(v)
    }

    /// True if the body of this file is finished, so it appears at once
    pub fn is_stored(&self, steps: &[FeatureKind]) -> bool {
        self.stored(steps).is_some_and(|p| p.exists())
    }

    /// Body of canonical steps. A known body comes from memory. A failed operation is remembered too, because it would
    /// fail again; a crash is not. An imported file can be missing now and there later.
    pub fn body(&self, steps: &[FeatureKind]) -> Result<Arc<Body>, Failure> {
        let key = serde_json::to_string(steps).expect("steps are plain data");
        if let Some(known) = self.cache.lock().unwrap().bodies.get(&key) {
            return known.clone();
        }
        let place = self.stored(steps);
        let made = self.made(steps, &key);
        let result = match place.as_deref().and_then(Self::load).or_else(|| Self::load_made(made.as_deref()?, &key)) {
            Some(body) => Ok(Arc::new(body)),
            None => self.build(steps, false).map(|body| {
                // Without the stored copy the next start is only slower
                let _ = place.map(|p| Self::store(&p, &body));
                let _ = made.map(|p| self.store_made(&p, &key, &body));
                Arc::new(body)
            }),
        };
        let imported = steps.iter().any(|s| matches!(s, FeatureKind::Step { .. }));
        if result.is_ok() || matches!(result, Err(Failure::Operation(_))) && !imported {
            let mut cache = self.cache.lock().unwrap();
            cache.bytes += bytes(&result);
            match cache.bodies.insert(key.clone(), result.clone()) {
                None => cache.order.push_back(key),
                Some(old) => cache.bytes -= bytes(&old),
            }
            cache.fit(self.cache_bytes.load(Ordering::Relaxed));
        }
        result
    }

    /// Body from memory only
    pub fn known(&self, steps: &[FeatureKind]) -> Option<Result<Arc<Body>, Failure>> {
        self.cache.lock().unwrap().bodies.get(&serde_json::to_string(steps).ok()?).cloned()
    }

    /// With smaller triangles, for a file
    pub fn fine_body(&self, steps: &[FeatureKind]) -> Result<Body, Failure> {
        self.build(steps, true)
    }

    /// Faces and measures without a mesh. The answer is not remembered.
    pub fn describe(&self, steps: &[FeatureKind]) -> Result<Solid, Failure> {
        let (answer, _) = self.ask(&Request::Describe { steps: steps.to_vec() })?;
        Solid::deserialize(answer).map_err(|e| Failure::BadAnswer(e.to_string()))
    }

    /// Volume that two solids share, in mm³. `transform` places `b` in the coordinates of `a`.
    pub fn overlap(&self, a: &[FeatureKind], b: &[FeatureKind], transform: Transform) -> Result<f64, Failure> {
        let (answer, _) = self.ask(&Request::Overlap { a: a.to_vec(), b: b.to_vec(), transform })?;
        answer.as_f64().filter(|v| *v >= 0.0).ok_or_else(|| Failure::BadAnswer("the shared volume is not a number".into()))
    }

    /// Edges with the hidden ones marked; see [`Request::Views`]
    pub fn views(&self, steps: &[FeatureKind], directions: &[(Vec3, Vec3)]) -> Result<Vec<View>, Failure> {
        let (answer, _) = self.ask(&Request::Views { steps: steps.to_vec(), directions: directions.to_vec() })?;
        Vec::<View>::deserialize(answer).map_err(|e| Failure::BadAnswer(e.to_string()))
    }

    /// STEP file of a robot; see [`Request::Step`] for `nodes`. Files of makers go in as they are.
    pub fn robot_file(&self, products: &[Product], nodes: &[Node]) -> Result<Vec<u8>, Failure> {
        let bad = |name: &str, e: String| Failure::BadAnswer(format!("{name}: {e}"));
        let file = |p: &Product| match &p.steps[..] {
            [FeatureKind::Step { sha256, place: Some(place), .. }] => Some((self.assets.join(format!("{sha256}.step")), *place)),
            _ => None,
        };
        // Own parts and files without products go through OCCT, some in each process
        let translate = |own: &[usize]| -> Result<Vec<Vec<u8>>, Failure> {
            let groups: Vec<&[usize]> = own.chunks(own.len().div_ceil(3).max(1)).collect();
            std::thread::scope(|s| {
                let work: Vec<_> = groups.iter().map(|g| s.spawn(|| self.step_file(&Request::Step { products: g.iter().map(|i| products[*i].clone()).collect(), nodes: vec![] }))).collect();
                work.into_iter().map(|w| w.join().unwrap_or(Err(Failure::Stopped))).collect()
            })
        };
        let mut places: Vec<(Vec<Root>, Transform)> = vec![(vec![], Transform::default()); products.len()];
        let files: Vec<_> = products.iter().map(|p| file(p).and_then(|(path, place)| Some((std::fs::read(path).ok()?, place)))).collect();
        let mut out = Merge::new(files.iter().flatten().map(|f| f.0.len() * 21 / 20).sum());
        let mut own = vec![];
        for (i, f) in files.into_iter().enumerate() {
            match f.and_then(|(data, place)| Some((out.add(&data).ok()?, place))) {
                Some(done) => places[i] = done,
                None => own.push(i),
            }
        }
        let texts = if own.is_empty() { vec![] } else { translate(&own)? };
        let mut roots = own.iter();
        for text in texts {
            for root in out.add(&text).map_err(|e| bad("OCCT", e))? {
                let i = *roots.next().ok_or_else(|| bad("OCCT", "too many products".into()))?;
                places[i].0.push(root);
            }
        }
        if roots.next().is_some() {
            return Err(bad("OCCT", "a product is missing".into()));
        }
        Ok(out.finish(&places, nodes))
    }

    /// Products of a STEP file in the assets, each part with its own file
    pub fn split(&self, sha256: &str) -> Result<(Split, Vec<Vec<u8>>), Failure> {
        let (answer, bytes) = self.ask(&Request::Split { sha256: sha256.into() })?;
        let split = Split::deserialize(answer).map_err(|e| Failure::BadAnswer(e.to_string()))?;
        let (mut files, mut rest) = (vec![], &bytes[..]);
        for p in &split.products {
            let (file, after) = rest.split_at_checked(p.size).ok_or_else(|| Failure::BadAnswer("the files are too short".into()))?;
            files.push(file.to_vec());
            rest = after;
        }
        let known = |i: usize| i < files.len();
        if !split.uses.iter().all(|u| known(u.child) && u.parent.is_none_or(known) && u.transform.checked().is_ok()) {
            return Err(Failure::BadAnswer("a product is used that is not there".into()));
        }
        Ok((split, files))
    }

    pub fn step_file(&self, request: &Request) -> Result<Vec<u8>, Failure> {
        self.ask(request).map(|(_, bytes)| bytes)
    }

    /// Sends a request without a check of the answer; for tests
    pub fn raw(&self, request: &Request) -> Result<(), Failure> {
        self.ask(request).map(|_| ())
    }
}
