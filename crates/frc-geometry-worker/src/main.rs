//! Geometry process: reads requests from stdin and writes answers to stdout. See `frc_geometry::protocol`.

mod kernel;

use cxx::UniquePtr;
use frc_geometry::outline::{Sweep, swept};
use frc_geometry::protocol::{Coarse, Curve, Edge, Face, Fault, Request, Solid, Split, SplitProduct, SplitUse, Surface, View, ViewLine};
use frc_model::math::{Vec3, add, scale, sub, unit};
use frc_model::sketch::{Region, Segment};
use frc_model::{Counterbore, EdgeSet, FeatureKind, Frame, Mode, Transform};
use kernel::{Shape, SolidData};
use meshopt::{SimplifyOptions, SimplifyVertex};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Instant;

type Solids = Rc<UniquePtr<Shape>>;

/// Solids after each step, so a change of the last step does not build the earlier ones again
const STEPS: usize = 600;

struct Worker {
    assets: PathBuf,
    known: HashMap<String, Solids>,
    order: VecDeque<String>,
}

fn text(e: impl std::fmt::Display) -> String {
    e.to_string()
}

fn matrix(t: &Transform) -> [f64; 12] {
    let (x, y, z) = (t.direction([1.0, 0.0, 0.0]), t.direction([0.0, 1.0, 0.0]), t.direction([0.0, 0.0, 1.0]));
    let row = |i: usize| [x[i], y[i], z[i], t.at[i]];
    let (a, b, c) = (row(0), row(1), row(2));
    std::array::from_fn(|i| [a, b, c][i / 4][i % 4])
}

fn segments(regions: &[Region], frame: &Frame) -> Vec<kernel::Segment> {
    let (mut out, mut wire) = (vec![], 0);
    for (face, r) in regions.iter().enumerate() {
        for outline in std::iter::once(&r.outer).chain(&r.holes) {
            for s in outline {
                let (kind, a, mid, mid2, b, radius) = match *s {
                    Segment::Line { from, to } => (0, frame.point(from), [0.0; 3], [0.0; 3], frame.point(to), 0.0),
                    Segment::Arc { from, mid, to } => (1, frame.point(from), frame.point(mid), [0.0; 3], frame.point(to), 0.0),
                    Segment::Circle { center, radius } => (2, frame.point(center), frame.z, [0.0; 3], [0.0; 3], radius),
                    Segment::Bezier { from, c1, c2, to } => (3, frame.point(from), frame.point(c1), frame.point(c2), frame.point(to), 0.0),
                };
                out.push(kernel::Segment { kind, a, mid, mid2, b, radius, wire, face: face as u32 });
            }
            wire += 1;
        }
    }
    out
}

fn sweep(regions: &[Region], frame: &Frame, sweep: Sweep) -> Result<UniquePtr<Shape>, String> {
    let faces = kernel::faces(&segments(regions, frame), frame.origin, frame.z).map_err(text)?;
    match sweep {
        Sweep::Along(v) => kernel::extrude(&faces, v),
        Sweep::Turn(angle) => kernel::revolve(&faces, frame.origin, frame.y(), angle),
    }
    .map_err(text)
}

/// Cylinders for all holes of a step
fn drills(frame: &Frame, points: &[[f64; 2]], diameter: f64, depth: Option<f64>, wide: Option<Counterbore>, solid: &Shape) -> Result<UniquePtr<Shape>, String> {
    let b = kernel::bounds(solid).map_err(text)?;
    let (low, high) = ([b[0], b[1], b[2]], [b[3], b[4], b[5]]);
    let size = frc_model::math::length(sub(high, low));
    let far = points.iter().map(|p| frc_model::math::length(sub(frame.point(*p), low))).fold(0.0, f64::max);
    let through = 2.0 * (size + far);
    let mut all = kernel::group();
    for (d, h) in [Some((diameter, depth.unwrap_or(through))), wide.map(|c| (c.diameter, c.depth))].into_iter().flatten() {
        let regions: Vec<Region> =
            points.iter().map(|p| Region { outer: vec![Segment::Circle { center: *p, radius: d / 2.0 }], holes: vec![] }).collect();
        kernel::add(all.pin_mut(), &*sweep(&regions, frame, Sweep::Along(scale(frame.z, -h)))?).map_err(text)?;
    }
    Ok(all)
}

/// The steps are the file of a maker and nothing else
fn bought(steps: &[FeatureKind]) -> bool {
    matches!(steps, [FeatureKind::Step { place: Some(_), .. }])
}

