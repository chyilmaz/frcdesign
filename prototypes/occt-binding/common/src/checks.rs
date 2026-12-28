use crate::fixtures::{self, Assembly, References, Solid, load};
use crate::{Boolean, Kernel, Leaf, Result, Vec3, process};
use serde_json::{Value, json};
use std::collections::{BTreeSet, HashMap};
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

/// Face names that follow the history of each operation
type Names = HashMap<u64, String>;

fn name_faces<K: Kernel>(shape: &K::Shape, feature: &str, low: Vec3, high: Vec3) -> Names {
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
            (f.id, format!("{feature}.{}", axis.unwrap_or("side".into())))
        })
        .collect()
}

fn follow<K: Kernel>(shape: &K::Shape, before: &Names) -> Names {
    let history = K::history(shape);
    let mut names: Names = history.iter().filter_map(|[new, old]| Some((*new, before.get(old)?.clone()))).collect();
    for f in K::faces(shape) {
        if let (false, Some(n)) = (names.contains_key(&f.id), before.get(&f.id)) {
            names.insert(f.id, n.clone());
        }
    }
    names
}

fn find<K: Kernel>(shape: &K::Shape, names: &Names, pair: &[String; 2]) -> Vec<(u64, Vec3)> {
    let mut on_face: [HashMap<u64, Vec3>; 2] = Default::default();
    for f in K::faces(shape) {
        for i in 0..2 {
            if names.get(&f.id) == Some(&pair[i]) {
                on_face[i].extend(f.edges.iter().map(|e| (e.id, e.center)));
            }
        }
    }
    let mut both: Vec<_> = on_face[0].iter().filter(|(id, _)| on_face[1].contains_key(id)).map(|(id, c)| (*id, *c)).collect();
    both.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap());
    both
}

fn reference<K: Kernel>(refs: &References, v: &fixtures::Variant) -> Result<Value> {
    let [l, w, t] = v.size;
    let mut shape = K::cuboid(v.size, [0.0; 3]);
    let mut names = name_faces::<K>(&shape, "base", [0.0; 3], v.size);
    let mut tools = vec![];
    if let Some([x, y, r]) = v.hole {
        let tool = K::cylinder(r, t, [x, y, 0.0]);
        tools.push((name_faces::<K>(&tool, "hole", [f64::NAN, f64::NAN, 0.0], [f64::NAN, f64::NAN, t]), tool));
    }
    if let Some([[x0, y0], [x1, y1]]) = v.notch {
        assert!(x1 <= l && y1 <= w);
        let tool = K::cuboid([x1 - x0, y1 - y0, t], [x0, y0, 0.0]);
        tools.push((name_faces::<K>(&tool, "notch", [x0, y0, 0.0], [x1, y1, t]), tool));
    }
    for (tool_names, tool) in &tools {
        names.extend(tool_names.clone());
        let next = K::boolean(Boolean::Cut, &shape, tool)?;
        names = follow::<K>(&next, &names);
        shape = next;
    }
    if !near(K::volume(&shape), v.volume) {
        return Err(format!("volume {}, expected {}", K::volume(&shape), v.volume));
    }
    let mut found = serde_json::Map::new();
    for (name, pair) in &refs.edges {
        let edges = find::<K>(&shape, &names, pair);
        let status = ["lost", "kept", "split"][edges.len().min(2)];
        let want = &v.references[name];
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
    let ids: Vec<u64> = find::<K>(&shape, &names, &refs.edges[&refs.fillet.edge]).iter().map(|e| e.0).collect();
    if let Some(want) = v.volume_after_fillet {
        let volume = K::volume(&K::fillet(&shape, &ids, refs.fillet.value)?);
        if !near(volume, want) {
            return Err(format!("volume after fillet {volume}, expected {want}"));
        }
    }
    Ok(Value::Object(found))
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
