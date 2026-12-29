//! Parts that hit each other while the joints move, what holds a joint that should move, and joints for shafts in bearings.

use crate::mounts::Kind;
use crate::scene::{Origin, Scene};
use crate::works::{Fix, Robot};
use frc_geometry::{Body, near, tree};
use frc_model::math::{Vec3, add, dot, length, scale, sub, unit};
use frc_model::{Assembly, Command, Document, FeatureKind, Id, Joint, JointKind, Source, Transform};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};

/// Less shared volume than this is a press fit, or flat triangles on round faces
pub(crate) const TOUCH_MM3: f64 = 50.0;
/// A point moves at most this far between two positions of one joint
const STEP_MM: f64 = 4.0;
const MOST_STEPS: usize = 720;
/// Positions of each of two joints
const GRID: usize = 32;
/// Positions for three and more joints
const MANY: usize = 1500;

/// A joint that a person can move
#[derive(Clone, Debug, Serialize)]
pub struct Free {
    pub id: Id,
    pub name: String,
    pub kind: JointKind,
    pub range: [f64; 2],
    pub value: f64,
}

/// A joint that a closed chain moves
#[derive(Clone, Debug)]
struct Passive {
    id: Id,
    /// Place of its assembly in the document
    assembly: usize,
    value: f64,
    /// The free joints of its assembly that are in closed chains
    drivers: Vec<usize>,
}

/// The joints of a robot at one position. The numbers of `all` are first the ones of `free` and then the ones of `passive`.
pub(crate) struct Joints<'a> {
    pub document: &'a Document,
    /// Positions of the joints that are not in `free`
    values: HashMap<Id, f64>,
    pub free: Vec<Free>,
    passive: Vec<Passive>,
}

/// One joint above an item, in the coordinates of the robot as it is now
#[derive(Clone, Debug)]
pub(crate) struct Link {
    /// The instances above the joint, and the joint
    key: (Vec<Id>, Id),
    /// Number of the joint that gives the position, see `Joints`
    from: usize,
    base: f64,
    ratio: f64,
    kind: JointKind,
    origin: Vec3,
    axis: Vec3,
}

impl Link {
    pub(crate) fn key(&self) -> &(Vec<Id>, Id) {
        &self.key
    }

    pub(crate) fn line(&self) -> (Vec3, Vec3) {
        (self.origin, self.axis)
    }

    fn motion(&self, by: f64) -> Transform {
        match self.kind {
            JointKind::Fixed => Transform::default(),
            JointKind::Revolute => Transform::turn_about(self.origin, self.axis, (by * self.ratio).to_radians()),
            JointKind::Slider => Transform::translation(scale(self.axis, by * self.ratio)),
        }
    }
}

/// Items that never move against each other
struct Group {
    links: Vec<Link>,
    leaves: Vec<usize>,
}

/// Two items that can meet
pub struct Pair {
    pub a: usize,
    pub b: usize,
    groups: [usize; 2],
    sweep: usize,
}

/// Positions of the joints between two groups
struct Sweep {
    joints: Vec<usize>,
    /// Values of these joints
    positions: Vec<Vec<f64>>,
    /// From the second group to the first one, for each position
    moves: Vec<Transform>,
}

pub struct Plan<'a> {
    robot: &'a Robot<'a>,
    joints: Joints<'a>,
    groups: Vec<Group>,
    sweeps: Vec<Sweep>,
    pub pairs: Vec<Pair>,
    /// Sliders and joints that cannot be tried, because they have no limits
    pub unlimited: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Hit {
    /// Joints that decide about it, with the first position where the parts meet
    pub values: BTreeMap<Id, f64>,
    /// With one joint: all its positions where they meet
    pub ranges: Vec<[f64; 2]>,
    /// Part of the tried positions where they meet
    pub share: f64,
    /// Where they meet, in the coordinates of the robot at this position
    pub point: Vec3,
    /// They meet in the present position too
    pub now: bool,
    /// How far the joints go from the present position, as a part of their ranges
    pub way: f64,
}

