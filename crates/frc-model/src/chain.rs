//! Closed chains, for example a linkage with four bars.
//!
//! Joints are a tree, so one connection of a closed chain is not a joint but a `Loop`. It says which joints of the chain
//! it moves; the others stay free. The way from the position where the chain was closed to the wanted one is always done
//! in the same small steps, so the same free joints give the same place on every computer.

use crate::assembly::up;
use crate::math::{Vec3, add, cross, dot, scale, sub, unit};
use crate::part::check_name;
use crate::{Assembly, Error, Id, Joint, JointKind, Result, Transform};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

/// Gap that is still closed
const CLOSED_MM: f64 = 0.05;
/// A turn of one radian counts like this distance
const ARM_MM: f64 = 100.0;
/// Largest step of a free joint
const STEP: [f64; 2] = [5.0, 15.0];

/// The connection that closes a chain
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Loop {
    #[serde(default)]
    pub id: Id,
    pub name: String,
    /// What the connection lets free; `fixed` lets nothing free
    pub kind: JointKind,
    pub parent: Id,
    pub child: Id,
    /// In the coordinates of the parent
    pub origin: Vec3,
    #[serde(default = "up")]
    pub axis: Vec3,
    /// The child in the coordinates of the parent when the chain was closed
    #[serde(default)]
    pub place: Transform,
    /// Joints that the chain moves
    #[serde(default)]
    pub sets: Vec<Id>,
    /// Positions of the joints of the chain when it was closed
    #[serde(default)]
    pub at: BTreeMap<Id, f64>,
}

impl Loop {
    pub fn new(name: impl Into<String>, kind: JointKind, parent: Id, child: Id, origin: Vec3, axis: Vec3) -> Loop {
        Loop { id: Id::new(), name: name.into(), kind, parent, child, origin, axis, place: Transform::default(), sets: vec![], at: BTreeMap::new() }
    }

    /// The same loop between copies. `None` if a part of the chain has no copy.
    pub(crate) fn copied(&self, ids: &HashMap<Id, Id>) -> Option<Loop> {
        let of = |id: &Id| ids.get(id).copied();
        Some(Loop {
            id: Id::new(), parent: of(&self.parent)?, child: of(&self.child)?, sets: self.sets.iter().map(of).collect::<Option<_>>()?,
            at: self.at.iter().map(|(j, v)| Some((of(j)?, *v))).collect::<Option<_>>()?, ..self.clone()
        })
    }

    /// How far the connection is open: a distance and a turn
    fn gap(&self, parent: &Transform, child: &Transform) -> [f64; 6] {
        let m = parent.inverse().then_local(child).then_local(&self.place.inverse());
        let axis = unit(self.axis).unwrap_or(up());
        let off = sub(m.point(self.origin), self.origin);
        let turn = {
            let [x, y, z] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]].map(|v| cross(v, m.direction(v)));
            scale(add(add(x, y), z), 0.5)
        };
        let (off, turn) = match self.kind {
            JointKind::Revolute => (off, cross(axis, m.direction(axis))),
            JointKind::Slider => (sub(off, scale(axis, dot(off, axis))), turn),
            JointKind::Fixed => (off, turn),
        };
        let turn = scale(turn, ARM_MM);
        [off[0], off[1], off[2], turn[0], turn[1], turn[2]]
    }
}

/// One joint on the way to an end of a chain, with what comes after it
struct Step<'a> {
    joint: &'a Joint,
    master: Id,
    ratio: f64,
    local: Transform,
}

/// The two ways from the last common item to the ends of one loop
struct Ways<'a> {
    of: &'a Loop,
    ways: [Vec<Step<'a>>; 2],
}

/// Loops that share joints are solved together
struct Set<'a> {
    loops: Vec<Ways<'a>>,
    masters: Vec<&'a Joint>,
    /// Which of the masters the chain moves
    moved: Vec<usize>,
}

