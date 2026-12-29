//! Which motor moves which joint: through links between joints, gears, chains and belts. With it: joints and wheels without a
//! motor, pulleys that are not in line, and the way of the game piece from the intake to the shooter.

use crate::checks::Level;
use crate::library::Shape;
use crate::make;
use crate::mass::mass_of;
use crate::mechanism::{self, Motor};
use crate::season;
use crate::works::{Fix, Issue, Limits, Report, Robot, slide, issue, round, toothed};
use frc_model::math::{Vec3, add, cross, dot, length, scale, sub, unit};
use frc_model::{Assembly, BeltProfile, Command, FeatureKind, Id, Joint, JointKind, Mechanism, MechanismKind, Transform};
use serde_json::{Map, json};
use std::collections::{BTreeMap, HashMap, HashSet};

const DOWN: Vec3 = [0.0, 0.0, -1.0];

/// A joint that can move, in one place of the robot
struct Moves<'a> {
    before: Vec<Id>,
    assembly: &'a Assembly,
    joint: &'a Joint,
    origin: Vec3,
    axis: Vec3,
    /// Items that this joint moves directly, without another moving joint between
    leaves: Vec<usize>,
}

/// Something that turns: a joint or the shaft of a motor. `true` for the ones that a motor or a cylinder moves.
struct Net {
    links: Vec<Vec<(usize, f64)>>,
    source: Vec<bool>,
}

impl Net {
    fn link(&mut self, a: usize, b: usize, way: f64) {
        self.links[a].push((b, way));
        self.links[b].push((a, way));
    }

    /// Number of the group of each, and its direction in the group as a vector along its axis
    fn groups(&self) -> Vec<(usize, f64)> {
        let mut out = vec![(usize::MAX, 1.0); self.links.len()];
        for start in 0..out.len() {
            if out[start].0 != usize::MAX {
                continue;
            }
            out[start] = (start, 1.0);
            let mut next = vec![start];
            while let Some(n) = next.pop() {
                for (m, way) in &self.links[n] {
                    if out[*m].0 == usize::MAX {
                        out[*m] = (start, out[n].1 * way);
                        next.push(*m);
                    }
                }
            }
        }
        out
    }
}

/// Something with teeth or grooves on an axis
struct Round {
    leaf: usize,
    center: Vec3,
    axis: Vec3,
    /// Radius of the pitch line
    radius: f64,
    width: f64,
    kind: Teeth,
}

#[derive(Clone, Copy, PartialEq)]
enum Teeth {
    Gear(f64),
    Chain(f64),
    Belt(BeltProfile),
    Rope,
}

fn off_axis(origin: Vec3, axis: Vec3, p: Vec3) -> f64 {
    let v = sub(p, origin);
    length(sub(v, scale(axis, dot(v, axis))))
}

fn has(name: &str, words: &[&str]) -> bool {
    let name = name.to_lowercase();
    words.iter().any(|w| name.contains(w))
}

fn apart(a: &[Vec3; 2], b: &[Vec3; 2]) -> f64 {
    length(std::array::from_fn(|i| (a[0][i] - b[1][i]).max(b[0][i] - a[1][i]).max(0.0)))
}

/// Place of an assembly in the robot
fn place(r: &Robot, before: &[Id]) -> Option<Transform> {
    let mut at = Transform::default();
    for (k, id) in before.iter().enumerate() {
        at = at.then_local(r.assembly(&before[..k])?.poses(&HashMap::new()).get(id)?);
    }
    Some(at)
}

fn moves<'a>(r: &'a Robot<'a>) -> Vec<Moves<'a>> {
    let mut above: HashMap<Id, HashMap<Id, &Joint>> = HashMap::new();
    let mut out: Vec<Moves> = vec![];
    let mut known: HashMap<(Vec<Id>, Id), usize> = HashMap::new();
    for n in r.shown().filter(|n| r.scene.leaves[*n].aside.is_none()) {
        let path = &r.scene.leaves[n].path;
        'up: for depth in (0..path.len()).rev() {
            let Some(a) = r.assembly(&path[..depth]) else { break };
            let joints = above.entry(a.id).or_insert_with(|| a.joints.iter().map(|j| (j.child, j)).collect());
            let mut at = path[depth];
            for _ in 0..=a.joints.len() {
                let Some(j) = joints.get(&at) else { break };
                if j.kind != JointKind::Fixed {
                    let key = (path[..depth].to_vec(), j.id);
                    let k = match known.get(&key) {
                        Some(k) => *k,
                        None => {
                            let at = place(r, &path[..depth]).and_then(|p| Some(p.then_local(a.poses(&HashMap::new()).get(&j.parent)?)));
                            let Some((at, axis)) = at.and_then(|p| Some((p, unit(p.direction(j.axis))?))) else { break 'up };
                            out.push(Moves { before: key.0.clone(), assembly: a, joint: j, origin: at.point(j.origin), axis, leaves: vec![] });
                            known.insert(key, out.len() - 1);
                            out.len() - 1
                        }
                    };
                    out[k].leaves.push(n);
                    break 'up;
                }
                at = j.parent;
            }
        }
    }
    out
}