impl Worker {
    /// Shape of a STEP file. OCCT needs seconds for a large one, so the shape is kept in its own format beside the file.
    fn file(&self, sha256: &str, name: &str, loose: bool) -> Result<UniquePtr<Shape>, String> {
        let fast = self.assets.join(format!("{sha256}.shape{}", if loose { "-l" } else { "" }));
        if let Some(shape) = std::fs::read(&fast).ok().and_then(|data| kernel::unpack(&data).ok()) {
            return Ok(shape);
        }
        let data = std::fs::read(self.assets.join(format!("{sha256}.step"))).map_err(|_| format!("the file {name} is not on this computer; import it again"))?;
        let shape = kernel::read_step(&data, loose).map_err(text)?;
        if data.len() > 200_000 {
            // Another process can write the same file; each one has its own unfinished copy. Without the copy it is only slower.
            let part = fast.with_extension(format!("part{}", std::process::id()));
            let _ = kernel::pack(&shape).map_err(text).and_then(|d| std::fs::write(&part, d).and_then(|_| std::fs::rename(&part, &fast)).map_err(text));
        }
        Ok(shape)
    }

    /// The solid that a step adds or removes. `before` is the part at the place of that step.
    fn tool(&self, kind: &FeatureKind, before: Option<&Shape>) -> Result<(UniquePtr<Shape>, Mode), String> {
        if let Some(s) = swept(kind) {
            return Ok((sweep(&s.regions, &s.frame, s.sweep)?, s.mode));
        }
        match kind {
            FeatureKind::Hole { frame, points, diameter, depth, counterbore } => {
                let solid = before.ok_or("there is no solid for the hole")?;
                Ok((drills(frame, points, *diameter, *depth, *counterbore, solid)?, Mode::Cut))
            }
            FeatureKind::Step { sha256, file_name, place } => {
                let solid = self.file(sha256, file_name, place.is_some())?;
                Ok((if let Some(t) = place { kernel::moved(&solid, matrix(t)).map_err(text)? } else { solid }, Mode::Add))
            }
            FeatureKind::Bodies { bodies } => {
                let mut all = kernel::group();
                for (n, b) in bodies.iter().enumerate() {
                    let wrong = |e: String| format!("solid {}: {e}", n + 1);
                    let mut solid = self.step(&b.steps, 0, None).map_err(wrong)?;
                    for i in 1..b.steps.len() {
                        solid = self.step(&b.steps, i, Some(&solid)).map_err(wrong)?;
                    }
                    let color = u32::from_str_radix(&b.color[1..], 16).map_err(text)?;
                    kernel::add_colored(all.pin_mut(), &solid, 1 << 24 | color).map_err(text)?;
                }
                Ok((all, Mode::Add))
            }
            _ => Err("this step cannot be repeated".into()),
        }
    }

    /// Copies of an earlier step for a pattern or a mirror, without the first one
    fn copies(&self, steps: &[FeatureKind], at: usize, before: &Shape) -> Result<(UniquePtr<Shape>, Mode), String> {
        let source = steps[at].repeats().and_then(|id| (0..at).find(|&i| frc_model::Id::from_number(i as u128) == id));
        let (tool, mode) = self.tool(&steps[source.ok_or("the repeated step does not exist")?], Some(before))?;
        let mut all = kernel::group();
        let mut put = |t: Transform| -> Result<(), String> {
            kernel::add(all.pin_mut(), &*kernel::moved(&tool, matrix(&t)).map_err(text)?).map_err(text)
        };
        let along = |v: Vec3, distance: f64| scale(unit(v).unwrap_or([1.0, 0.0, 0.0]), distance);
        match &steps[at] {
            FeatureKind::LinearPattern { direction, spacing, count, second, .. } => {
                for j in 0..second.map_or(1, |s| s.count) {
                    for i in (0..*count).filter(|i| i + j > 0) {
                        let other = second.map_or([0.0; 3], |s| along(s.direction, s.spacing * j as f64));
                        put(Transform::translation(add(along(*direction, spacing * i as f64), other)))?;
                    }
                }
            }
            FeatureKind::CircularPattern { center, axis, count, angle, .. } => {
                // A full turn has its last copy one step before the first one; an arc ends at its angle
                let parts = if *angle >= 360.0 { *count } else { count.saturating_sub(1).max(1) };
                for i in 1..*count {
                    put(Transform::turn_about(*center, *axis, angle.to_radians() * i as f64 / parts as f64))?;
                }
            }
            FeatureKind::Mirror { center, normal, .. } => {
                kernel::add(all.pin_mut(), &*kernel::mirrored(&tool, *center, *normal).map_err(text)?).map_err(text)?;
            }
            _ => unreachable!("only for steps that repeat"),
        }
        Ok((all, mode))
    }