impl<'a> Joints<'a> {
    /// The joints that a person can move, and the names of the sliders without limits. `far` is the range of such a slider;
    /// without it they stay where they are.
    pub(crate) fn of(document: &'a Document, values: &HashMap<Id, f64>, far: Option<f64>) -> (Joints<'a>, Vec<String>) {
        let mut out = Joints { document, values: values.clone(), free: vec![], passive: vec![] };
        let mut unlimited = vec![];
        for a in &document.assemblies {
            for j in a.joints.iter().filter(|j| a.is_free(j)) {
                let value = a.value(j, values);
                let range = match (j.limits, j.kind, far) {
                    (Some(l), ..) => l,
                    (None, JointKind::Revolute, _) => [value - 180.0, value + 180.0],
                    (None, _, Some(far)) => [value - far, value + far],
                    _ => {
                        unlimited.push(j.name.clone());
                        continue;
                    }
                };
                if range[1] - range[0] > 1e-9 {
                    out.free.push(Free { id: j.id, name: j.name.clone(), kind: j.kind, range, value });
                }
            }
        }
        for (assembly, a) in document.assemblies.iter().enumerate().filter(|(_, a)| !a.loops.is_empty()) {
            let settled = a.settled(values);
            let drivers: Vec<usize> = out.free.iter().enumerate().filter(|(_, f)| a.loops.iter().any(|l| l.at.contains_key(&f.id))).map(|(n, _)| n).collect();
            let moved = a.joints.iter().filter(|j| a.set_by_chain(j.id));
            out.passive.extend(moved.map(|j| Passive { id: j.id, assembly, value: settled.get(&j.id).copied().unwrap_or(j.value), drivers: drivers.clone() }));
        }
        (out, unlimited)
    }

    pub(crate) fn now(&self) -> Vec<f64> {
        self.free.iter().map(|f| f.value).collect()
    }

    /// The positions of all joints for the positions of the free ones
    pub(crate) fn all(&self, free: &[f64]) -> Vec<f64> {
        let mut out = free.to_vec();
        if !self.passive.is_empty() {
            let values = self.named(free);
            let mut known: Option<(usize, HashMap<Id, f64>)> = None;
            for p in &self.passive {
                if known.as_ref().is_none_or(|k| k.0 != p.assembly) {
                    known = Some((p.assembly, self.document.assemblies[p.assembly].settled(&values)));
                }
                out.push(known.as_ref().and_then(|k| k.1.get(&p.id)).copied().unwrap_or(p.value));
            }
        }
        out
    }

    pub(crate) fn named(&self, free: &[f64]) -> HashMap<Id, f64> {
        let mut values = self.values.clone();
        values.extend(self.free.iter().zip(free).map(|(f, v)| (f.id, *v)));
        values
    }

    /// The free joints that move these links
    pub(crate) fn used<'l>(&self, links: impl Iterator<Item = &'l Link>) -> Vec<usize> {
        let n = self.free.len();
        let mut out: Vec<usize> = links.flat_map(|l| if l.from < n { vec![l.from] } else { self.passive[l.from - n].drivers.clone() }).collect();
        out.sort();
        out.dedup();
        out
    }

    fn number(&self, id: Id) -> Option<usize> {
        self.free.iter().position(|f| f.id == id).or_else(|| Some(self.free.len() + self.passive.iter().position(|p| p.id == id)?))
    }

    /// All joints above an item that are not fixed, from the robot down
    pub(crate) fn links(&self, path: &[Id]) -> Vec<Link> {
        let (mut place, mut out) = (Transform::default(), vec![]);
        let Some(mut a) = self.document.assembly(self.document.root) else { return out };
        for depth in 0..path.len() {
            let poses = a.poses(&self.values);
            let (mut at, mut here) = (path[depth], vec![]);
            while let Some(j) = a.joints.iter().find(|j| j.child == at) {
                if j.kind != JointKind::Fixed && let (master, ratio) = a.master(j)
                    && let Some(from) = self.number(master.id)
                    && let Some(parent) = poses.get(&j.parent)
                {
                    let place = place.then_local(parent);
                    let axis = unit(place.direction(j.axis)).unwrap_or([0.0, 0.0, 1.0]);
                    let base = self.free.get(from).map_or_else(|| self.passive[from - self.free.len()].value, |f| f.value);
                    here.push(Link { key: (path[..depth].to_vec(), j.id), from, base, ratio, kind: j.kind, origin: place.point(j.origin), axis });
                }
                at = j.parent;
            }
            out.extend(here.into_iter().rev());
            place = place.then_local(poses.get(&path[depth]).unwrap_or(&Transform::default()));
            let Some(Source::Assembly { id }) = a.instance(path[depth]).map(|i| &i.source) else { break };
            let Some(next) = self.document.assembly(*id) else { break };
            a = next;
        }
        out
    }
}

/// From the present place of an item to the one with the positions `all` of the joints
pub(crate) fn moved(links: &[Link], all: &[f64]) -> Transform {
    links.iter().fold(Transform::default(), |t, l| t.then_local(&l.motion(all[l.from] - l.base)))
}