impl Ways<'_> {
    fn gap(&self, values: &HashMap<Id, f64>) -> [f64; 6] {
        let [a, b] = [0, 1].map(|n| {
            self.ways[n].iter().fold(Transform::default(), |t, s| t.then_local(&s.joint.motion(s.ratio * values.get(&s.master).copied().unwrap_or(0.0))).then_local(&s.local))
        });
        self.of.gap(&a, &b)
    }

    fn signature(&self) -> Vec<(Id, JointKind, Id, f64, Vec<f64>)> {
        let one = |s: &Step| {
            let numbers = s.joint.origin.iter().chain(&s.joint.axis).chain(&s.local.at).chain(&s.local.rotation).copied().collect();
            (s.joint.id, s.joint.kind, s.master, s.ratio, numbers)
        };
        self.ways.iter().flatten().map(one).collect()
    }
}

fn norm(v: &[f64]) -> f64 {
    v.iter().map(|x| x * x).sum::<f64>().sqrt()
}

/// Step of the method of Levenberg and Marquardt. `rows` has one row for each unknown.
fn step(rows: &[Vec<f64>], gap: &[f64], damping: f64) -> Option<Vec<f64>> {
    let n = rows.len();
    let of = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(x, y)| x * y).sum::<f64>();
    let mut m: Vec<Vec<f64>> = (0..n).map(|i| (0..n).map(|k| of(&rows[i], &rows[k]) * if i == k { 1.0 + damping } else { 1.0 }).chain([-of(&rows[i], gap)]).collect()).collect();
    for i in 0..n {
        m[i][i] += 1e-12;
        let best = (i..n).max_by(|a, b| m[*a][i].abs().total_cmp(&m[*b][i].abs()))?;
        m.swap(i, best);
        if m[i][i].abs() < 1e-14 {
            return None;
        }
        for k in (0..n).filter(|k| *k != i) {
            let f = m[k][i] / m[i][i];
            for c in i..=n {
                let v = m[i][c];
                m[k][c] -= f * v;
            }
        }
    }
    Some((0..n).map(|i| m[i][n] / m[i][i]).collect())
}

impl<'a> Set<'a> {
    fn gap(&self, values: &HashMap<Id, f64>) -> Vec<f64> {
        self.loops.iter().flat_map(|l| l.gap(values)).collect()
    }

    /// Change of the gap for a small change of each of the joints
    fn rows(&self, joints: &[usize], values: &HashMap<Id, f64>) -> Vec<Vec<f64>> {
        const BY: f64 = 1e-4;
        let mut values = values.clone();
        joints.iter().map(|n| {
            let id = self.masters[*n].id;
            let at = values.get(&id).copied().unwrap_or(0.0);
            let mut side = |by: f64| {
                values.insert(id, at + by);
                self.gap(&values)
            };
            let (more, less) = (side(BY), side(-BY));
            values.insert(id, at);
            more.iter().zip(&less).map(|(a, b)| (a - b) / (2.0 * BY)).collect()
        }).collect()
    }

    /// Closes the chain from a position that is near. False if it stays open or a joint goes over its limits.
    fn close(&self, values: &mut HashMap<Id, f64>) -> bool {
        let mut gap = self.gap(values);
        let mut damping = 1e-6;
        for _ in 0..40 {
            if norm(&gap) < 1e-7 {
                break;
            }
            let Some(by) = step(&self.rows(&self.moved, values), &gap, damping) else { break };
            let mut next = values.clone();
            for (n, by) in self.moved.iter().zip(&by) {
                *next.entry(self.masters[*n].id).or_default() += by;
            }
            let after = self.gap(&next);
            if norm(&after) < norm(&gap) {
                let small = norm(&by) < 1e-9;
                (*values, gap, damping) = (next, after, (damping / 10.0).max(1e-12));
                if small {
                    break;
                }
            } else {
                damping *= 10.0;
                if damping > 1e6 {
                    break;
                }
            }
        }
        let inside = |n: &usize| {
            let j = self.masters[*n];
            j.limits.is_none_or(|[low, high]| (low - 1e-6..=high + 1e-6).contains(&values.get(&j.id).copied().unwrap_or(0.0)))
        };
        norm(&gap) < CLOSED_MM && self.moved.iter().all(inside)
    }