    fn step(&self, steps: &[FeatureKind], at: usize, before: Option<&Shape>) -> Result<UniquePtr<Shape>, String> {
        let kind = &steps[at];
        kind.validate().map_err(|e| e.text())?;
        let blend = |chamfer, edges: &EdgeSet, size| {
            let (selector, points) = match edges {
                EdgeSet::All => (0, vec![]),
                EdgeSet::Parallel { direction } => (1, direction.to_vec()),
                EdgeSet::Near { points } => (2, points.concat()),
            };
            kernel::blend(before.ok_or("there is no solid")?, chamfer, selector, &points, size).map_err(text)
        };
        let ((tool, mode), before) = match (kind, before) {
            (FeatureKind::Fillet { edges, radius }, _) => return blend(false, edges, *radius),
            (FeatureKind::Chamfer { edges, distance }, _) => return blend(true, edges, *distance),
            (_, None) if kind.makes_solid() => return Ok(self.tool(kind, None)?.0),
            (_, None) => return Err("the first step must make a solid".into()),
            (_, Some(b)) if matches!(kind, FeatureKind::LinearPattern { count: 1, second: None, .. } | FeatureKind::CircularPattern { count: 1, .. }) => {
                return kernel::moved(b, matrix(&Transform::default())).map_err(text);
            }
            (_, Some(b)) if kind.repeats().is_some() => (self.copies(steps, at, b)?, b),
            (_, Some(b)) => (self.tool(kind, Some(b))?, b),
        };
        let op = match mode {
            Mode::Cut => 0,
            Mode::Add => 1,
            Mode::Intersect => 2,
        };
        kernel::boolean(op, before, &tool).map_err(text)
    }

    fn build(&mut self, steps: &[FeatureKind]) -> Result<Solids, Fault> {
        if bought(steps) {
            // Large and quick to read again, so it is not remembered
            return self.step(steps, 0, None).map(Rc::new).map_err(|e| Fault::new(Some(0), e));
        }
        let mut keys = Vec::with_capacity(steps.len());
        let mut key = String::new();
        for s in steps {
            key.push_str(&serde_json::to_string(s).map_err(|e| Fault::new(None, text(e)))?);
            keys.push(key.clone());
        }
        let done = (0..steps.len()).rev().find(|&i| self.known.contains_key(&keys[i]));
        let mut solid = done.map(|i| self.known[&keys[i]].clone());
        for i in done.map_or(0, |i| i + 1)..steps.len() {
            let next = self.step(steps, i, solid.as_ref().map(|s| &***s)).map_err(|e| Fault::new(Some(i), e))?;
            let wrong = kernel::fault(&next).map_err(|e| Fault::new(Some(i), text(e)))?;
            if !wrong.is_empty() {
                return Err(Fault::new(Some(i), wrong));
            }
            let next = Rc::new(next);
            self.known.insert(keys[i].clone(), next.clone());
            self.order.push_back(keys[i].clone());
            solid = Some(next);
        }
        while self.order.len() > STEPS {
            if let Some(old) = self.order.pop_front() {
                self.known.remove(&old);
            }
        }
        solid.ok_or_else(|| Fault::new(None, "the part has no active step"))
    }

