//! "Will it work": the things that a team forgets. Each check has a reason, and most have a command that repairs it.

use crate::checks::Level;
use crate::holes::{Rim, Stack, stacks};
use crate::library::{Component, Shape};
use crate::mechanism::{self, Motor};
use crate::mounts::{Kind, Mount};
use crate::scene::{Origin, Scene};
use crate::{Library, screws};
use frc_geometry::protocol::Curve;
use frc_geometry::{Body, near};
use frc_model::math::{Vec3, add, cross, dot, length, scale, sub, unit};
use frc_model::{Assembly, Command, Document, FeatureKind, Follow, Id, Instance, Joint, JointKind, Mechanism, MechanismKind, Part, Source, Transform};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

/// A number that the team can change; the document keeps the changes under [`KEY`]
#[derive(Clone, Copy, Debug, Serialize)]
pub struct Limit {
    pub key: &'static str,
    pub name: &'static str,
    pub value: f64,
    pub unit: &'static str,
    /// Why this number
    pub basis: &'static str,
    /// Page with the number; empty for a rule of thumb
    pub url: &'static str,
}

pub const KEY: &str = "check_limits";
const THUMB: &str = "Rule of thumb of this program; change it for your robot";
const fn thumb(key: &'static str, name: &'static str, value: f64, unit: &'static str) -> Limit {
    Limit { key, name, value, unit, basis: THUMB, url: "" }
}

pub const LIMITS: &[Limit] = &[
    thumb("gear_far_mm", "Gears: distance above the calculated one", 0.25, "mm"),
    thumb("gear_near_mm", "Gears: distance below the calculated one", 0.03, "mm"),
    thumb("gear_face", "Gears: least shared part of the width", 0.7, ""),
    thumb("chain_mm", "Chain: error of the distance without a tensioner", 1.0, "mm"),
    thumb("motor_margin", "Mechanism: torque of the motors over the load", 2.0, "×"),
    thumb("ratio_gain", "Mechanism: time that a better ratio must save", 0.2, ""),
    thumb("drive_fast", "Drivetrain: fastest useful speed", 6.0, "m/s"),
    thumb("drive_slow", "Drivetrain: slowest useful speed", 2.5, "m/s"),
    thumb("floor_mm", "Wheels: difference in height above the floor", 1.0, "mm"),
    thumb("wrench_mm", "Screws: free space for a tool in line with the screw", 30.0, "mm"),
    thumb("thread_turns", "Screws: turns of the thread in a tapped hole", 5.0, ""),
    thumb("screw_rest_mm", "Screws: length that stands out of the nut", 16.0, "mm"),
    Limit {
        key: "edge_diameters", name: "Holes: distance from the middle to the edge, in diameters", value: 1.5, unit: "×",
        basis: "Smallest distance of the Aluminum Design Manual, J.5.3, as this page gives it; 2 is better", url: "https://www.engineeringexpress.com/wiki/steel-bolt-edge-distance-requirements/",
    },
    Limit {
        key: "plate_metal_mm", name: "Plates: metal that carries a motor or a bearing", value: 3.175, unit: "mm",
        basis: "The handbook of FRCDesign.org uses 1/8 in for structure, and 1/4 in for joints with a high load", url: "https://www.frcdesign.org/design-handbook/structure/materials/",
    },
    Limit {
        key: "plate_plastic_mm", name: "Plates: plastic that carries a motor or a bearing", value: 6.0, unit: "mm",
        basis: "The handbook of FRCDesign.org uses 1/4 in polycarbonate for strength; some sheets are 6 mm", url: "https://www.frcdesign.org/design-handbook/structure/materials/",
    },
    thumb("plate_span", "Plates: length for each mm of thickness", 150.0, "×"),
    thumb("belt_mm", "Belts: distance out of line", 0.5, "mm"),
    thumb("rope_deg", "Ropes: angle to the spool", 2.0, "°"),
    thumb("piece_mm", "Game piece: distance between rollers; 0 is the size of the piece", 0.0, "mm"),
    thumb("shot_from_m", "Shot: distance to the goal", 1.5, "m"),
    thumb("sink_mm", "Movement: depth below the floor", 3.0, "mm"),
    thumb("overhang_deg", "3D print: overhang from the vertical", 45.0, "°"),
    thumb("overhang_mm2", "3D print: area that may hang free", 60.0, "mm²"),
    thumb("bed_mm", "3D print: edge of the printer bed", 256.0, "mm"),
];

#[derive(Clone, Debug)]
pub struct Limits(HashMap<&'static str, f64>);

impl Limits {
    /// The limits with the changes of a team
    pub fn of(document: &Document) -> Limits {
        let own = document.extra.get(KEY);
        Limits(LIMITS.iter().map(|l| (l.key, own.and_then(|o| o[l.key].as_f64()).filter(|v| v.is_finite() && *v >= 0.0).unwrap_or(l.value))).collect())
    }

    pub fn get(&self, key: &str) -> f64 {
        self.0[key]
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Fix {
    /// Text of the button
    pub label: &'static str,
    pub command: Command,
}

#[derive(Clone, Debug, Serialize)]
pub struct Issue {
    /// Stable name; the window has the text and the reason for it
    pub code: &'static str,
    pub level: Level,
    /// Instances, from the robot down
    pub items: Vec<Vec<Id>>,
    /// Names and numbers for the text
    pub args: Vec<Value>,
    pub limit: Option<&'static str>,
    /// Number in the game manual
    pub rule: Option<&'static str>,
    pub mechanism: Option<Id>,
    pub fix: Option<Fix>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Report {
    pub issues: Vec<Issue>,
    /// Each check with the number of things that it looked at; 0 means there was nothing
    pub checked: Vec<(&'static str, usize)>,
}

/// The robot with everything that the checks need
pub struct Robot<'a> {
    pub document: &'a Document,
    pub library: &'a Library,
    pub scene: &'a Scene,
    pub bodies: &'a [Option<Arc<Body>>],
    /// For each leaf in the coordinates of the robot
    pub mounts: &'a [Vec<Mount>],
}

/// Parts of an assembly that hold together
struct Cluster {
    leaves: Vec<usize>,
    /// Instances of the assembly that has the cluster
    instances: Vec<Id>,
}

struct Loose<'a> {
    assembly: &'a Assembly,
    depth: usize,
    main: Vec<usize>,
    others: Vec<Cluster>,
}

pub(crate) fn round(v: f64, digits: i32) -> f64 {
    let k = 10f64.powi(digits);
    (v * k).round() / k
}

/// Set of numbers that are joined step by step
struct Union(Vec<usize>);

impl Union {
    fn root(&mut self, mut n: usize) -> usize {
        while self.0[n] != n {
            self.0[n] = self.0[self.0[n]];
            n = self.0[n];
        }
        n
    }

    fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.root(a), self.root(b));
        self.0[b] = a;
    }
}

/// The moving joint above a leaf, with its axis in the coordinates of the robot
#[derive(Clone, Copy)]
pub struct Driven<'a> {
    pub assembly: Id,
    pub joint: &'a Joint,
    pub origin: Vec3,
    pub axis: Vec3,
}