pub(crate) fn placed(b: &Body, t: &Transform) -> [Vec3; 2] {
    let half = scale(sub(b.solid.high, b.solid.low), 0.5);
    let middle = t.point(add(b.solid.low, half));
    let axes = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]].map(|v| t.direction(v));
    let wide: Vec3 = std::array::from_fn(|i| (0..3).map(|k| axes[k][i].abs() * half[k]).sum());
    [sub(middle, wide), add(middle, wide)]
}

pub(crate) fn meet(a: &[Vec3; 2], b: &[Vec3; 2]) -> bool {
    (0..3).all(|i| a[0][i] < b[1][i] - 1e-3 && b[0][i] < a[1][i] - 1e-3)
}

/// Shared volume, if the surfaces cross; the place is in the coordinates of `a`. An open surface gives an endless volume.
pub(crate) fn crossing(a: &Body, b: &Body, place: &Transform) -> Option<(f64, Vec3)> {
    let [low, high] = placed(b, place);
    let low: Vec3 = std::array::from_fn(|i| low[i].max(a.solid.low[i]));
    let high: Vec3 = std::array::from_fn(|i| high[i].min(a.solid.high[i]));
    if (0..3).any(|i| high[i] - low[i] < 0.02) {
        return None;
    }
    let point = near::near(a.tree(), b.tree(), place, 0.0)?;
    Some((tree::shared(a.tree(), b.tree(), place, low, high).unwrap_or(f64::INFINITY), point))
}

/// An own part with teeth
pub(crate) fn gears(document: &Document, scene: &Scene, n: usize) -> bool {
    let Origin::Part(id) = scene.shapes[scene.leaves[n].shape].origin else { return false };
    document.part(id).is_some_and(|p| p.features.iter().any(|f| f.enabled && matches!(f.kind, FeatureKind::Gear { .. })))
}