/// Pulleys of own parts, and spools and pulleys of ropes, which have no teeth and so are known by their names
fn pulleys(r: &Robot) -> Vec<Round> {
    let mut out = vec![];
    for n in r.shown() {
        let Some(p) = r.part(n) else { continue };
        let t = &r.scene.leaves[n].transform;
        let before = out.len();
        for f in p.features.iter().filter(|f| f.enabled) {
            if let FeatureKind::Pulley { frame, teeth, profile, width, .. } = &f.kind {
                let axis = t.direction(frame.z);
                let center = add(t.point(frame.origin), scale(axis, width / 2.0));
                out.push(Round { leaf: n, center, axis, radius: profile.groove().pitch * f64::from(*teeth) / std::f64::consts::TAU, width: *width, kind: Teeth::Belt(*profile) });
            }
        }
        if out.len() == before && has(r.name(n), &["rope", "halat"]) && has(r.name(n), &["spool", "pulley", "drum", "makara", "tambur"]) && let Some(b) = r.body(n) {
            let middle: Vec3 = std::array::from_fn(|i| (b.solid.low[i] + b.solid.high[i]) / 2.0);
            let size = sub(b.solid.high, b.solid.low);
            out.push(Round { leaf: n, center: t.point(middle), axis: t.direction([0.0, 0.0, 1.0]), radius: size[0].max(size[1]) / 2.0, width: size[2], kind: Teeth::Rope });
        }
    }
    out
}

pub(crate) struct Power<'a> {
    r: &'a Robot<'a>,
    moves: Vec<Moves<'a>>,
    /// Joints first, then the shafts of the motors
    groups: Vec<(usize, f64)>,
    powered: HashSet<usize>,
    motors: Vec<usize>,
    pulleys: Vec<Round>,
}