impl<'a> Robot<'a> {
    pub fn component(&self, n: usize) -> Option<&'a Component> {
        match &self.scene.shapes[self.scene.leaves[n].shape].origin {
            Origin::Component(key) => self.library.get(key),
            _ => None,
        }
    }

    pub(crate) fn is(&self, n: usize, category: &str) -> bool {
        self.component(n).is_some_and(|c| c.category == category)
    }

    pub(crate) fn part(&self, n: usize) -> Option<&'a Part> {
        match self.scene.shapes[self.scene.leaves[n].shape].origin {
            Origin::Part(id) => self.document.part(id).map(|p| &**p),
            _ => None,
        }
    }

    pub(crate) fn body(&self, n: usize) -> Option<&'a Body> {
        self.bodies[self.scene.leaves[n].shape].as_deref()
    }

    pub(crate) fn shown(&self) -> impl Iterator<Item = usize> + '_ {
        (0..self.scene.leaves.len()).filter(|n| !self.scene.leaves[*n].hidden)
    }

    pub(crate) fn name(&self, n: usize) -> &'a str {
        &self.scene.leaves[n].name
    }

    pub(crate) fn path(&self, n: usize) -> Vec<Id> {
        self.scene.leaves[n].path.clone()
    }

    pub(crate) fn boxed(&self, n: usize) -> Option<[Vec3; 2]> {
        let (b, t) = (self.body(n)?, &self.scene.leaves[n].transform);
        let mut out = [[f64::INFINITY; 3], [f64::NEG_INFINITY; 3]];
        for c in 0..8 {
            let p = t.point(std::array::from_fn(|i| if c >> i & 1 == 0 { b.solid.low[i] } else { b.solid.high[i] }));
            for i in 0..3 {
                (out[0][i], out[1][i]) = (out[0][i].min(p[i]), out[1][i].max(p[i]));
            }
        }
        Some(out)
    }

    /// Box around several items
    pub(crate) fn together(&self, leaves: &[usize]) -> Option<[Vec3; 2]> {
        leaves.iter().filter_map(|n| self.boxed(*n)).reduce(|a, b| [std::array::from_fn(|i| a[0][i].min(b[0][i])), std::array::from_fn(|i| a[1][i].max(b[1][i]))])
    }

    /// Assembly of a depth of a path
    pub(crate) fn assembly(&self, path: &[Id]) -> Option<&'a Assembly> {
        let mut a = self.document.assembly(self.document.root)?;
        for id in path {
            let Source::Assembly { id } = a.instance(*id)?.source else { return None };
            a = self.document.assembly(id)?;
        }
        Some(a)
    }

    /// First joint above the leaf that is not fixed
    pub fn driven(&self, n: usize) -> Option<Driven<'a>> {
        let path = &self.scene.leaves[n].path;
        for depth in (0..path.len()).rev() {
            let a = self.assembly(&path[..depth])?;
            let mut at = path[depth];
            while let Some(j) = a.joints.iter().find(|j| j.child == at) {
                if j.kind != JointKind::Fixed {
                    let mut place = Transform::default();
                    for (k, id) in path[..depth].iter().enumerate() {
                        place = place.then_local(self.assembly(&path[..k])?.poses(&HashMap::new()).get(id)?);
                    }
                    let place = place.then_local(a.poses(&HashMap::new()).get(&j.parent)?);
                    return Some(Driven { assembly: a.id, joint: j, origin: place.point(j.origin), axis: unit(place.direction(j.axis))? });
                }
                at = j.parent;
            }
        }
        None
    }

    pub(crate) fn is_shaft(&self, n: usize) -> bool {
        self.is(n, "shaft") || self.part(n).is_some_and(|p| p.features.iter().find(|f| f.enabled).is_some_and(|f| matches!(f.kind, FeatureKind::HexShaft { .. })))
    }

    /// The longest outside of a shaft
    pub(crate) fn longest(&self, n: usize) -> Option<&'a Mount> {
        self.mounts[n].iter().filter(|m| m.kind == Kind::Shaft).max_by(|a, b| a.depth.total_cmp(&b.depth))
    }

    /// Bearings of the library on a shaft, and round holes of own parts that are only a little larger, each with its place along it
    pub(crate) fn seats(&self, n: usize, m: &Mount) -> Vec<(usize, f64)> {
        let turns = |h: &Mount| h.kind == Kind::Hole && !h.hex && m.same_axis(h, 0.3) && (0.0..0.5).contains(&(h.size - if m.hex { m.size * 1.1547 } else { m.size }));
        let seat = |o: usize| {
            if self.is(o, "bearing") {
                self.mounts[o].iter().find(|b| b.kind == Kind::Hole && m.same_axis(b, 0.3))
            } else {
                self.mounts[o].iter().find(|h| self.part(o).is_some() && turns(h))
            }
        };
        let mut out: Vec<(usize, f64)> = self.shown().filter(|o| *o != n).filter_map(|o| Some((o, m.away(seat(o)?.middle()).1))).collect();
        out.retain(|s| (-m.depth - 1.0..=1.0).contains(&s.1));
        out.sort_by(|a, b| a.1.total_cmp(&b.1));
        out
    }

    /// True if material is not farther than `gap` from the other leaf
    pub(crate) fn touch(&self, a: usize, b: usize, gap: f64) -> bool {
        let (Some(x), Some(y)) = (self.body(a), self.body(b)) else { return false };
        near::near(x.tree(), y.tree(), &self.scene.leaves[a].transform.inverse().then_local(&self.scene.leaves[b].transform), gap).is_some()
    }

    fn clusters(&self, a: &'a Assembly, path: &mut Vec<Id>, index: &HashMap<&[Id], usize>, volume: &[f64], loose: &mut Vec<Loose<'a>>) -> Vec<usize> {
        let mut nodes: Vec<Vec<usize>> = vec![];
        for i in &a.instances {
            path.push(i.id);
            nodes.push(match &i.source {
                Source::Assembly { id } => self.document.assembly(*id).map(|a| self.clusters(a, path, index, volume, loose)).unwrap_or_default(),
                _ => index.get(&path[..]).map(|n| vec![*n]).unwrap_or_default(),
            });
            path.pop();
        }
        let at: HashMap<Id, usize> = a.instances.iter().enumerate().map(|(n, i)| (i.id, n)).collect();
        let mut sets = Union((0..nodes.len()).collect());
        for j in &a.joints {
            if let (Some(p), Some(c)) = (at.get(&j.parent), at.get(&j.child)) {
                sets.join(*p, *c);
            }
        }
        let mut groups: BTreeMap<usize, Cluster> = BTreeMap::new();
        for (n, leaves) in nodes.into_iter().enumerate().filter(|n| !n.1.is_empty()) {
            let g = groups.entry(sets.root(n)).or_insert(Cluster { leaves: vec![], instances: vec![] });
            g.leaves.extend(leaves);
            g.instances.push(a.instances[n].id);
        }
        let mut groups: Vec<Cluster> = groups.into_values().collect();
        // The largest group is the frame
        let size = |c: &Cluster| c.leaves.iter().map(|n| volume[*n]).sum::<f64>();
        groups.sort_by(|a, b| size(b).total_cmp(&size(a)));
        if groups.is_empty() {
            return vec![];
        }
        let others = groups.split_off(1);
        let main = groups.remove(0).leaves;
        if !others.is_empty() {
            loose.push(Loose { assembly: a, depth: path.len(), main: main.clone(), others });
        }
        main
    }

    /// Pairs of leaves whose boxes are not farther apart than `gap`
    pub(crate) fn neighbours(&self, gap: f64) -> Vec<(usize, usize)> {
        let mut boxes: Vec<(usize, [Vec3; 2])> = self.shown().filter_map(|n| Some((n, self.boxed(n)?))).collect();
        boxes.sort_by(|a, b| a.1[0][0].total_cmp(&b.1[0][0]));
        let mut out = vec![];
        for (i, (n, a)) in boxes.iter().enumerate() {
            for (m, b) in boxes[i + 1..].iter().take_while(|b| b.1[0][0] <= a[1][0] + gap) {
                if (1..3).all(|k| a[0][k] <= b[1][k] + gap && b[0][k] <= a[1][k] + gap) {
                    out.push((*n, *m));
                }
            }
        }
        out
    }
}

