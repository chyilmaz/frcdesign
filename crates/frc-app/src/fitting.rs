//! What fits on a part of the robot, and the points that a dragged part snaps to.

use crate::places::walk;
use crate::{Answer, App, Reply, arg, lock, matrix, packed, shape_key};
use frc_engine::fits::{self, How, Place};
use frc_engine::mounts::{self, Kind, Mount};
use frc_engine::scene::Origin;
use frc_engine::{Component, Library, Scene};
use frc_geometry::protocol::Surface;
use frc_geometry::{Body, bought, canonical, tree};
use frc_model::math::{Vec3, dot, length, scale, sub};
use frc_model::{Command, Document, FeatureKind, Id, Instance, Joint, JointKind, Source, Transform};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// Mounts by the key of a shape, because the file of a maker needs some milliseconds
pub(crate) type Known = Mutex<HashMap<String, Arc<Vec<Mount>>>>;

/// Less shared volume than this is a press fit or flat triangles on round faces
const TOUCH_MM3: f64 = 50.0;
/// Items that are compared with the robot
const COMPARED: usize = 48;
const THREADS: usize = 6;
/// Length of a new shaft in one bearing, for the person to change
const SHORT: f64 = 100.0;

/// Something that can be put in the robot
struct Item<'a> {
    source: Value,
    name: &'a str,
    category: &'a str,
    component: Option<&'a Component>,
    steps: Vec<FeatureKind>,
    mounts: Arc<Vec<Mount>>,
}

struct Found {
    item: usize,
    leaf: usize,
    place: Place,
    length: Option<f64>,
    hits: Vec<String>,
}

/// Runs `work` for each number below `count` on some threads. The order of the answers is the order of the numbers.
pub(crate) fn each<T: Send>(count: usize, work: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let (next, done) = (AtomicUsize::new(0), Mutex::new(Vec::with_capacity(count)));
    std::thread::scope(|s| {
        for _ in 0..THREADS.min(count) {
            s.spawn(|| {
                loop {
                    let n = next.fetch_add(1, Ordering::Relaxed);
                    if n >= count {
                        break;
                    }
                    let one = work(n);
                    lock(&done).push((n, one));
                }
            });
        }
    });
    let mut done = done.into_inner().unwrap_or_else(|e| e.into_inner());
    done.sort_by_key(|d| d.0);
    done.into_iter().map(|d| d.1).collect()
}

pub(crate) fn boxed(b: &Body, t: &Transform) -> [Vec3; 2] {
    let mut out = [[f64::INFINITY; 3], [f64::NEG_INFINITY; 3]];
    for n in 0..8 {
        let p = t.point(std::array::from_fn(|i| if n >> i & 1 == 0 { b.solid.low[i] } else { b.solid.high[i] }));
        for i in 0..3 {
            (out[0][i], out[1][i]) = (out[0][i].min(p[i]), out[1][i].max(p[i]));
        }
    }
    out
}

/// The box where both bodies can be, in the coordinates of `a`; `None` if they are apart
fn common(a: &Body, b: &Body, place: &Transform) -> Option<[Vec3; 2]> {
    let [low, high] = boxed(b, place);
    let low: Vec3 = std::array::from_fn(|i| low[i].max(a.solid.low[i]));
    let high: Vec3 = std::array::from_fn(|i| high[i].min(a.solid.high[i]));
    (0..3).all(|i| high[i] - low[i] >= 0.02).then_some([low, high])
}

pub(crate) fn component<'a>(scene: &Scene, library: &'a Library, leaf: usize) -> Option<&'a Component> {
    match &scene.shapes[scene.leaves[leaf].shape].origin {
        Origin::Component(key) => library.get(key),
        _ => None,
    }
}

pub(crate) fn is_fastener(scene: &Scene, library: &Library, leaf: usize) -> bool {
    component(scene, library, leaf).is_some_and(|c| c.category == "fastener")
}

