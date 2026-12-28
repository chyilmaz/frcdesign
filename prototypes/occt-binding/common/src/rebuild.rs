//! Keeps the geometry of the parts equal to the document. The document is the only source; all data here can be rebuilt.
//!
//! [`Rebuilder`] decides and remembers, [`Engine`] talks to the geometry process. [`Rebuilder::plan`] and
//! [`Rebuilder::finish`] are fast and run beside the document; [`Engine::build`] can wait and belongs on another thread
//! than the window. A failed build changes only the status: the last good geometry stays.

use crate::process::{Failure, Host};
use crate::protocol::{BoxAnswer, BoxRequest};
use frc_model::{Document, Id, Plate};
use serde::Deserialize;
use serde_json::json;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

/// Everything that decides the shape of a plate, and nothing else: a new name gives the same key. The key holds the exact
/// bits of the dimensions, so it is equal on every run and two different shapes cannot share it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Key([u64; 3]);

impl Key {
    pub fn of(plate: &Plate) -> Self {
        Key([plate.width_mm, plate.height_mm, plate.thickness_mm].map(f64::to_bits))
    }

    fn request(self) -> BoxRequest {
        BoxRequest::new(self.0.map(f64::from_bits))
    }
}

/// Checked geometry of one key
#[derive(Debug, PartialEq)]
pub struct Geometry {
    pub key: Key,
    pub answer: BoxAnswer,
    /// Mesh bytes as the geometry process sent them, ready for the viewport
    pub mesh: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    /// A build is planned or runs
    Pending,
    /// The geometry agrees with the document
    Current,
    /// The build for the dimensions in the document failed. It is not repeated by itself; see [`Rebuilder::retry`].
    Failed(Failure),
}

#[derive(Clone, Debug)]
pub struct PartGeometry {
    /// Key of the dimensions in the document
    pub wanted: Key,
    pub status: Status,
    /// Last good geometry. It is older than the document while the status is not `Current`.
    pub geometry: Option<Arc<Geometry>>,
    /// Grows by one each time `geometry` is replaced
    pub revision: u64,
}

impl PartGeometry {
    fn show(&mut self, geometry: &Arc<Geometry>) {
        self.status = Status::Current;
        if self.geometry.as_ref().is_none_or(|g| g.key != geometry.key) {
            self.geometry = Some(geometry.clone());
            self.revision += 1;
        }
    }
}

/// One build. Each job must be given back to [`Rebuilder::finish`], also after a failure.
#[derive(Debug)]
pub struct Job {
    key: Key,
    pub request: BoxRequest,
}

/// Results that no part shows are kept for undo and redo, up to this number
const CACHE: usize = 256;

#[derive(Default)]
pub struct Rebuilder {
    /// Also parts that were deleted, so an undo finds their last good geometry again
    parts: HashMap<Id, PartGeometry>,
    /// Newest last
    cache: VecDeque<Arc<Geometry>>,
    running: HashSet<Key>,
}

impl Rebuilder {
    /// Compares the document with the known geometry and returns the builds that are missing. Two parts with equal
    /// dimensions need one build.
    pub fn plan(&mut self, document: &Document) -> Vec<Job> {
        let mut jobs = vec![];
        for part in &document.parts {
            let key = Key::of(&part.plate);
            let state = self.parts.entry(part.id).or_insert(PartGeometry {
                wanted: key,
                status: Status::Pending,
                geometry: None,
                revision: 0,
            });
            if state.wanted == key && state.status != Status::Pending {
                continue;
            }
            state.wanted = key;
            let known = state.geometry.iter().chain(&self.cache).find(|g| g.key == key).cloned();
            if let Some(geometry) = known {
                state.show(&geometry);
                continue;
            }
            state.status = Status::Pending;
            if self.running.insert(key) {
                jobs.push(Job { key, request: key.request() });
            }
        }
        jobs
    }

    /// Takes the result of a job. Only parts that still want this geometry change; a late result is only remembered.
    pub fn finish(&mut self, job: Job, result: Result<Geometry, Failure>) {
        self.running.remove(&job.key);
        let result = result.map(Arc::new);
        for state in self.parts.values_mut().filter(|s| s.wanted == job.key && s.status == Status::Pending) {
            match &result {
                Ok(geometry) => state.show(geometry),
                Err(e) => state.status = Status::Failed(e.clone()),
            }
        }
        if let Ok(geometry) = result {
            self.cache.push_back(geometry);
            if self.cache.len() > CACHE {
                self.cache.pop_front();
            }
        }
    }

    /// Plans, builds and finishes everything on this thread. Returns the number of builds.
    pub fn update(&mut self, document: &Document, engine: &mut Engine) -> usize {
        let jobs = self.plan(document);
        let count = jobs.len();
        for job in jobs {
            let result = engine.build(&job.request);
            self.finish(job, result);
        }
        count
    }

    /// Lets the next [`plan`](Rebuilder::plan) build a failed part again
    pub fn retry(&mut self, id: Id) {
        if let Some(state) = self.parts.get_mut(&id).filter(|s| matches!(s.status, Status::Failed(_))) {
            state.status = Status::Pending;
        }
    }

    pub fn part(&self, id: Id) -> Option<&PartGeometry> {
        self.parts.get(&id)
    }
}

/// Owner of the geometry process
pub struct Engine {
    program: PathBuf,
    fixtures: PathBuf,
    limit: Duration,
    host: Option<Host>,
}

impl Engine {
    pub fn new(program: PathBuf, fixtures: PathBuf, limit: Duration) -> Self {
        Engine { program, fixtures, limit, host: None }
    }

    /// Builds and checks one box. The process is started when it is needed. After a stop or a time limit the request is
    /// **not** repeated (D-04); the next request gets a new process.
    pub fn build(&mut self, request: &BoxRequest) -> Result<Geometry, Failure> {
        request.validate().map_err(Failure::Operation)?;
        let host = match &mut self.host {
            Some(host) => host,
            none => {
                let started = Host::start(&self.program, &self.fixtures);
                none.insert(started.map_err(|e| Failure::Start(format!("{}: {e}", self.program.display())))?)
            }
        };
        let reply = host.ask_within(json!({ "op": "build_box", "request": request }), self.limit);
        if reply.as_ref().is_err_and(|e| !e.process_is_usable()) {
            self.host = None;
        }
        let (answer, mesh) = reply?;
        let answer = BoxAnswer::deserialize(answer).map_err(|e| Failure::BadGeometry(e.to_string()))?;
        answer.check(request, &mesh).map_err(Failure::BadGeometry)?;
        Ok(Geometry { key: Key(request.size.map(f64::to_bits)), answer, mesh })
    }

    pub fn pid(&self) -> Option<u32> {
        self.host.as_ref().map(Host::pid)
    }
}
