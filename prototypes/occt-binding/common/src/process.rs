//! Geometry process and its watcher. Requests are JSON lines; a mesh follows its answer as raw bytes.

use crate::checks::Report;
use crate::fixtures::{self, Assembly, load};
use crate::protocol::{BoxAnswer, BoxRequest, Code, Fault, MeshSize, Milliseconds, VERSION};
use crate::{Boolean, Kernel, Mesh, Result};
use serde::Deserialize;
use serde_json::{Value, json};
use std::fmt;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::{Duration, Instant};

pub fn worker<K: Kernel>(dir: &Path) -> bool {
    let robot: Assembly = load(&dir.join("robot.json"));
    let mut out = std::io::stdout().lock();
    for line in std::io::stdin().lock().split(b'\n') {
        let Ok(line) = line else { return false };
        let mut payload = vec![];
        let (id, result) = match serde_json::from_slice::<Value>(&line) {
            Ok(q) => (q["id"].clone(), answer::<K>(&robot, &q, &mut payload)),
            Err(e) => (Value::Null, Err(Fault::new(Code::InvalidRequest, format!("the request is not JSON: {e}")))),
        };
        if result.is_err() {
            payload.clear();
        }
        let (ok, fault) = (result.as_ref().ok(), result.as_ref().err());
        let answer = json!({ "id": id, "ok": ok, "error": fault.map(|f| &f.message), "code": fault.map(|f| f.code), "bytes": payload.len() });
        if writeln!(out, "{answer}").and_then(|_| out.write_all(&payload)).and_then(|_| out.flush()).is_err() {
            return false; // the core is gone
        }
    }
    true
}

fn answer<K: Kernel>(robot: &Assembly, q: &Value, payload: &mut Vec<u8>) -> std::result::Result<Value, Fault> {
    Ok(match q["op"].as_str().unwrap_or_default() {
        "echo" => json!(null),
        "build_box" => {
            let request = BoxRequest::deserialize(&q["request"])
                .map_err(|e| Fault::new(Code::InvalidRequest, format!("build_box: {e}")))?;
            json!(build_box::<K>(request, payload)?)
        }
        "plate" => {
            let length = q["length"].as_f64().ok_or_else(|| Fault::new(Code::InvalidRequest, "plate: no length"))?;
            json!(plate::<K>(length, 1)?)
        }
        // Long job for the kill test
        "busy" => json!(plate::<K>(100.0, usize::MAX)?),
        "crash" => std::process::abort(),
        "robot-mesh" => {
            let m = robot_mesh::<K>(robot)?;
            m.write(payload);
            json!({ "triangles": m.indices.len() / 3 })
        }
        "model" => model::<K>(robot, payload)?,
        other => return Err(Fault::new(Code::InvalidRequest, format!("unknown operation {other:?}"))),
    })
}

fn build_box<K: Kernel>(request: BoxRequest, payload: &mut Vec<u8>) -> std::result::Result<BoxAnswer, Fault> {
    request.validate()?;
    let start = Instant::now();
    let shape = K::build_box(request.size, request.at)?;
    let built = Instant::now();
    let mesh = K::mesh(&shape)?;
    let solid = K::inspect(&shape)?;
    let meshed = Instant::now();
    mesh.write(payload);
    let ms = |from: Instant, to: Instant| (to - from).as_secs_f64() * 1e3;
    Ok(BoxAnswer {
        v: VERSION,
        request,
        solid,
        mesh: MeshSize { vertices: mesh.positions.len() / 3, triangles: mesh.indices.len() / 3 },
        ms: Milliseconds { solid: ms(start, built), mesh_and_measures: ms(built, meshed), payload: ms(meshed, Instant::now()) },
    })
}

/// Plate with 20 holes and four fillets; returns the volume
fn plate<K: Kernel>(length: f64, times: usize) -> Result<f64> {
    let mut volume = 0.0;
    for _ in 0..times {
        let mut s = K::cuboid([length, 60.0, 6.0], [0.0; 3]);
        for i in 0..20 {
            let at = [length / 11.0 * (i % 10 + 1) as f64, if i < 10 { 15.0 } else { 45.0 }, 0.0];
            s = K::boolean(Boolean::Cut, &s, &K::cylinder(2.5, 6.0, at))?;
        }
        let corner = |e: &crate::Edge| {
            [0, 1].iter().all(|&i| (e.start[i] - e.end[i]).abs() < 1e-9) && (e.start[0] < 1e-9 || e.start[0] > length - 1e-9)
        };
        let mut ids: Vec<u64> = K::faces(&s).iter().flat_map(|f| &f.edges).filter(|e| corner(e)).map(|e| e.id).collect();
        ids.sort();
        ids.dedup();
        volume = K::volume(&K::fillet(&s, &ids, 5.0)?);
    }
    Ok(volume)
}

