//! Strength of frames: tubes, bars and shafts as beams in space (direct stiffness), the screws between them, and a shaft with
//! its gears. Small movements and a steady load. Parts that are not long count as stiff, and what touches
//! or has a joint counts as joined.

use crate::materials::{Material, material_of};
use crate::mounts::Kind;
use crate::solve::System;
use crate::works::Robot;
use frc_model::math::{Vec3, add, cross, dot, length, perpendicular, scale, sub, unit};
use frc_model::{Bore, FeatureKind, Frame, Id};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::f64::consts::PI;

/// Of a beam, in mm. The first side is X of the section and the second one is Y.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Section {
    pub area: f64,
    /// For bending along X and along Y
    pub inertia: [f64; 2],
    /// From the middle to the outside
    pub far: [f64; 2],
    pub twist: f64,
    /// Shear stress for a torque of 1 Nmm
    pub torque: f64,
    /// Shear stress in the middle for a force of 1 N
    pub shear: f64,
}

/// Section, length, and place with the beam along Z from the origin
pub fn section(kind: &FeatureKind) -> Option<(Section, f64, Frame)> {
    let round = |bore: &Bore| match bore {
        Bore::None => Some(0.0),
        Bore::Round { diameter } => Some(*diameter),
        _ => None,
    };
    Some(match kind {
        FeatureKind::Tube { frame, width: w, height: h, wall: t, length } => {
            let (a, b) = (w - 2.0 * t, h - 2.0 * t);
            let (mw, mh) = (w - t, h - t);
            let area = w * h - a * b;
            let s = Section {
                area,
                inertia: [(h * w.powi(3) - b * a.powi(3)) / 12.0, (w * h.powi(3) - a * b.powi(3)) / 12.0],
                far: [w / 2.0, h / 2.0],
                // Bredt: the shear flows around the middle line of the wall
                twist: 2.0 * t * (mw * mh).powi(2) / (mw + mh),
                torque: 1.0 / (2.0 * mw * mh * t),
                shear: 2.0 / area,
            };
            (s, *length, *frame)
        }
        FeatureKind::Box { frame, size, .. } => {
            let axes = [frame.x, frame.y(), frame.z];
            let long = (0..3).max_by(|a, b| size[*a].total_cmp(&size[*b]))?;
            let (i, j) = ((long + 1) % 3, (long + 2) % 3);
            let (w, h) = (size[i], size[j]);
            let (a, b) = (w.max(h), w.min(h));
            let s = Section {
                area: w * h,
                inertia: [h * w.powi(3) / 12.0, w * h.powi(3) / 12.0],
                far: [w / 2.0, h / 2.0],
                twist: a * b.powi(3) * (1.0 / 3.0 - 0.21 * b / a * (1.0 - (b / a).powi(4) / 12.0)),
                torque: (3.0 + 1.8 * b / a) / (a * b * b),
                shear: 1.5 / (w * h),
            };
            let origin = add(frame.origin, add(scale(axes[i], w / 2.0), scale(axes[j], h / 2.0)));
            (s, size[long], Frame { origin, z: axes[long], x: axes[i] })
        }
        FeatureKind::Cylinder { frame, diameter: d, length, bore, .. } => {
            let (b, i) = (round(bore)?, PI * (d.powi(4) - round(bore)?.powi(4)) / 64.0);
            let area = PI * (d * d - b * b) / 4.0;
            (Section { area, inertia: [i; 2], far: [d / 2.0; 2], twist: 2.0 * i, torque: d / 4.0 / i, shear: if b > 0.0 { 2.0 } else { 4.0 / 3.0 } / area }, *length, *frame)
        }
        FeatureKind::HexShaft { frame, across_flats: f, length, bore } => {
            let b = round(bore)?;
            let hex = 3f64.sqrt() / 2.0 * f * f;
            let i = 5.0 * 3f64.sqrt() / 144.0 * f.powi(4) - PI * b.powi(4) / 64.0;
            let area = hex - PI * b * b / 4.0;
            // Torsion of a hexagon (Roark): K = 0.133 A d², stress = T / (0.217 A d)
            (Section { area, inertia: [i; 2], far: [f / 3f64.sqrt(); 2], twist: 0.133 * hex * f * f - PI * b.powi(4) / 32.0, torque: 1.0 / (0.217 * hex * f), shear: 1.5 / area }, *length, *frame)
        }
        _ => return None,
    })
}

type Six = [f64; 6];

#[derive(Clone, Copy, Debug)]
pub struct Beam {
    pub ends: [usize; 2],
    /// X of the section
    pub x: Vec3,
    pub section: Section,
    pub young: f64,
    pub shear_modulus: f64,
}

/// Points in space with beams between them. Forces and movements have six numbers: along and about X, Y and Z.
#[derive(Clone, Debug, Default)]
pub struct Model {
    pub nodes: Vec<Vec3>,
    pub beams: Vec<Beam>,
    pub held: Vec<[bool; 6]>,
    pub forces: Vec<Six>,
}

/// Forces that a beam gets at its two ends, along its own axes: X and Y of the section, then along the beam
pub type Ends = [Six; 2];