    fn answer(&mut self, request: Request, payload: &mut Vec<u8>) -> Result<Value, Fault> {
        let plain = |e: cxx::Exception| Fault::new(None, text(e));
        match request {
            Request::Ready => Ok(Value::Null),
            Request::Build { steps, fine } => {
                let start = Instant::now();
                let shape = self.build(&steps)?;
                let b = kernel::bounds(&shape).map_err(plain)?;
                let (low, high) = ([b[0], b[1], b[2]], [b[3], b[4], b[5]]);
                let size = frc_model::math::length(sub(high, low));
                // For the window: at most 0.3 mm beside the exact surface; a file is ten times finer
                let (linear, angular) = if fine { ((size * 1e-4).clamp(0.005, 0.03), 0.1) } else { ((size * 1e-3).clamp(0.02, 0.3), 0.35) };
                let shortest = if bought(&steps) { size * 0.01 } else { 0.0 };
                let data = kernel::mesh(&shape, linear, angular, shortest, bought(&steps)).map_err(plain)?;
                write_mesh(&data, payload);
                let coarse = if fine { vec![] } else { coarser(&data, payload) };
                Ok(json!(solid(data, low, high, coarse, start)))
            }
            Request::Describe { steps } => {
                let start = Instant::now();
                let shape = self.build(&steps)?;
                let b = kernel::bounds(&shape).map_err(plain)?;
                let data = kernel::mesh(&shape, 0.0, 0.0, 0.0, true).map_err(plain)?;
                Ok(json!(solid(data, [b[0], b[1], b[2]], [b[3], b[4], b[5]], vec![], start)))
            }
            Request::Split { sha256 } => {
                let data = std::fs::read(self.assets.join(format!("{sha256}.step"))).map_err(|e| Fault::new(None, text(e)))?;
                let mut doc = kernel::open_step(&data).map_err(plain)?;
                let tree = doc.pin_mut().tree().map_err(plain)?;
                let mut products = vec![];
                for (i, p) in tree.products.iter().enumerate() {
                    let before = payload.len();
                    if !p.assembly {
                        payload.extend(doc.pin_mut().write_product(i).map_err(plain)?);
                    }
                    products.push(SplitProduct { name: p.name.clone(), assembly: p.assembly, color: p.color, size: payload.len() - before });
                }
                let place = |m: &[f64; 12]| Transform::from_frame(&Frame { origin: [m[3], m[7], m[11]], z: [m[2], m[6], m[10]], x: [m[0], m[4], m[8]] });
                let uses = tree.uses.iter().map(|u| SplitUse {
                    parent: (u.parent != u32::MAX).then_some(u.parent as usize), child: u.child as usize, name: u.name.clone(), transform: place(&u.place), color: u.color,
                });
                Ok(json!(Split { uses: uses.collect(), products }))
            }
            Request::Step { products, nodes } => {
                let mut doc = kernel::document().map_err(plain)?;
                for p in &products {
                    let shape = self.build(&p.steps).map_err(|f| Fault::new(None, format!("{}: {}", p.name, f.message)))?;
                    doc.pin_mut().add_part(&p.name, &shape, p.color).map_err(plain)?;
                }
                for n in &nodes {
                    let id = doc.pin_mut().add_assembly(&n.name).map_err(plain)?;
                    for c in &n.children {
                        doc.pin_mut().add_child(id, c.index, &c.name, matrix(&c.transform)).map_err(plain)?;
                    }
                }
                *payload = doc.pin_mut().write_step().map_err(plain)?;
                Ok(Value::Null)
            }
            Request::Overlap { a, b, transform } => {
                let (a, b) = (self.build(&a)?, self.build(&b)?);
                let b = kernel::moved(&b, matrix(&transform)).map_err(plain)?;
                Ok(json!(kernel::shared_volume(&a, &b).map_err(plain)?))
            }
            Request::Views { steps, directions } => {
                let shape = self.build(&steps)?;
                let mut views = vec![];
                for (to, x) in directions {
                    let data = kernel::view(&shape, to, x).map_err(plain)?;
                    let mut points = data.points.as_chunks::<2>().0.iter().copied();
                    let lines = data.counts.iter().zip(&data.hidden).map(|(n, hidden)| ViewLine { hidden: *hidden, points: points.by_ref().take(*n as usize).collect() });
                    views.push(View { lines: lines.collect() });
                }
                Ok(json!(views))
            }
            Request::Crash => std::process::abort(),
            Request::Hang => loop {
                std::thread::park();
            },
        }
    }
}

fn write_mesh(data: &SolidData, out: &mut Vec<u8>) {
    out.reserve(4 * (data.positions.len() * 2 + data.indices.len() + data.lines.len()));
    out.extend(data.positions.iter().chain(&data.normals).flat_map(|v| v.to_le_bytes()));
    out.extend(data.indices.iter().flat_map(|v| v.to_le_bytes()));
    out.extend(data.lines.iter().flat_map(|v| v.to_le_bytes()));
}

/// Normal and colour of each vertex, and the vertices on the line between two colours: a label keeps its form
fn looks(data: &SolidData) -> (Vec<f32>, Vec<SimplifyVertex>) {
    let count = data.positions.len() / 3;
    let mut colors = vec![0u32; count];
    let mut at = 0;
    for f in &data.faces {
        let end = at + f.triangles as usize * 3;
        data.indices[at..end].iter().for_each(|i| colors[*i as usize] = f.color);
        at = end;
    }
    let place = |i: usize| [0, 1, 2].map(|k| data.positions[i * 3 + k].to_bits());
    let mut first: HashMap<[u32; 3], (u32, bool)> = HashMap::new();
    for (i, c) in colors.iter().enumerate() {
        first.entry(place(i)).and_modify(|f| f.1 |= f.0 != *c).or_insert((*c, false));
    }
    let locks = (0..count).map(|i| if first[&place(i)].1 { SimplifyVertex::Protect } else { SimplifyVertex::None }).collect();
    let looks = (0..count).flat_map(|i| {
        let (n, c) = (&data.normals[i * 3..i * 3 + 3], colors[i]);
        [n[0], n[1], n[2], (c >> 16 & 255) as f32 / 255.0, (c >> 8 & 255) as f32 / 255.0, (c & 255) as f32 / 255.0]
    }).collect();
    (looks, locks)
}