impl App {
    /// Mounts of a shape in its own coordinates. A simple envelope has only the documented ones.
    fn mounts_of(&self, steps: &[FeatureKind], c: Option<&Component>, long: Option<f64>, body: Option<&Arc<Body>>) -> Arc<Vec<Mount>> {
        let key = format!("{} {} {long:?}", shape_key(steps), c.map_or("", |c| &c.id));
        if let Some(known) = lock(&self.mounts).get(&key) {
            return known.clone();
        }
        let envelope = c.is_some() && !bought(steps);
        let body = if envelope { None } else { body.cloned().or_else(|| self.engine.body(steps).ok()) };
        let mut all = body.map(|b| mounts::of(&b)).unwrap_or_default();
        if let Some(c) = c {
            all.extend(mounts::documented(c, long, &all));
        }
        let all = Arc::new(all);
        lock(&self.mounts).insert(key, all.clone());
        all
    }

    /// Mounts of the leaves in the coordinates of the robot; nothing for fasteners and hidden parts
    pub(crate) fn mounts_in(&self, document: &Document, library: &Library, scene: &Scene, bodies: &[Option<Arc<Body>>]) -> Vec<Vec<Mount>> {
        let first: HashMap<usize, usize> = scene.leaves.iter().enumerate().rev().map(|(n, l)| (l.shape, n)).collect();
        let own = each(scene.shapes.len(), |s| {
            let Some(leaf) = first.get(&s) else { return Arc::new(vec![]) };
            let c = component(scene, library, *leaf);
            let long = match instance(document, &scene.leaves[*leaf].path) {
                Some(Instance { source: Source::Component { length, .. }, .. }) => *length,
                _ => None,
            };
            if is_fastener(scene, library, *leaf) || bodies[s].is_none() { Arc::new(vec![]) } else { self.mounts_of(&scene.shapes[s].steps, c, long, bodies[s].as_ref()) }
        });
        scene.leaves.iter().map(|l| if l.hidden { vec![] } else { own[l.shape].iter().map(|m| m.placed(&l.transform)).collect() }).collect()
    }

