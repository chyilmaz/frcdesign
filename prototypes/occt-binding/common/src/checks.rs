use crate::fixtures::{self, Assembly, Case, Feature, Primitive, References, Solid, load};
use crate::{Boolean, Kernel, Leaf, Result, Vec3, process};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;
use std::time::Instant;

pub struct Report {
    rows: Vec<Value>,
    failed: usize,
}

impl Report {
    /// `Ok` = pass, `Err` = fail
    pub fn add(&mut self, id: impl Into<String>, start: Instant, result: Result<Value>) {
        let ms = (start.elapsed().as_secs_f64() * 1e4).round() / 10.0;
        let (word, detail) = match result {
            Ok(v) => ("pass", v),
            Err(e) => ("fail", json!(e)),
        };
        self.row(id.into(), word, detail, ms);
    }

    fn row(&mut self, id: String, word: &str, detail: Value, ms: f64) {
        self.failed += (word != "pass") as usize;
        println!("{word:<12} {id:<34} {ms:>8} ms  {detail}");
        self.rows.push(json!({ "id": id, "result": word, "ms": ms, "detail": detail }));
    }
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-6 * b.abs().max(1.0)
}

fn near3(a: Vec3, b: Vec3) -> bool {
    a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-5)
}

pub fn all<K: Kernel>(dir: &Path, out: &Path) -> bool {
    std::fs::create_dir_all(out).unwrap();
    let mut r = Report { rows: vec![], failed: 0 };

    for s in load::<Vec<Solid>>(&dir.join("solids.json")) {
        let t = Instant::now();
        let result = solid::<K>(&s);
        r.add(format!("solid/{}", s.id), t, result);
    }

    let refs: References = load(&dir.join("references.json"));
    for v in &refs.variants {
        let t = Instant::now();
        let result = reference::<K>(&refs, v);
        r.add(format!("reference/{}", v.id), t, result);
    }

    for case in load::<Vec<Case>>(&dir.join("features.json")) {
        for v in &case.variants {
            let t = Instant::now();
            r.add(format!("{}/{}", case.id, v.id), t, features::<K>(&case, v));
        }
    }

    let small: Assembly = load(&dir.join("assembly.json"));
    let foreign = std::fs::read(dir.join("assembly.step")).unwrap();
    import::<K>(&mut r, "step/import-foreign", &small, &foreign);
    for (name, doc) in [("assembly", &small), ("robot", &load(&dir.join("robot.json")))] {
        let t = Instant::now();
        let parts = fixtures::parts::<K>(doc).unwrap();
        r.add(format!("step/build-parts-{name}"), t, Ok(json!({ "parts": parts.len() })));
        let t = Instant::now();
        let data = K::write_step(doc, &parts);
        r.add(format!("step/export-{name}"), t, data.as_ref().map(|d| json!({ "bytes": d.len() })).map_err(|e| e.clone()));
        let Ok(data) = data else { continue };
        std::fs::write(out.join(format!("{name}-{}.step", K::NAME)), &data).unwrap();
        import::<K>(&mut r, &format!("step/round-trip-{name}"), doc, &data);
        let t = Instant::now();
        let same = K::write_step(doc, &parts).and_then(|again| {
            let (a, b) = (lines(&data), lines(&again));
            let diff = a.iter().zip(&b).filter(|(a, b)| a != b).count() + a.len().abs_diff(b.len());
            if diff == 0 { Ok(json!("equal except the time in the header")) } else { Err(format!("{diff} lines differ")) }
        });
        r.add(format!("step/second-export-{name}"), t, same);
    }

    process::checks(&mut r, dir);

    println!("{}: {} checks, {} not passed", K::NAME, r.rows.len(), r.failed);
    let report =
        json!({ "binding": K::NAME, "system": format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH), "checks": r.rows });
    std::fs::write(out.join(format!("{}.json", K::NAME)), serde_json::to_string_pretty(&report).unwrap() + "\n").unwrap();
    r.failed == 0
}