/// All 550 instances as one mesh, which is the worst case for the transfer
fn robot_mesh<K: Kernel>(doc: &Assembly) -> Result<Mesh> {
    let parts: std::collections::HashMap<String, Mesh> =
        fixtures::parts::<K>(doc)?.into_iter().map(|(n, s)| Ok((n, K::mesh(&s)?))).collect::<Result<_>>()?;
    let mut all = Mesh::default();
    for leaf in &doc.expected.leaves {
        let m = &parts[&leaf.product];
        let base = all.positions.len() as u32 / 3;
        let (s, c) = (leaf.turn.to_radians().sin() as f32, leaf.turn.to_radians().cos() as f32);
        let turn = |v: &[f32]| [c * v[0] - s * v[1], s * v[0] + c * v[1], v[2]];
        for p in m.positions.as_chunks::<3>().0 {
            let q = turn(p);
            all.positions.extend((0..3).map(|i| q[i] + leaf.at[i] as f32));
        }
        all.normals.extend(m.normals.as_chunks::<3>().0.iter().flat_map(|n| turn(n)));
        all.indices.extend(m.indices.iter().map(|i| i + base));
    }
    Ok(all)
}

/// The tree and each part once. The payload has the meshes in the order of `parts`.
fn model<K: Kernel>(doc: &Assembly, payload: &mut Vec<u8>) -> Result<Value> {
    let t = Instant::now();
    let mut parts = vec![];
    for (name, shape) in fixtures::parts::<K>(doc)? {
        let m = K::mesh(&shape)?;
        m.write(payload);
        let (vertices, triangles) = (m.positions.len() / 3, m.indices.len() / 3);
        parts.push(json!({ "name": name, "volume": K::volume(&shape), "vertices": vertices, "triangles": triangles }));
    }
    let children: std::collections::BTreeMap<_, _> =
        doc.products.iter().filter(|(_, p)| p.shape.is_none()).map(|(n, p)| (n, &p.children)).collect();
    let ms = t.elapsed().as_secs_f64() * 1e3;
    Ok(json!({ "root": doc.root, "parts": parts, "children": children, "ms": ms }))
}

/// Why there is no answer from the geometry process
#[derive(Clone, Debug, PartialEq)]
pub enum Failure {
    /// The program did not start
    Start(String),
    Stopped,
    TimeLimit,
    /// The answer belongs to another request
    WrongAnswer,
    /// The process works, but it refused the request or the operation failed
    Operation(Fault),
    /// The answer does not agree with the request
    BadGeometry(String),
}

impl Failure {
    /// True if the process can take the next request
    pub fn process_is_usable(&self) -> bool {
        matches!(self, Failure::Operation(_) | Failure::BadGeometry(_))
    }
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Failure::Start(e) => write!(f, "process did not start: {e}"),
            Failure::Stopped => write!(f, "process stopped"),
            Failure::TimeLimit => write!(f, "time limit"),
            Failure::WrongAnswer => write!(f, "wrong answer"),
            Failure::Operation(fault) => write!(f, "{}", fault.message),
            Failure::BadGeometry(e) => write!(f, "wrong geometry: {e}"),
        }
    }
}

/// Largest mesh that is accepted, so a damaged answer cannot ask for all memory
const MAX_PAYLOAD: u64 = 1 << 30;

pub struct Host {
    program: PathBuf,
    dir: PathBuf,
    child: Child,
    input: ChildStdin,
    answers: Receiver<(Value, Vec<u8>)>,
    next: u64,
}

impl Host {
    pub fn start(program: &Path, dir: &Path) -> std::io::Result<Host> {
        let mut child = Command::new(program).arg("worker").arg(dir).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn()?;
        let mut output = BufReader::with_capacity(1 << 20, child.stdout.take().unwrap());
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
        Ok(Host { program: program.into(), dir: dir.into(), input: child.stdin.take().unwrap(), child, answers, next: 0 })
    }