impl Model {
    pub fn node(&mut self, at: Vec3) -> usize {
        self.nodes.push(at);
        self.held.push([false; 6]);
        self.forces.push([0.0; 6]);
        self.nodes.len() - 1
    }

    fn axes(&self, b: &Beam) -> ([Vec3; 3], f64) {
        let v = sub(self.nodes[b.ends[1]], self.nodes[b.ends[0]]);
        let l = length(v);
        let z = scale(v, 1.0 / l);
        let x = unit(sub(b.x, scale(z, dot(b.x, z)))).unwrap_or_else(|| perpendicular(z));
        ([x, cross(z, x), z], l)
    }

    /// Stiffness of a beam in its own axes
    fn stiffness(b: &Beam, l: f64) -> [[f64; 12]; 12] {
        let mut k = [[0.0; 12]; 12];
        let mut put = |i: usize, j: usize, v: f64| (k[i][j], k[j][i]) = (v, v);
        let mut bar = |i: usize, v: f64| {
            put(i, i, v);
            put(i + 6, i + 6, v);
            put(i, i + 6, -v);
        };
        bar(2, b.young * b.section.area / l);
        bar(5, b.shear_modulus * b.section.twist / l);
        // A movement along X turns about Y, and one along Y turns about -X
        for (move_, turn, sign, i) in [(0, 4, 1.0, b.section.inertia[0]), (1, 3, -1.0, b.section.inertia[1])] {
            let e = b.young * i;
            let (a, c, d, f) = (12.0 * e / l.powi(3), sign * 6.0 * e / (l * l), 4.0 * e / l, 2.0 * e / l);
            for (p, q, v) in [
                (move_, move_, a), (move_ + 6, move_ + 6, a), (move_, move_ + 6, -a), (move_, turn, c), (move_, turn + 6, c), (turn, move_ + 6, -c), (move_ + 6, turn + 6, -c),
                (turn, turn, d), (turn + 6, turn + 6, d), (turn, turn + 6, f),
            ] {
                put(p, q, v);
            }
        }
        k
    }

    /// Movement of the nodes, and the forces at the ends of the beams. `None` if something is loose.
    pub fn solve(&self) -> Option<(Vec<Six>, Vec<Ends>)> {
        let unknowns: Vec<Vec<usize>> = self.beams.iter().map(|b| b.ends.iter().flat_map(|n| n * 6..n * 6 + 6).collect()).collect();
        // A node without a beam does not take part
        let used: HashSet<usize> = self.beams.iter().flat_map(|b| b.ends).collect();
        let held: Vec<bool> = self.held.iter().enumerate().flat_map(|(n, h)| h.map(|h| h || !used.contains(&n))).collect();
        let mut system = System::new(self.nodes.len() * 6, &unknowns, &held);
        let own: Vec<_> = self.beams.iter().map(|b| {
            let (axes, l) = self.axes(b);
            (axes, Self::stiffness(b, l))
        }).collect();
        for ((axes, k), u) in own.iter().zip(&unknowns) {
            // T' K T, with the same turn for all four groups of three
            let mut half = [[0.0; 12]; 12];
            let mut all = vec![0.0; 144];
            for i in 0..12 {
                for j in 0..12 {
                    half[i][j] = (0..3).map(|m| k[i][j / 3 * 3 + m] * axes[m][j % 3]).sum();
                }
            }
            for i in 0..12 {
                for j in 0..12 {
                    all[i * 12 + j] = (0..3).map(|m| half[i / 3 * 3 + m][j] * axes[m][i % 3]).sum();
                }
            }
            system.add(u, &all);
        }
        let x = system.factor()?.solve(&self.forces.concat());
        let moved: Vec<Six> = x.as_chunks::<6>().0.to_vec();
        let ends = self.beams.iter().zip(&own).map(|(b, (axes, k))| {
            let u: Vec<f64> = b.ends.iter().flat_map(|n| {
                let m = moved[*n];
                [[m[0], m[1], m[2]], [m[3], m[4], m[5]]].into_iter().flat_map(|v| axes.map(|a| dot(a, v)))
            }).collect();
            let f: [f64; 12] = std::array::from_fn(|i| (0..12).map(|j| k[i][j] * u[j]).sum());
            [std::array::from_fn(|i| f[i]), std::array::from_fn(|i| f[i + 6])]
        }).collect();
        Some((moved, ends))
    }

    /// Largest stress of a beam by von Mises. Bending is largest at the outside and shear in the middle of a side, so they are
    /// compared and not added.
    pub fn stress(b: &Beam, ends: &Ends) -> f64 {
        let s = &b.section;
        ends.iter().map(|f| {
            let along = f[2].abs() / s.area + f[4].abs() * s.far[0] / s.inertia[0] + f[3].abs() * s.far[1] / s.inertia[1];
            let twist = f[5].abs() * s.torque;
            (along * along + 3.0 * twist * twist).sqrt().max(3f64.sqrt() * (twist + f[0].hypot(f[1]) * s.shear))
        }).fold(0.0, f64::max)
    }

