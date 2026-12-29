//! Puts another part or component in the place of a placed one. The item keeps its ID, so its joints and wires stay; what the
//! new one cannot hold goes, and the answer says what that was.

use crate::fitting::{boxed, instance, is_fastener};
use crate::places::walk;
use crate::{Answer, App, Reply, arg};
use frc_engine::mounts::{Kind, Mount};
use frc_engine::wiring::devices;
use frc_engine::{Scene, fits};
use frc_geometry::{Body, canonical};
use frc_model::math::{Vec3, add, dot, length, scale, sub};
use frc_model::{Command, Document, Id, Instance, Joint, JointKind, Source, Transform};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

/// Something was fixed here: a point on the axis, its direction and the size of the hole or the shaft
#[derive(Clone, Copy)]
struct Used {
    mount: Mount,
}

impl Used {
    fn met(&self, own: &[Mount]) -> bool {
        own.iter().any(|m| {
            m.kind == self.mount.kind && m.hex == self.mount.hex && (m.size - self.mount.size).abs() < 1.1 && m.same_axis(&self.mount, 0.4) && {
                let far = dot(sub(m.middle(), self.mount.middle()), self.mount.frame.z).abs();
                far < (m.depth + self.mount.depth) / 2.0 + 1.0
            }
        })
    }
}

struct Next {
    source: Source,
    name: String,
    body: Arc<Body>,
    mounts: Arc<Vec<Mount>>,
}

fn near(a: &[Vec3; 2], b: &[Vec3; 2], room: f64) -> bool {
    (0..3).all(|i| a[0][i] <= b[1][i] + room && b[0][i] <= a[1][i] + room)
}

fn on_axis(m: &Mount, point: Vec3, axis: Vec3) -> bool {
    dot(m.frame.z, axis).abs() > 0.9998 && m.away(point).0 < 0.4
}

fn count(notes: &mut BTreeMap<&'static str, Vec<String>>, text: &'static str, name: impl Into<String>) {
    notes.entry(text).or_default().push(name.into());
}

impl App {
    /// `paths` are the items, and `all` adds every other use of the same thing. `source` is as in a document.
    pub(crate) fn replace(&self, args: &Value) -> Answer {
        let (mut paths, source): (Vec<Vec<Id>>, Source) = (arg(args, "paths")?, arg(args, "source")?);
        let document = self.document();
        let library = self.library();
        let (scene, bodies) = self.whole(&document, &HashMap::new());
        let around = self.mounts_in(&document, &library, &scene, &bodies);
        let old_source = instance(&document, paths.first().ok_or("choose an instance first")?).ok_or("the instance does not exist any more")?.source.clone();
        if args["all"] == true {
            for l in &scene.leaves {
                if instance(&document, &l.path).is_some_and(|i| i.source == old_source) && !paths.contains(&l.path) {
                    paths.push(l.path.clone());
                }
            }
        }
        // An assembly can be in the robot more than once, and its item is still one item
        let mut once = HashSet::new();
        paths.retain(|p| p.last().is_some_and(|id| once.insert(*id)));

        let (name, features, component) = match &source {
            Source::Part { id } => {
                let p = document.part(*id).ok_or("the part does not exist")?;
                (p.name.clone(), p.features.clone(), None)
            }
            Source::Component { key, length } => {
                let c = library.get(key).ok_or("the component is not in the library")?;
                (c.name.clone(), c.features(*length).ok_or("the component has no shape")?, Some(c))
            }
            Source::Assembly { .. } => return Err("choose a part or a component".into()),
        };
        let steps = canonical(&features).0;
        let body = self.engine.body(&steps).map_err(|e| e.to_string())?;
        let long = if let Source::Component { length, .. } = &source { *length } else { None };
        let next = Next { source: source.clone(), name, mounts: self.mounts_of(&steps, component, long, Some(&body)), body };

        let (mut commands, mut notes, mut holes) = (vec![], BTreeMap::new(), [0, 0]);
        let mut gone: HashSet<Id> = HashSet::new();
        for path in &paths {
            let i = instance(&document, path).ok_or("the instance does not exist any more")?;
            if matches!(i.source, Source::Assembly { .. }) {
                return Err("choose a part or a component".into());
            }
            let found = self.put_in_place(&document, &scene, &bodies, &around, &library, path, i, &next, &mut notes, &mut gone)?;
            commands.extend(found.0);
            holes = [holes[0] + found.1[0], holes[1] + found.1[1]];
        }
        if !gone.is_empty() {
            let screws = gone.len();
            commands.push(Command::Delete { ids: gone.into_iter().collect() });
            count(&mut notes, "{0} screws and nuts were removed, because their holes changed", screws.to_string());
        }

        // Wires stay at a device of the same kind
        let batch = Command::Batch { label: String::new(), commands: commands.clone() };
        let (after, _) = batch.apply(&document).map_err(|e| e.text())?;
        let roles = |d: &Document, s: &Scene, b: &[Option<Arc<Body>>]| -> HashMap<Id, devices::Role> { devices::find(d, &library, s, b).into_iter().map(|d| (d.end.instance, d.role)).collect() };
        let new_scene = Scene::of(&after, &library, &HashMap::new());
        let (was, is) = (roles(&document, &scene, &bodies), roles(&after, &new_scene, &new_scene.bodies(&self.engine)));
        let port = |p: &str| p.is_empty() || component.is_none_or(|c| c.ports.is_empty() || c.ports.iter().any(|x| x["id"] == p || x["name"] == p || x["type"] == p));
        let mine: HashSet<Id> = paths.iter().filter_map(|p| p.last().copied()).collect();
        let lost: Vec<Id> = after.wires.iter().filter(|w| [&w.from, &w.to].into_iter().any(|e| {
            mine.contains(&e.instance) && (!port(&e.port) || was.get(&e.instance).is_some_and(|r| is.get(&e.instance) != Some(r)))
        })).map(|w| {
            count(&mut notes, "the wire {0} was removed, because the new item is another kind of device", w.name.clone());
            w.id
        }).collect();
        if !lost.is_empty() {
            commands.push(Command::Delete { ids: lost });
        }

        let mut state = self.run(&Command::Batch { label: format!("Replace with {}", next.name), commands })?;
        if let Reply::Json(state) = &mut state {
            let mut list: Vec<Value> = vec![];
            for (text, mut names) in notes {
                names.sort();
                names.dedup();
                list.push(json!({ "text": text, "values": [names.join(", ")] }));
            }
            (state["notes"], state["holes"], state["replaced"]) = (json!(list), json!(holes), json!(paths.len()));
        }
        Ok(state)
    }

