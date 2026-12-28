//! Plates from the document to checked geometry, with the real geometry process.

use common::Mesh;
use common::process::{Failure, Host};
use common::protocol::{BoxRequest, Code, MAX_SIZE, MIN_SIZE, Surface};
use common::rebuild::{Engine, Geometry, Key, Rebuilder, Status};
use frc_model::{Command, Document, History, Id, Plate};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::time::{Duration, Instant};

const PROGRAM: &str = env!("CARGO_BIN_EXE_with-bridge");

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../tests/fixtures/geometry")
}

fn engine() -> Engine {
    Engine::new(PROGRAM.into(), fixtures(), Duration::from_secs(20))
}

/// A project with one plate of 100 × 60 × 5 mm
struct Project {
    document: Document,
    history: History,
    id: Id,
    rebuilder: Rebuilder,
    engine: Engine,
}

impl Project {
    fn new(engine: Engine) -> Self {
        let (mut document, mut history) = (Document::new(), History::new());
        history.apply(&mut document, Command::CreatePlate { name: "Plate".into(), plate: Plate::new(100.0, 60.0, 5.0) }).unwrap();
        Project { id: document.parts[0].id, document, history, rebuilder: Rebuilder::default(), engine }
    }

    fn resize(&mut self, w: f64, h: f64, t: f64) {
        self.history.apply(&mut self.document, Command::UpdatePlate { id: self.id, plate: Plate::new(w, h, t) }).unwrap();
    }

    fn update(&mut self) -> usize {
        self.rebuilder.update(&self.document, &mut self.engine)
    }

    fn status(&self) -> Status {
        self.rebuilder.part(self.id).unwrap().status.clone()
    }

    fn geometry(&self) -> Arc<Geometry> {
        self.rebuilder.part(self.id).unwrap().geometry.clone().unwrap()
    }

    fn revision(&self) -> u64 {
        self.rebuilder.part(self.id).unwrap().revision
    }
}

/// Independent of `BoxAnswer::check`: every number is compared with the size of the box
fn assert_box(g: &Geometry, size: [f64; 3], at: [f64; 3]) {
    let near = |a: f64, b: f64, tolerance: f64| assert!((a - b).abs() <= tolerance, "{a} is not {b} for {size:?} at {at:?}");
    let [w, h, t] = size;
    let s = &g.answer.solid;
    assert!(s.solid && s.valid);
    assert_eq!((s.vertices, s.edges, s.faces.len()), (8, 12, 6));
    near(s.volume, w * h * t, 1e-9 * w * h * t);
    let area = 2.0 * (w * h + w * t + h * t);
    near(s.area, area, 1e-9 * area);
    for i in 0..3 {
        near(s.low[i], at[i], 1e-6);
        near(s.high[i], at[i] + size[i], 1e-6);
        near(s.center[i], at[i] + size[i] / 2.0, 1e-6);
    }

    let m = Mesh::read(&g.mesh, g.answer.mesh).unwrap();
    assert_eq!((m.positions.len(), m.normals.len(), m.indices.len()), (24 * 3, 24 * 3, 12 * 3));
    assert!(m.positions.iter().chain(&m.normals).all(|v| v.is_finite()));
    assert!(m.indices.iter().all(|&i| i < 24));
    let point = |i: u32| -> [f32; 3] { m.positions.as_chunks::<3>().0[i as usize] };

    // Each vertex is a corner of the box: the picture has the same dimensions as the solid
    let corner = |v: f32, i: usize| v == at[i] as f32 || v == (at[i] + size[i]) as f32;
    assert!(m.positions.as_chunks::<3>().0.iter().all(|p| (0..3).all(|i| corner(p[i], i))));

    // The surface is closed and all triangles have the same direction: each edge occurs once in each direction
    let mut edges = HashMap::new();
    for t in m.indices.as_chunks::<3>().0 {
        for k in 0..3 {
            let key = |i: u32| point(i).map(f32::to_bits);
            *edges.entry((key(t[k]), key(t[(k + 1) % 3]))).or_insert(0) += 1;
        }
    }
    assert_eq!(edges.len(), 36);
    assert!(edges.iter().all(|((a, b), n)| *n == 1 && edges.contains_key(&(*b, *a))));

    // Each side has one face. Its triangles lie on that side, and the order of their corners gives the outward normal
    let mut first = 0;
    let mut sides = vec![];
    for face in &s.faces {
        let Surface::Plane { normal } = face.surface else { panic!("a box has only planes") };
        let axis = normal.iter().position(|n| n.abs() == 1.0).unwrap();
        let side = if normal[axis] > 0.0 { at[axis] + size[axis] } else { at[axis] } as f32;
        sides.push((axis, normal[axis] as i32));
        for t in &m.indices.as_chunks::<3>().0[first..first + face.triangles as usize] {
            let [a, b, c] = t.map(|i| point(i).map(f64::from));
            assert!(t.iter().all(|&i| point(i)[axis] == side));
            let (j, k) = ((axis + 1) % 3, (axis + 2) % 3);
            let across = (b[j] - a[j]) * (c[k] - a[k]) - (b[k] - a[k]) * (c[j] - a[j]);
            assert!(across * normal[axis] > 0.0);
            for &i in t {
                assert_eq!(m.normals.as_chunks::<3>().0[i as usize].map(f64::from), normal.map(|n| n + 0.0));
            }
        }
        first += face.triangles as usize;
    }
    sides.sort();
    assert_eq!(sides, [(0, -1), (0, 1), (1, -1), (1, 1), (2, -1), (2, 1)]);
}