struct Work<'a> {
    r: &'a Robot<'a>,
    limits: Limits,
    out: Report,
}

pub(crate) fn issue(code: &'static str, level: Level) -> Issue {
    Issue { code, level, items: vec![], args: vec![], limit: None, rule: None, mechanism: None, fix: None }
}

/// A gear or a sprocket of an own part, in the coordinates of the robot
pub(crate) struct Toothed {
    pub(crate) leaf: usize,
    pub(crate) teeth: f64,
    /// Module of a gear, or the pitch of a sprocket
    pub(crate) step: f64,
    pub(crate) center: Vec3,
    pub(crate) axis: Vec3,
    pub(crate) width: f64,
}

/// Gears or sprockets of own parts
pub(crate) fn toothed(r: &Robot, sprockets: bool) -> Vec<Toothed> {
    let mut out = vec![];
    for n in r.shown() {
        let Some(p) = r.part(n) else { continue };
        let t = &r.scene.leaves[n].transform;
        for f in p.features.iter().filter(|f| f.enabled) {
            let (frame, teeth, step, width) = match &f.kind {
                FeatureKind::Gear { frame, teeth, module_mm, width, .. } if !sprockets => (frame, *teeth, *module_mm, *width),
                FeatureKind::Sprocket { frame, teeth, pitch, width, .. } if sprockets => (frame, *teeth, *pitch, *width),
                _ => continue,
            };
            let axis = t.direction(frame.z);
            out.push(Toothed { leaf: n, teeth: f64::from(teeth), step, center: add(t.point(frame.origin), scale(axis, width / 2.0)), axis, width });
        }
    }
    out
}

/// Moves one item, if both are in one assembly and it is not held by something else
pub(crate) fn slide(r: &Robot, n: usize, with: usize, by: Vec3) -> Option<Fix> {
    let (a, b) = (&r.scene.leaves[n].path, &r.scene.leaves[with].path);
    let (last, before) = a.split_last()?;
    if before != &b[..b.len() - 1] {
        return None;
    }
    let assembly = r.assembly(before)?;
    let mut place = Transform::default();
    for (k, id) in before.iter().enumerate() {
        place = place.then_local(r.assembly(&before[..k])?.poses(&HashMap::new()).get(id)?);
    }
    let by = Transform::translation(place.inverse().direction(by));
    Some(Fix { label: "Move it into the plane", command: Command::Move { assembly: assembly.id, instances: vec![*last], by, values: HashMap::new() } })
}

pub fn check(robot: &Robot) -> Report {
    let mut w = Work { r: robot, limits: Limits::of(robot.document), out: Report::default() };
    if robot.scene.leaves.is_empty() {
        return w.out;
    }
    w.floating();
    w.motors();
    w.shafts();
    w.gears();
    w.chains();
    w.joints();
    w.mechanisms();
    w.floor();
    w.swerve();
    w.devices();
    w.screws();
    w.holes();
    w.prints();
    crate::power::places(robot, &mut w.out);
    crate::power::Power::of(robot).check(&w.limits, &mut w.out);
    crate::stance::check(robot, &w.limits, &mut w.out);
    w.out.issues.sort_by_key(|i| i.level);
    w.out
}

impl<'a> Work<'a> {
    fn say(&mut self, i: Issue) {
        self.out.issues.push(i);
    }

    fn looked(&mut self, code: &'static str, count: usize) {
        self.out.checked.push((code, count));
    }