    /// From the closed position to the wanted one. A chain that cannot go there stays at the last place where it is closed.
    fn go(&self, wanted: impl Fn(&Joint) -> f64) -> HashMap<Id, f64> {
        let mut at: HashMap<Id, f64> = self.masters.iter().map(|j| (j.id, j.value)).collect();
        self.loops.iter().for_each(|l| at.extend(l.of.at.iter().filter(|(id, _)| self.masters.iter().any(|j| j.id == **id)).map(|(id, v)| (*id, *v))));
        let free: Vec<(&Joint, f64, f64)> = (0..self.masters.len()).filter(|n| !self.moved.contains(n)).map(|n| (self.masters[n], at[&self.masters[n].id], wanted(self.masters[n]))).collect();
        let steps = free.iter().map(|(j, from, to)| ((to - from).abs() / STEP[usize::from(j.kind == JointKind::Slider)]).ceil()).fold(1.0, f64::max).min(2000.0);
        if free.iter().all(|(_, from, to)| (to - from).abs() < 1e-12) {
            return at;
        }
        let (mut done, mut size) = (0.0, 1.0 / steps);
        while done < 1.0 - 1e-12 {
            let to = (done + size).min(1.0);
            let mut next = at.clone();
            next.extend(free.iter().map(|(j, a, b)| (j.id, a + (b - a) * to)));
            // A jump is another branch of the chain
            let jump = |next: &HashMap<Id, f64>| self.moved.iter().any(|n| {
                let j = self.masters[*n];
                (next[&j.id] - at[&j.id]).abs() > 8.0 * STEP[usize::from(j.kind == JointKind::Slider)]
            });
            if self.close(&mut next) && !jump(&next) {
                (at, done) = (next, to);
            } else if size * steps > 1e-3 {
                size /= 2.0;
            } else {
                break;
            }
        }
        at
    }

    /// Joints that the chain has to move, so that the ones at the front of `order` stay free. `None` if nothing stays free.
    fn choose(&self, order: &[usize], values: &HashMap<Id, f64>) -> Option<Vec<usize>> {
        let rows = self.rows(&(0..self.masters.len()).collect::<Vec<_>>(), values);
        let (mut base, mut moved): (Vec<Vec<f64>>, Vec<usize>) = (vec![], vec![]);
        for n in order.iter().rev() {
            let mut v = rows[*n].clone();
            let size = norm(&v);
            for b in &base {
                let k: f64 = b.iter().zip(&v).map(|(x, y)| x * y).sum();
                v.iter_mut().zip(b).for_each(|(x, y)| *x -= k * y);
            }
            let left = norm(&v);
            if size > 1e-9 && left > 1e-5 * size {
                v.iter_mut().for_each(|x| *x /= left);
                base.push(v);
                moved.push(*n);
            }
        }
        (moved.len() < self.masters.len()).then_some(moved)
    }
}

