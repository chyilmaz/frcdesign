//! The robot for the routes: every item in a tree of boxes for fast rays, and the groups of items that move together.

use crate::Scene;
use frc_geometry::Body;
use frc_model::math::{Vec3, sub};
use frc_model::{Document, Id, Joint, JointKind, Source, Transform};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Runs `f` for each item on several threads and keeps the order
pub fn each<T: Sync, R: Send>(items: &[T], f: impl Fn(usize, &T) -> R + Sync) -> Vec<R> {
    const PIECE: usize = 32;
    let next = AtomicUsize::new(0);
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).min(8).min(items.len().div_ceil(PIECE));
    let work = || {
        let mut out = vec![];
        loop {
            let from = next.fetch_add(PIECE, Ordering::Relaxed);
            if from >= items.len() {
                return out;
            }
            let to = (from + PIECE).min(items.len());
            out.push((from, items[from..to].iter().enumerate().map(|(i, t)| f(from + i, t)).collect::<Vec<R>>()));
        }
    };
    let mut pieces = if threads < 2 {
        work()
    } else {
        std::thread::scope(|s| (0..threads).map(|_| s.spawn(work)).collect::<Vec<_>>().into_iter().flat_map(|t| t.join().unwrap()).collect())
    };
    pieces.sort_by_key(|p| p.0);
    pieces.into_iter().flat_map(|p| p.1).collect()
}

pub type Bounds = (Vec3, Vec3);

struct Cell {
    bounds: Bounds,
    /// First item of a leaf, or the second child; the first child is the next cell
    at: usize,
    count: usize,
}

pub struct World<'a> {
    pub scene: &'a Scene,
    bodies: Vec<Option<&'a Body>>,
    back: Vec<Transform>,
    pub bounds: Vec<Option<Bounds>>,
    order: Vec<usize>,
    cells: Vec<Cell>,
    pub group: Vec<usize>,
    pub floor: f64,
}

/// A small screw or rivet does not stop a wire
fn small(b: &Body) -> bool {
    let mut size: Vec3 = sub(b.solid.high, b.solid.low);
    size.sort_by(f64::total_cmp);
    size[2] < 45.0 && size[1] < 14.0
}

fn around(b: &Body, t: &Transform) -> Bounds {
    let mut out = ([f64::MAX; 3], [f64::MIN; 3]);
    for n in 0..8 {
        let p = t.point([0, 1, 2].map(|i| if n >> i & 1 == 0 { b.solid.low[i] } else { b.solid.high[i] }));
        for i in 0..3 {
            (out.0[i], out.1[i]) = (out.0[i].min(p[i]), out.1[i].max(p[i]));
        }
    }
    out
}

