//! Parts that hit each other while the joints move, what holds a joint that should move, and joints for shafts in bearings.

use crate::mounts::Kind;
use crate::works::{Fix, Robot};
use frc_geometry::{Body, near, tree};
use frc_model::math::{Vec3, add, dot, length, scale, sub, unit};
use frc_model::{Assembly, Command, FeatureKind, Id, Joint, JointKind, Source, Transform};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};

/// Less shared volume than this is a press fit, or flat triangles on round faces
const TOUCH_MM3: f64 = 50.0;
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

/// One joint above an item, in the coordinates of the robot as it is now
#[derive(Clone, Debug)]
pub(crate) struct Link {
    /// The instances above the joint, and the joint
    key: (Vec<Id>, Id),
    pub(crate) free: usize,
    ratio: f64,
    kind: JointKind,
    origin: Vec3,
    axis: Vec3,
}

impl Link {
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
    pub free: Vec<Free>,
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

/// The joints that a person can move, and the names of the ones without limits
pub(crate) fn joints(robot: &Robot, values: &HashMap<Id, f64>) -> (Vec<Free>, Vec<String>) {
    let mut free = vec![];
    let mut unlimited = vec![];
    for (a, j) in robot.document.assemblies.iter().flat_map(|a| a.joints.iter().map(move |j| (a, j))) {
        if j.kind == JointKind::Fixed || j.follows.is_some() || free.iter().any(|f: &Free| f.id == j.id) {
            continue;
        }
        let value = a.value(j, values);
        let range = match (j.limits, j.kind) {
            (Some(l), _) => l,
            (None, JointKind::Revolute) => [value - 180.0, value + 180.0],
            _ => {
                unlimited.push(j.name.clone());
                continue;
            }
        };
        if range[1] - range[0] > 1e-9 {
            free.push(Free { id: j.id, name: j.name.clone(), kind: j.kind, range, value });
        }
    }
    (free, unlimited)
}

/// All joints above a leaf that are not fixed, from the robot down
pub(crate) fn links(robot: &Robot, n: usize, free: &[Free], values: &HashMap<Id, f64>) -> Vec<Link> {
    let path = &robot.scene.leaves[n].path;
    let (mut place, mut out) = (Transform::default(), vec![]);
    for depth in 0..path.len() {
        let Some(a) = robot.assembly(&path[..depth]) else { break };
        let poses = a.poses(values);
        let (mut at, mut here) = (path[depth], vec![]);
        while let Some(j) = a.joints.iter().find(|j| j.child == at) {
            if let Some((driver, ratio)) = (j.kind != JointKind::Fixed).then(|| driver(a, j)).flatten()
                && let Some(k) = free.iter().position(|f| f.id == driver)
                && let Some(parent) = poses.get(&j.parent)
            {
                let place = place.then_local(parent);
                let axis = unit(place.direction(j.axis)).unwrap_or([0.0, 0.0, 1.0]);
                here.push(Link { key: (path[..depth].to_vec(), j.id), free: k, ratio, kind: j.kind, origin: place.point(j.origin), axis });
            }
            at = j.parent;
        }
        out.extend(here.into_iter().rev());
        place = place.then_local(poses.get(&path[depth]).unwrap_or(&Transform::default()));
    }
    out
}

/// The joint that a joint follows in the end, with the ratio
fn driver(a: &Assembly, j: &Joint) -> Option<(Id, f64)> {
    let (mut at, mut ratio) = (j, 1.0);
    for _ in 0..=a.joints.len() {
        let Some(f) = at.follows else { return Some((at.id, ratio)) };
        (at, ratio) = (a.joints.iter().find(|j| j.id == f.joint)?, ratio * f.ratio);
    }
    None
}

pub(crate) fn moved(links: &[Link], free: &[Free], values: &[f64]) -> Transform {
    links.iter().fold(Transform::default(), |t, l| t.then_local(&l.motion(values[l.free] - free[l.free].value)))
}

fn placed(b: &Body, t: &Transform) -> [Vec3; 2] {
    let half = scale(sub(b.solid.high, b.solid.low), 0.5);
    let middle = t.point(add(b.solid.low, half));
    let axes = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]].map(|v| t.direction(v));
    let wide: Vec3 = std::array::from_fn(|i| (0..3).map(|k| axes[k][i].abs() * half[k]).sum());
    [sub(middle, wide), add(middle, wide)]
}

fn meet(a: &[Vec3; 2], b: &[Vec3; 2]) -> bool {
    (0..3).all(|i| a[0][i] < b[1][i] - 1e-3 && b[0][i] < a[1][i] - 1e-3)
}

/// Shared volume, if the surfaces cross; the place is in the coordinates of `a`. An open surface gives an endless volume.
fn crossing(a: &Body, b: &Body, place: &Transform) -> Option<(f64, Vec3)> {
    let [low, high] = placed(b, place);
    let low: Vec3 = std::array::from_fn(|i| low[i].max(a.solid.low[i]));
    let high: Vec3 = std::array::from_fn(|i| high[i].min(a.solid.high[i]));
    if (0..3).any(|i| high[i] - low[i] < 0.02) {
        return None;
    }
    let point = near::near(a.tree(), b.tree(), place, 0.0)?;
    Some((tree::shared(a.tree(), b.tree(), place, low, high).unwrap_or(f64::INFINITY), point))
}