    /// Force and torque at a beam's end, in the coordinates of the robot
    fn global(&self, b: &Beam, f: &Six) -> (Vec3, Vec3) {
        let (axes, _) = self.axes(b);
        let turn = |v: [f64; 3]| (0..3).fold([0.0; 3], |s, i| add(s, scale(axes[i], v[i])));
        (turn([f[0], f[1], f[2]]), turn([f[3], f[4], f[5]]))
    }
}

pub const KEY: &str = "loads";

/// What a person says about a frame; the project keeps it
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Loads {
    pub held: Vec<Vec<Id>>,
    pub forces: Vec<Force>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Force {
    pub path: Vec<Id>,
    /// In N, along the axes of the robot
    pub force: Vec3,
}

#[derive(Clone, Debug, Serialize)]
pub struct MemberResult {
    pub path: Vec<Id>,
    pub name: String,
    pub stress_mpa: f64,
    pub safety: f64,
    /// Largest bending moment and torque in Nm, and force along it in N
    pub bending_nm: f64,
    pub torque_nm: f64,
    pub along_n: f64,
    pub moved_mm: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct ScrewResult {
    pub path: Vec<Id>,
    pub name: String,
    pub between: [String; 2],
    pub shear_n: f64,
    pub tension_n: f64,
    /// Shear and tension together in the thread, by von Mises
    pub stress_mpa: f64,
    /// Pressure on the wall of the weaker hole, and its safety
    pub bearing_mpa: f64,
    pub safety: Option<f64>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Report {
    pub members: Vec<MemberResult>,
    pub screws: Vec<ScrewResult>,
    pub deflection_mm: f64,
    pub lowest_safety: Option<f64>,
    /// Parts that count as stiff
    pub stiff: usize,
    /// Tubes and bars that have a material without known strength, so they count as stiff too
    pub unknown: Vec<String>,
}

struct Member {
    leaf: usize,
    from: Vec3,
    way: Vec3,
    x: Vec3,
    long: f64,
    section: Section,
    material: &'static Material,
    /// Places along it that need a node
    cuts: Vec<f64>,
}

/// Places where two items are joined: along the first one and the second one, or in the middle of a stiff part
struct Contact {
    a: usize,
    b: usize,
    at: Vec<Vec3>,
}

const STIFF: Section = Section { area: 1e5, inertia: [1e8; 2], far: [1.0; 2], twist: 1e8, torque: 0.0, shear: 0.0 };

pub fn check(robot: &Robot, loads: &Loads) -> Result<Report, String> {
    if loads.held.is_empty() || loads.forces.is_empty() {
        return Err("choose the parts that are held and the parts with a force".into());
    }
    let leaves: Vec<usize> = robot.shown().filter(|n| robot.body(*n).is_some()).collect();
    let mut members: BTreeMap<usize, Member> = BTreeMap::new();
    let mut unknown = vec![];
    for n in &leaves {
        let l = &robot.scene.leaves[*n];
        let steps = &robot.scene.shapes[l.shape].steps;
        let Some((section, long, frame)) = steps.first().and_then(section) else { continue };
        if long < 3.0 * 2.0 * section.far[0].max(section.far[1]) || robot.is(*n, "bearing") || robot.is(*n, "fastener") {
            continue;
        }
        let Some(material) = robot.part(*n).and_then(|p| material_of(&p.material)).filter(|m| m.stiffness_gpa.is_some() && m.yield_mpa.is_some()) else {
            unknown.push(l.name.clone());
            continue;
        };
        let way = l.transform.direction(frame.z);
        members.insert(*n, Member { leaf: *n, from: l.transform.point(frame.origin), way, x: l.transform.direction(frame.x), long, section, material, cuts: vec![0.0, long / 2.0, long] });
    }
    if members.is_empty() {
        return Err("no tube, bar or shaft with a known material is in the robot".into());
    }

    // What touches is joined
    let known: HashSet<usize> = leaves.iter().copied().collect();
    let mut pairs: Vec<(usize, usize)> = robot.neighbours(0.5).into_iter()
        .filter(|(a, b)| known.contains(a) && known.contains(b) && !robot.is(*a, "fastener") && !robot.is(*b, "fastener") && robot.touch(*a, *b, 0.5)).collect();
    // And what a joint of the project holds, at the two parts that are nearest. A joint that moves counts as stopped.
    let mut groups: Vec<&[Id]> = leaves.iter().flat_map(|n| { let p = &robot.scene.leaves[*n].path; (0..p.len()).map(|d| &p[..d]) }).collect();
    groups.sort_unstable();
    groups.dedup();
    for g in groups {
        let of = |id: Id| -> Vec<usize> { leaves.iter().copied().filter(|n| robot.scene.leaves[*n].path.starts_with(g) && robot.scene.leaves[*n].path.get(g.len()) == Some(&id) && !robot.is(*n, "fastener")).collect() };
        for j in robot.assembly(g).into_iter().flat_map(|a| &a.joints) {
            let (parent, child) = (of(j.parent), of(j.child));
            if pairs.iter().any(|(a, b)| parent.contains(a) && child.contains(b) || parent.contains(b) && child.contains(a)) {
                continue;
            }
            let gap = |a: usize, b: usize| robot.boxed(a).zip(robot.boxed(b)).map_or(f64::MAX, |(x, y)| (0..3).map(|i| (x[0][i].max(y[0][i]) - x[1][i].min(y[1][i])).max(0.0).powi(2)).sum());
            pairs.extend(parent.iter().flat_map(|a| child.iter().map(|b| (*a, *b))).min_by(|p, q| gap(p.0, p.1).total_cmp(&gap(q.0, q.1))));
        }
    }
    let mut contacts: Vec<Contact> = vec![];
    for (a, b) in pairs {
        let (a, b) = if members.contains_key(&a) { (a, b) } else { (b, a) };
        let (Some(x), Some(y)) = (robot.boxed(a), robot.boxed(b)) else { continue };
        let low: Vec3 = std::array::from_fn(|i| x[0][i].max(y[0][i]));
        let high: Vec3 = std::array::from_fn(|i| x[1][i].min(y[1][i]));
        let middle = scale(add(low, high), 0.5);
        let at = match members.get(&a) {
            Some(m) => {
                let along = dot(sub(middle, m.from), m.way).clamp(0.0, m.long);
                let half: f64 = (0..3).map(|i| m.way[i].abs() * (high[i] - low[i]).max(0.0) / 2.0).sum();
                // A long contact is joined at three places
                if half > 3.0 * m.section.far[0].max(m.section.far[1]) {
                    [-half, 0.0, half].iter().map(|h| add(m.from, scale(m.way, (along + h).clamp(0.0, m.long)))).collect()
                } else {
                    vec![add(m.from, scale(m.way, along))]
                }
            }
            None => vec![middle],
        };
        contacts.push(Contact { a, b, at });
    }
    for c in &contacts {
        for n in [c.a, c.b] {
            if let Some(m) = members.get_mut(&n) {
                m.cuts.extend(c.at.iter().map(|p| dot(sub(*p, m.from), m.way).clamp(0.0, m.long)));
            }
        }
    }

    let mut model = Model::default();
    let mut nodes: HashMap<usize, Vec<(f64, usize)>> = HashMap::new();
    let mut of: Vec<(usize, usize)> = vec![];
    for m in members.values_mut() {
        m.cuts.sort_by(f64::total_cmp);
        m.cuts.dedup_by(|a, b| (*a - *b).abs() < 0.5);
        let list: Vec<(f64, usize)> = m.cuts.iter().map(|c| (*c, model.node(add(m.from, scale(m.way, *c))))).collect();
        let young = m.material.stiffness_gpa.unwrap_or(1.0) * 1e3;
        for w in list.windows(2) {
            of.push((m.leaf, model.beams.len()));
            model.beams.push(Beam { ends: [w[0].1, w[1].1], x: m.x, section: m.section, young, shear_modulus: young / 2.66 });
        }
        nodes.insert(m.leaf, list);
    }
    // A stiff part is one node in its middle
    let mut stiff = 0;
    for n in leaves.iter().filter(|n| !members.contains_key(n) && !robot.is(**n, "fastener")) {
        if let Some(b) = robot.boxed(*n) {
            nodes.insert(*n, vec![(0.0, model.node(scale(add(b[0], b[1]), 0.5)))]);
            stiff += 1;
        }
    }
    let at = |n: usize, p: Vec3| -> Option<usize> {
        let list = nodes.get(&n)?;
        let along = members.get(&n).map_or(0.0, |m| dot(sub(p, m.from), m.way));
        list.iter().min_by(|a, b| (a.0 - along).abs().total_cmp(&(b.0 - along).abs())).map(|x| x.1)
    };
    // Contact, first node, second node, and the stiff beam at the first node
    let mut links: Vec<(usize, usize, usize, usize)> = vec![];
    for (k, c) in contacts.iter().enumerate() {
        for p in &c.at {
            let (Some(i), Some(j)) = (at(c.a, *p), at(c.b, *p)) else { continue };
            if links.iter().any(|l| (l.1, l.2) == (i, j)) {
                continue;
            }
            links.push((k, i, j, model.beams.len()));
            // Two axes that cross need a little distance for the direction; 1 mm changes nothing
            if length(sub(model.nodes[i], model.nodes[j])) < 1.0 {
                let side = perpendicular(members.get(&c.a).map_or([0.0, 0.0, 1.0], |m| m.way));
                let middle = model.node(add(model.nodes[i], scale(side, 5.0)));
                let link = |ends| Beam { ends, x: [1.0, 0.0, 0.0], section: STIFF, young: 2e5, shear_modulus: 8e4 };
                model.beams.extend([link([i, middle]), link([middle, j])]);
            } else {
                model.beams.push(Beam { ends: [i, j], x: [1.0, 0.0, 0.0], section: STIFF, young: 2e5, shear_modulus: 8e4 });
            }
        }
    }

    let under = |path: &[Id]| leaves.iter().copied().filter(|n| robot.scene.leaves[*n].path.starts_with(path)).collect::<Vec<_>>();
    let mut fixed = vec![];
    for path in &loads.held {
        for n in under(path) {
            for (_, i) in nodes.get(&n).into_iter().flatten() {
                model.held[*i] = [true; 6];
                fixed.push(*i);
            }
        }
    }
    if fixed.is_empty() {
        return Err("a held part does not exist any more".into());
    }
    // Everything that hangs together with a held part
    let mut near: Vec<Vec<usize>> = vec![vec![]; model.nodes.len()];
    for b in &model.beams {
        near[b.ends[0]].push(b.ends[1]);
        near[b.ends[1]].push(b.ends[0]);
    }
    let mut seen = vec![false; model.nodes.len()];
    while let Some(i) = fixed.pop() {
        if !std::mem::replace(&mut seen[i], true) {
            fixed.extend(&near[i]);
        }
    }
    for f in &loads.forces {
        let all = under(&f.path);
        // The force is in the middle of the item: of a tube, or of all parts of an assembly
        let places: Vec<usize> = all.iter().filter_map(|n| {
            let list = nodes.get(n)?;
            let half = members.get(n).map_or(0.0, |m| m.long / 2.0);
            list.iter().min_by(|a, b| (a.0 - half).abs().total_cmp(&(b.0 - half).abs())).map(|x| x.1)
        }).collect();
        if places.is_empty() {
            return Err("a part with a force does not exist any more".into());
        }
        if !f.force.iter().all(|v| v.is_finite()) {
            return Err("a force is not a number".into());
        }
        for i in &places {
            if !seen[*i] {
                let name = robot.document.instance(f.path[f.path.len() - 1]).map_or(String::new(), |i| i.1.name.clone());
                return Err(format!("{name:?} is not joined to anything that leads to a held part"));
            }
            for k in 0..3 {
                model.forces[*i][k] += f.force[k] / places.len() as f64;
            }
        }
    }
    // Loose items do not take part
    for (i, s) in seen.iter().enumerate() {
        if !s {
            model.held[i] = [true; 6];
        }
    }
    let (moved, ends) = model.solve().ok_or("the held parts do not hold the frame")?;

    let far = |i: usize| length([moved[i][0], moved[i][1], moved[i][2]]);
    let mut out = vec![];
    for m in members.values().filter(|m| nodes[&m.leaf].iter().any(|n| seen[n.1])) {
        let mine: Vec<usize> = of.iter().filter(|o| o.0 == m.leaf).map(|o| o.1).collect();
        let most = |f: &dyn Fn(&Six) -> f64| mine.iter().flat_map(|k| ends[*k].iter()).map(f).fold(0.0, f64::max);
        let stress = mine.iter().map(|k| Model::stress(&model.beams[*k], &ends[*k])).fold(0.0, f64::max);
        out.push(MemberResult {
            path: robot.path(m.leaf), name: robot.name(m.leaf).into(), stress_mpa: stress, safety: (m.material.yield_mpa.unwrap_or(0.0) / stress.max(1e-9)).min(9999.0),
            bending_nm: most(&|f| f[3].hypot(f[4])) / 1e3, torque_nm: most(&|f| f[5].abs()) / 1e3, along_n: most(&|f| f[2].abs()), moved_mm: nodes[&m.leaf].iter().map(|n| far(n.1)).fold(0.0, f64::max),
        });
    }
    out.sort_by(|a, b| a.safety.total_cmp(&b.safety));

    // What goes from one part to the other, and the screws that carry it
    let mut screws: Vec<ScrewResult> = vec![];
    for (k, c) in contacts.iter().enumerate() {
        let mine: Vec<(usize, usize)> = links.iter().filter(|l| l.0 == k && seen[l.1]).map(|l| (l.1, l.3)).collect();
        if mine.is_empty() {
            continue;
        }
        let through: Vec<(usize, Vec3, Vec3, f64, f64)> = leaves.iter().copied().filter(|n| robot.is(*n, "fastener")).filter_map(|n| {
            let (c0, t) = (robot.component(n)?, &robot.scene.leaves[n].transform);
            let (long, d) = c0.number("lengthMm").zip(c0.number("threadDiameterMm"))?;
            let way = t.direction([0.0, 0.0, 1.0]);
            let holes = |m: usize| robot.mounts[m].iter().filter(|h| {
                let v = sub(h.middle(), t.at);
                h.kind == Kind::Hole && !h.hex && h.size > d - 0.9 && h.size < d + 1.5 && dot(h.frame.z, way).abs() > 0.999 && length(sub(v, scale(way, dot(v, way)))) < 0.8 && (-long..0.5).contains(&dot(v, way))
            }).collect::<Vec<_>>();
            let (x, y) = (holes(c.a), holes(c.b));
            // Pressure on the wall: the force over the diameter times the length of the wall, which has the yield of its part
            let wall = |n: usize, list: &[&crate::mounts::Mount]| {
                let thick = list.iter().map(|h| h.depth).sum::<f64>() / 2.0;
                (thick, robot.part(n).and_then(|p| material_of(&p.material)).and_then(|m| m.yield_mpa))
            };
            if x.is_empty() || y.is_empty() {
                return None;
            }
            let (p, q) = (wall(c.a, &x), wall(c.b, &y));
            // Lowest force on each wall for a safety of 1, or only the thickness
            let weak = [p, q].iter().filter_map(|(t, s)| Some(t * d * (*s)?)).fold(f64::INFINITY, f64::min);
            Some((n, t.at, way, p.0.min(q.0) * d, weak))
        }).collect();
        if through.is_empty() {
            continue;
        }
        let count = through.len() as f64;
        let middle = scale(through.iter().fold([0.0; 3], |s, t| add(s, t.1)), 1.0 / count);
        let way = through[0].2;
        // Everything that the links give to the first part
        let (mut force, mut torque) = ([0.0; 3], [0.0; 3]);
        for (i, b) in &mine {
            let (f, t) = model.global(&model.beams[*b], &ends[*b][0]);
            force = add(force, f);
            torque = add(torque, add(t, cross(sub(model.nodes[*i], middle), f)));
        }
        let flat = |v: Vec3| sub(v, scale(way, dot(v, way)));
        let polar: f64 = through.iter().map(|t| { let r = flat(sub(t.1, middle)); dot(r, r) }).sum();
        for (n, p, _, walls, weak) in &through {
            let r = flat(sub(*p, middle));
            let mut shear = scale(flat(force), 1.0 / count);
            let mut tension = dot(force, way).abs() / count;
            if polar > 1.0 {
                shear = add(shear, scale(cross(way, r), dot(torque, way) / polar));
                // The bending of the joint pulls at the screws far from its line
                let bend = flat(torque);
                let axis = length(bend);
                if axis > 0.0 {
                    let arm = |p: Vec3| dot(cross(way, scale(bend, 1.0 / axis)), flat(sub(p, middle)));
                    let sum: f64 = through.iter().map(|t| arm(t.1).powi(2)).sum();
                    if sum > 1.0 {
                        tension += axis * arm(*p).abs() / sum;
                    }
                }
            }
            let c = robot.component(*n);
            let (d, per_inch) = (c.and_then(|c| c.number("threadDiameterMm")).unwrap_or(5.0), c.and_then(|c| c.number("threadsPerInch")).unwrap_or(32.0));
            // Stress area of a thread in inches (ASME B1.1): 0.7854 (d - 0.9743 / n)²
            let area = 0.7854 * (d - 0.9743 * 25.4 / per_inch).powi(2);
            let v = length(shear);
            screws.push(ScrewResult {
                path: robot.path(*n), name: robot.name(*n).into(), between: [robot.name(contacts[k].a).into(), robot.name(contacts[k].b).into()], shear_n: v, tension_n: tension,
                stress_mpa: ((tension / area).powi(2) + 3.0 * (v / area).powi(2)).sqrt(), bearing_mpa: v / walls.max(1e-9), safety: weak.is_finite().then(|| (weak / v.max(1e-9)).min(9999.0)),
            });
        }
    }
    screws.sort_by(|a, b| b.stress_mpa.total_cmp(&a.stress_mpa));
    let lowest = out.iter().map(|m| m.safety).chain(screws.iter().filter_map(|s| s.safety)).min_by(f64::total_cmp);
    Ok(Report { lowest_safety: lowest, deflection_mm: (0..model.nodes.len()).filter(|i| seen[*i]).map(far).fold(0.0, f64::max), members: out, screws, stiff, unknown })
}

/// Something on a shaft that gives or takes a torque
#[derive(Clone, Debug, Serialize)]
pub struct Wheel {
    pub name: String,
    /// Along the shaft from its first end
    pub at: f64,
    /// Where the force acts, from the axis
    pub radius: f64,
    /// Along the circle and toward the axis, for the whole torque
    pub force_n: [f64; 2],
}

#[derive(Clone, Debug, Serialize)]
pub struct Shaft {
    pub stress_mpa: f64,
    pub safety: f64,
    pub deflection_mm: f64,
    pub twist_deg: f64,
    pub bearings: Vec<f64>,
    pub wheels: Vec<Wheel>,
    pub material: &'static str,
}

/// A shaft in its bearings with a torque that goes in at the first wheel and out at the others. All forces have the worst
/// direction: in one plane, the ones of the drive against the ones of the others.
pub fn shaft(robot: &Robot, path: &[Id], torque_nm: f64, material: &'static Material) -> Result<Shaft, String> {
    let n = robot.shown().find(|n| robot.scene.leaves[*n].path.starts_with(path)).ok_or("the part does not exist")?;
    let steps = &robot.scene.shapes[robot.scene.leaves[n].shape].steps;
    let (section, long, _) = steps.first().filter(|_| robot.is_shaft(n)).and_then(section).ok_or("choose a shaft")?;
    let m = robot.longest(n).ok_or("choose a shaft")?;
    let (young, strength) = material.stiffness_gpa.zip(material.yield_mpa).ok_or("the strength of this material is not known here")?;
    if !(torque_nm > 0.0 && torque_nm.is_finite()) {
        return Err("the torque must be larger than zero".into());
    }
    let place = |along: f64| (along + m.depth).clamp(0.0, long);
    let mut bearings: Vec<f64> = robot.seats(n, m).into_iter().map(|s| place(s.1)).collect();
    bearings.dedup_by(|a, b| (*a - *b).abs() < 3.0);
    if bearings.len() < 2 {
        return Err("the shaft needs two bearings".into());
    }
    let mut wheels: Vec<Wheel> = vec![];
    for o in robot.shown().filter(|o| *o != n && !robot.is(*o, "bearing")) {
        let Some(hole) = robot.mounts[o].iter().find(|h| h.kind == Kind::Hole && m.same_axis(h, 0.3) && (h.size - m.size).abs() < 0.5) else { continue };
        let at = m.away(hole.middle()).1;
        if !(-m.depth - 0.5..=0.5).contains(&at) {
            continue;
        }
        // A gear pushes at its pitch circle with 20°, a chain only pulls; for others the outside counts
        let toothed = robot.part(o).and_then(|p| p.features.iter().filter(|f| f.enabled).find_map(|f| match &f.kind {
            FeatureKind::Gear { teeth, module_mm, pressure_angle, .. } => Some((f64::from(*teeth) * module_mm / 2.0, pressure_angle.to_radians().tan())),
            FeatureKind::Sprocket { teeth, pitch, .. } => Some((pitch / 2.0 / (PI / f64::from(*teeth)).sin(), 0.0)),
            _ => None,
        }));
        let outside = robot.body(o).map_or(0.0, |b| {
            let mut s: Vec3 = std::array::from_fn(|i| b.solid.high[i] - b.solid.low[i]);
            s.sort_by(f64::total_cmp);
            s[2] / 2.0
        });
        let (radius, toward) = toothed.unwrap_or((outside, 0.0));
        // A spacer carries nothing
        if toothed.is_none() && radius < m.radius() + 8.0 {
            continue;
        }
        let along = torque_nm * 1e3 / radius;
        wheels.push(Wheel { name: robot.name(o).into(), at: place(at), radius, force_n: [along, along * toward] });
    }
    wheels.sort_by(|a, b| a.at.total_cmp(&b.at));
    if wheels.len() < 2 {
        return Err("the shaft needs two gears, sprockets or wheels: one gives the torque and one takes it".into());
    }
    // The smallest radius has the largest force, so the smallest one is the drive
    let drive = (0..wheels.len()).min_by(|a, b| wheels[*a].radius.total_cmp(&wheels[*b].radius)).unwrap_or(0);
    let mut model = Model::default();
    let mut cuts: Vec<f64> = bearings.iter().copied().chain(wheels.iter().map(|w| w.at)).chain([0.0, long]).collect();
    cuts.sort_by(f64::total_cmp);
    cuts.dedup_by(|a, b| (*a - *b).abs() < 1e-3);
    for c in &cuts {
        model.node([0.0, 0.0, *c]);
    }
    let node = |at: f64| (0..cuts.len()).min_by(|a, b| (cuts[*a] - at).abs().total_cmp(&(cuts[*b] - at).abs())).unwrap_or(0);
    for i in 1..cuts.len() {
        model.beams.push(Beam { ends: [i - 1, i], x: [1.0, 0.0, 0.0], section, young: young * 1e3, shear_modulus: young * 1e3 / 2.66 });
    }
    for b in &bearings {
        (model.held[node(*b)][0], model.held[node(*b)][1]) = (true, true);
    }
    model.held[node(bearings[0])][2] = true;
    // The torques are in balance; this only takes the free turn away
    model.held[node(wheels[drive].at)][5] = true;
    let others = (wheels.len() - 1) as f64;
    for (i, w) in wheels.iter_mut().enumerate() {
        let (part, sign) = if i == drive { (1.0, 1.0) } else { (1.0 / others, -1.0) };
        w.force_n = w.force_n.map(|f| f * part);
        let k = node(w.at);
        // Both forces of a gear together; the drive and the others in the same direction bend the most between two bearings
        model.forces[k][0] += w.force_n[0].hypot(w.force_n[1]);
        model.forces[k][5] += sign * torque_nm * 1e3 * part;
    }
    let (moved, ends) = model.solve().ok_or("the bearings do not hold the shaft")?;
    let stress = model.beams.iter().zip(&ends).map(|(b, e)| Model::stress(b, e)).fold(0.0, f64::max);
    let turns = moved.iter().map(|m| m[5]);
    Ok(Shaft {
        stress_mpa: stress, safety: strength / stress, deflection_mm: moved.iter().map(|m| m[0].hypot(m[1])).fold(0.0, f64::max),
        twist_deg: (turns.clone().fold(f64::MIN, f64::max) - turns.fold(f64::MAX, f64::min)).to_degrees(), bearings, wheels, material: material.name,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tube() -> Section {
        section(&FeatureKind::Tube { frame: Frame::default(), width: 25.4, height: 50.8, wall: 3.175, length: 500.0 }).unwrap().0
    }

    fn beam(ends: [usize; 2], x: Vec3, section: Section) -> Beam {
        Beam { ends, x, section, young: 68_900.0, shear_modulus: 26_000.0 }
    }

    fn is(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-6 * b.abs().max(1e-6), "{a} is not {b}");
    }

    #[test]
    fn a_beam_that_sticks_out_has_the_exact_answers() {
        let s = tube();
        let mut m = Model::default();
        for x in [0.0, 200.0, 500.0] {
            m.node([x, 0.0, 0.0]);
        }
        m.held[0] = [true; 6];
        // X of the section is Y of the robot, so Y of the section is Z
        m.beams = vec![beam([0, 1], [0.0, 1.0, 0.0], s), beam([1, 2], [0.0, 1.0, 0.0], s)];
        m.forces[2] = [40.0, 30.0, -100.0, 5000.0, 0.0, 0.0];
        let (u, ends) = m.solve().unwrap();
        let l3 = 500f64.powi(3);
        is(u[2][2], -100.0 * l3 / (3.0 * 68_900.0 * s.inertia[1]));
        is(u[2][1], 30.0 * l3 / (3.0 * 68_900.0 * s.inertia[0]));
        is(u[2][0], 40.0 * 500.0 / (68_900.0 * s.area));
        is(u[2][3], 5000.0 * 500.0 / (26_000.0 * s.twist));
        // At the wall: 50 Nm and 15 Nm of bending, 5 Nm of torque and 40 N
        let bend = 40.0 / s.area + 50_000.0 * 25.4 / s.inertia[1] + 15_000.0 * 12.7 / s.inertia[0];
        is(Model::stress(&m.beams[0], &ends[0]), (bend * bend + 3.0 * (5000.0 * s.torque).powi(2)).sqrt());
        // The same tube as in `beam.rs`: 9.198 MPa for 100 N alone
        assert!((50_000.0 * 25.4 / s.inertia[1] - 9.198).abs() < 0.01);
    }

    #[test]
    fn a_portal_frame_is_as_in_the_table() {
        // Two columns of h = 400 held at the floor and a beam of l = 600 with 1000 N in the middle, the same section everywhere.
        // Kleinlogel, k = h / l: moment at the corner P l / (4 (k + 2)), at the floor half of it
        let s = Section { area: 1e9, ..tube() };
        let (h, l, p) = (400.0, 600.0, 1000.0);
        let mut m = Model::default();
        for at in [[0.0, 0.0, 0.0], [0.0, 0.0, h], [l / 2.0, 0.0, h], [l, 0.0, h], [l, 0.0, 0.0]] {
            m.node(at);
        }
        m.held[0] = [true; 6];
        m.held[4] = [true; 6];
        let y = [0.0, 1.0, 0.0];
        m.beams = vec![beam([0, 1], y, s), beam([1, 2], y, s), beam([2, 3], y, s), beam([3, 4], y, s)];
        m.forces[2][2] = -p;
        let (_, ends) = m.solve().unwrap();
        let corner = p * l / (4.0 * (h / l + 2.0));
        assert!((ends[0][1][3].abs() / corner - 1.0).abs() < 1e-3, "{} {corner}", ends[0][1][3]);
        assert!((ends[0][0][3].abs() / (corner / 2.0) - 1.0).abs() < 1e-3);
        assert!((ends[1][1][3].abs() / (p * l / 4.0 - corner) - 1.0).abs() < 1e-3);
        // Without the floor it falls
        m.held = vec![[false; 6]; 5];
        assert!(m.solve().is_none());
    }

    #[test]
    fn sections_have_the_numbers_of_the_tables() {
        // Hexagon of 12.7 mm: A = 139.68 mm², J = 0.133 A d² = 2996.4 mm⁴
        let (s, long, _) = section(&FeatureKind::HexShaft { frame: Frame::default(), across_flats: 12.7, length: 80.0, bore: Bore::None }).unwrap();
        assert!((s.area - 139.68).abs() < 0.01 && (s.twist - 2996.4).abs() < 1.0 && long == 80.0, "{s:?}");
        // Round bar: J = π d⁴ / 32, stress = 16 T / (π d³)
        let (s, ..) = section(&FeatureKind::Cylinder { frame: Frame::default(), diameter: 10.0, length: 80.0, bore: Bore::None, mode: Default::default() }).unwrap();
        is(s.twist, PI * 1e4 / 32.0);
        is(s.torque, 16.0 / (PI * 1e3));
        // Square bar: J = 0.1406 a⁴, stress = T / (0.208 a³)
        let (s, long, f) = section(&FeatureKind::Box { frame: Frame::default(), size: [10.0, 200.0, 10.0], mode: Default::default() }).unwrap();
        assert!((s.twist / 1e4 - 0.1406).abs() < 0.001 && (s.torque * 1e3 * 0.208 - 1.0).abs() < 0.01, "{s:?}");
        assert!(long == 200.0 && f.z == [0.0, 1.0, 0.0] && f.origin == [5.0, 0.0, 5.0], "{f:?}");
    }
}
