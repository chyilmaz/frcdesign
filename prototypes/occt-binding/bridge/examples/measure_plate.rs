//! Measures the way from a plate to checked geometry and prints JSON: measure_plate <with-bridge> <fixtures>
//! Memory and processor time come from `footprint` and `ps` of macOS.

use common::process::Host;
use common::protocol::{BoxAnswer, BoxRequest};
use common::rebuild::{Engine, Rebuilder, Status};
use frc_model::{Command, Document, History, Plate};
use serde::Deserialize;
use serde_json::{Value, json};
use std::hint::black_box;
use std::path::PathBuf;
use std::time::{Duration, Instant};

const LIMIT: Duration = Duration::from_secs(20);

fn ms(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1e3
}

fn numbers(mut v: Vec<f64>) -> Value {
    v.sort_by(f64::total_cmp);
    let at = |q: f64| (v[((v.len() - 1) as f64 * q).round() as usize] * 1e4).round() / 1e4;
    json!({ "n": v.len(), "median": at(0.5), "p95": at(0.95), "max": at(1.0) })
}

fn text(program: &str, arguments: &[&str]) -> String {
    let out = std::process::Command::new(program).args(arguments).output();
    out.map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default()
}

/// Physical footprint now and its highest value, in MB
fn memory(pid: u32) -> Value {
    let out = text("footprint", &["-p", &pid.to_string(), "-f", "bytes"]);
    let find = |name: &str| {
        let rest = &out[out.find(name)? + name.len()..];
        rest.split_whitespace().next()?.parse::<f64>().ok().map(|b| (b / 1e4).round() / 100.0)
    };
    json!({ "now": find("Footprint: "), "peak": find("phys_footprint_peak: ") })
}

/// Processor time in seconds, as `ps` gives it: minutes:seconds
fn cpu(pid: u32) -> Option<f64> {
    let out = text("ps", &["-o", "cputime=", "-p", &pid.to_string()]);
    out.trim().split(':').try_fold(0.0, |sum, part| Some(sum * 60.0 + part.parse::<f64>().ok()?))
}

fn main() {
    let mut paths = std::env::args().skip(1).map(PathBuf::from);
    let (program, fixtures) = (paths.next().expect("program"), paths.next().expect("fixtures"));
    let request = BoxRequest::new([100.0, 60.0, 5.0]);

    // New process each time. The first run also loads files that are not yet in the disk cache.
    let (mut start, mut first, mut first_solid, mut first_mesh) = (vec![], vec![], vec![], vec![]);
    for _ in 0..20 {
        let t = Instant::now();
        let mut host = Host::start(&program, &fixtures).unwrap();
        host.ask(json!({ "op": "echo" })).unwrap();
        start.push(ms(t));
        let t = Instant::now();
        let (answer, _) = host.ask(json!({ "op": "build_box", "request": request })).unwrap();
        first.push(ms(t));
        let answer = BoxAnswer::deserialize(answer).unwrap();
        first_solid.push(answer.ms.solid);
        first_mesh.push(answer.ms.mesh_and_measures);
    }
    let start_first = start[0];

    // One process, equal request: the parts of one round trip
    let mut host = Host::start(&program, &fixtures).unwrap();
    let mut echo = vec![];
    for _ in 0..2000 {
        let t = Instant::now();
        host.ask(json!({ "op": "echo" })).unwrap();
        echo.push(ms(t));
    }
    let names = ["round_trip", "solid", "mesh_and_measures", "payload", "outside_operation", "write_json", "read_json", "check"];
    let mut columns: Vec<Vec<f64>> = vec![vec![]; names.len()];
    let (mut json_bytes, mut mesh_bytes) = (0, 0);
    for _ in 0..2000 {
        let t = Instant::now();
        let (value, mesh) = host.ask(json!({ "op": "build_box", "request": request })).unwrap();
        let total = ms(t);
        let t = Instant::now();
        let answer = BoxAnswer::deserialize(&value).unwrap();
        let read = ms(t);
        let t = Instant::now();
        let line = black_box(serde_json::to_string(&answer).unwrap());
        let write = ms(t);
        let t = Instant::now();
        answer.check(&request, &mesh).unwrap();
        let check = ms(t);
        let inside = answer.ms;
        let outside = total - inside.solid - inside.mesh_and_measures - inside.payload;
        let row = [total, inside.solid, inside.mesh_and_measures, inside.payload, outside, write, read, check];
        columns.iter_mut().zip(row).for_each(|(c, v)| c.push(v));
        (json_bytes, mesh_bytes) = (line.len(), mesh.len());
    }
    drop(host);
    let parts: serde_json::Map<String, Value> =
        names.iter().map(|n| n.to_string()).zip(columns.into_iter().map(numbers)).collect();

    // From the document: each change has a new size, so nothing comes from the cache
    let mut engine = Engine::new(program, fixtures, LIMIT);
    let (mut document, mut history, mut rebuilder) = (Document::new(), History::new(), Rebuilder::default());
    history.apply(&mut document, Command::CreatePlate { name: "Plate".into(), plate: Plate::new(100.0, 60.0, 5.0) }).unwrap();
    rebuilder.update(&document, &mut engine);
    let (pid, id) = (engine.pid().unwrap(), document.parts[0].id);
    let count = 20_000;
    let (mut change, mut samples) =
        (vec![], vec![json!({ "rebuilds": 1, "geometry": memory(pid), "core": memory(std::process::id()) })]);
    let (cpu_before, all) = (cpu(pid), Instant::now());
    let mut sampling = 0.0;
    for i in 1..=count {
        let t = Instant::now();
        let plate = Plate::new(100.0 + i as f64 * 0.01, 60.0, 5.0);
        history.apply(&mut document, Command::UpdatePlate { id, plate }).unwrap();
        assert_eq!(rebuilder.update(&document, &mut engine), 1);
        change.push(ms(t));
        assert_eq!(rebuilder.part(id).unwrap().status, Status::Current);
        if i % (count / 5) == 0 {
            let t = Instant::now();
            samples.push(json!({ "rebuilds": i, "geometry": memory(pid), "core": memory(std::process::id()) }));
            sampling += ms(t) / 1e3;
        }
    }
    let wall = all.elapsed().as_secs_f64() - sampling;
    let used = cpu(pid).zip(cpu_before).map(|(b, a)| b - a);
    let mut cached = vec![];
    for _ in 0..200 {
        let t = Instant::now();
        assert!(history.undo(&mut document));
        assert_eq!(rebuilder.update(&document, &mut engine), 0);
        cached.push(ms(t));
    }
    assert_eq!(rebuilder.part(id).unwrap().revision, count as u64 + 1 + 200);

    let report = json!({
        "system": format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH),
        "macos": text("sw_vers", &["-productVersion"]).trim(),
        "unit": "ms",
        "new_process": {
            "start_to_first_answer": numbers(start), "very_first_start": start_first,
            "first_box_round_trip": numbers(first), "first_box_solid": numbers(first_solid), "first_box_mesh": numbers(first_mesh),
        },
        "empty_message_round_trip": numbers(echo),
        "repeated_box": parts,
        "answer_bytes": { "json": json_bytes, "mesh": mesh_bytes },
        "document_change_to_checked_geometry": numbers(change),
        "undo_from_cache": numbers(cached),
        "geometry_process": { "seconds": wall, "processor_seconds": used, "memory_mb": samples },
    });
    println!("{}", serde_json::to_string_pretty(&report).unwrap());
}
