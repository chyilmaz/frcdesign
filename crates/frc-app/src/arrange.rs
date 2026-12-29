//! Patterns, mirror, align and other ways to arrange placed items, with a preview. The window gives paths of one assembly
//! and works in the coordinates of the robot.

use crate::fitting::{boxed, is_fastener};
use crate::places::{leaf_rims, walk};
use crate::{Answer, App, Reply, arg, matrix};
use frc_engine::{Library, Scene, holes, mass};
use frc_geometry::Body;
use frc_model::math::{Vec3, add, dot, length, scale, sub, unit};
use frc_model::{Assembly, Command, Copies, Document, Id, Instance, Plane, Source, Transform};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

type Bodies = Vec<Option<Arc<Body>>>;
type Box3 = [Vec3; 2];

/// Holes of FRC tubes are this far apart, so a pattern begins with a multiple of it
const PITCH: f64 = 12.7;
const MOST: usize = 200;

/// All directions in degrees or millimetres in the coordinates of the robot
#[derive(Deserialize)]
#[serde(tag = "tool", rename_all = "snake_case")]
enum Tool {
    /// `count` has the first one; without `gap` the copies are beside each other
    Linear { axis: Vec3, #[serde(default)] gap: Option<f64>, count: usize },
    Circular { axis: Vec3, center: Vec3, count: usize, #[serde(default = "round")] angle: f64 },
    Mirror { normal: Vec3, #[serde(default)] at: f64 },
    /// To the first item: its low side, its middle or its high side
    Align { axis: usize, side: Side },
    /// The first and the last item stay
    Distribute { axis: usize },
    /// The other items go to the middle between the first two, or between two picked faces
    Between { #[serde(default)] faces: Option<[[Vec3; 2]; 2]> },
    /// To the middle of the robot
    Center { axis: usize },
    Straighten,
    /// `about` is a point; without it the item turns about its only screw or about its middle
    Turn { axis: Vec3, degrees: f64, #[serde(default)] about: Option<Vec3> },
    /// The middle of the selection goes to this place
    Place { to: [Option<f64>; 3] },
}

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "snake_case")]
enum Side {
    Low,
    Middle,
    High,
}

fn round() -> f64 {
    360.0
}

/// What a request will do
#[derive(Default)]
struct Plan {
    commands: Vec<Command>,
    /// Leaf and the matrix that shows it at its new place
    ghosts: Vec<(usize, [f64; 16])>,
    /// Text for the window with its values
    notes: Vec<Value>,
    facts: Value,
}

struct Work<'a> {
    document: &'a Document,
    library: &'a Library,
    scene: &'a Scene,
    bodies: &'a Bodies,
    assembly: &'a Assembly,
    /// Place of the assembly in the robot
    at: Transform,
    poses: HashMap<Id, Transform>,
    before: &'a [Id],
}

fn join(boxes: impl Iterator<Item = Box3>) -> Option<Box3> {
    boxes.reduce(|a, b| [std::array::from_fn(|i| a[0][i].min(b[0][i])), std::array::from_fn(|i| a[1][i].max(b[1][i]))])
}

fn middle(b: &Box3) -> Vec3 {
    scale(add(b[0], b[1]), 0.5)
}

/// Box of a leaf; exact also when it is turned
fn tight(b: &Body, t: &Transform) -> Box3 {
    let square = |v: Vec3| v.iter().filter(|c| c.abs() > 1e-6).count() == 1;
    if square(t.direction([1.0, 0.0, 0.0])) && square(t.direction([0.0, 1.0, 0.0])) {
        return boxed(b, t);
    }
    let points = b.positions().into_iter().map(|p| t.point(p.map(f64::from))).map(|p| [p, p]);
    join(points).unwrap_or_else(|| boxed(b, t))
}

/// `t`, and then a mirror. A matrix can do that, a transform cannot.
fn mirrored(t: &Transform, plane: &Plane) -> [f64; 16] {
    let m = matrix(t);
    let turned = |i: usize| plane.direction([m[i], m[i + 1], m[i + 2]]);
    let ([a, b, c], p) = ([turned(0), turned(4), turned(8)], plane.of(t.at));
    [a[0], a[1], a[2], 0.0, b[0], b[1], b[2], 0.0, c[0], c[1], c[2], 0.0, p[0], p[1], p[2], 1.0]
}

/// The part of the edges that have an edge on the other side of the plane
fn symmetry(b: &Body, plane: &Plane) -> f64 {
    let cell = |p: Vec3| p.map(|v| (v * 10.0).floor() as i64);
    let mut known: HashMap<[i64; 3], Vec<Vec3>> = HashMap::new();
    b.solid.edges.iter().flat_map(|e| [e.start, e.middle, e.end]).for_each(|p| known.entry(cell(p)).or_default().push(p));
    let there = |p: Vec3| {
        let c = cell(p);
        (0..27).any(|n| known.get(&[c[0] + n % 3 - 1, c[1] + n / 3 % 3 - 1, c[2] + n / 9 - 1]).into_iter().flatten().any(|q| length(sub(p, *q)) < 0.05))
    };
    let good = b.solid.edges.iter().filter(|e| there(plane.of(e.middle)) && there(plane.of(e.start)) && there(plane.of(e.end))).count();
    good as f64 / b.solid.edges.len().max(1) as f64
}

const AXES: [Vec3; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

/// Mirrored items of an assembly, with the parts and the assemblies that they need
#[derive(Default)]
struct Mirrored {
    commands: Vec<Command>,
    /// Each source has only one mirrored form
    known: HashMap<Id, Option<(Plane, Source)>>,
    /// Names of components that are not exact
    rough: Vec<String>,
}

impl Mirrored {
    /// The place of the mirrored item, and what it shows if that is not the same
    fn of(&mut self, w: &Work, i: &Instance, pose: &Transform, plane: &Plane) -> Result<(Transform, Option<Source>), String> {
        let inner = plane.within(pose);
        // The axis of the item that is nearest to the normal of the plane keeps the item in its position
        let mut axes = AXES;
        axes.sort_by(|a, b| dot(*b, inner.normal).abs().total_cmp(&dot(*a, inner.normal).abs()));
        let body = match &i.source {
            Source::Assembly { id } => {
                let (own, source) = self.group(w, *id)?;
                return Ok((plane.around(pose, &own), source));
            }
            source => w.scene.leaves.iter().find(|l| l.path.last() == Some(&i.id)).and_then(|l| w.bodies[l.shape].as_ref()).ok_or_else(|| format!("{source:?} has no shape"))?,
        };
        let through = |normal: &Vec3| Plane { point: scale(add(body.solid.low, body.solid.high), 0.5), normal: *normal };
        let scores = axes.each_ref().map(|a| symmetry(body, &through(a)));
        if let Some(n) = scores.iter().position(|s| *s > 0.999) {
            return Ok((plane.around(pose, &through(&axes[n])), None));
        }
        if let Source::Part { id } = &i.source {
            if let Some(Some((own, source))) = self.known.get(id) {
                return Ok((plane.around(pose, own), Some(source.clone())));
            }
            let part = w.document.part(*id).ok_or("the part does not exist")?;
            let own = through(&axes[0]);
            if let Ok(mut new) = part.mirrored(&own) {
                new.name = format!("{} (mirrored)", part.name);
                let source = Source::Part { id: new.id };
                self.known.insert(*id, Some((own, source.clone())));
                self.commands.push(Command::PutPart { part: new, place: None });
                return Ok((plane.around(pose, &own), Some(source)));
            }
        }
        let best = (0..3).max_by(|a, b| scores[*a].total_cmp(&scores[*b]).then(b.cmp(a))).unwrap_or(0);
        self.rough.push(i.name.clone());
        Ok((plane.around(pose, &through(&axes[best])), None))
    }

    /// The other form of an assembly on its own plane; none if both forms are equal
    fn group(&mut self, w: &Work, id: Id) -> Result<(Plane, Option<Source>), String> {
        if let Some(known) = self.known.get(&id) {
            return Ok(known.clone().map_or((Plane { point: [0.0; 3], normal: AXES[1] }, None), |(p, s)| (p, Some(s))));
        }
        let a = w.document.assembly(id).ok_or("the assembly does not exist")?;
        let own = Plane { point: [0.0; 3], normal: AXES[1] };
        let poses = a.poses(&HashMap::new());
        let mut copy = Copies { mirror: Some(own), ..Default::default() };
        let mut equal = true;
        for i in &a.instances {
            let (place, source) = self.of(w, i, &poses[&i.id], &own)?;
            equal &= source.is_none() && a.instances.iter().any(|o| o.source == i.source && same(&poses[&o.id], &place));
            copy.places.insert(i.id, place);
            copy.sources.extend(source.map(|s| (i.id, s)));
        }
        if equal {
            self.known.insert(id, None);
            return Ok((own, None));
        }
        let mut commands = self.commands.clone();
        commands.push(Command::Copy { assembly: id, instances: a.instances.iter().map(|i| i.id).collect(), copies: vec![copy], join: false });
        let (document, _) = Command::Batch { label: String::new(), commands }.apply(w.document).map_err(|e| e.text())?;
        let old: HashSet<Id> = a.instances.iter().map(|i| i.id).collect();
        let mut new = (**document.assembly(id).ok_or("the assembly does not exist")?).clone();
        (new.id, new.name) = (Id::new(), format!("{} (mirrored)", a.name));
        new.instances.retain(|i| !old.contains(&i.id));
        new.joints.retain(|j| !old.contains(&j.child));
        let source = Source::Assembly { id: new.id };
        self.commands.push(Command::PutAssembly { assembly: new, place: None });
        self.known.insert(id, Some((own, source.clone())));
        Ok((own, Some(source)))
    }
}

fn same(a: &Transform, b: &Transform) -> bool {
    [[0.0; 3], [100.0, 0.0, 0.0], [0.0, 100.0, 0.0]].iter().all(|p| length(sub(a.point(*p), b.point(*p))) < 0.1)
}

/// The turn to the nearest position in which every axis is along an axis of the robot
fn straight(t: &Transform) -> Transform {
    let (z, x) = (t.direction(AXES[2]), t.direction(AXES[0]));
    let nearest = |v: Vec3, free: &dyn Fn(usize) -> bool| {
        let n = (0..3).filter(|i| free(*i)).max_by(|a, b| v[*a].abs().total_cmp(&v[*b].abs())).unwrap_or(0);
        (n, scale(AXES[n], v[n].signum()))
    };
    // The axis that is nearest to its goal goes first
    let far = |v: Vec3| v.iter().fold(0f64, |m, c| m.max(c.abs()));
    let (goal_z, goal_x) = if far(z) >= far(x) {
        let (n, gz) = nearest(z, &|_| true);
        (gz, nearest(x, &|i| i != n).1)
    } else {
        let (n, gx) = nearest(x, &|_| true);
        (nearest(z, &|i| i != n).1, gx)
    };
    Transform { at: [0.0; 3], ..Transform::from_frame(&frc_model::Frame { origin: [0.0; 3], z: goal_z, x: goal_x }) }.then_local(&Transform { at: [0.0; 3], ..*t }.inverse())
}

impl Work<'_> {
    fn leaves(&self, id: Id) -> Vec<usize> {
        let n = self.before.len();
        (0..self.scene.leaves.len()).filter(|l| self.scene.leaves[*l].path.get(n) == Some(&id) && self.scene.leaves[*l].path.starts_with(self.before)).collect()
    }

    fn body(&self, leaf: usize) -> Option<&Arc<Body>> {
        self.bodies[self.scene.leaves[leaf].shape].as_ref()
    }

    fn size(&self, ids: &[Id]) -> Result<Box3, String> {
        let leaves: Vec<usize> = ids.iter().flat_map(|id| self.leaves(*id)).collect();
        join(leaves.iter().filter_map(|l| Some(tight(self.body(*l)?, &self.scene.leaves[*l].transform)))).ok_or_else(|| "the selection has no shape".into())
    }

    /// Chosen items without the ones that move with another chosen one
    fn units(&self, items: &[Id]) -> Vec<Id> {
        let below: HashSet<Id> = items.iter().flat_map(|i| self.assembly.with_children(*i).into_iter().skip(1)).collect();
        items.iter().copied().filter(|i| !below.contains(i)).collect()
    }

    fn go(&self, plan: &mut Plan, items: &[Id], by: &Transform, values: &HashMap<Id, f64>) {
        let local = self.at.inverse().then_local(by).then_local(&self.at);
        let with: HashSet<Id> = items.iter().flat_map(|i| self.assembly.with_children(*i)).collect();
        for id in with {
            plan.ghosts.extend(self.leaves(id).into_iter().map(|l| (l, matrix(&by.then_local(&self.scene.leaves[l].transform)))));
        }
        plan.commands.push(Command::Move { assembly: self.assembly.id, instances: items.to_vec(), by: local, values: values.clone() });
    }

    /// Screws of the chosen items go with them
    fn with_screws(&self, items: &[Id]) -> Vec<Id> {
        let on = |id: &Id| self.assembly.joints.iter().any(|j| j.child == *id && items.contains(&j.parent));
        let screws = self.assembly.instances.iter().map(|i| i.id).filter(|id| !items.contains(id) && on(id) && self.leaves(*id).iter().any(|l| is_fastener(self.scene, self.library, *l)));
        items.iter().copied().chain(screws).collect()
    }

    fn copies(&self, plan: &mut Plan, items: &[Id], list: Vec<Transform>) {
        for by in &list {
            for l in items.iter().flat_map(|i| self.leaves(*i)) {
                plan.ghosts.push((l, matrix(&by.then_local(&self.scene.leaves[l].transform))));
            }
        }
        let back = self.at.inverse();
        let copies = list.iter().map(|by| Copies { by: back.then_local(by).then_local(&self.at), ..Default::default() }).collect();
        plan.commands.push(Command::Copy { assembly: self.assembly.id, instances: items.to_vec(), copies, join: true });
    }

    /// The axis of the only screw or shaft that goes through an item and another one
    fn hinge(&self, items: &[Id], axis: Vec3) -> Option<Vec3> {
        let own: HashSet<usize> = items.iter().flat_map(|i| self.leaves(*i)).collect();
        let near = join(own.iter().filter_map(|l| Some(boxed(self.body(*l)?, &self.scene.leaves[*l].transform))))?;
        let close = |l: &usize| self.body(*l).is_some_and(|b| {
            let [low, high] = boxed(b, &self.scene.leaves[*l].transform);
            (0..3).all(|i| low[i] < near[1][i] + 1.0 && high[i] > near[0][i] - 1.0)
        });
        let parts = (0..self.scene.leaves.len()).filter(|l| !self.scene.leaves[*l].hidden && close(l));
        let (screws, parts): (Vec<usize>, Vec<usize>) = parts.partition(|l| is_fastener(self.scene, self.library, *l));
        let rims: Vec<_> = parts.into_iter().map(|l| (l, leaf_rims(self.scene, self.bodies, l))).collect();
        let stacks: Vec<_> = holes::stacks(&rims).into_iter().filter(|s| s.items.iter().any(|i| own.contains(i)) && s.items.iter().any(|i| !own.contains(i))).filter(|s| {
            screws.iter().any(|l| {
                let v = sub(self.scene.leaves[*l].transform.at, s.head);
                length(sub(v, scale(s.out, dot(v, s.out)))) < 0.5 && dot(v, s.out).abs() < s.grip + 5.0
            })
        }).collect();
        match &stacks[..] {
            [one] if dot(one.out, axis).abs() > 0.999 => Some(one.head),
            _ => None,
        }
    }

    fn mirror(&self, plan: &mut Plan, items: &[Id], plane: Plane) -> Result<(), String> {
        let local = Plane { point: self.at.inverse().point(plane.point), normal: self.at.inverse().direction(plane.normal) };
        let (mut made, mut copy, mut chosen, mut skipped) = (Mirrored::default(), Copies { mirror: Some(local), ..Default::default() }, vec![], 0);
        for id in items {
            let i = self.assembly.instance(*id).ok_or("the instance does not exist any more")?;
            let (rough, leaves) = (made.rough.len(), self.leaves(*id));
            let (place, source) = made.of(self, i, &self.poses[id], &local)?;
            // A part in the middle, or a part that has its partner already, needs no second one
            let world = self.at.then_local(&place).then_local(&self.at.then_local(&self.poses[id]).inverse());
            let there = |ids: &[Id], by: &Transform| join(ids.iter().flat_map(|i| self.leaves(*i)).filter_map(|l| Some(boxed(self.body(l)?, &by.then_local(&self.scene.leaves[l].transform)))));
            let goal = there(&[*id], &world);
            let equal = |o: &Instance| o.source == i.source && match (there(&[o.id], &Transform::default()), goal) {
                (Some(a), Some(b)) => (0..3).all(|k| (a[0][k] - b[0][k]).abs() < 0.2 && (a[1][k] - b[1][k]).abs() < 0.2),
                _ => false,
            };
            if source.is_none() && self.assembly.instances.iter().any(|o| equal(o)) {
                skipped += 1;
                continue;
            }
            for l in leaves {
                let at = &self.scene.leaves[l].transform;
                plan.ghosts.push((l, if made.rough.len() > rough { matrix(&world.then_local(at)) } else { mirrored(at, &plane) }));
            }
            chosen.push(*id);
            copy.places.insert(*id, place);
            copy.sources.extend(source.map(|s| (*id, s)));
        }
        if chosen.is_empty() {
            return Err("everything is already on the other side".into());
        }
        // Without its user a new part would stay in the list
        plan.commands.append(&mut made.commands);
        if skipped > 0 {
            plan.notes.push(json!({ "text": "{0} already on the other side", "values": [skipped] }));
        }
        made.rough.sort();
        made.rough.dedup();
        for name in made.rough {
            plan.notes.push(json!({ "text": "{0} has no exact mirror image; check it", "values": [name] }));
        }
        plan.commands.push(Command::Copy { assembly: self.assembly.id, instances: chosen, copies: vec![copy], join: true });
        Ok(())
    }

    fn plan(&self, tool: &Tool, items: &[Id], values: &HashMap<Id, f64>) -> Result<Plan, String> {
        let mut plan = Plan::default();
        let direction = |v: &Vec3| unit(*v).ok_or_else(|| "a direction must not be zero".to_owned());
        let along = |axis: usize, by: f64| Transform::translation(std::array::from_fn(|i| if i == axis { by } else { 0.0 }));
        let enough = |n: usize| if (2..=MOST).contains(&n) { Ok(()) } else { Err(format!("the number must be from 2 to {MOST}")) };
        let units = self.units(items);
        let axis_ok = |a: usize| if a < 3 { Ok(a) } else { Err("a direction must not be zero".to_owned()) };
        match tool {
            Tool::Linear { axis, gap, count } => {
                enough(*count)?;
                let (axis, all) = (direction(axis)?, self.with_screws(items));
                let gap = match gap {
                    Some(g) => *g,
                    None => {
                        let [low, high] = self.size(items)?;
                        let size: f64 = (0..3).map(|i| (high[i] - low[i]) * axis[i].abs()).sum();
                        ((size / PITCH - 1e-6).ceil() * PITCH).max(PITCH)
                    }
                };
                if !gap.is_finite() || gap.abs() < 0.001 {
                    return Err("the distance must not be zero".into());
                }
                self.copies(&mut plan, &all, (1..*count).map(|n| Transform::translation(scale(axis, gap * n as f64))).collect());
                plan.facts = json!({ "gap": gap });
            }
            Tool::Circular { axis, center, count, angle } => {
                enough(*count)?;
                if !angle.is_finite() || angle.abs() < 0.01 || angle.abs() > 360.0 {
                    return Err("the angle must be from 0 to 360 degrees".into());
                }
                let whole = (angle.abs() - 360.0).abs() < 1e-9;
                let step = angle.to_radians() / if whole { *count as f64 } else { *count as f64 - 1.0 };
                let axis = direction(axis)?;
                let line = |p: Vec3| {
                    let v = sub(p, *center);
                    length(sub(v, scale(axis, dot(v, axis))))
                };
                if line(middle(&self.size(items)?)) < 0.1 {
                    plan.notes.push(json!({ "text": "The axis goes through the middle of the selection, so the copies are in the same place", "values": [] }));
                }
                self.copies(&mut plan, &self.with_screws(items), (1..*count).map(|n| Transform::turn_about(*center, axis, step * n as f64)).collect());
            }
            Tool::Mirror { normal, at } => {
                let normal = direction(normal)?;
                self.mirror(&mut plan, &self.with_screws(items), Plane { point: scale(normal, *at), normal })?;
            }
            Tool::Align { axis, side } => {
                let axis = axis_ok(*axis)?;
                if units.len() < 2 || units[0] != items[0] {
                    return Err("choose at least two items that are not joined to each other".into());
                }
                let value = |b: Box3| match side {
                    Side::Low => b[0][axis],
                    Side::Middle => middle(&b)[axis],
                    Side::High => b[1][axis],
                };
                let goal = value(self.size(&units[..1])?);
                for id in &units[1..] {
                    self.go(&mut plan, &[*id], &along(axis, goal - value(self.size(&[*id])?)), values);
                }
            }
            Tool::Distribute { axis } => {
                let axis = axis_ok(*axis)?;
                let mut list: Vec<(Id, f64)> = units.iter().map(|id| Ok((*id, middle(&self.size(&[*id])?)[axis]))).collect::<Result<_, String>>()?;
                if list.len() < 3 {
                    return Err("choose at least three items that are not joined to each other".into());
                }
                list.sort_by(|a, b| a.1.total_cmp(&b.1));
                let (first, step) = (list[0].1, (list[list.len() - 1].1 - list[0].1) / (list.len() - 1) as f64);
                for (n, (id, at)) in list.iter().enumerate().take(list.len() - 1).skip(1) {
                    self.go(&mut plan, &[*id], &along(axis, first + step * n as f64 - at), values);
                }
                plan.facts = json!({ "gap": step });
            }
            Tool::Between { faces } => {
                let (moving, by) = match faces {
                    Some([[a, n], [b, m]]) => {
                        let n = direction(n)?;
                        if dot(n, direction(m)?).abs() < 0.9999 {
                            return Err("the two faces are not parallel".into());
                        }
                        let at = middle(&self.size(items)?);
                        (units.clone(), scale(n, dot(sub(scale(add(*a, *b), 0.5), at), n)))
                    }
                    None => {
                        if units.len() < 3 || units[..2] != items[..2] {
                            return Err("choose the two outer items first, and then the one that goes between them".into());
                        }
                        let (a, b) = (self.size(&units[..1])?, self.size(&units[1..2])?);
                        // The direction with free space between the two
                        let space = |i: usize| (a[0][i] - b[1][i]).max(b[0][i] - a[1][i]);
                        let axis = (0..3).max_by(|x, y| space(*x).total_cmp(&space(*y))).unwrap_or(0);
                        if space(axis) < 0.0 {
                            return Err("there is no space between the first two items".into());
                        }
                        let (low, high) = if a[0][axis] < b[0][axis] { (a[1][axis], b[0][axis]) } else { (b[1][axis], a[0][axis]) };
                        let at = middle(&self.size(&units[2..])?);
                        (units[2..].to_vec(), scale(AXES[axis], (low + high) / 2.0 - at[axis]))
                    }
                };
                self.go(&mut plan, &moving, &Transform::translation(by), values);
            }
            Tool::Center { axis } => {
                let axis = axis_ok(*axis)?;
                self.go(&mut plan, &units, &along(axis, -middle(&self.size(items)?)[axis]), values);
            }
            Tool::Straighten => {
                let mut bent = false;
                for id in &units {
                    let turn = straight(&self.at.then_local(&self.poses[id]));
                    let small = 1.0 - turn.rotation[3].abs() < 1e-12;
                    bent |= !small;
                    if !small {
                        let c = middle(&self.size(&[*id])?);
                        let by = Transform::translation(c).then_local(&turn).then_local(&Transform::translation(scale(c, -1.0)));
                        self.go(&mut plan, &[*id], &by, values);
                    }
                }
                if !bent {
                    return Err("it is already straight".into());
                }
            }
            Tool::Turn { axis, degrees, about } => {
                let axis = direction(axis)?;
                if !degrees.is_finite() || degrees.abs() > 360.0 {
                    return Err("the angle must be from 0 to 360 degrees".into());
                }
                let hinge = about.is_none().then(|| self.hinge(&units, axis)).flatten();
                let center = match about.or(hinge) {
                    Some(p) => p,
                    None => middle(&self.size(items)?),
                };
                plan.facts = json!({ "hinge": hinge.is_some() });
                self.go(&mut plan, &units, &Transform::turn_about(center, axis, degrees.to_radians()), values);
            }
            Tool::Place { to } => {
                let c = middle(&self.size(items)?);
                plan.facts = json!({ "center": c });
                self.go(&mut plan, &units, &Transform::translation(std::array::from_fn(|i| to[i].map_or(0.0, |v| v - c[i]))), values);
            }
        }
        Ok(plan)
    }
}

impl App {
    /// Arranges items of one assembly. With `preview` the document does not change, and the answer has the places.
    pub(crate) fn arrange(&self, args: &Value) -> Answer {
        let paths: Vec<Vec<Id>> = arg(args, "paths")?;
        let tool = Tool::deserialize(args).map_err(|e| e.to_string())?;
        let first = paths.first().ok_or("choose an instance first")?;
        let before = &first[..first.len().saturating_sub(1)];
        if paths.iter().any(|p| p[..p.len().saturating_sub(1)] != *before) {
            return Err("move the instances of one assembly at a time".into());
        }
        // Copies are made from the stored positions of the joints
        let values = if matches!(tool, Tool::Linear { .. } | Tool::Circular { .. } | Tool::Mirror { .. }) { HashMap::new() } else { Self::values(args)? };
        let (document, library) = (self.document(), self.library());
        let scene = Scene::of(&document, &library, &values);
        let bodies = scene.bodies(&self.engine);
        let (assembly, at, _) = walk(&document, first, &values)?;
        let work = Work { document: &document, library: &library, scene: &scene, bodies: &bodies, assembly, at, poses: assembly.poses(&values), before };
        let items: Vec<Id> = paths.iter().filter_map(|p| p.last().copied()).collect();
        let plan = work.plan(&tool, &items, &values)?;
        if args["preview"] == true {
            let ghosts: Vec<Value> = plan.ghosts.iter().map(|(l, m)| json!({ "leaf": l, "matrix": m })).collect();
            return Ok(Reply::Json(json!({ "ghosts": ghosts, "notes": plan.notes, "facts": plan.facts })));
        }
        let label = match tool {
            Tool::Linear { .. } | Tool::Circular { .. } => "Pattern",
            Tool::Mirror { .. } => "Mirror",
            Tool::Align { .. } => "Align",
            Tool::Distribute { .. } => "Distribute",
            Tool::Between { .. } | Tool::Center { .. } => "Center",
            Tool::Straighten => "Straighten",
            Tool::Turn { .. } => "Turn",
            Tool::Place { .. } => "Move",
        };
        // The new items are the ones of the last command
        let copies = matches!(plan.commands.last(), Some(Command::Copy { .. }));
        let mut state = self.run(&Command::Batch { label: label.into(), commands: plan.commands })?;
        if let Reply::Json(state) = &mut state {
            let made: Vec<Id> = serde_json::from_value(state["touched"].clone()).unwrap_or_default();
            let now = self.document();
            let mine: Vec<Vec<Id>> = made.iter().filter(|id| now.assembly(assembly.id).is_some_and(|a| a.instance(**id).is_some())).map(|id| [before, &[*id]].concat()).collect();
            (state["notes"], state["facts"]) = (json!(plan.notes), plan.facts);
            state["paths"] = if copies { json!(mine) } else { json!(paths) };
        }
        Ok(state)
    }

    /// Mass and centre of the robot and of the chosen items
    pub(crate) fn balance(&self, args: &Value) -> Answer {
        let paths: Vec<Vec<Id>> = if args["paths"].is_null() { vec![] } else { arg(args, "paths")? };
        let document = self.document();
        let (library, (scene, bodies)) = (self.library(), self.whole(&document, &Self::values(args)?));
        let robot = mass::report(&document, &library, &scene, &bodies);
        let (mut kg, mut sum, mut unknown) = (0.0, [0.0; 3], 0);
        for l in scene.leaves.iter().filter(|l| paths.iter().any(|p| l.path.starts_with(p))) {
            let body = bodies[l.shape].as_deref();
            match (mass::mass_of(&scene.shapes[l.shape].origin, body, &document, &library), body) {
                (Some(m), Some(b)) => (kg, sum) = (kg + m, add(sum, scale(l.transform.point(b.solid.center), m))),
                _ => unknown += 1,
            }
        }
        let chosen = (kg > 0.0).then(|| scale(sum, 1.0 / kg));
        Ok(Reply::Json(json!({
            "robot": { "kg": robot.mass_kg, "center": robot.center, "unknown": robot.unknown.len() }, "chosen": { "kg": kg, "center": chosen, "unknown": unknown },
        })))
    }

    /// The steps of the assembly guide with the leaves that they add. An assembly that is used more than once is shown once.
    pub(crate) fn build_steps(&self) -> Answer {
        let document = self.document();
        let scene = Scene::of(&document, &self.library(), &HashMap::new());
        let mut out = vec![];
        for (a, times) in frc_engine::guide::order(&document) {
            // The first use in the robot
            let Some(before) = scene.leaves.iter().find_map(|l| {
                let mut at = document.assembly(document.root)?;
                for n in 0..l.path.len() {
                    if at.id == a.id {
                        return Some(l.path[..n].to_vec());
                    }
                    let Source::Assembly { id } = at.instance(l.path[n])?.source else { return None };
                    at = document.assembly(id)?;
                }
                None
            }) else { continue };
            for (n, s) in frc_engine::guide::steps(a).into_iter().enumerate() {
                let under = |id: &Id| -> Vec<usize> {
                    let path = [&before[..], &[*id]].concat();
                    (0..scene.leaves.len()).filter(|l| scene.leaves[*l].path.starts_with(&path)).collect()
                };
                let name = a.instance(s.items[0]).map_or("", |i| &i.name);
                let on = s.parent.and_then(|p| a.instance(p)).map(|p| &p.name);
                out.push(json!({
                    "assembly": if a.id == document.root { None } else { Some(&a.name) }, "times": times, "name": name, "count": s.items.len(), "on": on, "kind": s.kind,
                    "leaves": s.items.iter().flat_map(under).collect::<Vec<_>>(), "first": n == 0,
                }));
            }
        }
        Ok(Reply::Json(json!({ "steps": out, "leaves": scene.leaves.len() })))
    }
}