/// Adds the indices of meshes with fewer triangles
fn coarser(data: &SolidData, out: &mut Vec<u8>) -> Vec<Coarse> {
    let (mut list, mut last) = (vec![], data.indices.len());
    if last < 3 * 3000 {
        return list;
    }
    let points: &[[f32; 3]] = data.positions.as_chunks::<3>().0;
    let (looks, locks) = looks(data);
    let options = SimplifyOptions::ErrorAbsolute | SimplifyOptions::Prune | SimplifyOptions::Permissive;
    for wanted in [0.25f32, 1.0, 2.5] {
        let mut error = 0.0;
        // A wrong direction of the light counts like a wrong place, else a flat face gets the shadows of its neighbour
        let weights = [0.6, 0.6, 0.6, 2.0, 2.0, 2.0].map(|w: f32| w * wanted.min(1.0));
        let indices = meshopt::simplify_with_attributes_and_locks_decoder(&data.indices, points, &looks, &weights, 24, &locks, 0, wanted, options, Some(&mut error));
        // A mesh that is not much smaller is only more memory
        if indices.is_empty() || indices.len() * 10 > last * 7 {
            continue;
        }
        last = indices.len();
        let indices = meshopt::optimize_vertex_cache(&indices, points.len());
        out.extend(indices.iter().flat_map(|v| v.to_le_bytes()));
        list.push(Coarse { triangles: indices.len() / 3, error: error as f64 });
    }
    list
}

fn solid(data: SolidData, low: Vec3, high: Vec3, coarse: Vec<Coarse>, start: Instant) -> Solid {
    let faces = data.faces.iter().map(|f| Face {
        surface: match f.kind {
            1 => Surface::Plane { center: f.origin, normal: f.axis, x: f.x },
            2 => Surface::Cylinder { center: f.origin, axis: f.axis, x: f.x, radius: f.radius, hole: f.inner },
            _ => Surface::Other,
        },
        area: f.area,
        triangles: f.triangles,
        color: f.color,
    });
    let edges = data.edges.iter().map(|e| Edge {
        curve: match e.kind {
            1 => Curve::Line,
            2 => Curve::Circle { center: e.center, axis: e.axis, radius: e.radius },
            _ => Curve::Other,
        },
        start: e.start,
        middle: e.middle,
        end: e.end,
        points: e.points,
    });
    Solid {
        volume: data.volume,
        area: data.area,
        center: data.center,
        inertia: data.inertia,
        low,
        high,
        bodies: data.solids,
        faces: faces.collect(),
        edges: edges.collect(),
        vertices: data.positions.len() / 3,
        triangles: data.indices.len() / 3,
        edge_points: data.lines.len() / 3,
        coarse,
        ms: start.elapsed().as_secs_f64() * 1e3,
    }
}

fn main() {
    let Some(assets) = std::env::args_os().nth(1) else {
        eprintln!("frc-geometry <directory of imported files>: the geometry process of FRCDesign; the application starts it");
        std::process::exit(2);
    };
    kernel::quiet();
    let mut worker = Worker { assets: assets.into(), known: HashMap::new(), order: VecDeque::new() };
    let mut out = std::io::stdout().lock();
    for line in std::io::stdin().lock().split(b'\n') {
        let Ok(line) = line else { return };
        let mut payload = vec![];
        let (id, result) = match serde_json::from_slice::<Value>(&line) {
            Ok(q) => {
                let request = Request::deserialize(&q["request"]).map_err(|e| Fault::new(None, format!("wrong request: {e}")));
                (q["id"].clone(), request.and_then(|r| worker.answer(r, &mut payload)))
            }
            Err(e) => (Value::Null, Err(Fault::new(None, format!("the request is not JSON: {e}")))),
        };
        if result.is_err() {
            payload.clear();
        }
        let answer = json!({ "id": id, "ok": result.as_ref().ok(), "error": result.as_ref().err(), "bytes": payload.len() });
        if writeln!(out, "{answer}").and_then(|_| out.write_all(&payload)).and_then(|_| out.flush()).is_err() {
            return; // the application is gone
        }
    }
}