    /// Everything of the library and of the project that fits on a part, best first. `point` is a place on the wall of a hole
    /// or of a shaft, and `eye` the place of the camera; with them the answer is only for this hole or shaft.
    pub(crate) fn fits(&self, args: &Value) -> Answer {
        let started = Instant::now();
        let path: Vec<Id> = arg(args, "path")?;
        let (document, library) = (self.document(), self.library());
        let (scene, bodies) = self.whole(&document, &Self::values(args)?);
        let around = self.mounts_in(&document, &library, &scene, &bodies);
        let targets: Vec<usize> = (0..scene.leaves.len()).filter(|n| scene.leaves[*n].path.starts_with(&path) && !around[*n].is_empty()).collect();
        let point: Option<Vec3> = if args["point"].is_null() { None } else { Some(arg(args, "point")?) };
        let picked = match point {
            None => None,
            Some(p) => {
                let eye: Vec3 = arg(args, "eye")?;
                let on = |m: &Mount| {
                    let (side, along) = m.away(p);
                    (side - m.radius()).abs() < 0.6 + if m.hex { 0.09 * m.size } else { 0.0 } && (-m.depth - 0.5..=0.5).contains(&along)
                };
                let toward = |m: &Mount| dot(sub(eye, m.frame.origin), m.frame.z);
                targets.iter().flat_map(|n| around[*n].iter().map(move |m| (*n, *m))).filter(|(_, m)| on(m)).max_by(|a, b| toward(&a.1).total_cmp(&toward(&b.1)))
            }
        };

        // Everything that can be added
        let mut items: Vec<Item> = vec![];
        let parts: Vec<(Id, &str, Vec<FeatureKind>)> = document.parts.iter().map(|p| (p.id, &*p.name, canonical(&p.features).0)).filter(|p| !p.2.is_empty()).collect();
        let used = |id: Id| targets.iter().any(|n| scene.shapes[scene.leaves[*n].shape].origin == Origin::Part(id));
        for (id, name, steps) in &parts {
            if !used(*id) {
                items.push(Item { source: json!({ "type": "part", "id": id }), name, category: "part", component: None, steps: steps.clone(), mounts: Arc::new(vec![]) });
            }
        }
        for c in library.all().filter(|c| c.category != "fastener") {
            if let Some(f) = c.features(None) {
                items.push(Item { source: json!({ "type": "component", "key": c.id }), name: &c.name, category: &c.category, component: Some(c), steps: canonical(&f).0, mounts: Arc::new(vec![]) });
            }
        }
        let known = each(items.len(), |n| self.mounts_of(&items[n].steps, items[n].component, None, None));
        for (item, m) in items.iter_mut().zip(known) {
            item.mounts = m;
        }

        let mut found: Vec<Found> = each(items.len(), |i| {
            let mut out = vec![];
            for leaf in targets.iter().filter(|n| picked.is_none_or(|p| p.0 == **n)) {
                for place in fits::places(&around[*leaf], &items[i].mounts, point, picked.as_ref().map(|p| &p.1)).into_iter().take(6) {
                    out.push(Found { item: i, leaf: *leaf, place, length: None, hits: vec![] });
                }
            }
            out
        })
        .into_iter()
        .flatten()
        .collect();
        found.sort_by(|a, b| b.place.score.total_cmp(&a.place.score).then(a.item.cmp(&b.item)));
        // The items with the best places, and for each one its places in this order
        let mut order: Vec<usize> = vec![];
        for f in &found {
            if !order.contains(&f.item) {
                order.push(f.item);
            }
        }
        order.truncate(COMPARED);
        let mut groups: HashMap<usize, Vec<Found>> = HashMap::new();
        for f in found {
            groups.entry(f.item).or_default().push(f);
        }
        let groups: Vec<Vec<Found>> = order.iter().filter_map(|i| groups.remove(i)).collect();
        let boxes: Vec<Option<[Vec3; 2]>> = scene.leaves.iter().map(|l| bodies[l.shape].as_ref().filter(|_| !l.hidden).map(|b| boxed(b, &l.transform))).collect();
        let screws: Vec<bool> = (0..scene.leaves.len()).map(|n| is_fastener(&scene, &library, n)).collect();
        let checked = each(groups.len(), |g| {
            let item = &items[groups[g][0].item];
            let mut best: Option<Found> = None;
            let mut last: Vec<usize> = vec![];
            'places: for f in groups[g].iter().take(8) {
                let (place, long) = fitted(item, f, &around);
                let steps = match (long, item.component) {
                    (Some(_), Some(c)) => canonical(&c.features(long)?).0,
                    _ => item.steps.clone(),
                };
                let body = self.engine.body(&steps).ok()?;
                let mounts: Arc<Vec<Mount>> = self.mounts_of(&steps, item.component, long, Some(&body));
                // A part on a long shaft can be beside the ones that are there
                let steps = (0..=8).flat_map(|n| [f64::from(n), -f64::from(n)]).skip(1).map(|n| n * place.slide / 8.0).take(if place.how == How::OnShaft && place.slide > 1.0 { 17 } else { 1 });
                for by in steps {
                    let at = Transform::translation(scale(place.axis[1], by)).then_local(&place.at);
                    // As many as the best place has are enough to know that this one is not better
                    let enough = best.as_ref().map_or(usize::MAX, |b| b.hits.len());
                    let hits = self.hits(&body, &at, &mounts, place.how, &scene, &bodies, &boxes, &around, &screws, enough, &mut last);
                    let better = best.as_ref().is_none_or(|b| hits.len() < b.hits.len());
                    if better {
                        let free = hits.is_empty();
                        best = Some(Found { item: f.item, leaf: f.leaf, place: Place { at, ..place.clone() }, length: long, hits });
                        if free {
                            break 'places;
                        }
                    }
                }
            }
            best
        });
        let mut checked: Vec<Found> = checked.into_iter().flatten().collect();
        checked.sort_by(|a, b| a.hits.len().min(1).cmp(&b.hits.len().min(1)).then(b.place.score.total_cmp(&a.place.score)));
        let compared = checked.len();
        let limit = args["limit"].as_u64().unwrap_or(24) as usize;
        let list: Vec<Value> = checked.into_iter().take(limit).map(|f| {
            let item = &items[f.item];
            let steps = match (f.length, item.component) {
                (Some(_), Some(c)) => c.features(f.length).map(|f| canonical(&f).0).unwrap_or_default(),
                _ => item.steps.clone(),
            };
            let key = shape_key(&steps);
            lock(&self.shapes).entry(key.clone()).or_insert(steps);
            let target = component(&scene, &library, f.leaf);
            // The inner ring of a bearing turns
            let turns = match f.place.how {
                How::Holes => false,
                How::InBore => target.is_some_and(|c| c.category == "bearing"),
                How::OnShaft => item.category == "bearing",
            };
            let joint = if turns { json!({ "kind": "revolute", "origin": f.place.axis[0], "axis": f.place.axis[1] }) } else { json!({ "kind": "fixed" }) };
            json!({
                "source": item.source, "name": item.name, "maker": item.component.map_or("", |c| &c.manufacturer), "category": item.category, "to_path": scene.leaves[f.leaf].path, "to_name": scene.leaves[f.leaf].name, "place": f.place.at,
                "matrix": matrix(&f.place.at), "key": key, "how": f.place.how, "holes": f.place.holes, "size": f.place.size, "clearance": f.place.clearance, "length": f.length,
                "joint": joint, "hits": f.hits,
            })
        }).collect();
        let picked = picked.map(|(_, m)| json!({ "kind": m.kind, "hex": m.hex, "size": m.size, "at": m.frame.origin }));
        Ok(Reply::Json(json!({
            "fits": list, "picked": picked, "items": items.len(), "compared": compared, "mounts": targets.iter().map(|n| around[*n].len()).sum::<usize>(), "ms": started.elapsed().as_secs_f64() * 1e3,
        })))
    }

    /// Names of the leaves that are in the way; the search ends when there are `enough`. `last` has the leaves
    /// that were in the way the time before, and a new place often has the same ones, so they come first.
    #[allow(clippy::too_many_arguments)]
    fn hits(&self, body: &Body, at: &Transform, own: &[Mount], how: How, scene: &Scene, bodies: &[Option<Arc<Body>>], boxes: &[Option<[Vec3; 2]>], around: &[Vec<Mount>], screws: &[bool], enough: usize, last: &mut Vec<usize>) -> Vec<String> {
        let [low, high] = boxed(body, at);
        let own: Vec<Mount> = own.iter().map(|m| m.placed(at)).collect();
        let mut out: Vec<String> = vec![];
        let before = std::mem::take(last);
        for n in before.iter().copied().chain((0..boxes.len()).filter(|n| !before.contains(n))) {
            let Some([a, b]) = boxes[n].filter(|_| !screws[n]) else { continue };
            if (0..3).any(|i| high[i] <= a[i] + 0.02 || b[i] <= low[i] + 0.02) {
                continue;
            }
            // An envelope has no drawn bore, so a shaft through it is not in the way
            let through = how != How::Holes && around[n].iter().any(|m| own.iter().any(|o| (!m.drawn || !o.drawn) && m.clearance(o).is_some() && m.same_axis(o, 0.2)));
            let leaf = &scene.leaves[n];
            let Some(other) = bodies[leaf.shape].as_ref().filter(|_| !through && !out.contains(&leaf.name)) else { continue };
            let place = leaf.transform.inverse().then_local(at);
            if common(other, body, &place).is_some_and(|[low, high]| tree::shares_more(other.tree(), body.tree(), &place, low, high, TOUCH_MM3)) {
                out.push(leaf.name.clone());
                last.push(n);
                if out.len() >= enough {
                    break;
                }
            }
        }
        out.sort();
        out
    }

    /// Adds an answer of `fits` with its joint
    pub(crate) fn place_fit(&self, args: &Value) -> Answer {
        #[derive(Deserialize)]
        #[serde(tag = "kind", rename_all = "snake_case")]
        enum Wanted {
            Fixed,
            Revolute { origin: Vec3, axis: Vec3 },
        }
        let (to_path, place, wanted): (Vec<Id>, Transform, Wanted) = (arg(args, "to_path")?, arg(args, "place")?, arg(args, "joint")?);
        let source = match args["source"]["type"].as_str() {
            Some("part") => Source::Part { id: arg(&args["source"], "id")? },
            _ => Source::Component { key: arg(&args["source"], "key")?, length: args["length"].as_f64() },
        };
        let (document, values) = (self.document(), Self::values(args)?);
        let (library, to) = (self.library(), *to_path.last().ok_or("choose an instance first")?);
        let name = match &source {
            Source::Part { id } => document.part(*id).ok_or("the part does not exist")?.name.clone(),
            Source::Component { key, .. } => library.get(key).ok_or("the component is not in the library")?.name.clone(),
            Source::Assembly { .. } => return Err("choose a part or a component".into()),
        };
        let (assembly, at, pose) = walk(&document, &to_path, &values)?;
        // In the drawing the parent can be at another place than in the view
        let local = at.then_local(&pose).inverse();
        let drawn = assembly.poses(&HashMap::new())[&to];
        let instance = Instance::new(name.clone(), source, drawn.then_local(&local).then_local(&place));
        let fixed = Joint::fixed(to, instance.id);
        let joint = match wanted {
            Wanted::Fixed => fixed,
            Wanted::Revolute { origin, axis } => Joint { name: name.clone(), kind: JointKind::Revolute, origin: local.point(origin), axis: local.direction(axis), ..fixed },
        };
        let new: Vec<Id> = to_path[..to_path.len() - 1].iter().copied().chain([instance.id]).collect();
        let commands = vec![Command::PutInstance { assembly: assembly.id, instance }, Command::PutJoint { assembly: assembly.id, joint }];
        let mut state = self.run(&Command::Batch { label: format!("Add {name}"), commands })?;
        if let Reply::Json(state) = &mut state {
            state["path"] = json!(new);
        }
        Ok(state)
    }

    /// Mounts and flat faces of the parts that move and of the ones that rest, as numbers for the window. One mount has 13
    /// numbers: kind (0 round hole, 1 hex hole, 2 round shaft, 3 hex shaft), size, origin, z, x, depth, leaf. One face has 5: normal,
    /// distance from the origin, leaf. The boxes of all leaves come first.
    pub(crate) fn snap_points(&self, args: &Value) -> Answer {
        let started = Instant::now();
        let moving: HashSet<usize> = arg::<Vec<usize>>(args, "moving")?.into_iter().collect();
        let (document, library) = (self.document(), self.library());
        let (scene, bodies) = self.whole(&document, &Self::values(args)?);
        let around = self.mounts_in(&document, &library, &scene, &bodies);
        let mut data: Vec<f32> = vec![];
        for l in &scene.leaves {
            let b = bodies[l.shape].as_ref().map_or([[f64::INFINITY; 3], [f64::NEG_INFINITY; 3]], |b| boxed(b, &l.transform));
            data.extend(b.concat().iter().map(|v| *v as f32));
        }
        let mut counts = [0usize; 4];
        for (side, wanted) in [true, false].into_iter().enumerate() {
            for (n, list) in around.iter().enumerate().filter(|(n, _)| moving.contains(n) == wanted) {
                for m in list.iter().filter(|m| m.size <= 80.0) {
                    let kind = f64::from(m.hex) + if m.kind == Kind::Shaft { 2.0 } else { 0.0 };
                    let f = &m.frame;
                    data.extend([&[kind, m.size][..], &f.origin, &f.z, &f.x, &[m.depth, n as f64]].concat().iter().map(|v| *v as f32));
                    counts[side] += 1;
                }
            }
        }
        // The largest faces of each direction; a robot has thousands of small ones
        let faces: Vec<Vec<(Vec3, f64)>> = bodies.iter().map(|b| {
            let mut planes: Vec<(Vec3, f64, f64)> = vec![];
            for f in b.iter().flat_map(|b| &b.solid.faces) {
                let Surface::Plane { center, normal, .. } = f.surface else { continue };
                let far = dot(center, normal);
                match planes.iter().position(|p| dot(p.0, normal) > 1.0 - 1e-6 && (p.1 - far).abs() < 0.01) {
                    Some(i) => planes[i].2 += f.area,
                    None if planes.len() < 600 => planes.push((normal, far, f.area)),
                    None => {}
                }
            }
            planes.sort_by(|a, b| b.2.total_cmp(&a.2));
            planes.truncate(12);
            planes.into_iter().filter(|p| p.2 > 20.0).map(|p| (p.0, p.1)).collect()
        }).collect();
        for (side, wanted) in [true, false].into_iter().enumerate() {
            for (n, l) in scene.leaves.iter().enumerate().filter(|(n, l)| moving.contains(n) == wanted && !l.hidden && !is_fastener(&scene, &library, *n)) {
                for (normal, far) in &faces[l.shape] {
                    let (z, p) = (l.transform.direction(*normal), l.transform.point(scale(*normal, *far)));
                    data.extend([z[0], z[1], z[2], dot(z, p), n as f64].map(|v| v as f32));
                    counts[side + 2] += 1;
                }
            }
        }
        let head = json!({ "leaves": scene.leaves.len(), "mounts": [counts[0], counts[1]], "faces": [counts[2], counts[3]], "ms": started.elapsed().as_secs_f64() * 1e3 });
        Ok(Reply::Bytes(packed(head, &data.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>())))
    }
}