#[test]
fn boxes_have_the_requested_size() {
    let mut e = engine();
    let sizes = [
        [100.0, 60.0, 5.0],
        [60.0, 100.0, 5.0],
        [5.0, 5.0, 5.0],
        [812.8, 25.4, 3.175],
        [0.1, 0.2, 0.3],
        [1.0 / 3.0, 1000.0, 1e-2],
        [MIN_SIZE, MIN_SIZE, MIN_SIZE],
        [MAX_SIZE, MAX_SIZE, MAX_SIZE],
        [MAX_SIZE, MAX_SIZE, MIN_SIZE],
        [MAX_SIZE, MIN_SIZE, MIN_SIZE],
    ];
    for size in sizes {
        assert_box(&e.build(&BoxRequest::new(size)).unwrap_or_else(|e| panic!("{size:?}: {e}")), size, [0.0; 3]);
    }
}

/// Sizes without a short binary form, where the rounding of the mesh to 32 bits shows
#[test]
fn many_sizes_pass() {
    let mut e = engine();
    let mut bad = vec![];
    for i in 1..=4000 {
        let size = [100.0 + i as f64 * 0.01, 7.0 + i as f64 / 3.0, 0.5 + i as f64 * 0.0137];
        match e.build(&BoxRequest::new(size)) {
            Ok(g) => assert_box(&g, size, [0.0; 3]),
            Err(e) => bad.push(format!("{size:?}: {e}")),
        }
    }
    assert!(bad.is_empty(), "{} sizes, for example {:?}", bad.len(), &bad[..bad.len().min(4)]);
}

#[test]
fn a_box_starts_at_its_position() {
    let mut e = engine();
    let size = [100.0, 60.0, 5.0];
    for at in [[10.0, -20.0, 30.5], [-50.0, -30.0, -2.5]] {
        assert_box(&e.build(&BoxRequest { at, ..BoxRequest::new(size) }).unwrap(), size, at);
    }
}