impl<'a> Power<'a> {
    pub(crate) fn of(r: &'a Robot<'a>) -> Power<'a> {
        let moves = moves(r);
        let motors: Vec<usize> = r.shown().filter(|n| r.is(*n, "motor") || r.is(*n, "gearbox")).collect();
        let pulleys = pulleys(r);
        let mut net = Net { links: vec![vec![]; moves.len() + motors.len()], source: vec![false; moves.len() + motors.len()] };
        let shaft = |k: usize| (r.scene.leaves[motors[k]].transform.at, r.scene.leaves[motors[k]].transform.direction(DOWN));
        let boxes: Vec<Option<[Vec3; 2]>> = moves.iter().map(|m| r.together(&m.leaves)).collect();
        for (k, m) in moves.iter().enumerate() {
            net.source[k] = r.document.mechanisms.iter().any(|x| x.joint == Some(m.joint.id))
                || m.leaves.iter().any(|n| r.is(*n, "pneumatics")) || m.joint.kind == JointKind::Slider && m.leaves.iter().any(|n| has(r.name(*n), &["cylinder", "piston", "silindir"]));
            if let Some(f) = m.joint.follows && let Some(o) = moves.iter().position(|o| o.joint.id == f.joint && o.before == m.before) {
                let same = if dot(m.axis, moves[o].axis) < 0.0 { -1.0 } else { 1.0 };
                net.link(k, o, f.ratio.signum() * same);
            }
            // Directly on the shaft of a motor or of a gearbox
            for (i, _) in motors.iter().enumerate().filter(|_| m.joint.kind == JointKind::Revolute) {
                let (at, way) = shaft(i);
                let near = boxes[k].is_some_and(|[low, high]| (0..3).all(|a| (low[a] - 60.0..=high[a] + 60.0).contains(&at[a])));
                if near && off_axis(m.origin, m.axis, at) < 1.0 && dot(m.axis, way).abs() > 0.999 {
                    net.link(k, moves.len() + i, dot(m.axis, way).signum());
                }
            }
        }
        for v in &mut net.source[moves.len()..] {
            *v = true;
        }
        let tooth = |chain| toothed(r, chain).into_iter().map(move |g| {
            let radius = if chain { g.step / (2.0 * (std::f64::consts::PI / g.teeth).sin()) } else { g.step * g.teeth / 2.0 };
            Round { leaf: g.leaf, center: g.center, axis: g.axis, radius, width: g.width, kind: if chain { Teeth::Chain(g.step) } else { Teeth::Gear(g.step) } }
        });
        let all: Vec<Round> = tooth(false).chain(tooth(true)).collect();
        let owner: HashMap<usize, usize> = moves.iter().enumerate().flat_map(|(k, m)| m.leaves.iter().map(move |n| (*n, k))).collect();
        let on = |g: &Round| {
            let joint = owner.get(&g.leaf).copied().filter(|k| moves[*k].joint.kind == JointKind::Revolute && off_axis(moves[*k].origin, moves[*k].axis, g.center) < 1.0 && dot(moves[*k].axis, g.axis).abs() > 0.999);
            joint.map(|k| (k, moves[k].axis)).or_else(|| {
                let on = |i: &usize| { let (at, way) = shaft(*i); off_axis(at, way, g.center) < 1.0 && dot(way, g.axis).abs() > 0.999 && (-5.0..80.0).contains(&dot(sub(g.center, at), way)) };
                (0..motors.len()).find(on).map(|i| (moves.len() + i, shaft(i).1))
            })
        };
        let every: Vec<&Round> = all.iter().chain(&pulleys).collect();
        let owners: Vec<_> = every.iter().map(|g| on(g)).collect();
        for i in 0..every.len() {
            for j in i + 1..every.len() {
                let (Some((a, x)), Some((b, y))) = (owners[i], owners[j]) else { continue };
                if a != b && let Some(way) = drives(every[i], every[j]) {
                    net.link(a, b, way * dot(x, y).signum());
                }
            }
        }
        let groups = net.groups();
        let powered = groups.iter().zip(&net.source).filter(|g| *g.1).map(|g| g.0.0).collect();
        Power { r, moves, groups, powered, motors, pulleys }
    }

    fn is_powered(&self, k: usize) -> bool {
        self.powered.contains(&self.groups[k].0)
    }

    /// Bought gears and pulleys have no numbers of their teeth, so nobody knows what they turn
    fn unsure(&self, k: usize) -> bool {
        self.moves[k].leaves.iter().any(|n| self.r.is(*n, "power_transmission") && has(self.r.name(*n), &["gear", "sprocket", "pulley", "belt", "chain", "dişli", "kasnak"]))
    }

    fn turns_free(&self, k: usize) -> bool {
        let j = self.moves[k].joint;
        j.kind == JointKind::Revolute && !j.limits.is_some_and(|l| l[1] > l[0])
    }

    fn items(&self, k: usize) -> Vec<Vec<Id>> {
        self.moves[k].leaves.iter().take(40).map(|n| self.r.path(*n)).collect()
    }

    pub(crate) fn check(&self, limits: &Limits, out: &mut Report) {
        let floor = self.wheels(limits, out);
        self.joints(&floor, out);
        self.piece(limits, &floor, out);
        self.lines(limits, out);
    }

    fn joints(&self, floor: &HashSet<usize>, out: &mut Report) {
        let mut said = HashSet::new();
        let mut count = 0;
        for k in 0..self.moves.len() {
            let m = &self.moves[k];
            let free = self.turns_free(k);
            let wheel = m.leaves.iter().any(|n| self.r.is(*n, "wheel") || has(self.r.name(*n), &["roller", "wheel", "teker", "silindir tekeri"]));
            if free && !wheel || floor.contains(&k) || m.joint.follows.is_some_and(|_| !free) {
                continue;
            }
            count += 1;
            // Everything that is linked needs one motor, so it is one finding
            if self.is_powered(k) || !said.insert(self.groups[k].0) {
                continue;
            }
            let level = if self.unsure(k) { Level::Unknown } else { Level::Warning };
            let fix = if level == Level::Warning { self.mechanism(k) } else { None };
            out.issues.push(Issue { items: self.items(k), args: vec![json!(m.joint.name)], fix, ..issue(if free { "roller_power" } else { "joint_power" }, level) });
        }
        out.checked.push(("joint_power", count));
    }

    /// The motor that the robot has most often
    fn motor(&self) -> Option<&'a str> {
        let mut count: BTreeMap<&str, usize> = BTreeMap::new();
        for c in self.motors.iter().filter_map(|n| self.r.component(*n)).filter(|c| Motor::of(c).is_some()) {
            *count.entry(&c.id).or_default() += 1;
        }
        count.into_iter().max_by_key(|c| c.1).map(|c| c.0)
    }

    /// A mechanism for a joint, with the mass and the way of the drawing and the best ratio
    fn mechanism(&self, k: usize) -> Option<Fix> {
        let (r, m) = (self.r, &self.moves[k]);
        let motor = self.motor()?;
        let data = Motor::of(r.library.get(motor)?)?;
        let below: HashSet<Id> = m.assembly.with_children(m.joint.child).into_iter().collect();
        let (mut mass, mut sum, mut inertia) = (0.0, [0.0; 3], 0.0);
        for l in r.scene.leaves.iter().filter(|l| l.aside.is_none() && l.path.starts_with(&m.before) && l.path.get(m.before.len()).is_some_and(|id| below.contains(id))) {
            let body = r.bodies[l.shape].as_deref();
            let Some((kg, body)) = mass_of(&r.scene.shapes[l.shape].origin, body, r.document, r.library).zip(body) else { continue };
            let at = l.transform.point(body.solid.center);
            (mass, sum) = (mass + kg, add(sum, scale(at, kg)));
            let size = sub(body.solid.high, body.solid.low).map(f64::abs);
            inertia += kg * (off_axis(m.origin, m.axis, at).powi(2) + (size[0] * size[0] + size[1] * size[1] + size[2] * size[2]) / 12.0) * 1e-6;
        }
        if mass <= 0.0 {
            return None;
        }
        let limits = m.joint.limits.filter(|l| l[1] > l[0]);
        let kind = match (m.joint.kind, limits) {
            (JointKind::Slider, Some([low, high])) => MechanismKind::Elevator { spool_diameter_mm: 40.0, load_kg: round(mass, 2).max(0.01), travel_mm: round(high - low, 1), stages: 1 },
            (JointKind::Revolute, Some([low, high])) => {
                // An axis that stands up lifts nothing
                let ahead = unit(cross(m.axis, [0.0, 0.0, 1.0]))?;
                if m.axis[2].abs() > 0.3 {
                    return None;
                }
                let v = sub(scale(sum, 1.0 / mass), m.origin);
                let v = sub(v, scale(m.axis, dot(v, m.axis)));
                // Positive turns about the axis lower what is on the side of `ahead`
                let now = v[2].atan2(dot(v, ahead)).to_degrees();
                let [a, b] = [low, high].map(|q| round(now - (q - m.joint.value), 1));
                MechanismKind::Arm { cg_distance_mm: round(length(v), 1).max(1.0), load_kg: round(mass, 2).max(0.01), from_deg: a.min(b), to_deg: a.max(b) }
            }
            (JointKind::Revolute, None) => MechanismKind::Flywheel { inertia_kg_m2: inertia.max(1e-6), target_rpm: 0.0 },
            _ => return None,
        };
        let mut made = Mechanism { id: Id::new(), name: m.joint.name.clone(), motor: motor.into(), motors: 1, ratio: 1.0, efficiency: 0.9, current_limit_a: 40.0, joint: Some(m.joint.id), kind, extra: Map::new() };
        if let MechanismKind::Flywheel { target_rpm, .. } = &mut made.kind {
            // Nobody knows the speed that is wanted, so half of what the motor can
            (made.ratio, *target_rpm) = (2.0, (data.free_speed * 60.0 / std::f64::consts::TAU / 4.0).round());
        } else {
            let best = [4.0, 64.0].iter().flat_map(|ratio| mechanism::ratios(&Mechanism { ratio: *ratio, ..made.clone() }, &data)).filter(|t| t.time_s.is_some() && t.margin.is_none_or(|v| v >= 2.0));
            made.ratio = best.min_by(|a, b| a.time_s.unwrap_or(f64::MAX).total_cmp(&b.time_s.unwrap_or(f64::MAX))).map_or(30.0, |b| round(b.ratio, 1).max(0.1));
        }
        made.validate().ok()?;
        Some(Fix { label: "Give it a mechanism", command: Command::PutMechanism { mechanism: made } })
    }

    /// Drive wheels; gives the joints that have them
    fn wheels(&self, limits: &Limits, out: &mut Report) -> HashSet<usize> {
        let r = self.r;
        let modules = r.shown().filter(|n| r.is(*n, "swerve_module")).count();
        if modules > 0 {
            out.checked.push(("wheel_drive", modules));
            if modules < 3 {
                let items = r.shown().filter(|n| r.is(*n, "swerve_module")).map(|n| r.path(n)).collect();
                out.issues.push(Issue { items, args: vec![json!(modules)], ..issue("few_modules", Level::Error) });
            }
            return HashSet::new();
        }
        let lowest = r.shown().filter(|n| r.scene.leaves[*n].aside.is_none()).filter_map(|n| r.boxed(n)).map(|b| b[0][2]).fold(f64::INFINITY, f64::min);
        let stands = |n: &usize| {
            let round = matches!(r.component(*n).and_then(|c| c.shape.as_ref()), Some(Shape::Wheel { .. })) || r.is(*n, "wheel");
            round && r.scene.leaves[*n].transform.direction([0.0, 0.0, 1.0])[2].abs() < 0.02 && r.boxed(*n).is_some_and(|b| b[0][2] < lowest + limits.get("floor_mm"))
        };
        let wheels: Vec<usize> = r.shown().filter(stands).collect();
        out.checked.push(("wheel_drive", wheels.len()));
        if wheels.len() < 2 {
            if r.document.mechanisms.iter().any(|m| matches!(m.kind, MechanismKind::Drivetrain { .. })) {
                out.issues.push(issue("no_wheels", Level::Error));
            }
            return HashSet::new();
        }
        let owner = |n: usize| self.moves.iter().position(|m| m.leaves.contains(&n));
        let direct = |n: usize| {
            let t = &r.scene.leaves[n].transform;
            self.motors.iter().any(|k| {
                let (at, way) = (r.scene.leaves[*k].transform.at, r.scene.leaves[*k].transform.direction(DOWN));
                off_axis(at, way, t.at) < 1.0 && dot(way, t.direction([0.0, 0.0, 1.0])).abs() > 0.999 && length(sub(at, t.at)) < 150.0
            })
        };
        let axis = r.scene.leaves[wheels[0]].transform.direction([0.0, 0.0, 1.0]);
        let along = |n: usize| r.boxed(n).map_or(0.0, |b| dot(scale(add(b[0], b[1]), 0.5), axis));
        let places: Vec<f64> = wheels.iter().map(|n| along(*n)).collect();
        let middle = (places.iter().copied().fold(f64::INFINITY, f64::min) + places.iter().copied().fold(f64::NEG_INFINITY, f64::max)) / 2.0;
        let turned: Vec<bool> = wheels.iter().map(|n| direct(*n) || owner(*n).is_some_and(|k| self.is_powered(k))).collect();
        let unsure = wheels.iter().filter_map(|n| owner(*n)).any(|k| self.unsure(k));
        let sides: HashSet<bool> = places.iter().zip(&turned).filter(|w| *w.1).map(|w| *w.0 > middle).collect();
        if sides.len() < 2 {
            let still: Vec<Vec<Id>> = wheels.iter().zip(&turned).zip(&places).filter(|w| !*w.0.1 && !sides.contains(&(*w.1 > middle))).map(|w| r.path(*w.0.0)).collect();
            let level = if unsure { Level::Unknown } else { Level::Warning };
            out.issues.push(Issue { args: vec![json!(still.len())], items: still, ..issue(if sides.is_empty() { "wheels_free" } else { "one_side" }, level) });
        }
        wheels.iter().filter_map(|n| owner(*n)).collect()
    }

    /// Does the piece get from one roller to the next one, and do they push the same way?
    fn piece(&self, limits: &Limits, floor: &HashSet<usize>, out: &mut Report) {
        let r = self.r;
        let year = season::frc_year(r.document);
        let words = |k: usize| {
            let m = &self.moves[k];
            let mut all = m.joint.name.clone();
            r.document.mechanisms.iter().filter(|x| x.joint == Some(m.joint.id)).for_each(|x| all = format!("{all} {}", x.name));
            m.leaves.iter().for_each(|n| all = format!("{all} {}", r.name(*n)));
            all
        };
        struct Stop {
            k: usize,
            role: u8,
            around: [Vec3; 2],
        }
        let stops: Vec<Stop> = (0..self.moves.len()).filter(|k| self.turns_free(*k) && !floor.contains(k)).filter_map(|k| {
            let name = words(k);
            let turns = self.moves[k].leaves.iter().any(|n| r.is(*n, "wheel") || has(r.name(*n), &["wheel", "roller", "teker", "merdane"]));
            let role = if has(&name, &["shoot", "flywheel", "launch", "atıcı", "volan"]) {
                2
            } else if has(&name, &["intake", "pickup", "alım", "alıcı", "toplay"]) {
                0
            } else if turns || has(&name, &["feed", "index", "hopper", "kicker", "convey", "transfer", "besle"]) {
                1
            } else {
                return None;
            };
            Some(Stop { k, role, around: r.together(&self.moves[k].leaves)? })
        }).collect();
        let (first, last): (Vec<_>, Vec<_>) = (stops.iter().filter(|s| s.role == 0).collect(), stops.iter().filter(|s| s.role == 2).collect());
        let known = year.and_then(make::piece_size);
        out.checked.push(("piece_way", if first.is_empty() || last.is_empty() { last.len() } else { stops.len() }));
        for s in &last {
            self.shot(s.k, known.unwrap_or(150.0), limits, year, out);
        }
        if first.is_empty() || last.is_empty() {
            return;
        }
        let own = limits.get("piece_mm");
        let most = if own > 0.0 { own } else { known.unwrap_or(150.0) };
        // What the piece reaches from the intake, with the narrowest way on
        let mut reached: Vec<bool> = stops.iter().map(|s| s.role == 0).collect();
        let mut worst: Option<(f64, usize, usize)> = None;
        while !stops.iter().zip(&reached).any(|s| s.0.role == 2 && *s.1) {
            let pairs = (0..stops.len()).filter(|i| reached[*i]).flat_map(|i| (0..stops.len()).map(move |j| (i, j))).filter(|(_, j)| !reached[*j]);
            let Some((gap, i, j)) = pairs.map(|(i, j)| (apart(&stops[i].around, &stops[j].around), i, j)).min_by(|a, b| a.0.total_cmp(&b.0)) else { break };
            reached[j] = true;
            if worst.is_none_or(|w| gap > w.0) {
                worst = Some((gap, i, j));
            }
        }
        if let Some((gap, i, j)) = worst.filter(|w| w.0 > most) {
            let (a, b) = (stops[i].k, stops[j].k);
            let items = [self.items(a), self.items(b)].concat();
            let args = vec![json!(self.moves[a].joint.name), json!(self.moves[b].joint.name), json!(round(gap, 0)), json!(round(most, 1))];
            out.issues.push(Issue { items, args, limit: Some("piece_mm"), ..issue("piece_gap", Level::Warning) });
        }
        let middle = |s: &Stop| scale(add(s.around[0], s.around[1]), 0.5);
        let way = sub(middle(last[0]), middle(first[0]));
        for i in 0..stops.len() {
            for j in i + 1..stops.len() {
                let (a, b) = (&stops[i], &stops[j]);
                let (x, y) = (&self.moves[a.k], &self.moves[b.k]);
                let (g, h) = (self.groups[a.k], self.groups[b.k]);
                // The program can turn a motor around, but not two rollers of one motor against each other
                if g.0 != h.0 || dot(x.axis, y.axis).abs() < 0.99 || apart(&a.around, &b.around) > 1.2 * most {
                    continue;
                }
                let flat = |v: Vec3| unit(sub(v, scale(x.axis, dot(v, x.axis))));
                let (Some(along), Some(between)) = (flat(way), flat(sub(middle(b), middle(a)))) else { continue };
                let same = g.1 * h.1 * dot(x.axis, y.axis).signum() > 0.0;
                let line = dot(along, between).abs();
                // Beside each other on one side of the way, or with the piece between them
                let wanted = if line > 0.9 { true } else if line < 0.4 { false } else { continue };
                if same != wanted {
                    let items = [self.items(a.k), self.items(b.k)].concat();
                    out.issues.push(Issue { items, args: vec![json!(x.joint.name), json!(y.joint.name)], ..issue(if wanted { "piece_against" } else { "piece_rolls" }, Level::Warning) });
                }
            }
        }
    }

    /// Something must press the piece on the wheel, and the wheel must be fast enough for the hub
    fn shot(&self, k: usize, piece: f64, limits: &Limits, year: Option<u16>, out: &mut Report) {
        let (r, m) = (self.r, &self.moves[k]);
        let Some(around) = r.together(&m.leaves) else { return };
        let wheel = m.leaves.iter().filter(|n| r.is(**n, "wheel") || has(r.name(**n), &["wheel", "roller", "teker", "merdane"])).filter_map(|n| r.body(*n)).map(|b| {
            let mut s = sub(b.solid.high, b.solid.low);
            s.sort_by(f64::total_cmp);
            // Two sides of a wheel are its diameter
            if s[2] - s[1] < s[1] - s[0] { s[2] } else { s[0].max(s[1]) }
        }).fold(0.0, f64::max);
        if wheel <= 0.0 {
            return;
        }
        let middle = scale(add(around[0], around[1]), 0.5);
        let center = add(m.origin, scale(m.axis, dot(sub(middle, m.origin), m.axis)));
        let u = frc_model::math::perpendicular(m.axis);
        let v = cross(m.axis, u);
        let others: Vec<usize> = r.shown().filter(|n| !m.leaves.contains(n) && r.boxed(*n).is_some_and(|b| apart(&[center, center], &b) < wheel / 2.0 + 1.1 * piece)).collect();
        let guided = (0..24).filter(|i| {
            let (s, c) = (f64::from(*i) * std::f64::consts::TAU / 24.0).sin_cos();
            let out = add(scale(u, c), scale(v, s));
            let ends = [wheel / 2.0 + 0.5 * piece, wheel / 2.0 + 1.1 * piece].map(|d| add(center, scale(out, d)));
            others.iter().any(|n| {
                let back = r.scene.leaves[*n].transform.inverse();
                r.body(*n).is_some_and(|b| b.tree().blocks(back.point(ends[0]), back.point(ends[1])))
            })
        }).count();
        if guided < 2 {
            out.issues.push(Issue { items: self.items(k), args: vec![json!(m.joint.name), json!(round(piece, 0))], ..issue("shot_free", Level::Warning) });
        }
        // The front edge of the hub of 2026 is 72 in above the floor, section 5.4 of the manual
        let Some(edge) = year.map(crate::targets::official).into_iter().flatten().find(|t| t.id == "hub").and_then(|t| t.low) else { return };
        let speeds = r.document.mechanisms.iter().filter(|x| x.joint == Some(m.joint.id)).filter_map(|x| {
            let motor = Motor::of(r.library.get(&x.motor)?)?;
            let MechanismKind::Flywheel { target_rpm, .. } = x.kind else { return None };
            Some((x, target_rpm.min(motor.free_speed / x.ratio * 60.0 / std::f64::consts::TAU)))
        });
        let floor = r.shown().filter_map(|n| r.boxed(n)).map(|b| b[0][2]).fold(f64::INFINITY, f64::min);
        for (x, rpm) in speeds {
            let (rise, far) = ((edge + piece / 2.0 - (center[2] - floor)) / 1000.0, limits.get("shot_from_m"));
            // Least speed for this height and distance at the best angle, without air; a wheel gives at most its own speed
            let least = (9.80665 * (rise + rise.hypot(far))).max(0.0).sqrt();
            let speed = rpm / 60.0 * std::f64::consts::PI * wheel / 1000.0;
            if speed < least {
                let args = vec![json!(x.name), json!(round(speed, 1)), json!(round(least, 1)), json!(far)];
                out.issues.push(Issue { items: self.items(k), args, limit: Some("shot_from_m"), mechanism: Some(x.id), ..issue("shot_slow", Level::Error) });
            }
        }
    }

    /// Belts and ropes run in one plane
    fn lines(&self, limits: &Limits, out: &mut Report) {
        let r = self.r;
        let mut meets = vec![false; self.pulleys.len()];
        for i in 0..self.pulleys.len() {
            for j in i + 1..self.pulleys.len() {
                let (a, b) = (&self.pulleys[i], &self.pulleys[j]);
                let v = sub(b.center, a.center);
                let along = dot(v, a.axis);
                let distance = length(sub(v, scale(a.axis, along)));
                if a.kind != b.kind || a.leaf == b.leaf || dot(a.axis, b.axis).abs() < 0.9999 || distance < a.radius + b.radius || distance > 1500.0 {
                    continue;
                }
                let base = |code| Issue { items: vec![r.path(a.leaf), r.path(b.leaf)], args: vec![json!(r.name(a.leaf)), json!(r.name(b.leaf))], ..issue(code, Level::Warning) };
                if a.kind == Teeth::Rope {
                    (meets[i], meets[j]) = (true, true);
                    // The rope leaves a spool anywhere on its width
                    let angle = ((along.abs() - (a.width - b.width).abs() / 2.0).max(0.0) / distance).atan().to_degrees();
                    if angle > limits.get("rope_deg") && along.abs() < distance / 4.0 {
                        let fix = slide(r, b.leaf, a.leaf, scale(a.axis, -along));
                        let mut i = base("rope_plane");
                        i.args.extend([json!(round(along.abs(), 1)), json!(round(angle, 1))]);
                        out.issues.push(Issue { fix, limit: Some("rope_deg"), ..i });
                    }
                } else if along.abs() < a.width.max(b.width) + 5.0 {
                    (meets[i], meets[j]) = (true, true);
                    if along.abs() > limits.get("belt_mm") {
                        let fix = slide(r, b.leaf, a.leaf, scale(a.axis, -along));
                        let mut i = base("belt_plane");
                        i.args.push(json!(round(along.abs(), 2)));
                        out.issues.push(Issue { fix, limit: Some("belt_mm"), ..i });
                    }
                }
            }
        }
        for (p, _) in self.pulleys.iter().zip(&meets).filter(|m| !m.1 && m.0.kind != Teeth::Rope) {
            out.issues.push(Issue { items: vec![r.path(p.leaf)], args: vec![json!(r.name(p.leaf))], ..issue("pulley_alone", Level::Warning) });
        }
        out.checked.push(("belt_plane", self.pulleys.len()));
    }
}