impl Assembly {
    /// The joint that gives its value to this one, with the ratio
    pub fn master<'a>(&'a self, joint: &'a Joint) -> (&'a Joint, f64) {
        let (mut at, mut ratio) = (joint, 1.0);
        // `validate` refuses circles; the limit is for a document that was not checked
        for _ in 0..self.joints.len() {
            let Some((f, next)) = at.follows.and_then(|f| Some((f, self.joints.iter().find(|j| j.id == f.joint)?))) else { break };
            (at, ratio) = (next, ratio * f.ratio);
        }
        (at, ratio)
    }

    /// True if a closed chain gives this joint its position
    pub fn set_by_chain(&self, joint: Id) -> bool {
        self.loops.iter().any(|l| l.sets.contains(&joint))
    }

    /// True if a person can move this joint alone
    pub fn is_free(&self, joint: &Joint) -> bool {
        joint.kind != JointKind::Fixed && joint.follows.is_none() && !self.set_by_chain(joint.id)
    }

    fn ways<'a>(&'a self, of: &'a Loop) -> Option<Ways<'a>> {
        let up = |mut at: Id| {
            let mut out = vec![];
            while let Some(j) = self.joints.iter().find(|j| j.child == at).filter(|_| out.len() <= self.joints.len()) {
                out.push(j);
                at = j.parent;
            }
            out.reverse();
            (at, out)
        };
        let ((a, one), (b, two)) = (up(of.parent), up(of.child));
        if a != b {
            return None;
        }
        let same = one.iter().zip(&two).take_while(|(x, y)| x.id == y.id).count();
        let step = |j: &&'a Joint| {
            let (master, ratio) = self.master(j);
            let rest = |id| self.instance(id).map(|i| i.transform);
            Some(Step { joint: j, master: master.id, ratio, local: rest(j.parent)?.inverse().then_local(&rest(j.child)?) })
        };
        let ways = [&one[same..], &two[same..]].map(|w| w.iter().map(step).collect::<Option<Vec<_>>>());
        let [one, two] = ways;
        Some(Ways { of, ways: [one?, two?] })
    }

    fn sets(&self) -> Vec<Set<'_>> {
        let mut out: Vec<Set> = vec![];
        for ways in self.loops.iter().filter_map(|l| self.ways(l)) {
            let masters: HashSet<Id> = ways.ways.iter().flatten().filter(|s| s.joint.kind != JointKind::Fixed).map(|s| s.master).collect();
            let mut new = Set { loops: vec![ways], masters: self.joints.iter().filter(|j| masters.contains(&j.id)).collect(), moved: vec![] };
            for old in out.extract_if(.., |s| s.masters.iter().any(|j| masters.contains(&j.id))) {
                let more: Vec<&Joint> = old.masters.into_iter().filter(|j| !new.masters.iter().any(|x| x.id == j.id)).collect();
                new.masters.extend(more);
                new.loops.splice(0..0, old.loops);
            }
            out.push(new);
        }
        for s in &mut out {
            s.moved = (0..s.masters.len()).filter(|n| s.loops.iter().any(|l| l.of.sets.contains(&s.masters[*n].id))).collect();
        }
        out
    }

    /// `values` with the positions of all joints that are in closed chains
    pub fn settled(&self, values: &HashMap<Id, f64>) -> HashMap<Id, f64> {
        let mut out = values.clone();
        for s in self.sets() {
            out.extend(s.go(|j| values.get(&j.id).copied().unwrap_or(j.value)));
        }
        out
    }

    /// Closes a chain with the joints at their present positions, or changes one that is there. The joint `drive` stays free;
    /// else the first ones from the base stay free, and before them the ones with limits.
    pub fn close(&mut self, of: Loop, drive: Option<Id>) -> Result<()> {
        let bad = |text: &str| Err(Error::Validation(format!("{:?}: {text}", of.name)));
        let values = self.settled(&HashMap::new());
        let id = of.id;
        self.loops.retain(|l| l.id != id);
        self.loops.push(of.clone());
        self.renew(&HashSet::from([id]), &values)?;
        let mut choice: Vec<(Id, Vec<Id>, HashMap<Id, f64>)> = vec![];
        for s in self.sets().iter().filter(|s| s.loops.iter().any(|l| l.of.id == id)) {
            if s.masters.is_empty() {
                return bad("nothing can move in this chain");
            }
            let mut order: Vec<usize> = (0..s.masters.len()).collect();
            let depth = |j: &Joint| {
                let (mut at, mut n) = (j.parent, 0);
                while let Some(up) = self.joints.iter().find(|x| x.child == at).filter(|_| n <= self.joints.len()) {
                    (at, n) = (up.parent, n + 1);
                }
                n
            };
            order.sort_by_key(|n| (drive != Some(s.masters[*n].id), s.masters[*n].limits.is_none(), depth(s.masters[*n])));
            let Some(moved) = s.choose(&order, &values) else { return bad("this connection lets nothing move") };
            let mut left: Vec<Id> = moved.iter().map(|n| s.masters[*n].id).collect();
            for l in &s.loops {
                let own: Vec<Id> = left.extract_if(.., |j| l.ways.iter().flatten().any(|s| s.master == *j)).collect();
                choice.push((l.of.id, own, s.masters.iter().map(|j| (j.id, values.get(&j.id).copied().unwrap_or(j.value))).collect()));
            }
        }
        if choice.is_empty() {
            return bad("the two items are not connected with joints");
        }
        let all: HashSet<Id> = choice.iter().map(|c| c.0).collect();
        for (l, sets, _) in choice {
            self.loops.iter_mut().filter(|x| x.id == l).for_each(|x| x.sets = sets.clone());
        }
        self.renew(&all, &values)
    }

    /// Takes the present positions as the ones where these chains are closed
    pub(crate) fn renew(&mut self, loops: &HashSet<Id>, values: &HashMap<Id, f64>) -> Result<()> {
        let poses = self.raw_poses(values);
        let at: HashMap<Id, BTreeMap<Id, f64>> = self.loops.iter().filter(|l| loops.contains(&l.id)).filter_map(|l| self.ways(l)).map(|w| {
            let masters = w.ways.iter().flatten().filter(|s| s.joint.kind != JointKind::Fixed).filter_map(|s| self.joints.iter().find(|j| j.id == s.master));
            (w.of.id, masters.map(|j| (j.id, values.get(&j.id).copied().unwrap_or(j.value))).collect())
        }).collect();
        for l in self.loops.iter_mut().filter(|l| loops.contains(&l.id)) {
            let (Some(a), Some(b)) = (poses.get(&l.parent), poses.get(&l.child)) else {
                return Err(Error::Validation(format!("{:?} uses an instance that does not exist", l.name)));
            };
            l.place = a.inverse().then_local(b);
            l.at = at.get(&l.id).cloned().unwrap_or_default();
        }
        Ok(())
    }

    pub(crate) fn validate_loops(&self) -> Result<()> {
        let mut ids = HashSet::new();
        for l in &self.loops {
            let bad = |text: &str| Err(Error::Validation(format!("closed chain {:?}: {text}", l.name)));
            check_name(&l.name)?;
            if !ids.insert(l.id) {
                return bad("two chains share its id");
            }
            if l.parent == l.child || [l.parent, l.child].iter().any(|i| self.instance(*i).is_none()) {
                return bad("it uses an instance that does not exist");
            }
            if unit(l.axis).is_none() || l.origin.iter().chain(l.at.values()).any(|v| !v.is_finite()) {
                return bad("the axis, the origin or a value is not usable");
            }
            l.place.checked()?;
            let known = |id: &Id| self.joints.iter().any(|j| j.id == *id && j.kind != JointKind::Fixed && j.follows.is_none());
            if !l.sets.iter().all(known) {
                return bad("it moves a joint that does not exist or that follows another one");
            }
        }
        Ok(())
    }
}