impl<'a> Plan<'a> {
    /// `values` are the present positions, and the scene of `robot` is at them
    pub fn of(robot: &'a Robot<'a>, values: &HashMap<Id, f64>) -> Plan<'a> {
        let (joints, unlimited) = Joints::of(robot.document, values, None);
        let mut groups: Vec<Group> = vec![];
        if !joints.free.is_empty() {
            let mut known: HashMap<Vec<(Vec<Id>, Id)>, usize> = HashMap::new();
            // Leaves with the same instances above them often have the same joints, but only the walk knows it
            for n in robot.shown().filter(|n| robot.body(*n).is_some()) {
                let links = joints.links(&robot.scene.leaves[n].path);
                let g = *known.entry(links.iter().map(|l| l.key.clone()).collect()).or_insert_with(|| {
                    groups.push(Group { links, leaves: vec![] });
                    groups.len() - 1
                });
                groups[g].leaves.push(n);
            }
        }
        let mut plan = Plan { robot, joints, groups, sweeps: vec![], pairs: vec![], unlimited };
        for a in 0..plan.groups.len() {
            for b in a + 1..plan.groups.len() {
                plan.compare(a, b);
            }
        }
        plan
    }

    fn body(&self, n: usize) -> &'a Body {
        self.robot.body(n).expect("only leaves with a body are in a group")
    }

    pub fn free(&self) -> &[Free] {
        &self.joints.free
    }

    /// From the second group to the first one, both as they are now
    fn between(&self, groups: [usize; 2], values: &[f64]) -> Transform {
        let all = self.joints.all(values);
        let [a, b] = groups.map(|g| moved(&self.groups[g].links, &all));
        a.inverse().then_local(&b)
    }

    fn compare(&mut self, a: usize, b: usize) {
        let (la, lb) = (&self.groups[a].links, &self.groups[b].links);
        let same = la.iter().zip(lb).take_while(|(x, y)| x.key == y.key).count();
        let joints = self.joints.used(la[same..].iter().chain(&lb[same..]));
        if joints.is_empty() {
            return;
        }
        let boxes = |g: usize| -> Vec<[Vec3; 2]> { self.groups[g].leaves.iter().map(|n| placed(self.body(*n), &self.robot.scene.leaves[*n].transform)).collect() };
        let (ba, bb) = (boxes(a), boxes(b));
        let positions: Vec<Vec<f64>> = match joints[..] {
            [j] => {
                // A joint of a closed chain can be faster than the joint that moves the chain
                let rates = self.rates(j);
                // The farthest corner decides how far the points move
                let far = [(la, &ba), (lb, &bb)].into_iter().flat_map(|(links, boxes)| links[same..].iter().map(move |l| (l, boxes))).map(|(l, boxes)| {
                    if l.kind == JointKind::Slider {
                        return l.ratio.abs() * rates[l.from];
                    }
                    let corner = |b: &[Vec3; 2], c: usize| -> Vec3 { std::array::from_fn(|i| b[c >> i & 1][i]) };
                    let radius = boxes.iter().flat_map(|b| (0..8).map(move |c| corner(b, c))).map(|p| {
                        let v = sub(p, l.origin);
                        length(sub(v, scale(l.axis, dot(v, l.axis))))
                    });
                    l.ratio.abs().to_radians() * rates[l.from] * radius.fold(0.0, f64::max)
                });
                let [low, high] = self.free()[j].range;
                let steps = ((high - low) * far.sum::<f64>() / STEP_MM).ceil().clamp(8.0, MOST_STEPS as f64) as usize;
                (0..=steps).map(|k| vec![low + (high - low) * k as f64 / steps as f64]).collect()
            }
            [i, j] => {
                let at = |j: usize, k: usize| self.free()[j].range[0] + (self.free()[j].range[1] - self.free()[j].range[0]) * k as f64 / GRID as f64;
                (0..=GRID).flat_map(|x| (0..=GRID).map(move |y| (x, y))).map(|(x, y)| vec![at(i, x), at(j, y)]).collect()
            }
            _ => {
                // Even positions: the parts of n times an irrational number, another one for each joint
                let step = |n: usize| ((n * n + n + 41) as f64).sqrt().fract();
                (0..MANY).map(|k| joints.iter().enumerate().map(|(n, j)| self.free()[*j].range[0] + (self.free()[*j].range[1] - self.free()[*j].range[0]) * (k as f64 * step(n)).fract()).collect()).collect()
            }
        };
        let moves: Vec<Transform> = positions.iter().map(|p| self.between([a, b], &self.all(&joints, p))).collect();
        // Box of all positions of each item, first from the box of the item
        let mut pairs = vec![];
        for (n, own) in self.groups[b].leaves.iter().zip(&bb) {
            let half = scale(sub(own[1], own[0]), 0.5);
            let middle = add(own[0], half);
            let mut all = [[f64::INFINITY; 3], [f64::NEG_INFINITY; 3]];
            for t in &moves {
                let axes = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]].map(|v| t.direction(v));
                let at = t.point(middle);
                for i in 0..3 {
                    let wide: f64 = (0..3).map(|k| axes[k][i].abs() * half[k]).sum();
                    (all[0][i], all[1][i]) = (all[0][i].min(at[i] - wide), all[1][i].max(at[i] + wide));
                }
            }
            pairs.extend(self.groups[a].leaves.iter().zip(&ba).filter(|(_, b)| meet(b, &all)).map(|(m, _)| (*m, *n)));
        }
        let sweep = self.sweeps.len();
        let turning = |links: &[Link]| links.last().filter(|l| l.kind == JointKind::Revolute).map(|l| l.axis);
        let parallel = turning(la).zip(turning(lb)).is_some_and(|(x, y)| dot(x, y).abs() > 0.999);
        let gear = |n: usize| gears(self.robot.document, self.robot.scene, n);
        // The teeth of gears go into each other; the check of the gears looks at them
        self.pairs.extend(pairs.into_iter().filter(|(m, n)| !(parallel && gear(*m) && gear(*n))).map(|(m, n)| Pair { a: m, b: n, groups: [a, b], sweep }));
        self.sweeps.push(Sweep { joints, positions, moves });
    }

    /// Largest speed of each joint while the free joint `j` moves with the speed 1
    fn rates(&self, j: usize) -> Vec<f64> {
        let n = self.joints.free.len();
        let mut out: Vec<f64> = vec![1.0; n + self.joints.passive.len()];
        if out.len() > n {
            let [low, high] = self.joints.free[j].range;
            let mut at = self.joints.now();
            let mut last: Option<Vec<f64>> = None;
            for k in 0..=72 {
                at[j] = low + (high - low) * k as f64 / 72.0;
                let next = self.joints.all(&at);
                if let Some(last) = &last {
                    for i in n..out.len() {
                        out[i] = out[i].max((next[i] - last[i]).abs() * 72.0 / (high - low));
                    }
                }
                last = Some(next);
            }
        }
        out
    }

    /// The free joints, with some of them changed
    fn all(&self, joints: &[usize], values: &[f64]) -> Vec<f64> {
        let mut out = self.joints.now();
        for (j, v) in joints.iter().zip(values) {
            out[*j] = *v;
        }
        out
    }

    /// Number of positions that are tried
    pub fn positions(&self) -> usize {
        self.sweeps.iter().map(|s| s.positions.len()).sum()
    }

    /// The same number for a pair with the same shapes, places and joints, so its old answer is right
    pub fn key(&self, pair: &Pair, shapes: &[u64]) -> u64 {
        let mut h = DefaultHasher::new();
        let number = |v: f64, h: &mut DefaultHasher| ((v * 1e6).round() as i64).hash(h);
        for n in [pair.a, pair.b] {
            let l = &self.robot.scene.leaves[n];
            shapes[l.shape].hash(&mut h);
            l.transform.at.iter().chain(&l.transform.rotation).for_each(|v| number(*v, &mut h));
        }
        for g in pair.groups {
            for l in &self.groups[g].links {
                l.kind.hash(&mut h);
                l.origin.iter().chain(&l.axis).chain([&l.ratio, &l.base]).for_each(|v| number(*v, &mut h));
                for f in self.joints.used(std::iter::once(l)).into_iter().map(|n| &self.free()[n]) {
                    f.id.hash(&mut h);
                    f.range.iter().chain([&f.value]).for_each(|v| number(*v, &mut h));
                }
                if let Some(p) = l.from.checked_sub(self.free().len()).map(|n| &self.joints.passive[n]) {
                    let a = &self.robot.document.assemblies[p.assembly];
                    let links = a.joints.iter().map(|j| (j.id, j.parent, j.child, j.origin, j.axis, j.follows));
                    serde_json::to_string(&(&a.loops, links.collect::<Vec<_>>())).unwrap_or_default().hash(&mut h);
                }
            }
            7u8.hash(&mut h);
        }
        h.finish()
    }

    /// Goes through all positions for one pair
    pub fn examine(&self, pair: &Pair) -> Option<Hit> {
        let sweep = &self.sweeps[pair.sweep];
        let (a, b) = (self.body(pair.a), self.body(pair.b));
        let (pa, pb) = (self.robot.scene.leaves[pair.a].transform, self.robot.scene.leaves[pair.b].transform);
        let back = pa.inverse();
        let place = |t: &Transform| back.then_local(t).then_local(&pb);
        // What is shared in the drawing is meant so
        let drawn = crossing(a, b, &place(&Transform::default()));
        let before = drawn.map_or(0.0, |d| d.0);
        let most = if before.is_finite() { before * 1.05 + TOUCH_MM3 } else { return None };
        let bad = |t: &Transform| crossing(a, b, &place(t)).filter(|(v, _)| *v > most);
        let own = [a.solid.low, a.solid.high];
        // Parts that slide or turn in each other cross at many positions with the same volume
        let (mut quiet, mut wait) = (0, 0);
        let mut hits: Vec<usize> = vec![];
        for (k, t) in sweep.moves.iter().enumerate() {
            if wait > 0 {
                wait -= 1;
                continue;
            }
            let t = place(t);
            if !meet(&placed(b, &t), &own) {
                continue;
            }
            match crossing(a, b, &t) {
                Some((v, _)) if v > most => {
                    quiet = 0;
                    hits.push(k);
                }
                Some(_) => {
                    quiet += 1;
                    wait = (quiet / 6).min(3);
                }
                None => {}
            }
        }
        let now = self.joints.now();
        let way = |p: &[f64]| sweep.joints.iter().zip(p).map(|(j, v)| ((v - now[*j]) / (self.free()[*j].range[1] - self.free()[*j].range[0])).powi(2)).sum::<f64>().sqrt();
        let nearest = *hits.iter().min_by(|x, y| way(&sweep.positions[**x]).total_cmp(&way(&sweep.positions[**y])))?;
        let start: Vec<f64> = sweep.joints.iter().map(|j| now[*j]).collect();
        // The place between a position that is free and one that is not. The first touch counts, if nothing touches in the drawing.
        let touch = |t: &Transform| if drawn.is_none() { crossing(a, b, &place(t)).is_some() } else { bad(t).is_some() };
        let edge = |mut free: Vec<f64>, mut hit: Vec<f64>| {
            for _ in 0..14 {
                let middle: Vec<f64> = free.iter().zip(&hit).map(|(x, y)| (x + y) / 2.0).collect();
                if touch(&self.between(pair.groups, &self.all(&sweep.joints, &middle))) { hit = middle } else { free = middle }
            }
            hit
        };
        let mut ranges = vec![];
        let first = if sweep.joints.len() == 1 {
            let at = |k: usize| sweep.positions[k].clone();
            let mut from = 0;
            while from < hits.len() {
                let mut to = from;
                while to + 1 < hits.len() && hits[to + 1] - hits[to] <= 4 {
                    to += 1;
                }
                let low = if hits[from] == 0 { at(0) } else { edge(at(hits[from] - 1), at(hits[from])) };
                let high = if hits[to] + 1 == sweep.positions.len() { at(hits[to]) } else { edge(at(hits[to] + 1), at(hits[to])) };
                ranges.push([low[0], high[0]]);
                from = to + 1;
            }
            let v = start[0];
            let best = ranges.iter().map(|[low, high]| v.clamp(*low, *high)).min_by(|x, y| (x - v).abs().total_cmp(&(y - v).abs()))?;
            vec![best]
        } else {
            edge(start.clone(), sweep.positions[nearest].clone())
        };
        let values = self.all(&sweep.joints, &first);
        let point = crossing(a, b, &place(&self.between(pair.groups, &values))).or_else(|| bad(&sweep.moves[nearest])).map(|h| h.1).unwrap_or_default();
        let to_world = moved(&self.groups[pair.groups[0]].links, &self.joints.all(&values)).then_local(&pa);
        Some(Hit {
            values: sweep.joints.iter().zip(&first).map(|(j, v)| (self.free()[*j].id, *v)).collect(),
            ranges,
            share: hits.len() as f64 / sweep.positions.len() as f64,
            point: to_world.point(point),
            now: way(&first) < 1e-6,
            way: way(&first),
        })
    }
}