/// The process refuses by itself, not only the core. It stays the same process and works after each error.
#[test]
fn the_process_refuses_bad_requests_and_survives() {
    let mut host = Host::start(Path::new(PROGRAM), &fixtures()).unwrap();
    let pid = host.pid();
    let good = json!({ "v": 1, "unit": "mm", "size": [100.0, 60.0, 5.0], "at": [0.0, 0.0, 0.0] });
    let with = |key: &str, value: Value| {
        let mut r = good.clone();
        r[key] = value;
        r
    };
    let cases = [
        (with("size", json!([0.0, 60.0, 5.0])), Code::InvalidDimension),
        (with("size", json!([100.0, -60.0, 5.0])), Code::InvalidDimension),
        (with("size", json!([100.0, 60.0, 1e-9])), Code::InvalidDimension),
        (with("size", json!([1e300, 60.0, 5.0])), Code::InvalidDimension),
        (with("at", json!([0.0, 0.0, 1e300])), Code::InvalidDimension),
        (with("size", json!([f64::NAN, 60.0, 5.0])), Code::InvalidRequest), // JSON has no NaN; it becomes null
        (with("size", json!([100.0, 60.0])), Code::InvalidRequest),
        (with("size", json!(["100", 60.0, 5.0])), Code::InvalidRequest),
        (with("unit", json!("inch")), Code::InvalidRequest),
        (with("v", json!(2)), Code::InvalidRequest),
        (with("radius", json!(2)), Code::InvalidRequest),
        (json!(null), Code::InvalidRequest),
    ];
    for (request, code) in cases {
        match host.ask(json!({ "op": "build_box", "request": request })) {
            Err(Failure::Operation(f)) => assert!(f.code == code && !f.message.is_empty(), "{request}: {f:?}"),
            other => panic!("{request}: {other:?}"),
        }
        assert!(host.ask(json!({ "op": "build_box", "request": good })).is_ok());
    }
    for job in [json!({}), json!({ "op": 5 }), json!({ "op": "plate" }), json!({ "op": "none" })] {
        assert!(matches!(host.ask(job), Err(Failure::Operation(f)) if f.code == Code::InvalidRequest));
    }
    assert_eq!(host.pid(), pid);
}