/// STEP lines without FILE_NAME, which contains the time of the export
fn lines(data: &[u8]) -> Vec<String> {
    let text = String::from_utf8_lossy(data).into_owned();
    match (text.find("FILE_NAME("), text.find("FILE_SCHEMA")) {
        (Some(a), Some(b)) => (text[..a].to_owned() + &text[b..]).lines().map(str::to_owned).collect(),
        _ => text.lines().map(str::to_owned).collect(),
    }
}

fn solid<K: Kernel>(s: &Solid) -> Result<Value> {
    let shape = match fixtures::build::<K>(&s.build) {
        Err(e) if s.error => return Ok(json!({ "reported": e })),
        other => other?,
    };
    if s.error {
        return Err(format!("no error was reported, volume {}", K::volume(&shape)));
    }
    let faces = K::faces(&shape);
    let edges: BTreeSet<u64> = faces.iter().flat_map(|f| f.edges.iter().map(|e| e.id)).collect();
    let volume = K::volume(&shape);
    if faces.len() != s.faces || edges.len() != s.edges || !near(volume, s.volume) {
        return Err(format!(
            "got {} faces, {} edges, volume {volume}; expected {}, {}, {}",
            faces.len(),
            edges.len(),
            s.faces,
            s.edges,
            s.volume
        ));
    }
    let mesh = K::mesh(&shape)?;
    if mesh.indices.is_empty() {
        return Err("empty mesh".into());
    }
    Ok(json!({ "volume_error": (volume - s.volume).abs() / s.volume, "triangles": mesh.indices.len() / 3 }))
}

/// Face names that follow the history of each operation. A merged face has the names of all its sources.
type Names = HashMap<u64, BTreeSet<String>>;

fn name_faces<K: Kernel>(shape: &K::Shape, feature: &str, primitive: &Primitive) -> Names {
    let none = f64::NAN;
    let (low, high) = match *primitive {
        Primitive::Box { size, at } => (at, [at[0] + size[0], at[1] + size[1], at[2] + size[2]]),
        Primitive::Cylinder { h, at, .. } => ([none, none, at[2]], [none, none, at[2] + h]),
    };
    let near = |a: f64, b: f64| (a - b).abs() < 1e-7;
    K::faces(shape)
        .into_iter()
        .map(|f| {
            let axis = (0..3).find_map(|i| {
                let letter = ["x", "y", "z"][i];
                if near(f.center[i], low[i]) {
                    Some(format!("{letter}0"))
                } else {
                    near(f.center[i], high[i]).then(|| format!("{letter}1"))
                }
            });
            (f.id, [format!("{feature}.{}", axis.unwrap_or("side".into()))].into())
        })
        .collect()
}

fn follow<K: Kernel>(shape: &K::Shape, before: &Names) -> Names {
    let history = K::history(shape);
    let mut names = Names::new();
    for [new, old] in &history {
        if let Some(n) = before.get(old) {
            names.entry(*new).or_default().extend(n.iter().cloned());
        }
    }
    for f in K::faces(shape) {
        if let (false, Some(n)) = (names.contains_key(&f.id), before.get(&f.id)) {
            names.insert(f.id, n.clone());
        }
    }
    names
}

fn find<K: Kernel>(shape: &K::Shape, names: &Names, pair: &[String; 2]) -> Vec<(u64, Vec3)> {
    // Edge, face and centre
    let mut on_face: [Vec<(u64, u64, Vec3)>; 2] = Default::default();
    for f in K::faces(shape) {
        for i in 0..2 {
            if names.get(&f.id).is_some_and(|n| n.contains(&pair[i])) {
                on_face[i].extend(f.edges.iter().map(|e| (e.id, f.id, e.center)));
            }
        }
    }
    // Two different faces: after a merge, one face can have both names, and then the edge between them is gone
    let meets = |a: &&(u64, u64, Vec3)| on_face[1].iter().any(|b| a.0 == b.0 && a.1 != b.1);
    let mut both: Vec<_> = on_face[0].iter().filter(meets).map(|&(id, _, c)| (id, c)).collect();
    both.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap());
    both
}