/// Why something does not move, or what stops it
#[derive(Clone, Debug, Serialize)]
pub struct Reason {
    pub code: &'static str,
    pub items: Vec<Vec<Id>>,
    pub args: Vec<Value>,
    pub joint: Option<Id>,
    pub fix: Option<Fix>,
}

fn reason(code: &'static str) -> Reason {
    Reason { code, items: vec![], args: vec![], joint: None, fix: None }
}

/// Goes from an item up to the first joint that moves it, and tells what holds this joint
pub fn why(robot: &Robot, path: &[Id], values: &HashMap<Id, f64>) -> Vec<Reason> {
    let mut out = vec![];
    let mut chain: Vec<String> = vec![];
    let mut found = None;
    let name = |a: &Assembly, id: Id| a.instance(id).map_or(String::new(), |i| i.name.clone());
    'up: for depth in (0..path.len()).rev() {
        let Some(a) = robot.assembly(&path[..depth]) else { return out };
        let mut at = path[depth];
        chain.push(name(a, at));
        while let Some(j) = a.joints.iter().find(|j| j.child == at) {
            if j.kind != JointKind::Fixed {
                found = Some((depth, a, j));
                break 'up;
            }
            at = j.parent;
            chain.push(name(a, at));
        }
    }
    let Some((depth, a, j)) = found else {
        let suggested = suggest(robot).into_iter().find(|s| s.items[0].starts_with(path) || path.starts_with(&s.items[0]));
        out.push(Reason { items: vec![path.to_vec()], args: vec![json!(chain.join(" → "))], fix: suggested.map(|s| s.fix), ..reason(if chain.len() > 1 { "only_fixed" } else { "no_joint" }) });
        return out;
    };
    let with = |code| Reason { joint: Some(j.id), ..reason(code) };
    if chain.len() > 1 {
        out.push(Reason { args: vec![json!(chain.join(" → ")), json!(j.name)], ..with("carried") });
    }
    if let Some(f) = j.follows {
        let first = Some(a.master(j).0);
        let free = Command::PutJoint { assembly: a.id, joint: Joint { follows: None, value: a.value(j, values), ..j.clone() } };
        out.push(Reason { args: vec![json!(j.name), json!(first.map(|f| &f.name)), json!(f.ratio)], fix: j.limits.is_none().then_some(Fix { label: "Let it move alone", command: free }), ..with("follows") });
    }
    if let Some(l) = a.loops.iter().find(|l| l.sets.contains(&j.id)) {
        let first: Vec<&str> = a.joints.iter().filter(|x| l.at.contains_key(&x.id) && a.is_free(x)).map(|x| &*x.name).collect();
        out.push(Reason { args: vec![json!(j.name), json!(l.name), json!(first.join(", "))], ..with("chain") });
    }
    let value = a.value(j, values);
    if let Some([low, high]) = j.limits.filter(|_| a.is_free(j)) {
        if high - low < 1e-6 {
            out.push(Reason { args: vec![json!(j.name), json!(low)], ..with("no_range") });
        } else if value - low < 1e-6 || high - value < 1e-6 {
            out.push(Reason { args: vec![json!(j.name), json!(value), json!(low), json!(high)], ..with("at_end") });
        }
    }

    // Everything below the joint, and everything else
    let below: HashSet<Id> = a.with_children(j.child).into_iter().collect();
    let moving = |n: usize| robot.scene.leaves[n].path.starts_with(&path[..depth]) && robot.scene.leaves[n].path.get(depth).is_some_and(|id| below.contains(id));
    let mut place = Transform::default();
    for (k, id) in path[..depth].iter().enumerate() {
        place = place.then_local(robot.assembly(&path[..k]).and_then(|a| a.poses(values).get(id).copied()).as_ref().unwrap_or(&Transform::default()));
    }
    let place = place.then_local(a.poses(values).get(&j.parent).unwrap_or(&Transform::default()));
    let (origin, axis) = (place.point(j.origin), unit(place.direction(j.axis)).unwrap_or([0.0, 0.0, 1.0]));

    // A pin goes through both sides and is not on the axis
    for n in robot.shown() {
        let l = &robot.scene.leaves[n];
        let pin = match (robot.component(n).filter(|c| c.category == "fastener"), robot.longest(n).filter(|_| robot.is_shaft(n))) {
            (Some(c), _) => c.number("lengthMm").zip(c.number("threadDiameterMm")).map(|(long, d)| (l.transform.at, l.transform.direction([0.0, 0.0, 1.0]), long, d)),
            (_, Some(m)) => Some((m.frame.origin, m.frame.z, m.depth, m.size)),
            _ => None,
        };
        let Some((from, way, long, size)) = pin else { continue };
        let v = sub(from, origin);
        if j.kind == JointKind::Revolute && dot(way, axis).abs() > 0.999 && length(sub(v, scale(axis, dot(v, axis)))) < 0.5 {
            continue;
        }
        let holds = |m: &usize| {
            *m != n && robot.mounts[*m].iter().any(|h| {
                let v = sub(h.middle(), from);
                let along = dot(v, way);
                h.kind == Kind::Hole && h.size > size - 0.8 && h.size < size + 1.5 && dot(h.frame.z, way).abs() > 0.999 && length(sub(v, scale(way, along))) < 0.8 && (-long..0.0).contains(&along)
            })
        };
        let sides: Vec<usize> = robot.shown().filter(holds).collect();
        if let (Some(x), Some(y)) = (sides.iter().find(|m| moving(**m)), sides.iter().find(|m| !moving(**m))) {
            let items = [n, *x, *y].map(|n| robot.path(n)).to_vec();
            out.push(Reason { items, args: [n, *x, *y].iter().map(|n| json!(robot.name(*n))).collect(), ..with("pin") });
        }
    }

    // A small step in both directions
    let boxes: Vec<(usize, [Vec3; 2])> = robot.shown().filter_map(|n| Some((n, placed(robot.body(n)?, &robot.scene.leaves[n].transform)))).collect();
    let far = boxes.iter().filter(|b| moving(b.0)).map(|b| length(sub(scale(add(b.1[0], b.1[1]), 0.5), origin)) + length(sub(b.1[1], b.1[0])) / 2.0).fold(1.0, f64::max);
    let step = if j.kind == JointKind::Slider { 1.0 } else { (2.0 / far).to_degrees() };
    let mut blocked = [false; 2];
    for (side, by) in [step, -step].into_iter().enumerate() {
        let t = match j.kind {
            JointKind::Revolute => Transform::turn_about(origin, axis, by.to_radians()),
            _ => Transform::translation(scale(axis, by)),
        };
        let mut worst: Option<(f64, usize, usize)> = None;
        for (m, own) in boxes.iter().filter(|b| moving(b.0)) {
            let Some(b) = robot.body(*m) else { continue };
            let after = t.then_local(&robot.scene.leaves[*m].transform);
            let wide = [std::array::from_fn(|i| own[0][i] - 3.0), std::array::from_fn(|i| own[1][i] + 3.0)];
            for (n, _) in boxes.iter().filter(|(n, x)| !moving(*n) && meet(x, &wide)) {
                let Some(o) = robot.body(*n) else { continue };
                let gears = |n: usize| robot.part(n).is_some_and(|p| p.features.iter().any(|f| matches!(f.kind, FeatureKind::Gear { .. })));
                if gears(*n) && gears(*m) {
                    continue;
                }
                let back = robot.scene.leaves[*n].transform.inverse();
                let volume = |t: &Transform| crossing(o, b, &back.then_local(t)).map_or(0.0, |c| c.0);
                let after = volume(&after);
                if after > TOUCH_MM3 {
                    let grown = after - volume(&robot.scene.leaves[*m].transform);
                    if grown > TOUCH_MM3 && worst.is_none_or(|w| grown > w.0) {
                        worst = Some((grown, *m, *n));
                    }
                }
            }
        }
        if let Some((_, m, n)) = worst {
            blocked[side] = true;
            out.push(Reason { items: vec![robot.path(m), robot.path(n)], args: vec![json!(robot.name(m)), json!(robot.name(n)), json!(j.name)], ..with(if side == 0 { "stops_up" } else { "stops_down" }) });
        }
    }
    if !out.iter().any(|r| matches!(r.code, "no_range" | "pin" | "follows" | "chain")) && blocked != [true, true] {
        let range = j.limits.map(|l| (json!(l[0]), json!(l[1])));
        let args = [vec![json!(j.name)], range.map(|r| vec![r.0, r.1]).unwrap_or_default()].concat();
        out.push(Reason { args, ..with(if j.limits.is_some() { "can_move" } else { "can_move_freely" }) });
    }
    out
}