    fn floating(&mut self) {
        let r = self.r;
        let index: HashMap<&[Id], usize> = r.scene.leaves.iter().enumerate().map(|(n, l)| (&l.path[..], n)).collect();
        let volume: Vec<f64> = (0..r.scene.leaves.len()).map(|n| r.body(n).map_or(0.0, |b| b.solid.volume.abs())).collect();
        let mut loose = vec![];
        if let Some(root) = r.document.assembly(r.document.root) {
            r.clusters(root, &mut vec![], &index, &volume, &mut loose);
        }
        let mut beside: HashMap<usize, Vec<usize>> = HashMap::new();
        if !loose.is_empty() {
            for (a, b) in r.neighbours(0.5) {
                beside.entry(a).or_default().push(b);
                beside.entry(b).or_default().push(a);
            }
        }
        self.looked("floating", r.scene.leaves.len());
        for l in loose {
            // Which cluster has a leaf; the frame is 0
            let mut owner: HashMap<usize, usize> = l.main.iter().map(|n| (*n, 0)).collect();
            for (k, c) in l.others.iter().enumerate() {
                owner.extend(c.leaves.iter().map(|n| (*n, k + 1)));
            }
            let mut held = vec![false; l.others.len() + 1];
            held[0] = true;
            let mut commands = vec![];
            loop {
                let mut found = None;
                'search: for (k, c) in l.others.iter().enumerate().filter(|(k, _)| !held[k + 1]) {
                    for n in &c.leaves {
                        // Two seats of one shaft are better than a side that only lies there
                        for m in beside.get(n).into_iter().flatten().filter(|m| owner.get(m).is_some_and(|o| held[*o])) {
                            if r.touch(*n, *m, 0.3) {
                                found = Some((k, *n, *m));
                                break 'search;
                            }
                        }
                    }
                }
                let Some((k, n, m)) = found else { break };
                held[k + 1] = true;
                // The top of the tree of joints in this group gets the new joint
                let mut child = r.scene.leaves[n].path[l.depth];
                while let Some(j) = l.assembly.joints.iter().find(|j| j.child == child) {
                    child = j.parent;
                }
                commands.push(Command::PutJoint { assembly: l.assembly.id, joint: Joint::fixed(r.scene.leaves[m].path[l.depth], child) });
            }
            let items: Vec<Vec<Id>> = l.others.iter().flat_map(|c| &c.instances).map(|i| {
                let leaf = l.others.iter().flat_map(|c| &c.leaves).find(|n| r.scene.leaves[**n].path[l.depth] == *i);
                leaf.map_or(vec![*i], |n| r.scene.leaves[*n].path[..=l.depth].to_vec())
            }).collect();
            let main = l.main.first().map_or("", |n| r.document.instance(r.scene.leaves[*n].path[l.depth]).map_or("", |i| &i.1.name));
            let fix = (!commands.is_empty()).then(|| Fix { label: "Join what touches", command: Command::Batch { label: "Join loose parts".into(), commands: commands.clone() } });
            let args = vec![json!(items.len()), json!(l.assembly.name), json!(main), json!(l.others.len() - commands.len())];
            self.say(Issue { items, args, fix, ..issue("floating", Level::Warning) });
        }
    }

    /// Something that takes the torque must be on the shaft of each motor
    fn motors(&mut self) {
        let r = self.r;
        let motors: Vec<usize> = r.shown().filter(|n| r.is(*n, "motor")).collect();
        let taker = |n: usize| {
            matches!(r.component(n).map(|c| &*c.category), Some("power_transmission" | "gearbox" | "swerve_module" | "wheel" | "shaft"))
                || r.part(n).is_some_and(|p| p.features.iter().any(|f| f.enabled && matches!(f.kind, FeatureKind::Gear { .. } | FeatureKind::Sprocket { .. } | FeatureKind::HexShaft { .. })))
        };
        let takers: Vec<usize> = r.shown().filter(|n| taker(*n)).collect();
        for n in &motors {
            let t = &r.scene.leaves[*n].transform;
            let out = t.direction([0.0, 0.0, -1.0]);
            let on = |m: &&usize| {
                let Some([low, high]) = r.boxed(**m) else { return false };
                let boxes = matches!(r.component(**m).map(|c| &*c.category), Some("gearbox" | "swerve_module"));
                (1..=8).map(|k| add(t.at, scale(out, 5.0 * f64::from(k)))).any(|p| {
                    let inside = (0..3).all(|i| (low[i] - 2.0..=high[i] + 2.0).contains(&p[i]));
                    // A gear or a wheel must have its middle on the shaft
                    let way = r.scene.leaves[**m].transform.direction([0.0, 0.0, 1.0]);
                    let v = sub(r.scene.leaves[**m].transform.at, t.at);
                    inside && (boxes || dot(way, out).abs() > 0.999 && length(sub(v, scale(out, dot(v, out)))) < 1.0)
                })
            };
            if !takers.iter().any(|m| on(&m)) {
                self.say(Issue { items: vec![r.path(*n)], args: vec![json!(r.name(*n))], ..issue("motor_free", Level::Warning) });
            }
        }
        self.looked("motor_free", motors.len());
    }

    fn shafts(&mut self) {
        let r = self.r;
        let shafts: Vec<usize> = r.shown().filter(|n| r.is_shaft(*n)).collect();
        for n in &shafts {
            let Some(m) = r.longest(*n) else { continue };
            let mut at: Vec<f64> = r.seats(*n, m).into_iter().map(|s| s.1).collect();
            at.retain(|v| (-m.depth - 1.0..=1.0).contains(v));
            at.sort_by(f64::total_cmp);
            at.dedup_by(|a, b| (*a - *b).abs() < 3.0);
            if at.len() < 2 {
                self.say(Issue { items: vec![r.path(*n)], args: vec![json!(r.name(*n)), json!(at.len())], ..issue("shaft_bearings", Level::Warning) });
            }
        }
        self.looked("shaft_bearings", shafts.len());
    }

    fn gears(&mut self) {
        let r = self.r;
        let gears = toothed(r, false);
        let (far, close, face) = (self.limits.get("gear_far_mm"), self.limits.get("gear_near_mm"), self.limits.get("gear_face"));
        let mut meets = vec![false; gears.len()];
        for i in 0..gears.len() {
            for j in i + 1..gears.len() {
                let (a, b) = (&gears[i], &gears[j]);
                if a.leaf == b.leaf || dot(a.axis, b.axis).abs() < 0.9999 {
                    continue;
                }
                let v = sub(b.center, a.center);
                let along = dot(v, a.axis);
                let way = sub(v, scale(a.axis, along));
                let distance = length(way);
                let ideal = (a.step * a.teeth + b.step * b.teeth) / 2.0;
                let tips = ideal + a.step + b.step;
                let shared = (a.width + b.width) / 2.0 - along.abs();
                // Farther apart than the tips are two gears that have nothing to do with each other
                if distance > tips + 1.5 || distance < 0.6 * ideal || shared < -12.0 {
                    continue;
                }
                (meets[i], meets[j]) = (true, true);
                let base = |code, level| Issue { items: vec![r.path(a.leaf), r.path(b.leaf)], args: vec![json!(r.name(a.leaf)), json!(r.name(b.leaf))], ..issue(code, level) };
                let with = |i: Issue, more: Vec<Value>, limit| Issue { args: [i.args.clone(), more].concat(), limit, ..i };
                if (a.step / b.step - 1.0).abs() > 0.01 {
                    self.say(with(base("gear_module", Level::Error), vec![json!(round(a.step, 3)), json!(round(b.step, 3))], None));
                    continue;
                }
                let least = a.width.min(b.width);
                if shared < face * least {
                    let fix = slide(r, b.leaf, a.leaf, scale(a.axis, -along));
                    self.say(Issue { fix, ..with(base("gear_plane", if shared <= 0.0 { Level::Error } else { Level::Warning }), vec![json!(round(along.abs(), 2))], Some("gear_face")) });
                }
                if distance - ideal > far || ideal - distance > close {
                    let level = if distance - ideal > 1.8 * a.step || ideal > distance { Level::Error } else { Level::Warning };
                    let code = if distance > ideal { "gear_far" } else { "gear_near" };
                    self.say(with(base(code, level), vec![json!(round(distance, 3)), json!(round(ideal, 3))], Some(if distance > ideal { "gear_far_mm" } else { "gear_near_mm" })));
                }
                self.follow(a, b);
            }
        }
        for (g, _) in gears.iter().zip(&meets).filter(|m| !m.1) {
            self.say(Issue { items: vec![r.path(g.leaf)], args: vec![json!(r.name(g.leaf))], ..issue("gear_alone", Level::Warning) });
        }
        self.looked("gear_distance", gears.len());
    }

    /// Two gears that mesh turn together with the ratio of their teeth
    fn follow(&mut self, a: &Toothed, b: &Toothed) {
        let r = self.r;
        let (Some(x), Some(y)) = (r.driven(a.leaf), r.driven(b.leaf)) else { return };
        let on = |d: &Driven, g: &Toothed| {
            let v = sub(g.center, d.origin);
            d.joint.kind == JointKind::Revolute && dot(d.axis, g.axis).abs() > 0.999 && length(sub(v, scale(d.axis, dot(v, d.axis)))) < 0.5
        };
        if x.joint.id == y.joint.id || x.assembly != y.assembly || !on(&x, a) || !on(&y, b) {
            return;
        }
        // The outsides of gears turn against each other
        let way = -dot(x.axis, y.axis).signum();
        let direct = |c: &Joint, p: &Joint| c.follows.filter(|f| f.joint == p.id).map(|f| f.ratio);
        let found = match (direct(y.joint, x.joint), direct(x.joint, y.joint)) {
            (Some(v), _) => Some((v, way * a.teeth / b.teeth)),
            (_, Some(v)) => Some((v, way * b.teeth / a.teeth)),
            _ => None,
        };
        // Through other joints it can still be right
        if found.is_none() && (x.joint.follows.is_some() && y.joint.follows.is_some()) {
            return;
        }
        let right = found.is_some_and(|(v, want)| (v - want).abs() < 0.002 * want.abs());
        if right {
            return;
        }
        let (child, parent, ratio) = if y.joint.follows.is_none_or(|f| f.joint == x.joint.id) && direct(x.joint, y.joint).is_none() {
            (y.joint, x.joint, way * a.teeth / b.teeth)
        } else {
            (x.joint, y.joint, way * b.teeth / a.teeth)
        };
        let joint = Joint { follows: Some(Follow { joint: parent.id, ratio }), ..child.clone() };
        let fix = Some(Fix { label: "Turn them together", command: Command::PutJoint { assembly: x.assembly, joint } });
        let args = vec![json!(r.name(a.leaf)), json!(r.name(b.leaf)), json!(round(ratio, 4)), json!(found.map(|f| round(f.0, 4)))];
        let code = if found.is_some() { "gear_ratio" } else { "gear_loose" };
        self.say(Issue { items: vec![r.path(a.leaf), r.path(b.leaf)], args, fix, ..issue(code, Level::Warning) });
    }

    fn chains(&mut self) {
        let r = self.r;
        let all = toothed(r, true);
        let most = self.limits.get("chain_mm");
        let mut meets = vec![false; all.len()];
        for i in 0..all.len() {
            for j in i + 1..all.len() {
                let (a, b) = (&all[i], &all[j]);
                let v = sub(b.center, a.center);
                let along = dot(v, a.axis);
                let distance = length(sub(v, scale(a.axis, along)));
                let out = |g: &Toothed| g.step / (2.0 * (std::f64::consts::PI / g.teeth).sin());
                if dot(a.axis, b.axis).abs() < 0.9999 || along.abs() > 15.0 || distance < out(a) + out(b) {
                    continue;
                }
                let base = |code, level| Issue { items: vec![r.path(a.leaf), r.path(b.leaf)], args: vec![json!(r.name(a.leaf)), json!(r.name(b.leaf))], ..issue(code, level) };
                let with = |i: Issue, more: Vec<Value>, limit| Issue { args: [i.args.clone(), more].concat(), limit, ..i };
                if (a.step / b.step - 1.0).abs() > 0.01 {
                    continue;
                }
                (meets[i], meets[j]) = (true, true);
                if along.abs() > 0.5 {
                    let fix = slide(r, b.leaf, a.leaf, scale(a.axis, -along));
                    self.say(Issue { fix, ..with(base("chain_plane", Level::Warning), vec![json!(round(along.abs(), 2))], None) });
                }
                let [below, above] = chain_distances(a.teeth, b.teeth, a.step, distance);
                let error = (distance - below).min(above - distance);
                if error > most {
                    let links = chain_links(a.teeth, b.teeth, a.step, distance);
                    self.say(with(base("chain_length", Level::Warning), vec![json!(round(distance, 2)), json!(round(below, 2)), json!(round(above, 2)), json!(round(links, 2))], Some("chain_mm")));
                }
            }
        }
        for (g, _) in all.iter().zip(&meets).filter(|m| !m.1) {
            self.say(Issue { items: vec![r.path(g.leaf)], args: vec![json!(r.name(g.leaf))], ..issue("sprocket_alone", Level::Warning) });
        }
        self.looked("chain_length", all.len());
    }

    fn joints(&mut self) {
        let r = self.r;
        let mut count = 0;
        for (a, j) in r.document.assemblies.iter().flat_map(|a| a.joints.iter().map(move |j| (a, j))).filter(|(_, j)| j.kind != JointKind::Fixed && j.follows.is_none()) {
            count += 1;
            if j.limits.is_some_and(|l| l[1] > l[0]) {
                continue;
            }
            let below = a.with_children(j.child);
            let leaves: Vec<usize> = r.shown().filter(|n| r.scene.leaves[*n].path.iter().any(|id| below.contains(id))).collect();
            let Some(first) = leaves.first() else { continue };
            let mechanism = r.document.mechanisms.iter().find(|m| m.joint == Some(j.id));
            let range = mechanism.and_then(|m| match m.kind {
                MechanismKind::Elevator { travel_mm, .. } if j.kind == JointKind::Slider => Some([0.0, travel_mm]),
                MechanismKind::Arm { from_deg, to_deg, .. } if j.kind == JointKind::Revolute => Some([from_deg.min(to_deg), from_deg.max(to_deg)]),
                _ => None,
            });
            // A shaft or a roller turns without end; an arm has its mass beside the axis
            if j.kind == JointKind::Revolute && range.is_none() {
                let Some(d) = r.driven(*first).filter(|d| d.joint.id == j.id) else { continue };
                let (mut mass, mut sum) = (0.0, [0.0; 3]);
                for b in leaves.iter().filter_map(|n| Some((n, r.body(*n)?))) {
                    let v = b.1.solid.volume.abs();
                    (mass, sum) = (mass + v, add(sum, scale(r.scene.leaves[*b.0].transform.point(b.1.solid.center), v)));
                }
                let v = sub(scale(sum, 1.0 / f64::max(mass, 1e-9)), d.origin);
                if length(sub(v, scale(d.axis, dot(v, d.axis)))) < 10.0 {
                    continue;
                }
            }
            let fix = range.map(|[low, high]| Fix {
                label: "Use the range of the mechanism",
                command: Command::PutJoint { assembly: a.id, joint: Joint { limits: Some([low.min(j.value), high.max(j.value)]), ..j.clone() } },
            });
            let code = if j.kind == JointKind::Slider { "slider_limits" } else { "turn_limits" };
            self.say(Issue { items: vec![r.path(*first)], args: vec![json!(j.name)], mechanism: mechanism.map(|m| m.id), fix, ..issue(code, Level::Warning) });
        }
        self.looked("limits", count);
    }

    fn mechanisms(&mut self) {
        let r = self.r;
        for m in &r.document.mechanisms {
            let base = |code, level| Issue { mechanism: Some(m.id), ..issue(code, level) };
            let Some(motor) = r.library.get(&m.motor).and_then(Motor::of) else {
                self.say(Issue { args: vec![json!(m.name), json!(m.motor)], ..base("motor_data", Level::Unknown) });
                continue;
            };
            let run = mechanism::run(m, &motor);
            let wanted = self.limits.get("motor_margin");
            let put = |ratio: f64| Command::PutMechanism { mechanism: Mechanism { ratio, ..(**m).clone() } };
            if let MechanismKind::Drivetrain { .. } = m.kind {
                let (slow, fast) = (self.limits.get("drive_slow"), self.limits.get("drive_fast"));
                if run.free_speed > fast || run.free_speed < slow {
                    let (code, limit) = if run.free_speed > fast { ("drive_fast", "drive_fast") } else { ("drive_slow", "drive_slow") };
                    self.say(Issue { args: vec![json!(m.name), json!(round(run.free_speed, 2)), json!(self.limits.get(limit))], limit: Some(limit), ..base(code, Level::Warning) });
                }
                continue;
            }
            // The fastest ratio that also has the margin
            let good = |t: &&mechanism::RatioRow| t.time_s.is_some() && t.margin.is_none_or(|v| v >= wanted);
            let mut rows = mechanism::ratios(m, &motor);
            if !rows.iter().any(|r| good(&r)) {
                rows = mechanism::ratios(&Mechanism { ratio: m.ratio * 16.0, ..(**m).clone() }, &motor);
            }
            let best = rows.iter().filter(good).min_by(|a, b| a.time_s.unwrap_or(f64::MAX).total_cmp(&b.time_s.unwrap_or(f64::MAX)));
            let fix = best.map(|b| Fix { label: "Use the better ratio", command: put(round(b.ratio, 1).max(0.1)) });
            let better = json!(best.map(|b| round(b.ratio, 1)));
            if let Some(margin) = run.margin.filter(|v| *v < wanted) {
                let (code, level) = if margin < 1.0 { ("motor_stalls", Level::Error) } else { ("motor_weak", Level::Warning) };
                self.say(Issue { args: vec![json!(m.name), json!(round(margin, 2)), json!(wanted), better], limit: Some("motor_margin"), fix, ..base(code, level) });
            } else if !run.reached {
                self.say(Issue { args: vec![json!(m.name), better], fix, ..base("never_there", Level::Error) });
            } else if let Some((b, time)) = best.and_then(|b| Some((b, b.time_s?))).filter(|b| b.1 < run.time_s * (1.0 - self.limits.get("ratio_gain"))) {
                let code = if b.ratio > m.ratio { "ratio_low" } else { "ratio_high" };
                self.say(Issue { args: vec![json!(m.name), json!(round(run.time_s, 2)), better, json!(round(time, 2))], limit: Some("ratio_gain"), fix, ..base(code, Level::Warning) });
            }
        }
        self.looked("motor_margin", r.document.mechanisms.len());
    }

    fn floor(&mut self) {
        let r = self.r;
        let most = self.limits.get("floor_mm");
        let lows: Vec<(usize, f64)> = r.shown().filter_map(|n| Some((n, r.boxed(n)?[0][2]))).collect();
        let flat = |n: usize| r.scene.leaves[n].transform.direction([0.0, 0.0, 1.0])[2].abs() < 0.02;
        let lowest = lows.iter().map(|l| l.1).fold(f64::INFINITY, f64::min);
        let modules: Vec<(usize, f64)> = lows.iter().copied().filter(|l| r.is(l.0, "swerve_module")).collect();
        // Other wheels only count when they are near the floor; a roller of an intake is not
        let wheels: Vec<(usize, f64)> = if modules.is_empty() {
            let high = |n: usize| r.component(n).and_then(|c| if let Some(Shape::Wheel { diameter, .. }) = c.shape { Some(diameter) } else { None });
            let all: Vec<_> = lows.iter().copied().filter(|l| r.is(l.0, "wheel") && flat(l.0) && high(l.0).is_some_and(|d| d > 70.0)).collect();
            let low = all.iter().map(|l| l.1).fold(f64::INFINITY, f64::min);
            all.into_iter().filter(|l| l.1 < low + 25.0).collect()
        } else {
            modules
        };
        self.looked("floor", wheels.len());
        let Some(floor) = wheels.iter().map(|w| w.1).reduce(f64::min) else { return };
        for (n, low) in wheels.iter().filter(|w| w.1 > floor + most) {
            self.say(Issue { items: vec![r.path(*n)], args: vec![json!(r.name(*n)), json!(round(low - floor, 1))], limit: Some("floor_mm"), ..issue("wheel_high", Level::Error) });
        }
        if lowest < floor - 0.05 {
            let below: Vec<&(usize, f64)> = lows.iter().filter(|l| l.1 < floor - 0.05).collect();
            let items = below.iter().map(|l| r.path(l.0)).collect();
            self.say(Issue { items, args: vec![json!(r.name(below[0].0)), json!(below.len() - 1), json!(round(floor - lowest, 1))], ..issue("below_wheels", Level::Error) });
        }
    }

    fn swerve(&mut self) {
        let r = self.r;
        let modules: Vec<usize> = r.shown().filter(|n| r.is(*n, "swerve_module")).collect();
        self.looked("swerve", modules.len());
        let middle = scale(modules.iter().fold([0.0; 3], |s, n| add(s, r.scene.leaves[*n].transform.at)), 1.0 / modules.len().max(1) as f64);
        for n in &modules {
            let t = &r.scene.leaves[*n].transform;
            let up = t.direction([0.0, 0.0, 1.0]);
            // About the place where the wheel stands
            let turn = |axis: Vec3, angle: f64| {
                let path = &r.scene.leaves[*n].path;
                let (last, before) = path.split_last()?;
                let assembly = r.assembly(before)?;
                let mut place = Transform::default();
                for (k, id) in before.iter().enumerate() {
                    place = place.then_local(r.assembly(&before[..k])?.poses(&HashMap::new()).get(id)?);
                }
                let by = place.inverse().then_local(&Transform::turn_about(t.at, axis, angle)).then_local(&place);
                Some(Fix { label: "Turn it", command: Command::Move { assembly: assembly.id, instances: vec![*last], by, values: HashMap::new() } })
            };
            if up[2] < 0.9998 {
                let axis = unit(cross(up, [0.0, 0.0, 1.0])).unwrap_or([1.0, 0.0, 0.0]);
                let fix = turn(axis, up[2].clamp(-1.0, 1.0).acos());
                self.say(Issue { items: vec![r.path(*n)], args: vec![json!(r.name(*n)), json!(round(up[2].clamp(-1.0, 1.0).acos().to_degrees(), 1))], fix, ..issue("swerve_tilted", Level::Error) });
                continue;
            }
            // The file of a maker is made for the front left corner, see `Component::features`; an envelope has no sides
            if modules.len() == 4 && r.component(*n).is_some_and(|c| c.cad.is_some()) {
                let away = sub(t.at, middle);
                let corner = |k: i32| dot(Transform::turn([0.0, 0.0, 1.0], f64::from(k) * std::f64::consts::FRAC_PI_2).direction(t.direction([1.0, 1.0, 0.0])), away);
                let best = [0, 1, 2, -1].into_iter().fold(0, |b, k| if corner(k) > corner(b) + 1.0 { k } else { b });
                if best != 0 {
                    let fix = turn([0.0, 0.0, 1.0], f64::from(best) * std::f64::consts::FRAC_PI_2);
                    self.say(Issue { items: vec![r.path(*n)], args: vec![json!(r.name(*n)), json!(best * 90)], fix, ..issue("swerve_turned", Level::Warning) });
                }
            }
        }
    }

    fn devices(&mut self) {
        let r = self.r;
        // Only a robot that can drive or that has a motor needs them
        let motors: Vec<usize> = r.shown().filter(|n| r.is(*n, "motor")).collect();
        let robot = !motors.is_empty() || !r.document.mechanisms.is_empty() || r.shown().any(|n| r.is(n, "swerve_module"));
        if !robot {
            return self.looked("devices", 0);
        }
        let have: Vec<&Component> = r.shown().filter_map(|n| r.component(n)).collect();
        let high = r.shown().filter_map(|n| r.boxed(n)).map(|b| b[1][2]).fold(0.0, f64::max);
        let new = document_is_new(r.document);
        // Rules of 2026; the manual of another season has other numbers
        let rule = |n: &'static str| (crate::season::frc_year(r.document) == Some(2026)).then_some(n);
        type Wanted = (&'static str, &'static str, &'static [&'static str], &'static str);
        let wanted: &[Wanted] = &[
            ("no_battery", "R601", &["mk-es17-12"], "mk-es17-12"),
            ("no_breaker", "R609", &["bussmann-cb285-120"], "bussmann-cb285-120"),
            ("no_distribution", "R609", &["rev-pdh", "ctre-pdp-2", "ctre-pdp", "ttb-powerhub"], "rev-pdh"),
            ("no_controller", "R701", &["ni-roborio-2", "limelight-systemcore"], "ni-roborio-2"),
            ("no_radio", "R702", &["vivid-vh-109"], "vivid-vh-109"),
            ("no_light", "R709", &["allen-bradley-rsl-855pb"], "allen-bradley-rsl-855pb"),
        ];
        for (n, (code, number, ids, first)) in wanted.iter().enumerate() {
            // A battery of the team has a capacity too
            let there = have.iter().any(|c| ids.contains(&&*c.id) || *code == "no_battery" && c.number("capacityAh").is_some());
            if there {
                continue;
            }
            let fix = r.library.get(first).filter(|_| !new).map(|c| {
                let at = Transform::translation([-250.0 + 100.0 * n as f64, 0.0, high + 60.0]);
                let instance = Instance::new(c.name.clone(), Source::Component { key: c.id.clone(), length: None }, at);
                Fix { label: "Add it above the robot", command: Command::PutInstance { assembly: r.document.root, instance } }
            });
            self.say(Issue { rule: rule(number), fix, ..issue(code, Level::Warning) });
        }
        let needs = motors.iter().filter(|n| r.component(**n).is_some_and(|c| !c.description_en.contains("integrated Talon FX"))).count();
        let controllers = have.iter().filter(|c| c.category == "motor_controller").count();
        if needs > controllers {
            self.say(Issue { args: vec![json!(needs), json!(controllers)], ..issue("few_controllers", Level::Warning) });
        }
        let bought = |ids: &[&str]| have.iter().any(|c| ids.contains(&&*c.id));
        if r.document.wires.is_empty() && !motors.is_empty() && bought(wanted[2].2) && bought(wanted[3].2) {
            self.say(issue("no_wires", Level::Warning));
        }
        self.looked("devices", wanted.len() + 2);
    }

    fn screws(&mut self) {
        let r = self.r;
        let number = |n: usize, key: &str| r.component(n).and_then(|c| c.number(key));
        let fasteners: Vec<usize> = r.shown().filter(|n| r.is(*n, "fastener")).collect();
        let all: Vec<usize> = fasteners.iter().copied().filter(|n| number(*n, "lengthMm").is_some()).collect();
        let nuts: Vec<usize> = fasteners.iter().copied().filter(|n| number(*n, "lengthMm").is_none() && number(*n, "heightMm").is_some()).collect();
        if all.is_empty() {
            return self.looked("screws", 0);
        }
        let rims: Vec<(usize, Vec<Rim>)> = r.shown().filter(|n| !fasteners.contains(n)).map(|n| {
            let holes = r.mounts[n].iter().filter(|m| m.kind == Kind::Hole && !m.hex);
            (n, holes.map(|m| Rim { center: m.frame.origin, out: m.frame.z, radius: m.size / 2.0, depth: m.depth }).collect())
        }).collect();
        let stacks = stacks(&rims);
        let boxes: Vec<(usize, [Vec3; 2])> = r.shown().filter_map(|n| Some((n, r.boxed(n)?))).collect();
        let (free, turns, most) = (self.limits.get("wrench_mm"), self.limits.get("thread_turns"), self.limits.get("screw_rest_mm"));
        for n in &all {
            let t = &r.scene.leaves[*n].transform;
            // The lower side of the head is at Z = 0, and the thread goes down
            let (head, up) = (t.at, t.direction([0.0, 0.0, 1.0]));
            let (Some(long), Some(d)) = (number(*n, "lengthMm"), number(*n, "threadDiameterMm")) else { continue };
            let pitch = number(*n, "threadsPerInch").map_or(0.8, |p| 25.4 / p);
            let on_axis = |p: Vec3| {
                let v = sub(p, head);
                let along = dot(v, up);
                (length(sub(v, scale(up, along))) < 0.5).then_some(along)
            };
            let nut = nuts.iter().copied().find(|m| on_axis(r.scene.leaves[*m].transform.at).is_some_and(|v| (-long - 25.0..=0.5).contains(&v)));
            // A head can also be at the other end of the holes
            let stack = stacks.iter().find(|s| dot(s.out, up).abs() > 0.999 && [s.head, add(s.head, scale(s.out, -s.grip))].into_iter().any(|p| on_axis(p).is_some_and(|v| v.abs() < 1.5)));
            let Some(stack) = stack else {
                self.say(Issue { items: vec![r.path(*n)], args: vec![json!(r.name(*n))], ..issue("screw_alone", Level::Warning) });
                continue;
            };
            let blocked = |from: Vec3, way: Vec3| {
                let to = add(from, scale(way, free));
                boxes.iter().filter(|(m, b)| m != n && Some(*m) != nut && (0..3).all(|i| from[i].min(to[i]) < b[1][i] && b[0][i] < from[i].max(to[i]))).any(|(m, _)| {
                    let back = r.scene.leaves[*m].transform.inverse();
                    // Beside the axis too, because a tool is as wide as the head
                    let side = scale(frc_model::math::perpendicular(way), 0.37 * d);
                    r.body(*m).is_some_and(|b| [0.0, 1.0, -1.0].into_iter().any(|k| b.tree().blocks(back.point(add(from, scale(side, k))), back.point(add(to, scale(side, k))))))
                })
            };
            let put = |choice: screws::Choice, both: bool| -> Option<Fix> {
                let path = &r.scene.leaves[*n].path;
                let (last, before) = path.split_last()?;
                let assembly = r.assembly(before)?;
                let old = assembly.instance(*last)?;
                let new = Instance { name: choice.screw.name.clone(), source: Source::Component { key: choice.screw.id.clone(), length: None }, ..(**old).clone() };
                let mut commands = vec![Command::PutInstance { assembly: assembly.id, instance: new }];
                if both {
                    let place = old.transform.then_local(&Transform::translation([0.0, 0.0, -stack.grip])).then_local(&Transform::turn([1.0, 0.0, 0.0], std::f64::consts::PI));
                    let instance = Instance::new(choice.nut.name.clone(), Source::Component { key: choice.nut.id.clone(), length: None }, place);
                    let joint = Joint::fixed(*last, instance.id);
                    commands.extend([Command::PutInstance { assembly: assembly.id, instance }, Command::PutJoint { assembly: assembly.id, joint }]);
                }
                Some(Fix { label: if both { "Use the right screw and nut" } else { "Use the right length" }, command: Command::Batch { label: "Change screw".into(), commands } })
            };
            let narrow = Stack { diameter: stack.diameter.max(d), ..stack.clone() };
            let choice = screws::choose(r.library, &narrow).ok();
            let args = |more: Vec<Value>| [vec![json!(r.name(*n))], more].concat();
            let items: Vec<Vec<Id>> = [*n].iter().chain(&stack.items).map(|m| r.path(*m)).collect();
            if let Some(m) = nut {
                let rest = long - stack.grip - number(m, "heightMm").unwrap_or(0.0);
                if rest < pitch - 0.01 {
                    let need = round(stack.grip + number(m, "heightMm").unwrap_or(0.0) + pitch, 1);
                    self.say(Issue { items, args: args(vec![json!(round(long, 1)), json!(need)]), fix: choice.and_then(|c| put(c, false)), ..issue("screw_short", Level::Error) });
                } else if rest > most {
                    self.say(Issue { items, args: args(vec![json!(round(rest, 1)), json!(most)]), limit: Some("screw_rest_mm"), fix: choice.and_then(|c| put(c, false)), ..issue("screw_long", Level::Warning) });
                } else {
                    let ends = [(add(head, scale(up, number(*n, "headHeightMm").unwrap_or(5.0) + 0.5)), up), (add(head, scale(up, -long - 0.5)), scale(up, -1.0))];
                    if ends.iter().all(|(p, way)| blocked(*p, *way)) {
                        self.say(Issue { items, args: args(vec![json!(free)]), limit: Some("wrench_mm"), ..issue("no_wrench", Level::Warning) });
                    }
                }
            } else {
                // Without a nut the last hole must have a thread
                let last = stack.items.iter().filter_map(|m| r.mounts[*m].iter().filter(|h| h.kind == Kind::Hole && !h.hex && h.size < d - 0.1 && on_axis(h.frame.origin).is_some()).map(|h| (h.depth, on_axis(h.frame.origin).unwrap_or(0.0))).max_by(|a, b| a.1.total_cmp(&b.1))).next();
                match last {
                    None => self.say(Issue { items, args: args(vec![]), fix: choice.and_then(|c| put(c, true)), ..issue("no_nut", Level::Error) }),
                    Some((depth, start)) => {
                        let held = (long + start.min(0.0)).min(depth);
                        if held < turns * pitch - 0.05 {
                            self.say(Issue { items, args: args(vec![json!(round(held.max(0.0) / pitch, 1)), json!(turns)]), limit: Some("thread_turns"), ..issue("thread_short", Level::Warning) });
                        }
                    }
                }
            }
        }
        self.looked("screws", all.len());
    }

    /// Material between a hole and the nearest edge of its face
    fn holes(&mut self) {
        let r = self.r;
        let least = self.limits.get("edge_diameters");
        let mut count = 0;
        let mut known: HashMap<usize, Vec<(f64, f64)>> = HashMap::new();
        for n in r.shown().filter(|n| r.part(*n).is_some()) {
            let shape = r.scene.leaves[n].shape;
            if known.contains_key(&shape) {
                continue;
            }
            let Some(b) = r.body(n) else { continue };
            let found = edges(b);
            count += found.len();
            let near: Vec<(f64, f64)> = found.into_iter().filter(|(d, e)| *e < least * d - 0.01).collect();
            if let Some(worst) = near.iter().copied().min_by(|a, b| (a.1 / a.0).total_cmp(&(b.1 / b.0))) {
                let args = vec![json!(r.name(n)), json!(near.len()), json!(round(worst.0, 2)), json!(round(worst.1, 2)), json!(round(least * worst.0, 2))];
                self.say(Issue { items: vec![r.path(n)], args, limit: Some("edge_diameters"), ..issue("hole_edge", Level::Warning) });
            }
            known.insert(shape, near);
        }
        self.looked("hole_edge", count);
    }

    fn prints(&mut self) {
        let r = self.r;
        let (steep, most, bed) = (self.limits.get("overhang_deg"), self.limits.get("overhang_mm2"), self.limits.get("bed_mm"));
        let mut seen = vec![];
        for n in r.shown() {
            let shape = r.scene.leaves[n].shape;
            let Some((p, b)) = r.part(n).zip(r.body(n)).filter(|(p, _)| matches!(&*p.material, "pla" | "petg" | "abs" | "nylon") && !seen.contains(&shape)) else { continue };
            seen.push(shape);
            let size: Vec3 = std::array::from_fn(|i| b.solid.high[i] - b.solid.low[i]);
            let mut order = size;
            order.sort_by(f64::total_cmp);
            if order[2] > bed {
                self.say(Issue { items: vec![r.path(n)], args: vec![json!(p.name), json!(round(order[2], 0)), json!(bed)], limit: Some("bed_mm"), ..issue("print_large", Level::Warning) });
            }
            let hang = overhang(b, steep);
            if hang > most {
                self.say(Issue { items: vec![r.path(n)], args: vec![json!(p.name), json!(round(hang / 100.0, 1)), json!(steep)], limit: Some("overhang_deg"), ..issue("print_overhang", Level::Warning) });
            }
        }
        self.looked("print", seen.len());
    }
}