/// Changes the body with one tool and updates the names
fn combine<K: Kernel>(shape: &mut K::Shape, names: &mut Names, op: Boolean, name: &str, tool: &Primitive) -> Result<()> {
    let solid = fixtures::primitive::<K>(tool);
    names.extend(name_faces::<K>(&solid, name, tool));
    let next = K::boolean(op, shape, &solid)?;
    *names = follow::<K>(&next, names);
    *shape = next;
    Ok(())
}

/// Finds all references and compares them with the expected states
fn states<K: Kernel>(
    shape: &K::Shape,
    names: &Names,
    pairs: &BTreeMap<String, [String; 2]>,
    expected: &BTreeMap<String, fixtures::Expected>,
) -> Result<Value> {
    let mut found = serde_json::Map::new();
    for (name, pair) in pairs {
        let edges = find::<K>(shape, names, pair);
        let status = ["lost", "kept", "split"][edges.len().min(2)];
        let want = &expected[name];
        let mut at = want.at.clone();
        at.sort_by(|a, b| a.partial_cmp(b).unwrap());
        if status != want.status || edges.len() != at.len() || !edges.iter().zip(&at).all(|(e, a)| near3(e.1, *a)) {
            return Err(format!(
                "{name}: {status} at {:?}, expected {} at {at:?}",
                edges.iter().map(|e| e.1).collect::<Vec<_>>(),
                want.status
            ));
        }
        found.insert(name.clone(), json!(status));
    }
    Ok(Value::Object(found))
}

fn body<K: Kernel>(steps: &[Feature]) -> Result<(K::Shape, Names)> {
    let mut body: Option<(K::Shape, Names)> = None;
    for step in steps {
        body = Some(match (step, body) {
            (Feature::Add { name, shape }, None) => {
                let solid = fixtures::primitive::<K>(shape);
                let names = name_faces::<K>(&solid, name, shape);
                (solid, names)
            }
            (Feature::Add { name, shape: tool }, Some((mut shape, mut names))) => {
                combine::<K>(&mut shape, &mut names, Boolean::Union, name, tool)?;
                (shape, names)
            }
            (Feature::Cut { name, shape: tool }, Some((mut shape, mut names))) => {
                combine::<K>(&mut shape, &mut names, Boolean::Cut, name, tool)?;
                (shape, names)
            }
            (Feature::Mirror { name, at, normal }, Some((shape, mut names))) => {
                let copy = K::mirror(&shape, *at, *normal)?;
                let own = follow::<K>(&copy, &names);
                names.extend(own.into_iter().map(|(id, n)| (id, n.iter().map(|n| format!("{name}.{n}")).collect())));
                let next = K::boolean(Boolean::Union, &shape, &copy)?;
                let names = follow::<K>(&next, &names);
                (next, names)
            }
            (Feature::Merge, Some((shape, names))) => {
                let next = K::merge(&shape)?;
                let names = follow::<K>(&next, &names);
                (next, names)
            }
            (_, None) => return Err("no body before the feature".into()),
        });
    }
    body.ok_or("no features".into())
}

fn features<K: Kernel>(case: &Case, v: &fixtures::CaseVariant) -> Result<Value> {
    let (shape, names) = match body::<K>(&v.steps) {
        Err(e) if v.error => return Ok(json!({ "reported": e })),
        other => other?,
    };
    if v.error {
        return Err(format!("no error was reported, volume {}", K::volume(&shape)));
    }
    let (volume, faces) = (K::volume(&shape), K::faces(&shape).len());
    if !near(volume, v.volume) || faces != v.faces {
        return Err(format!("volume {volume}, {faces} faces; expected {}, {}", v.volume, v.faces));
    }
    states::<K>(&shape, &names, &case.edges, &v.references)
}