    fn send(&mut self, mut q: Value) -> u64 {
        self.next += 1;
        q["id"] = json!(self.next);
        let _ = writeln!(self.input, "{q}"); // a dead process is reported by `wait`
        self.next
    }

    fn wait(&mut self, id: u64, limit: Duration) -> std::result::Result<(Value, Vec<u8>), Failure> {
        match self.answers.recv_timeout(limit) {
            Ok((v, _)) if v["id"] != id => Err(Failure::WrongAnswer),
            Ok((v, _)) if !v["error"].is_null() => Err(Failure::Operation(Fault {
                code: Code::deserialize(&v["code"]).unwrap_or(Code::Kernel),
                message: v["error"].as_str().unwrap_or("operation failed").to_owned(),
            })),
            Ok((v, p)) => Ok((v["ok"].clone(), p)),
            Err(RecvTimeoutError::Timeout) => Err(Failure::TimeLimit),
            Err(RecvTimeoutError::Disconnected) => Err(Failure::Stopped),
        }
    }

    pub fn ask(&mut self, q: Value) -> std::result::Result<(Value, Vec<u8>), Failure> {
        self.ask_within(q, Duration::from_secs(60))
    }

    /// After a time limit the process may still work on the request, so the caller must start a new one
    pub fn ask_within(&mut self, q: Value, limit: Duration) -> std::result::Result<(Value, Vec<u8>), Failure> {
        let id = self.send(q);
        self.wait(id, limit)
    }

    pub fn restart(&mut self) -> std::io::Result<()> {
        *self = Host::start(&self.program, &self.dir)?; // the old process is stopped by `drop`
        Ok(())
    }

    pub fn pid(&self) -> u32 {
        self.child.id()
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub fn checks(r: &mut Report, dir: &Path) {
    // The host owns the only copy of the project: one dimension
    let project = json!({ "op": "plate", "length": 140.0 });
    let t = Instant::now();
    let mut h = Host::start(&std::env::current_exe().unwrap(), dir).unwrap();
    let first = h.ask(project.clone());
    r.add("process/start-and-first-job", t, first.clone().map(|v| json!({ "volume": v.0 })).map_err(|e| e.to_string()));
    let Ok(first) = first else { return };

    let t = Instant::now();
    let n = 1000;
    let ok = (0..n).all(|_| h.ask(json!({ "op": "echo" })).is_ok());
    let each = t.elapsed().as_secs_f64() * 1e6 / n as f64;
    r.add("process/message-1000", t, if ok { Ok(json!({ "microseconds_each": each.round() })) } else { Err("no answer".into()) });

    let t = Instant::now();
    let changed = h.ask(json!({ "op": "plate", "length": 150.0 }));
    r.add("process/dimension-change", t, changed.map(|v| json!({ "volume": v.0 })).map_err(|e| e.to_string()));

    let t = Instant::now();
    let mesh = h.ask(json!({ "op": "robot-mesh" }));
    r.add("process/robot-mesh", t, mesh.map(|(v, p)| json!({ "answer": v, "bytes": p.len() })).map_err(|e| e.to_string()));

    type Break = fn(&mut Host) -> std::result::Result<(Value, Vec<u8>), Failure>;
    let ways: [(&str, &str, Break); 3] = [
        ("process/killed-during-job", "process stopped", |h| {
            let id = h.send(json!({ "op": "busy" }));
            std::thread::sleep(Duration::from_millis(200));
            let _ = h.child.kill();
            h.wait(id, Duration::from_secs(5))
        }),
        ("process/crash-in-kernel", "process stopped", |h| h.ask(json!({ "op": "crash" }))),
        ("process/time-limit", "time limit", |h| {
            let id = h.send(json!({ "op": "busy" }));
            h.wait(id, Duration::from_millis(500))
        }),
    ];
    for (id, want, run) in ways {
        let seen = run(&mut h).map_or_else(|e| e.to_string(), |_| "answered".into());
        let t = Instant::now();
        h.restart().unwrap();
        let again = h.ask(project.clone());
        let same = matches!(&again, Ok(v) if v.0 == first.0);
        let detail = json!({ "reported": seen, "same_result_after_restart": same });
        r.add(id, t, if seen == want && same { Ok(detail) } else { Err(detail.to_string()) });
    }
}