/// After a command: a chain that lost a joint opens, one with other parts is closed where they are now, and the stored
/// positions of the joints that a chain moves are the ones that a person sees.
pub(crate) fn mend(assemblies: &mut [Arc<Assembly>], before: &[Arc<Assembly>]) -> Result<()> {
    for a in assemblies.iter_mut().filter(|a| !a.loops.is_empty()) {
        let Some(old) = before.iter().find(|b| b.id == a.id) else { continue };
        if Arc::ptr_eq(old, a) {
            continue;
        }
        let a = Arc::make_mut(a);
        let values = old.settled(&HashMap::new());
        let known: HashSet<Id> = a.joints.iter().filter(|j| j.kind != JointKind::Fixed && j.follows.is_none()).map(|j| j.id).collect();
        let whole = |l: &Loop| a.ways(l).is_some_and(|w| w.ways.iter().any(|w| !w.is_empty())) && l.sets.iter().all(|j| known.contains(j));
        let kept: HashSet<Id> = a.loops.iter().filter(|l| whole(l)).map(|l| l.id).collect();
        let near = |x: &[f64], y: &[f64]| x.iter().zip(y).all(|(a, b)| (a - b).abs() < 1e-7);
        let other: HashSet<Id> = a.loops.iter().filter(|l| kept.contains(&l.id)).filter(|l| {
            let Some(o) = old.loops.iter().find(|o| o.id == l.id) else { return false };
            let (Some(x), Some(y)) = (a.ways(l), old.ways(o)) else { return true };
            let (x, y) = (x.signature(), y.signature());
            x.len() != y.len() || x.iter().zip(&y).any(|(x, y)| (x.0, x.1, x.2) != (y.0, y.1, y.2) || (x.3 - y.3).abs() > 1e-12 || !near(&x.4, &y.4))
        }).map(|l| l.id).collect();
        a.loops.retain(|l| kept.contains(&l.id));
        a.renew(&other, &values)?;
        // What a chain moved before stays where it was
        let settled = a.settled(&HashMap::new());
        let mut now: HashMap<Id, f64> = old.loops.iter().flat_map(|l| &l.sets).filter_map(|j| Some((*j, *values.get(j)?))).collect();
        now.extend(settled);
        for j in a.joints.iter_mut() {
            if let Some(v) = now.get(&j.id).filter(|v| (**v - j.value).abs() > 1e-9) {
                j.value = j.limits.map_or(*v, |[low, high]| v.clamp(low, high));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::length;
    use crate::{Command, Document, Follow, Instance, Source};

    fn away(a: Vec3, b: Vec3) -> f64 {
        length(sub(a, b))
    }

    /// Four bars in the XZ plane: crank 100, coupler 300, rocker 200, ground 300
    fn linkage() -> (Assembly, [Id; 3], [Id; 4]) {
        let mut a = Assembly::new("linkage");
        let at = |x: f64, z: f64| Arc::new(Instance::new("bar", Source::Component { key: "bar".into(), length: None }, Transform::translation([x, 0.0, z])));
        // With the crank at 90° the coupler goes from (0, 100) to the top of the rocker
        let top = {
            // Circles around (0, 100) with 300 and around (300, 0) with 200
            let (d, mid) = ((300f64 * 300.0 + 100.0 * 100.0).sqrt(), [0.0, 100.0]);
            let along = (300f64 * 300.0 - 200.0 * 200.0 + d * d) / (2.0 * d);
            let high = (300f64 * 300.0 - along * along).sqrt();
            let u = [300.0 / d, -100.0 / d];
            [mid[0] + along * u[0] + high * -u[1], mid[1] + along * u[1] + high * u[0]]
        };
        a.instances = vec![at(0.0, 0.0), at(0.0, 0.0), at(0.0, 100.0), at(300.0, 0.0)];
        let id: Vec<Id> = a.instances.iter().map(|i| i.id).collect();
        let hinge = |parent, child, origin| Joint { kind: JointKind::Revolute, axis: [0.0, 1.0, 0.0], origin, ..Joint::fixed(parent, child) };
        a.joints = vec![hinge(id[0], id[1], [0.0; 3]), hinge(id[1], id[2], [0.0, 0.0, 100.0]), hinge(id[0], id[3], [300.0, 0.0, 0.0])];
        a.joints[0].limits = Some([-360.0, 360.0]);
        // In the coordinates of the coupler
        let end = [top[0], 0.0, top[1] - 100.0];
        a.close(Loop::new("Top", JointKind::Revolute, id[2], id[3], end, [0.0, 1.0, 0.0]), None).unwrap();
        let joints = [a.joints[0].id, a.joints[1].id, a.joints[2].id];
        (a, joints, [id[0], id[1], id[2], id[3]])
    }

    #[test]
    fn a_linkage_with_four_bars_stays_closed() {
        let (a, [crank, coupler, rocker], id) = linkage();
        a.validate().unwrap();
        assert!(a.is_free(&a.joints[0]) && a.set_by_chain(coupler) && a.set_by_chain(rocker));
        let (end, local) = (a.loops[0].origin, a.loops[0].place.inverse().point(a.loops[0].origin));
        // The crank is the shortest bar, so it goes around completely
        for angle in (-360..=360).step_by(7) {
            let p = a.poses(&HashMap::from([(crank, f64::from(angle))]));
            assert!(away(p[&id[2]].point(end), p[&id[3]].point(local)) < 1e-6, "{angle}");
            // The bars keep their lengths, and the rocker is on the same side
            let top = p[&id[3]].point(local);
            assert!((away(top, [300.0, 0.0, 0.0]) - 200.0).abs() < 1e-6 && top[2] > 0.0, "{angle} {top:?}");
        }
        let full = a.settled(&HashMap::from([(crank, 360.0)]));
        assert!(full[&rocker].abs() < 1e-6, "{full:?}");
    }

    #[test]
    fn a_chain_stops_where_it_cannot_go() {
        let (mut a, [crank, _, rocker], _) = linkage();
        // Now the rocker is free. It cannot go around.
        let l = a.loops[0].clone();
        a.close(l, Some(rocker)).unwrap();
        assert!(a.set_by_chain(crank) && a.is_free(&a.joints[2]));
        let v = a.settled(&HashMap::from([(rocker, 300.0)]));
        assert!(v[&rocker] > 1.0 && v[&rocker] < 120.0, "{v:?}");
        // At the end the crank and the coupler are on one line: 400 or 200 from the middle to the top
        let p = a.poses(&HashMap::from([(rocker, 300.0)]));
        let top = p[&a.loops[0].parent].point(a.loops[0].origin);
        assert!((away(top, [0.0; 3]) - 400.0).abs() < 0.5, "{top:?}");
    }

    #[test]
    fn a_slider_crank_and_a_follower() {
        let mut a = Assembly::new("press");
        let at = |x: f64| Arc::new(Instance::new("x", Source::Component { key: "x".into(), length: None }, Transform::translation([x, 0.0, 0.0])));
        a.instances = vec![at(0.0), at(0.0), at(50.0), at(200.0), at(0.0)];
        let id: Vec<Id> = a.instances.iter().map(|i| i.id).collect();
        let hinge = |parent, child, origin| Joint { kind: JointKind::Revolute, origin, ..Joint::fixed(parent, child) };
        let slider = Joint { kind: JointKind::Slider, axis: [1.0, 0.0, 0.0], ..Joint::fixed(id[0], id[3]) };
        a.joints = vec![hinge(id[0], id[1], [0.0; 3]), hinge(id[1], id[2], [50.0, 0.0, 0.0]), slider, hinge(id[0], id[4], [0.0; 3])];
        a.joints[3].follows = Some(Follow { joint: a.joints[2].id, ratio: 2.0 });
        // The rod is 150 long
        a.close(Loop::new("Pin", JointKind::Revolute, id[2], id[3], [150.0, 0.0, 0.0], [0.0, 0.0, 1.0]), None).unwrap();
        let (crank, slide) = (a.joints[0].id, a.joints[2].id);
        assert!(a.set_by_chain(slide));
        for angle in [30.0f64, 90.0, 200.0, 355.0] {
            let v = a.settled(&HashMap::from([(crank, angle)]));
            let (s, c) = angle.to_radians().sin_cos();
            let want = 50.0 * c + (150f64 * 150.0 - (50.0 * s).powi(2)).sqrt() - 200.0;
            assert!((v[&slide] - want).abs() < 1e-6, "{angle}: {} {want}", v[&slide]);
            assert!((a.value(&a.joints[3], &HashMap::from([(crank, angle)])) - 2.0 * want).abs() < 1e-6);
        }
    }

    #[test]
    fn commands_keep_a_chain_closed() {
        let (a, [crank, _, rocker], id) = linkage();
        let mut doc = Document::new("r");
        doc.assemblies[0] = Arc::new(Assembly { id: doc.root, ..a });
        let run = |doc: &Document, c: Command| c.apply(doc).unwrap().0;
        let robot = |doc: &Document| doc.assemblies[0].clone();
        // The stored position of the rocker goes with the crank
        let joint = Joint { value: 40.0, ..robot(&doc).joints[0].clone() };
        let turned = run(&doc, Command::PutJoint { assembly: doc.root, joint });
        let value = robot(&turned).joints[2].value;
        assert!(value.abs() > 1.0 && (robot(&turned).settled(&HashMap::new())[&rocker] - value).abs() < 1e-9);
        // The whole linkage moves: the same chain
        let by = Transform::translation([10.0, 20.0, 30.0]);
        let moved = run(&turned, Command::Move { assembly: doc.root, instances: vec![id[0]], by, values: HashMap::new() });
        assert_eq!(robot(&moved).loops, robot(&turned).loops);
        // A copy is a chain of its own
        let twice = robot(&run(&turned, Command::Duplicate { assembly: doc.root, instances: id.to_vec(), by }));
        assert_eq!(twice.loops.len(), 2);
        let (new, old) = (&twice.joints[3], &turned.assemblies[0]);
        let (a, b) = (twice.poses(&HashMap::from([(new.id, 25.0)])), old.poses(&HashMap::from([(crank, 65.0)])));
        assert!(away(sub(a[&twice.joints[5].child].point([0.0, 0.0, 200.0]), by.at), b[&id[3]].point([0.0, 0.0, 200.0])) < 1e-6);
        // A rocker at another place gives another linkage, which is closed there
        let other = run(&turned, Command::Move { assembly: doc.root, instances: vec![id[3]], by: Transform::translation([5.0, 0.0, 0.0]), values: HashMap::new() });
        let r = robot(&other);
        assert_ne!(r.loops[0].place, robot(&turned).loops[0].place);
        assert!((r.settled(&HashMap::new())[&rocker] - value).abs() < 1e-9);
        // Without the coupler the chain is open, and the rocker stays where it is
        let open = robot(&run(&turned, Command::Delete { ids: vec![id[2]] }));
        assert!(open.loops.is_empty());
        assert!((open.joints.iter().find(|j| j.id == rocker).unwrap().value - value).abs() < 1e-9);
        // By hand
        let open = robot(&run(&turned, Command::DeleteLoop { assembly: doc.root, chain: robot(&turned).loops[0].id }));
        assert!(open.loops.is_empty() && (open.joints[2].value - value).abs() < 1e-9);
        let json = serde_json::to_value(&*robot(&doc)).unwrap();
        assert_eq!(serde_json::from_value::<Assembly>(json).unwrap(), *robot(&doc));
    }

    #[test]
    fn a_connection_that_holds_everything_is_refused() {
        let (mut a, _, id) = linkage();
        let e = a.close(Loop::new("Brace", JointKind::Fixed, id[0], id[1], [0.0; 3], up()), None).unwrap_err().to_string();
        assert!(e.contains("lets nothing move"), "{e}");
        let lonely = Arc::new(Instance::new("alone", Source::Component { key: "x".into(), length: None }, Transform::default()));
        let (mut a, _, id) = linkage();
        a.instances.push(lonely.clone());
        assert!(a.close(Loop::new("No way", JointKind::Revolute, id[0], lonely.id, [0.0; 3], up()), None).is_err());
    }
}