/// Lines that are not requests, as raw bytes
#[test]
fn the_process_survives_lines_that_are_not_json() {
    let mut child = std::process::Command::new(PROGRAM)
        .arg("worker")
        .arg(fixtures())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    let mut output = BufReader::new(child.stdout.take().unwrap());
    let mut answer = |line: &[u8]| {
        input.write_all(line).unwrap();
        input.write_all(b"\n").unwrap();
        let mut text = String::new();
        output.read_line(&mut text).unwrap();
        let v: Value = serde_json::from_str(&text).unwrap();
        output.read_exact(&mut vec![0; v["bytes"].as_u64().unwrap() as usize]).unwrap();
        v
    };
    let overflow = br#"{"id":3,"op":"build_box","request":{"v":1,"unit":"mm","size":[1e999,1,1],"at":[0,0,0]}}"#;
    for line in [&b"hello"[..], b"", b"{", b"\xff\xfe", b"[1]", overflow] {
        assert_eq!(answer(line)["code"], "invalid_request");
        assert_eq!(answer(br#"{"id":7,"op":"echo"}"#)["id"], 7);
    }
    drop(input);
    assert!(child.wait().unwrap().success());
}

#[test]
fn a_dimension_change_replaces_the_geometry() {
    let mut p = Project::new(engine());
    assert_eq!(p.update(), 1);
    assert_eq!((p.status(), p.revision()), (Status::Current, 1));
    assert_box(&p.geometry(), [100.0, 60.0, 5.0], [0.0; 3]);

    p.resize(120.0, 60.0, 5.0);
    assert_eq!(p.update(), 1);
    assert_eq!((p.status(), p.revision()), (Status::Current, 2));
    assert_box(&p.geometry(), [120.0, 60.0, 5.0], [0.0; 3]);
}

#[test]
fn equal_dimensions_need_no_new_build() {
    let mut p = Project::new(engine());
    p.update();
    let id = p.id;
    assert_eq!(p.update(), 0);
    p.history.apply(&mut p.document, Command::Rename { id, name: "Other name".into() }).unwrap();
    assert_eq!(p.update(), 0);
    p.resize(100.0, 60.0, 5.0);
    assert_eq!(p.update(), 0);
    assert_eq!(p.revision(), 1);

    // Two more plates with one new size: one build
    for _ in 0..2 {
        let plate = Plate::new(30.0, 30.0, 3.0);
        p.history.apply(&mut p.document, Command::CreatePlate { name: "Small".into(), plate }).unwrap();
    }
    assert_eq!(p.update(), 1);
    assert!(p.document.parts.iter().all(|part| p.rebuilder.part(part.id).unwrap().status == Status::Current));
}

/// Undo and redo take the geometry from the cache, and it always agrees with the document
#[test]
fn undo_and_redo_restore_the_geometry() {
    let mut p = Project::new(engine());
    p.update();
    p.resize(120.0, 60.0, 5.0);
    p.update();
    p.resize(120.0, 80.0, 6.0);
    p.update();
    let sizes = [[100.0, 60.0, 5.0], [120.0, 60.0, 5.0], [120.0, 80.0, 6.0]];
    for _ in 0..5 {
        for i in [1, 0] {
            assert!(p.history.undo(&mut p.document));
            assert_eq!(p.update(), 0);
            assert_eq!(p.status(), Status::Current);
            assert_box(&p.geometry(), sizes[i], [0.0; 3]);
        }
        for size in &sizes[1..] {
            assert!(p.history.redo(&mut p.document));
            assert_eq!(p.update(), 0);
            assert_box(&p.geometry(), *size, [0.0; 3]);
        }
    }

    // A deleted part comes back with its geometry
    let id = p.id;
    p.history.apply(&mut p.document, Command::DeletePart { id }).unwrap();
    assert_eq!(p.update(), 0);
    p.history.undo(&mut p.document);
    assert_eq!(p.update(), 0);
    assert_box(&p.geometry(), sizes[2], [0.0; 3]);
}

/// The document accepts any size above zero, but the geometry process has limits
#[test]
fn a_refused_size_keeps_the_last_good_geometry() {
    let mut p = Project::new(engine());
    p.update();
    let good = p.geometry();
    for size in [MIN_SIZE / 2.0, MAX_SIZE * 2.0] {
        p.resize(size, 60.0, 5.0);
        let document = p.document.clone();
        p.update();
        assert!(matches!(p.status(), Status::Failed(Failure::Operation(f)) if f.code == Code::InvalidDimension));
        assert_eq!((p.geometry(), p.revision()), (good.clone(), 1));
        assert_eq!(p.document, document, "the document is not changed by a failed build");
        assert_eq!(p.update(), 0, "a failed build is not repeated by itself");

        p.history.undo(&mut p.document);
        assert_eq!(p.update(), 0);
        assert_eq!((p.status(), p.revision()), (Status::Current, 1));
    }
    p.resize(70.0, 60.0, 5.0);
    p.update();
    assert_box(&p.geometry(), [70.0, 60.0, 5.0], [0.0; 3]);
}

#[test]
fn a_dead_process_keeps_the_last_good_geometry() {
    let mut p = Project::new(engine());
    p.update();
    let (good, old) = (p.geometry(), p.engine.pid().unwrap());
    assert!(std::process::Command::new("kill").arg("-9").arg(old.to_string()).status().unwrap().success());

    p.resize(120.0, 60.0, 5.0);
    p.update();
    assert_eq!(p.status(), Status::Failed(Failure::Stopped));
    assert_eq!((p.geometry(), p.revision()), (good, 1));
    assert_eq!(p.update(), 0);

    p.rebuilder.retry(p.id);
    assert_eq!(p.update(), 1);
    assert_eq!((p.status(), p.revision()), (Status::Current, 2));
    assert_ne!(p.engine.pid().unwrap(), old);
    assert_box(&p.geometry(), [120.0, 60.0, 5.0], [0.0; 3]);
}

/// A program that takes the place of the geometry process and answers wrongly
#[cfg(unix)]
fn broken(script: &str) -> Engine {
    use std::os::unix::fs::PermissionsExt;
    let path = std::env::temp_dir().join(format!("frc-broken-{}", Id::new()));
    std::fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    Engine::new(path, fixtures(), Duration::from_millis(700))
}

#[cfg(unix)]
#[test]
fn every_kind_of_failure_is_reported_and_keeps_the_geometry() {
    let mut p = Project::new(engine());
    p.update();
    let good = p.geometry();
    let missing = Engine::new("/does/not/exist".into(), fixtures(), Duration::from_secs(1));
    type Test = fn(&Failure) -> bool;
    let cases: [(&str, Engine, Test); 8] = [
        ("no program", missing, |f| matches!(f, Failure::Start(_))),
        ("stops at once", broken("exit 1"), |f| *f == Failure::Stopped),
        ("stops at the request", broken("read line; exit 1"), |f| *f == Failure::Stopped),
        ("hangs", broken("read line; exec sleep 60"), |f| *f == Failure::TimeLimit),
        ("not JSON", broken("read line; echo hello; exec sleep 60"), |f| *f == Failure::Stopped),
        ("asks for too much memory", broken(r#"read line; echo '{"id":1,"bytes":99999999999999}'; exec sleep 60"#), |f| {
            *f == Failure::Stopped
        }),
        ("another request", broken(r#"read line; echo '{"id":9,"ok":{},"error":null,"bytes":0}'; exec sleep 60"#), |f| {
            *f == Failure::WrongAnswer
        }),
        ("empty answer", broken(r#"read line; echo '{"id":1,"ok":{},"error":null,"bytes":0}'; exec sleep 60"#), |f| {
            matches!(f, Failure::BadGeometry(_))
        }),
    ];
    for (i, (name, engine, expected)) in cases.into_iter().enumerate() {
        p.engine = engine;
        p.resize(200.0 + i as f64, 60.0, 5.0);
        let start = Instant::now();
        p.update();
        let Status::Failed(failure) = p.status() else { panic!("{name}: no failure") };
        assert!(expected(&failure), "{name}: {failure:?}");
        assert!(start.elapsed() < Duration::from_secs(5), "{name}");
        assert_eq!((p.geometry(), p.revision()), (good.clone(), 1), "{name}");
    }
}

/// An answer of the real process with one damage must not replace good geometry
#[test]
fn damaged_answers_are_refused() {
    let request = BoxRequest::new([100.0, 60.0, 5.0]);
    let g = engine().build(&request).unwrap();
    assert_eq!(g.answer.check(&request, &g.mesh), Ok(()));
    assert!(g.answer.check(&BoxRequest::new([100.0, 60.0, 6.0]), &g.mesh).is_err());

    let float = |at: usize, v: f32| {
        let mut m = g.mesh.clone();
        m[at * 4..at * 4 + 4].copy_from_slice(&v.to_le_bytes());
        m
    };
    let index = |at: usize| 24 * 6 + at;
    let mut turned = g.mesh.clone();
    turned.copy_within(index(1) * 4..index(2) * 4, index(0) * 4); // two equal corners: no surface
    let mut swapped = g.mesh.clone();
    let (a, b) = (index(1) * 4, index(2) * 4);
    (0..4).for_each(|i| swapped.swap(a + i, b + i));
    let mut missing = g.mesh.clone();
    missing[index(0) * 4..index(1) * 4].copy_from_slice(&24u32.to_le_bytes());
    let meshes = [
        ("not a number", float(0, f32::NAN)),
        ("infinite normal", float(72, f32::INFINITY)),
        ("wrong place", float(0, 50.0)),
        ("no surface", turned),
        ("wrong direction", swapped),
        ("no such vertex", missing),
        ("too short", g.mesh[..g.mesh.len() - 4].to_vec()),
        ("cut number", g.mesh[..g.mesh.len() - 1].to_vec()),
        ("empty", vec![]),
    ];
    for (name, mesh) in meshes {
        assert!(g.answer.check(&request, &mesh).is_err(), "{name}");
    }

    type Damage = fn(&mut common::protocol::BoxAnswer);
    let answers: [(&str, Damage); 8] = [
        ("version", |a| a.v = 2),
        ("not valid", |a| a.solid.valid = false),
        ("no solid", |a| a.solid.solid = false),
        ("volume", |a| a.solid.volume *= 1.001),
        ("volume is not a number", |a| a.solid.volume = f64::NAN),
        ("bounds", |a| a.solid.high[2] += 0.001),
        ("face missing", |a| a.solid.faces.truncate(5)),
        ("size of the mesh", |a| a.mesh.vertices = usize::MAX),
    ];
    for (name, damage) in answers {
        let mut answer = g.answer.clone();
        damage(&mut answer);
        assert!(answer.check(&request, &g.mesh).is_err(), "{name}");
    }
}

/// The user changes the size again while the first build runs
#[test]
fn a_late_result_does_not_replace_newer_geometry() {
    let mut p = Project::new(engine());
    let mut first = p.rebuilder.plan(&p.document);
    p.resize(120.0, 60.0, 5.0);
    let mut second = p.rebuilder.plan(&p.document);
    assert_eq!((first.len(), second.len()), (1, 1));
    assert!(p.rebuilder.plan(&p.document).is_empty(), "a running build is not planned again");
    let (first, second) = (first.remove(0), second.remove(0));
    let (a, b) = (p.engine.build(&first.request), p.engine.build(&second.request));

    p.rebuilder.finish(second, b);
    assert_box(&p.geometry(), [120.0, 60.0, 5.0], [0.0; 3]);
    p.rebuilder.finish(first, a);
    assert_eq!((p.status(), p.revision()), (Status::Current, 1));
    assert_box(&p.geometry(), [120.0, 60.0, 5.0], [0.0; 3]);

    // The late result was not wasted
    p.history.undo(&mut p.document);
    assert_eq!(p.update(), 0);
    assert_box(&p.geometry(), [100.0, 60.0, 5.0], [0.0; 3]);
}

/// Equal in one process, in another process, and between other operations
#[test]
fn equal_requests_give_equal_geometry() {
    let request = BoxRequest::new([100.0, 60.0, 5.0]);
    let mut e = engine();
    let first = e.build(&request).unwrap();
    for _ in 0..50 {
        let again = e.build(&request).unwrap();
        assert_eq!((again.key, &again.answer.solid, &again.mesh), (first.key, &first.answer.solid, &first.mesh));
    }
    let other = engine().build(&request).unwrap();
    assert_eq!((&other.answer.solid, &other.mesh), (&first.answer.solid, &first.mesh));
    assert_eq!(first.key, Key::of(&Plate::new(100.0, 60.0, 5.0)));
}

/// The robot of phase 1 has the same bytes before and after a new box in the same process
#[test]
fn a_box_does_not_change_the_robot() {
    let mut host = Host::start(Path::new(PROGRAM), &fixtures()).unwrap();
    let (before, meshes) = host.ask(json!({ "op": "model" })).unwrap();
    host.ask(json!({ "op": "build_box", "request": BoxRequest::new([100.0, 60.0, 5.0]) })).unwrap();
    let (after, again) = host.ask(json!({ "op": "model" })).unwrap();
    assert_eq!(meshes, again);
    assert_eq!((&before["parts"], &before["children"]), (&after["parts"], &after["children"]));
    let (merged, _) = host.ask(json!({ "op": "robot-mesh" })).unwrap();
    assert_eq!(merged["triangles"], 192_000);
}