/// How `b` turns when `a` turns: 1 the same way, -1 the other way
fn drives(a: &Round, b: &Round) -> Option<f64> {
    if dot(a.axis, b.axis).abs() < 0.999 {
        return None;
    }
    let v = sub(b.center, a.center);
    let along = dot(v, a.axis).abs();
    let distance = length(sub(v, scale(a.axis, dot(v, a.axis))));
    let line = along < (a.width + b.width) / 2.0;
    match (a.kind, b.kind) {
        (Teeth::Gear(m), Teeth::Gear(n)) => (line && (m / n - 1.0).abs() < 0.01 && (distance - a.radius - b.radius).abs() < 1.5 * m).then_some(-1.0),
        (Teeth::Chain(m), Teeth::Chain(n)) => ((m / n - 1.0).abs() < 0.01 && along < 5.0 && distance > a.radius + b.radius).then_some(1.0),
        (Teeth::Belt(m), Teeth::Belt(n)) => (m == n && line && distance > a.radius + b.radius).then_some(1.0),
        _ => None,
    }
}

/// Instances of missing library parts, and blocks that only keep a place
pub(crate) fn places(r: &Robot, out: &mut Report) {
    use crate::scene::Origin;
    let missing: Vec<usize> = r.shown().filter(|n| matches!(r.scene.shapes[r.scene.leaves[*n].shape].origin, Origin::Missing(_))).collect();
    if let Some(first) = missing.first() {
        out.issues.push(Issue { items: missing.iter().map(|n| r.path(*n)).collect(), args: vec![json!(missing.len()), json!(r.name(*first))], ..issue("missing_part", Level::Warning) });
    }
    let mut count = 0;
    for n in r.shown().filter(|n| r.scene.leaves[*n].aside.is_none()) {
        let Some(p) = r.part(n) else { continue };
        count += 1;
        let mut steps = p.features.iter().filter(|f| f.enabled);
        let (Some(f), None) = (steps.next(), steps.next()) else { continue };
        let FeatureKind::Box { size, .. } = &f.kind else { continue };
        let thin = size.iter().map(|v| v.abs()).fold(f64::INFINITY, f64::min);
        // A thick plain block in a robot stands for something, unless the person weighed it
        if p.material.is_empty() || thin >= 30.0 && p.mass_kg.is_none() {
            out.issues.push(Issue { items: vec![r.path(n)], args: vec![json!(r.name(n))], ..issue("rough_box", Level::Warning) });
        }
    }
    out.checked.push(("rough_box", count));
}

