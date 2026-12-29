//! Owner of the geometry processes. A crash or an endless calculation in OCCT ends only such a process, never the
//! application. After that the request is not repeated by itself; the next request gets a new process.

use crate::protocol::{Body, Fault, Request, Solid, View};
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
use std::time::Duration;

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

type Reply = (Value, Vec<u8>);

struct Host {
    child: Child,
    input: ChildStdin,
    answers: Receiver<Reply>,
    next: u64,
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
        Ok(Host { input: child.stdin.take().expect("stdin is a pipe"), child, answers, next: 0 })
    }

    /// After any failure except `Operation` the process must be replaced
    fn ask(&mut self, request: &Request, limit: Duration) -> Result<Reply, Failure> {
        self.next += 1;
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
}

pub struct Engine {
    program: PathBuf,
    /// Directory with imported STEP files
    assets: PathBuf,
    limit: Duration,
    /// Processes without work, and the number that may still start
    idle: Mutex<(Vec<Host>, usize)>,
    freed: Condvar,
    cache: Mutex<Cache>,
}

impl Engine {
    pub fn new(program: PathBuf, assets: PathBuf, processes: usize, limit: Duration) -> Self {
        Engine { program, assets, limit, idle: Mutex::new((vec![], processes.max(1))), freed: Condvar::new(), cache: Default::default() }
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
                let reply = host.ask(request, self.limit);
                (matches!(reply, Ok(_) | Err(Failure::Operation(_))).then_some(host), reply)
            }
        };
        let mut idle = self.idle.lock().unwrap();
        match host {
            Some(host) => idle.0.push(host),
            None => idle.1 += 1,
        }
        self.freed.notify_one();
        reply
    }

    /// Starts a process, so the first part does not wait for it
    pub fn warm_up(&self) -> Result<(), Failure> {
        self.ask(&Request::Ready).map(|_| ())
    }

    fn build(&self, steps: &[FeatureKind], fine: bool) -> Result<Body, Failure> {
        let (answer, mesh) = self.ask(&Request::Build { steps: steps.to_vec(), fine })?;
        let solid = Solid::deserialize(answer).map_err(|e| Failure::BadAnswer(e.to_string()))?;
        let body = Body { solid, mesh };
        body.check().map_err(Failure::BadAnswer)?;
        Ok(body)
    }

    /// Body of canonical steps. A known body comes from memory. A failed operation is remembered too, because it would
    /// fail again; a crash is not. An imported file can be missing now and there later.
    pub fn body(&self, steps: &[FeatureKind]) -> Result<Arc<Body>, Failure> {
        let key = serde_json::to_string(steps).expect("steps are plain data");
        if let Some(known) = self.cache.lock().unwrap().bodies.get(&key) {
            return known.clone();
        }
        let result = self.build(steps, false).map(Arc::new);
        let imported = steps.iter().any(|s| matches!(s, FeatureKind::Step { .. }));
        if result.is_ok() || matches!(result, Err(Failure::Operation(_))) && !imported {
            let mut cache = self.cache.lock().unwrap();
            if cache.bodies.insert(key.clone(), result.clone()).is_none() {
                cache.order.push_back(key);
            }
            while cache.order.len() > CACHE {
                if let Some(old) = cache.order.pop_front() {
                    cache.bodies.remove(&old);
                }
            }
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

    pub fn step_file(&self, request: &Request) -> Result<Vec<u8>, Failure> {
        self.ask(request).map(|(_, bytes)| bytes)
    }

    /// Sends a request without a check of the answer; for tests
    pub fn raw(&self, request: &Request) -> Result<(), Failure> {
        self.ask(request).map(|_| ())
    }
}