    #[allow(clippy::too_many_arguments)]
    fn put_in_place(
        &self, document: &Document, scene: &Scene, bodies: &[Option<Arc<Body>>], around: &[Vec<Mount>], library: &frc_engine::Library, path: &[Id], i: &Instance, next: &Next,
        notes: &mut BTreeMap<&'static str, Vec<String>>, gone: &mut HashSet<Id>,
    ) -> Result<(Vec<Command>, [usize; 2]), String> {
        let leaf = scene.leaves.iter().position(|l| l.path == path).ok_or("the instance does not exist any more")?;
        let (assembly, at, pose) = walk(document, path, &HashMap::new())?;
        let world = scene.leaves[leaf].transform;
        let boxes: Vec<Option<[Vec3; 2]>> = scene.leaves.iter().map(|l| bodies[l.shape].as_ref().map(|b| boxed(b, &l.transform))).collect();
        let old = boxes[leaf].unwrap_or([world.at; 2]);
        let own = &around[leaf];
        let beside: Vec<usize> = (0..scene.leaves.len()).filter(|n| *n != leaf && boxes[*n].is_some_and(|b| near(&b, &old, 1.0))).collect();
        let screws: Vec<usize> = beside.iter().copied().filter(|n| is_fastener(scene, library, *n)).collect();
        let passes = |m: &Mount, n: usize| {
            let t = &scene.leaves[n].transform;
            on_axis(m, t.at, t.direction([0.0, 0.0, 1.0])) && (-m.depth - 60.0..=60.0).contains(&m.away(t.at).1)
        };
        // Joints of this item, with their axes in the robot
        let axis_of = |j: &Joint| -> Option<(Vec3, Vec3)> {
            let parent = if j.parent == i.id { pose } else { *assembly.poses(&HashMap::new()).get(&j.parent)? };
            Some((at.point(parent.point(j.origin)), at.direction(parent.direction(j.axis))))
        };
        let joints: Vec<&Joint> = assembly.joints.iter().filter(|j| j.parent == i.id || j.child == i.id).collect();
        // Holes and shafts that hold something now
        let mut used: Vec<Used> = vec![];
        for m in own.iter() {
            let joined = beside.iter().any(|n| around[*n].iter().any(|o| {
                o.same_axis(m, 0.4) && (o.size - m.size).abs() < 1.4 && dot(sub(o.middle(), m.middle()), m.frame.z).abs() < (o.depth + m.depth) / 2.0 + 0.5
            }));
            let held = joined || screws.iter().any(|n| passes(m, *n)) || joints.iter().any(|j| j.kind == JointKind::Revolute && axis_of(j).is_some_and(|(p, a)| on_axis(m, p, a)));
            // Both ends of a hole are one hole
            if held && !used.iter().any(|u| u.mount.same_axis(m, 0.1) && length(sub(u.mount.middle(), m.middle())) < 0.1) {
                used.push(Used { mount: *m });
            }
        }

        // Where the new one can go: as the old one, on its base, or on the holes beside it
        let base = {
            let b = boxed(&next.body, &world);
            add(world.at, std::array::from_fn(|k| if k == 2 { old[0][2] - b[0][2] } else { (old[0][k] + old[1][k] - b[0][k] - b[1][k]) / 2.0 }))
        };
        let on_base = Transform { at: base, ..world };
        let middle = scale(add(old[0], old[1]), 0.5);
        let mut goals = if length(sub(base, world.at)) < 5.0 { vec![world, on_base] } else { vec![on_base, world] };
        let mut target: Vec<Mount> = beside.iter().flat_map(|n| around[*n].iter()).filter(|m| used.iter().any(|u| u.mount.same_axis(m, 0.4))).copied().collect();
        target.truncate(400);
        goals.extend(fits::places(&target, &next.mounts, Some(middle), None).into_iter().take(40).map(|p| p.at));
        for u in used.iter().take(6) {
            // The same hole, or the same shaft, in the same position
            for m in next.mounts.iter().filter(|m| m.kind == u.mount.kind && m.hex == u.mount.hex && (m.size - u.mount.size).abs() < 1.1).take(60) {
                let placed = m.placed(&world);
                if dot(placed.frame.z, u.mount.frame.z).abs() > 0.9998 {
                    goals.push(Transform::translation(sub(u.mount.middle(), placed.middle())).then_local(&world));
                }
            }
        }
        let met = |t: &Transform| {
            let mounts: Vec<Mount> = next.mounts.iter().map(|m| m.placed(t)).collect();
            used.iter().filter(|u| u.met(&mounts)).count()
        };
        let far = |t: &Transform| {
            let b = boxed(&next.body, t);
            length(sub(scale(add(b[0], b[1]), 0.5), middle))
        };
        let mut best = (met(&goals[0]), goals[0]);
        for g in &goals[1..] {
            let n = met(g);
            if n > best.0 || n == best.0 && n > 0 && far(g) < far(&best.1) - 1.0 {
                best = (n, *g);
            }
        }
        let (hits, goal) = best;
        let mounts: Vec<Mount> = next.mounts.iter().map(|m| m.placed(&goal)).collect();

        // The item itself; everything that is joined to it stays where it is
        let by = world.inverse().then_local(&goal);
        let old_name = scene_name(document, library, &i.source);
        let name = if i.name == old_name { next.name.clone() } else { i.name.clone() };
        let mut commands = vec![Command::PutInstance { assembly: assembly.id, instance: Instance { name, source: next.source.clone(), transform: i.transform.then_local(&by), ..i.clone() } }];
        let title = |id: Id| assembly.instance(id).map_or(String::new(), |i| i.name.clone());
        let new_box = boxed(&next.body, &goal);
        for j in joints {
            let other = if j.parent == i.id { j.child } else { j.parent };
            if j.kind == JointKind::Fixed {
                let touch = |b: &[Vec3; 2]| scene.leaves.iter().zip(&boxes).any(|(l, x)| l.path.get(path.len() - 1) == Some(&other) && l.path.starts_with(&path[..path.len() - 1]) && x.is_some_and(|x| near(&x, b, 1.0)));
                let fastener = scene.leaves.iter().position(|l| l.path.last() == Some(&other)).is_some_and(|n| is_fastener(scene, library, n));
                if !fastener && touch(&old) && !touch(&new_box) {
                    count(notes, "it does not touch {0} any more", title(other));
                }
            } else if let Some((p, a)) = axis_of(j) {
                let had = own.iter().any(|m| on_axis(m, p, a));
                if had && !mounts.iter().any(|m| on_axis(m, p, a)) {
                    count(notes, "the joint with {0} was removed, because the new item has no hole or shaft there", title(other));
                    commands.push(Command::DeleteJoint { assembly: assembly.id, joint: j.id });
                    continue;
                }
            }
            if j.parent == i.id {
                let back = by.inverse();
                commands.push(Command::PutJoint { assembly: assembly.id, joint: Joint { origin: back.point(j.origin), axis: back.direction(j.axis), ..j.clone() } });
            }
        }
        // A screw stays if its hole is still there and as deep as before
        for n in screws {
            let Some(hole) = own.iter().find(|m| m.kind == Kind::Hole && passes(m, n)) else { continue };
            let stays = mounts.iter().any(|m| m.kind == Kind::Hole && m.same_axis(hole, 0.4) && (m.size - hole.size).abs() < 0.6 && (m.depth - hole.depth).abs() < 0.3 && length(sub(m.middle(), hole.middle())) < 0.5);
            if !stays {
                gone.extend(scene.leaves[n].path.last());
            }
        }
        Ok((commands, [hits, used.len()]))
    }
}

/// The name that an item gets when it is added
fn scene_name(document: &Document, library: &frc_engine::Library, source: &Source) -> String {
    match source {
        Source::Part { id } => document.part(*id).map_or(String::new(), |p| p.name.clone()),
        Source::Component { key, .. } => library.get(key).map_or(String::new(), |c| c.name.clone()),
        Source::Assembly { id } => document.assembly(*id).map_or(String::new(), |a| a.name.clone()),
    }
}