/// A joint that the drawing asks for
#[derive(Clone, Debug, Serialize)]
pub struct Suggestion {
    pub items: Vec<Vec<Id>>,
    pub args: Vec<Value>,
    pub fix: Fix,
}

/// A shaft in two bearings turns, and everything with its hex bore turns with it
pub fn suggest(robot: &Robot) -> Vec<Suggestion> {
    let mut out = vec![];
    for n in robot.shown().filter(|n| robot.is_shaft(*n)) {
        let path = &robot.scene.leaves[n].path;
        let (Some((shaft, before)), Some(m)) = (path.split_last(), robot.longest(n)) else { continue };
        let Some(a) = robot.assembly(before) else { continue };
        let beside = |o: usize| robot.scene.leaves[o].path.len() == path.len() && robot.scene.leaves[o].path.starts_with(before);
        let seats: Vec<(usize, f64)> = robot.seats(n, m).into_iter().filter(|s| beside(s.0)).collect();
        if seats.len() < 2 || seats[seats.len() - 1].1 - seats[0].1 < 3.0 {
            continue;
        }
        let up = |mut at: Id| {
            let mut all = vec![at];
            while let Some(j) = a.joints.iter().find(|j| j.child == at) {
                at = j.parent;
                all.push(at);
            }
            all
        };
        let above = up(*shaft);
        // It turns already
        if a.joints.iter().any(|j| j.kind != JointKind::Fixed && above.contains(&j.child)) {
            continue;
        }
        let poses = a.poses(&HashMap::new());
        let last = |o: usize| robot.scene.leaves[o].path[path.len() - 1];
        let held = a.joints.iter().find(|j| j.child == *shaft);
        // A bearing that hangs on the shaft would make a circle
        let Some(parent) = held.map(|j| j.parent).or_else(|| seats.iter().map(|s| last(s.0)).find(|id| !up(*id).contains(shaft))) else { continue };
        let Some(pose) = poses.get(&parent) else { continue };
        let Some(own) = poses.get(shaft) else { continue };
        // From the coordinates of the robot to the ones of the assembly, by the shaft itself
        let local = own.then_local(&robot.scene.leaves[n].transform.inverse());
        let into = pose.inverse().then_local(&local);
        let (origin, axis) = (into.point(m.frame.origin), into.direction(m.frame.z));
        let clean = |v: Vec3| v.map(|x| (x * 1e6).round() / 1e6);
        let base = Joint { kind: JointKind::Revolute, name: format!("{} turns", robot.name(n)), origin: clean(origin), axis: clean(axis), ..Joint::fixed(parent, *shaft) };
        let joint = Joint { id: held.map_or(base.id, |j| j.id), ..base };
        let mut commands = vec![Command::PutJoint { assembly: a.id, joint }];
        let mut items = vec![robot.path(n), robot.path(seats[0].0), robot.path(seats[seats.len() - 1].0)];
        let mut names = vec![];
        for o in robot.shown().filter(|o| *o != n && beside(*o) && !robot.is(*o, "bearing")) {
            let on = robot.mounts[o].iter().any(|h| h.kind == Kind::Hole && h.hex && m.hex && m.same_axis(h, 0.3) && (h.size - m.size).abs() < 0.5 && (-m.depth..=0.0).contains(&m.away(h.middle()).1));
            if on && !a.joints.iter().any(|j| j.child == last(o)) && matches!(a.instance(last(o)).map(|i| &i.source), Some(Source::Part { .. } | Source::Component { .. })) {
                commands.push(Command::PutJoint { assembly: a.id, joint: Joint::fixed(*shaft, last(o)) });
                items.push(robot.path(o));
                names.push(robot.name(o));
            }
        }
        let args = vec![json!(robot.name(n)), json!(seats.len()), json!(names.len())];
        let command = Command::Batch { label: "Let a shaft turn".into(), commands };
        out.push(Suggestion { items, args, fix: Fix { label: "Let it turn", command } });
    }
    out
}