fn reference<K: Kernel>(refs: &References, v: &fixtures::Variant) -> Result<Value> {
    let [l, w, t] = v.size;
    let base = Primitive::Box { size: v.size, at: [0.0; 3] };
    let mut shape = fixtures::primitive::<K>(&base);
    let mut names = name_faces::<K>(&shape, "base", &base);
    let mut tools = vec![];
    if let Some([x, y, r]) = v.hole {
        tools.push(("hole", Primitive::Cylinder { r, h: t, at: [x, y, 0.0] }));
    }
    if let Some([[x0, y0], [x1, y1]]) = v.notch {
        assert!(x1 <= l && y1 <= w);
        tools.push(("notch", Primitive::Box { size: [x1 - x0, y1 - y0, t], at: [x0, y0, 0.0] }));
    }
    for (name, tool) in &tools {
        combine::<K>(&mut shape, &mut names, Boolean::Cut, name, tool)?;
    }
    if !near(K::volume(&shape), v.volume) {
        return Err(format!("volume {}, expected {}", K::volume(&shape), v.volume));
    }
    let found = states::<K>(&shape, &names, &refs.edges, &v.references)?;
    let ids: Vec<u64> = find::<K>(&shape, &names, &refs.edges[&refs.fillet.edge]).iter().map(|e| e.0).collect();
    if let Some(want) = v.volume_after_fillet {
        let volume = K::volume(&K::fillet(&shape, &ids, refs.fillet.value)?);
        if !near(volume, want) {
            return Err(format!("volume after fillet {volume}, expected {want}"));
        }
    }
    Ok(found)
}

fn import<K: Kernel>(r: &mut Report, id: &str, doc: &Assembly, data: &[u8]) {
    let t = Instant::now();
    let leaves = K::read_step(data);
    let ms = (t.elapsed().as_secs_f64() * 1e4).round() / 10.0;
    let leaves = match leaves {
        Ok(l) => l,
        Err(e) => return r.row(id.into(), "fail", json!(e), ms),
    };
    match positions(doc, &leaves) {
        Ok(v) => r.row(format!("{id}/geometry"), "pass", v, ms),
        Err(e) => r.row(format!("{id}/geometry"), "fail", json!(e), ms),
    }
    if leaves.iter().any(|l| l.path.is_none()) {
        return r.row(format!("{id}/names"), "unsupported", json!("the binding returns no names and no tree"), 0.0);
    }
    r.add(format!("{id}/names"), Instant::now(), names(doc, &leaves));
}

fn positions(doc: &Assembly, leaves: &[Leaf]) -> Result<Value> {
    let want = &doc.expected;
    if leaves.len() != want.instances {
        return Err(format!("{} instances, expected {}", leaves.len(), want.instances));
    }
    let mut free: Vec<&Leaf> = leaves.iter().collect();
    for e in &want.leaves {
        let c = e.center(doc);
        let Some(i) = free.iter().position(|l| near3(l.center, c) && near(l.volume, e.volume)) else {
            return Err(format!("no solid at {c:?} for {:?}", e.path));
        };
        free.swap_remove(i);
    }
    let parts = leaves.iter().map(|l| l.geometry).collect::<BTreeSet<_>>().len();
    if parts != want.parts {
        return Err(format!("{parts} different geometries, expected {}", want.parts));
    }
    Ok(json!({ "instances": leaves.len(), "geometries": parts }))
}

fn names(doc: &Assembly, leaves: &[Leaf]) -> Result<Value> {
    let by_path: HashMap<&[String], &Leaf> = leaves.iter().map(|l| (l.path.as_deref().unwrap(), l)).collect();
    for e in &doc.expected.leaves {
        match by_path.get(&e.path[..]) {
            None => return Err(format!("{:?} is missing; example of a path that was read: {:?}", e.path, leaves[0].path)),
            Some(l) if !near3(l.center, e.center(doc)) => return Err(format!("{:?} is at the wrong place", e.path)),
            _ => {}
        }
    }
    Ok(json!({ "paths": by_path.len() }))
}

pub fn read_file<K: Kernel>(assembly: &Path, step: &Path) -> bool {
    let mut r = Report { rows: vec![], failed: 0 };
    let name = step.file_stem().unwrap().to_string_lossy();
    import::<K>(&mut r, &format!("cross/{}-reads-{name}", K::NAME), &load(assembly), &std::fs::read(step).unwrap());
    r.failed == 0
}