/// An empty project gets no devices; the template comes first
fn document_is_new(d: &Document) -> bool {
    d.parts.is_empty() && d.assembly(d.root).is_none_or(|a| a.instances.is_empty())
}

/// Links of a chain around two sprockets with the distance `c`
pub fn chain_links(z1: f64, z2: f64, pitch: f64, c: f64) -> f64 {
    2.0 * c / pitch + (z1 + z2) / 2.0 + ((z2 - z1) / std::f64::consts::TAU).powi(2) * pitch / c
}

/// Nearest distances below and above `c` for a chain with an even number of links
pub fn chain_distances(z1: f64, z2: f64, pitch: f64, c: f64) -> [f64; 2] {
    let links = chain_links(z1, z2, pitch, c);
    let distance = |even: f64| {
        // Solved for the distance
        let half = even - (z1 + z2) / 2.0;
        let k = ((z2 - z1) / std::f64::consts::TAU).powi(2);
        pitch / 4.0 * (half + (half * half - 8.0 * k).max(0.0).sqrt())
    };
    let low = (links / 2.0 + 1e-9).floor() * 2.0;
    [distance(low), distance(low + 2.0)]
}

/// Diameter of each screw hole of a part and the distance of its middle to the nearest other edge of the face
fn edges(b: &Body) -> Vec<(f64, f64)> {
    let lines = b.edge_lines();
    let mut out: Vec<(f64, f64)> = vec![];
    let mut seen: Vec<(Vec3, Vec3)> = vec![];
    for m in crate::mounts::of(b).iter().filter(|m| m.kind == Kind::Hole && !m.hex && (2.4..=12.8).contains(&m.size)) {
        // The other end of the same hole
        let line = (m.middle(), m.frame.z);
        if seen.iter().any(|(p, z)| length(sub(*p, line.0)) < 0.01 && dot(*z, line.1).abs() > 0.999) {
            continue;
        }
        let (c, z) = (m.frame.origin, m.frame.z);
        let mut least = f64::INFINITY;
        for (e, points) in b.solid.edges.iter().zip(&lines) {
            // Its own circles, also of a larger hole on the same axis
            if let Curve::Circle { center, .. } = e.curve {
                let v = sub(center, c);
                if length(sub(v, scale(z, dot(v, z)))) < 0.05 {
                    continue;
                }
            }
            for pair in points.windows(2) {
                let [p, q] = [pair[0], pair[1]].map(|p| sub(p.map(f64::from), c));
                if dot(p, z).abs() > 0.05 || dot(q, z).abs() > 0.05 {
                    continue;
                }
                let d = sub(q, p);
                let k = if dot(d, d) > 0.0 { (-dot(p, d) / dot(d, d)).clamp(0.0, 1.0) } else { 0.0 };
                least = least.min(length(add(p, scale(d, k))));
            }
        }
        if least.is_finite() && least > m.radius() {
            seen.push(line);
            out.push((m.size, least));
        }
    }
    out
}