impl<'a> World<'a> {
    pub fn new(scene: &'a Scene, bodies: &'a [Option<Arc<Body>>], group: Vec<usize>) -> World<'a> {
        let bodies: Vec<Option<&Body>> = scene.leaves.iter().map(|l| bodies[l.shape].as_deref()).collect();
        let bounds: Vec<Option<Bounds>> = scene.leaves.iter().zip(&bodies).map(|(l, b)| Some(around((*b)?, &l.transform))).collect();
        let order: Vec<usize> = (0..scene.leaves.len()).filter(|i| !scene.leaves[*i].hidden && bodies[*i].is_some_and(|b| !small(b))).collect();
        let floor = bounds.iter().flatten().map(|b| b.0[2]).fold(f64::MAX, f64::min);
        let back = scene.leaves.iter().map(|l| l.transform.inverse()).collect();
        let mut out = World { scene, bodies, back, bounds, order: vec![], cells: vec![], group, floor };
        let mut order = order;
        let count = order.len();
        if count > 0 {
            out.split(&mut order, 0, count);
        }
        out.order = order;
        out
    }

    fn split(&mut self, all: &mut [usize], from: usize, to: usize) {
        let part = &mut all[from..to];
        let mut bounds = ([f64::MAX; 3], [f64::MIN; 3]);
        for i in part.iter() {
            let b = self.bounds[*i].unwrap();
            for k in 0..3 {
                (bounds.0[k], bounds.1[k]) = (bounds.0[k].min(b.0[k]), bounds.1[k].max(b.1[k]));
            }
        }
        let me = self.cells.len();
        self.cells.push(Cell { bounds, at: from, count: to - from });
        if to - from <= 2 {
            return;
        }
        let axis = (0..3).max_by(|a, b| (bounds.1[*a] - bounds.0[*a]).total_cmp(&(bounds.1[*b] - bounds.0[*b]))).unwrap();
        let half = part.len() / 2;
        let middle = |i: &usize| self.bounds[*i].map_or(0.0, |b| b.0[axis] + b.1[axis]);
        part.select_nth_unstable_by(half, |a, b| middle(a).total_cmp(&middle(b)));
        self.cells[me].count = 0;
        self.split(all, from, from + half);
        self.cells[me].at = self.cells.len();
        self.split(all, from + half, to);
    }

    /// The first item with material between the two points, of the items that `counts` accepts
    pub fn hit(&self, a: Vec3, b: Vec3, counts: impl Fn(usize) -> bool) -> Option<usize> {
        if self.cells.is_empty() {
            return None;
        }
        let way = sub(b, a);
        let turned = way.map(|v| 1.0 / v);
        let meets = |(low, high): &Bounds| {
            let mut span = [0.0f64, 1.0f64];
            for i in 0..3 {
                if way[i] == 0.0 {
                    if a[i] < low[i] || a[i] > high[i] {
                        return false;
                    }
                    continue;
                }
                let (s, t) = ((low[i] - a[i]) * turned[i], (high[i] - a[i]) * turned[i]);
                span = [span[0].max(s.min(t)), span[1].min(s.max(t))];
            }
            span[0] <= span[1]
        };
        let (mut stack, mut depth) = ([0usize; 48], 1);
        while depth > 0 {
            depth -= 1;
            let me = stack[depth];
            let c = &self.cells[me];
            if !meets(&c.bounds) {
                continue;
            }
            if c.count == 0 {
                (stack[depth], stack[depth + 1]) = (c.at, me + 1);
                depth += 2;
                continue;
            }
            for &i in &self.order[c.at..c.at + c.count] {
                if counts(i) && self.bounds[i].as_ref().is_some_and(meets) && self.bodies[i].is_some_and(|x| x.tree().blocks(self.back[i].point(a), self.back[i].point(b))) {
                    return Some(i);
                }
            }
        }
        None
    }

    /// The item whose material is at this point. A line that is completely in the material of a shaft hits nothing, so places need this look.
    pub fn within(&self, p: Vec3) -> Option<usize> {
        let holds = |b: &Bounds| (0..3).all(|i| p[i] >= b.0[i] && p[i] <= b.1[i]);
        let mut stack = if self.cells.is_empty() { vec![] } else { vec![0usize] };
        while let Some(me) = stack.pop() {
            let c = &self.cells[me];
            if !holds(&c.bounds) {
                continue;
            }
            if c.count == 0 {
                stack.extend([c.at, me + 1]);
                continue;
            }
            for &i in &self.order[c.at..c.at + c.count] {
                if self.bounds[i].as_ref().is_some_and(holds) && self.bodies[i].is_some_and(|b| b.tree().holds(self.back[i].point(p))) {
                    return Some(i);
                }
            }
        }
        None
    }

    /// Box of an item in its own coordinates
    pub fn local(&self, i: usize) -> Bounds {
        self.bodies[i].map_or(([0.0; 3], [0.0; 3]), |b| (b.solid.low, b.solid.high))
    }

    pub fn body(&self, i: usize) -> Option<&'a Body> {
        self.bodies[i]
    }

    pub fn free(&self, a: Vec3, b: Vec3) -> bool {
        self.hit(a, b, |_| true).is_none()
    }
}

/// Items that move together. The first group is the one that stands still.
#[derive(Clone, Debug)]
pub struct Group {
    pub parent: usize,
    /// The assembly and the joint that moves it
    pub joint: Option<(Id, Id)>,
    pub kind: JointKind,
    /// In the coordinates of the robot, with all joints at rest
    pub origin: Vec3,
    pub axis: Vec3,
    /// Value at rest
    rest: f64,
    /// Both ends of the movement from rest; `None` for a shaft that turns without a limit
    pub range: Option<[f64; 2]>,
}

impl Group {
    /// Movement from rest by a part of the joint value
    pub fn motion(&self, by: f64) -> Transform {
        match self.kind {
            JointKind::Fixed => Transform::default(),
            JointKind::Revolute => Transform::turn_about(self.origin, self.axis, by.to_radians()),
            JointKind::Slider => Transform::translation(self.axis.map(|v| v * by)),
        }
    }
}