pub(crate) fn instance<'a>(document: &'a Document, path: &[Id]) -> Option<&'a Instance> {
    let mut assembly = document.assembly(document.root)?;
    let (last, before) = path.split_last()?;
    for id in before {
        let Source::Assembly { id } = assembly.instance(*id)?.source else { return None };
        assembly = document.assembly(id)?;
    }
    assembly.instance(*last).map(|i| &**i)
}

/// A shaft goes through all bearings on its axis, and stock gets the length for them
fn fitted(item: &Item, f: &Found, around: &[Vec<Mount>]) -> (Place, Option<f64>) {
    let place = f.place.clone();
    let stock = item.component.is_some_and(|c| c.has_length());
    if place.how != How::InBore || !stock {
        return (place, None);
    }
    let [center, way] = place.axis;
    let on: Vec<&Mount> = around.iter().flatten().filter(|m| {
        m.kind == Kind::Hole && (m.size - place.size).abs() < 0.3 && dot(m.frame.z, way).abs() > 0.9998 && {
            let v = sub(m.frame.origin, center);
            length(sub(v, scale(way, dot(v, way)))) < 0.2
        }
    }).collect();
    let along = |m: &&Mount| dot(sub(m.frame.origin, center), way);
    let (low, high) = on.iter().map(along).fold((0f64, 0f64), |(a, b), v| (a.min(v), b.max(v)));
    // Two bearings are at least this far from each other; one bearing says nothing about the length
    if high - low < 20.0 {
        let z = place.at.direction([0.0, 0.0, 1.0]);
        return (Place { at: Transform { at: sub(center, scale(z, SHORT / 2.0)), ..place.at }, ..place }, Some(SHORT));
    }
    let long = ((high - low + 10.0) / 5.0).ceil() * 5.0;
    let middle = frc_model::math::add(center, scale(way, (low + high) / 2.0));
    let z = place.at.direction([0.0, 0.0, 1.0]);
    let at = Transform { at: sub(middle, scale(z, long / 2.0)), ..place.at };
    (Place { at, slide: 0.0, ..place }, Some(long))
}