/// Area in mm² that hangs free, for the best of six positions on the bed
fn overhang(b: &Body, steep: f64) -> f64 {
    let points = b.positions();
    let down = -(90.0 - steep).to_radians().cos();
    let mut hang = [0.0; 6];
    for t in b.triangles() {
        let [p, q, r] = t.map(|i| points[i as usize].map(f64::from));
        let n = cross(sub(q, p), sub(r, p));
        let area = length(n) / 2.0;
        if area < 1e-9 {
            continue;
        }
        for (k, sum) in hang.iter_mut().enumerate() {
            let (axis, sign) = (k / 2, if k % 2 == 0 { 1.0 } else { -1.0 });
            // On the bed the face is held
            let bed = if sign > 0.0 { b.solid.low[axis] } else { b.solid.high[axis] };
            if sign * n[axis] / (2.0 * area) < down - 1e-6 && [p, q, r].iter().any(|v| (v[axis] - bed).abs() > 0.05) {
                *sum += area;
            }
        }
    }
    hang.into_iter().fold(f64::INFINITY, f64::min)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chain_has_an_even_number_of_links() {
        // Two equal sprockets: the straight parts have 2C/p links, the teeth z
        assert!((chain_links(16.0, 16.0, 6.35, 127.0) - 56.0).abs() < 1e-12);
        let [a, b] = chain_distances(16.0, 16.0, 6.35, 127.0);
        assert!((a - 127.0).abs() < 1e-9 && (b - 133.35).abs() < 1e-9);
        // Different sizes: the distances give even numbers again
        let [a, b] = chain_distances(16.0, 48.0, 6.35, 200.0);
        for (c, links) in [(a, chain_links(16.0, 48.0, 6.35, a)), (b, chain_links(16.0, 48.0, 6.35, b))] {
            assert!((links / 2.0 - (links / 2.0).round()).abs() < 1e-9, "{c} {links}");
        }
        assert!(a <= 200.0 && b >= 200.0 && b - a < 6.7);
    }

    #[test]
    fn limits_of_a_team_replace_the_standard_ones() {
        let mut d = Document::new("R");
        assert_eq!(Limits::of(&d).get("edge_diameters"), 1.5);
        d.extra.insert(KEY.into(), json!({ "edge_diameters": 2.0, "bed_mm": "wide", "floor_mm": -4 }));
        let l = Limits::of(&d);
        assert_eq!((l.get("edge_diameters"), l.get("bed_mm"), l.get("floor_mm")), (2.0, 256.0, 1.0));
    }
}