/// The joint that gives its value to this one
fn master<'a>(joints: &'a [Joint], j: &'a Joint) -> &'a Joint {
    let mut at = j;
    for _ in 0..joints.len() {
        let Some(next) = at.follows.and_then(|f| joints.iter().find(|n| n.id == f.joint)) else { break };
        at = next;
    }
    at
}

pub fn masters(document: &Document) -> Vec<&Joint> {
    document.assemblies.iter().flat_map(|a| &a.joints).filter(|j| j.kind != JointKind::Fixed && j.follows.is_none()).collect()
}

/// Joint values for the pose where the routes are made. It does not change when a person moves a joint.
pub fn at_rest(document: &Document) -> HashMap<Id, f64> {
    masters(document).into_iter().map(|j| (j.id, j.limits.map_or(0.0, |l| 0f64.clamp(l[0], l[1])))).collect()
}

/// The groups, and the group of each leaf of the scene at rest
pub fn groups(document: &Document, rest: &HashMap<Id, f64>, scene: &Scene) -> (Vec<Group>, Vec<usize>) {
    let still = Group { parent: 0, joint: None, kind: JointKind::Fixed, origin: [0.0; 3], axis: [0.0, 0.0, 1.0], rest: 0.0, range: Some([0.0; 2]) };
    let (mut groups, mut of) = (vec![still], HashMap::new());
    walk(document, document.root, Transform::default(), &[], 0, rest, &mut groups, &mut of);
    let list = scene.leaves.iter().map(|l| of.get(&l.path).copied().unwrap_or(0)).collect();
    (groups, list)
}

#[allow(clippy::too_many_arguments)]
fn walk(document: &Document, id: Id, at: Transform, path: &[Id], base: usize, rest: &HashMap<Id, f64>, groups: &mut Vec<Group>, of: &mut HashMap<Vec<Id>, usize>) {
    let Some(a) = document.assembly(id) else { return };
    let poses = a.poses(rest);
    let above: HashMap<Id, &Joint> = a.joints.iter().filter(|j| poses.contains_key(&j.parent)).map(|j| (j.child, j)).collect();
    let mut known: HashMap<Id, usize> = HashMap::new();
    for i in &a.instances {
        // Up to an item with a known group, then back down
        let (mut way, mut here) = (vec![], i.id);
        while let (Some(j), None) = (above.get(&here), known.get(&here)) {
            if way.len() > a.joints.len() {
                break;
            }
            way.push(*j);
            here = j.parent;
        }
        let mut group = *known.entry(here).or_insert(base);
        for j in way.into_iter().rev() {
            if j.kind != JointKind::Fixed {
                let place = at.then_local(&poses[&j.parent]);
                let value = a.value(j, rest);
                let range = master(&a.joints, j).limits.map(|[low, high]| {
                    let m = master(&a.joints, j).id;
                    let [x, y] = [low, high].map(|v| a.value(j, &HashMap::from([(m, v)])) - value);
                    [x.min(y), x.max(y)]
                });
                groups.push(Group {
                    parent: group, joint: Some((a.id, j.id)), kind: j.kind, origin: place.point(j.origin),
                    axis: frc_model::math::unit(place.direction(j.axis)).unwrap_or([0.0, 0.0, 1.0]), rest: value, range,
                });
                group = groups.len() - 1;
            }
            known.insert(j.child, group);
        }
        let mut path = path.to_vec();
        path.push(i.id);
        match i.source {
            Source::Assembly { id } => walk(document, id, at.then_local(&poses[&i.id]), &path, known[&i.id], rest, groups, of),
            _ => {
                of.insert(path, known[&i.id]);
            }
        }
    }
}

/// How far each group is from its place at rest
pub fn moved(document: &Document, groups: &[Group], values: &HashMap<Id, f64>) -> Vec<Transform> {
    let mut out: Vec<Transform> = vec![];
    for g in groups {
        let by = g.joint.and_then(|(a, j)| {
            let a = document.assembly(a)?;
            Some(a.value(a.joints.iter().find(|x| x.id == j)?, values) - g.rest)
        });
        // A parent is always before its children
        out.push(by.map_or(Transform::default(), |by| out[g.parent].then_local(&g.motion(by))));
    }
    out
}