impl<'a> Plan<'a> {
    /// `values` are the present positions, and the scene of `robot` is at them
    pub fn of(robot: &'a Robot<'a>, values: &HashMap<Id, f64>) -> Plan<'a> {
        let (free, unlimited) = joints(robot, values);
        let mut groups: Vec<Group> = vec![];
        if !free.is_empty() {
            let mut known: HashMap<Vec<(Vec<Id>, Id)>, usize> = HashMap::new();
            // Leaves with the same instances above them often have the same joints, but only the walk knows it
            for n in robot.shown().filter(|n| robot.body(*n).is_some()) {
                let links = links(robot, n, &free, values);
                let g = *known.entry(links.iter().map(|l| l.key.clone()).collect()).or_insert_with(|| {
                    groups.push(Group { links, leaves: vec![] });
                    groups.len() - 1
                });
                groups[g].leaves.push(n);
            }
        }
        let mut plan = Plan { robot, free, groups, sweeps: vec![], pairs: vec![], unlimited };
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

    fn now(&self) -> Vec<f64> {
        self.free.iter().map(|f| f.value).collect()
    }

    /// From the second group to the first one, both as they are now
    fn between(&self, groups: [usize; 2], values: &[f64]) -> Transform {
        let [a, b] = groups.map(|g| moved(&self.groups[g].links, &self.free, values));
        a.inverse().then_local(&b)
    }

    fn compare(&mut self, a: usize, b: usize) {
        let (la, lb) = (&self.groups[a].links, &self.groups[b].links);
        let same = la.iter().zip(lb).take_while(|(x, y)| x.key == y.key).count();
        let mut joints: Vec<usize> = la[same..].iter().chain(&lb[same..]).map(|l| l.free).collect();
        joints.sort();
        joints.dedup();
        if joints.is_empty() {
            return;
        }
        let boxes = |g: usize| -> Vec<[Vec3; 2]> { self.groups[g].leaves.iter().map(|n| placed(self.body(*n), &self.robot.scene.leaves[*n].transform)).collect() };
        let (ba, bb) = (boxes(a), boxes(b));
        let positions: Vec<Vec<f64>> = match joints[..] {
            [j] => {
                // The farthest corner decides how far the points move
                let far = [(la, &ba), (lb, &bb)].into_iter().flat_map(|(links, boxes)| links[same..].iter().map(move |l| (l, boxes))).map(|(l, boxes)| {
                    if l.kind == JointKind::Slider {
                        return l.ratio.abs();
                    }
                    let corner = |b: &[Vec3; 2], c: usize| -> Vec3 { std::array::from_fn(|i| b[c >> i & 1][i]) };
                    let radius = boxes.iter().flat_map(|b| (0..8).map(move |c| corner(b, c))).map(|p| {
                        let v = sub(p, l.origin);
                        length(sub(v, scale(l.axis, dot(v, l.axis))))
                    });
                    l.ratio.abs().to_radians() * radius.fold(0.0, f64::max)
                });
                let [low, high] = self.free[j].range;
                let steps = ((high - low) * far.sum::<f64>() / STEP_MM).ceil().clamp(8.0, MOST_STEPS as f64) as usize;
                (0..=steps).map(|k| vec![low + (high - low) * k as f64 / steps as f64]).collect()
            }
            [i, j] => {
                let at = |j: usize, k: usize| self.free[j].range[0] + (self.free[j].range[1] - self.free[j].range[0]) * k as f64 / GRID as f64;
                (0..=GRID).flat_map(|x| (0..=GRID).map(move |y| (x, y))).map(|(x, y)| vec![at(i, x), at(j, y)]).collect()
            }
            _ => {
                // Even positions: the parts of n times an irrational number, another one for each joint
                let step = |n: usize| ((n * n + n + 41) as f64).sqrt().fract();
                (0..MANY).map(|k| joints.iter().enumerate().map(|(n, j)| self.free[*j].range[0] + (self.free[*j].range[1] - self.free[*j].range[0]) * (k as f64 * step(n)).fract()).collect()).collect()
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
        let gear = |n: usize| self.robot.part(n).is_some_and(|p| p.features.iter().any(|f| f.enabled && matches!(f.kind, FeatureKind::Gear { .. })));
        // The teeth of gears go into each other; the check of the gears looks at them
        self.pairs.extend(pairs.into_iter().filter(|(m, n)| !(parallel && gear(*m) && gear(*n))).map(|(m, n)| Pair { a: m, b: n, groups: [a, b], sweep }));
        self.sweeps.push(Sweep { joints, positions, moves });
    }

    /// All values, with some of them changed
    fn all(&self, joints: &[usize], values: &[f64]) -> Vec<f64> {
        let mut out = self.now();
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
                let f = &self.free[l.free];
                (f.id, l.kind == JointKind::Slider).hash(&mut h);
                l.origin.iter().chain(&l.axis).chain(&f.range).chain([&l.ratio, &f.value]).for_each(|v| number(*v, &mut h));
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
        let now = self.now();
        let way = |p: &[f64]| sweep.joints.iter().zip(p).map(|(j, v)| ((v - now[*j]) / (self.free[*j].range[1] - self.free[*j].range[0])).powi(2)).sum::<f64>().sqrt();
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
        let to_world = moved(&self.groups[pair.groups[0]].links, &self.free, &values).then_local(&pa);
        Some(Hit {
            values: sweep.joints.iter().zip(&first).map(|(j, v)| (self.free[*j].id, *v)).collect(),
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
        let first = driver(a, j).and_then(|d| a.joints.iter().find(|x| x.id == d.0));
        let free = Command::PutJoint { assembly: a.id, joint: Joint { follows: None, value: a.value(j, values), ..j.clone() } };
        out.push(Reason { args: vec![json!(j.name), json!(first.map(|f| &f.name)), json!(f.ratio)], fix: j.limits.is_none().then_some(Fix { label: "Let it move alone", command: free }), ..with("follows") });
    }
    let value = a.value(j, values);
    if let Some([low, high]) = j.limits.filter(|_| j.follows.is_none()) {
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
    if !out.iter().any(|r| matches!(r.code, "no_range" | "pin" | "follows")) && blocked != [true, true] {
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
