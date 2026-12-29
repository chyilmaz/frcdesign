//! Belts, chains and ropes. They are not in the document: joints that follow each other and the pulleys, sprockets and spools
//! on them say where one is, so it is always right for the project as it is now.

use crate::Library;
use crate::kit::RECORD;
use crate::make::{band_distance, band_length, chain_for};
use crate::motion::{Joints, Link};
use crate::scene::{Origin, Scene, Shape};
use frc_geometry::Body;
use frc_model::math::{Vec3, add, cross, dot, length, scale, sub, unit};
use frc_model::{BeltProfile, Document, FeatureKind, Id, JointKind, Part, Transform};
use serde::Serialize;
use serde_json::{Value, json};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::f64::consts::{PI, TAU};
use std::sync::Arc;

/// Key in the additional data of a part that is a spool, a guide pulley or the end of a rope: `kind`, `radius` to the middle of
/// the rope, `rope` and `center`
pub const ROPE: &str = "rope";
/// Farther out of the plane than this a wheel belongs to something else
const BESIDE_MM: f64 = 6.0;
/// Belt or chain that is not straight wears the wheels
const STRAIGHT_MM: f64 = 0.5;
/// Two belts of this width sit side by side on a pulley with twice the width
const HALF: f64 = 9.0;
/// A rope keeps some turns on the spool, and both ends need a knot
const TURNS: f64 = 5.0;
const KNOTS_MM: f64 = 200.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Belt,
    Chain,
    Rope,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Teeth {
    Belt(BeltProfile),
    /// Pitch
    Chain(f64),
}

impl Teeth {
    fn pitch(self) -> f64 {
        match self {
            Teeth::Belt(p) => p.groove().pitch,
            Teeth::Chain(p) => p,
        }
    }

    fn radius(self, teeth: u32) -> f64 {
        match self {
            Teeth::Belt(_) => self.pitch() * teeth as f64 / TAU,
            Teeth::Chain(p) => p / 2.0 / (PI / teeth as f64).sin(),
        }
    }

    /// Width of a tooth of a sprocket: ANSI B29.1
    fn tooth(self) -> f64 {
        if self.pitch() < 8.0 { 2.794 } else { 4.267 }
    }

    /// Kilograms of one metre. Chains: "Approx. Mass" of RS25-1 and RS35-1 on
    /// https://tsubaki.eu/products/chain/drive-chain/standard-roller-chain/ansi-g8/. Belts: grams for each metre and each
    /// millimetre of width, Gates 17898-B, "Sonic Tension Meter Belt Mass Constants",
    /// https://res.cloudinary.com/iwh/image/upload/q_auto,g_center/assets/1/26/Seiffert_Industrial_508C_Belt_Mass_Constants.pdf
    fn mass(self, width: f64) -> f64 {
        match self {
            Teeth::Chain(p) => if p < 8.0 { 0.14 } else { 0.33 },
            Teeth::Belt(p) => width / 1000.0 * match p {
                BeltProfile::Htd5m => 3.9,
                BeltProfile::Htd3m => 2.4,
                BeltProfile::Gt2_3m => 2.8,
                BeltProfile::Gt2_2m => 1.4,
            },
        }
    }

    fn name(self) -> &'static str {
        match self {
            Teeth::Chain(p) => if p < 8.0 { "#25" } else { "#35" },
            Teeth::Belt(BeltProfile::Htd5m) => "HTD 5 mm",
            Teeth::Belt(BeltProfile::Htd3m) => "HTD 3 mm",
            Teeth::Belt(BeltProfile::Gt2_3m) => "GT2 3 mm",
            Teeth::Belt(BeltProfile::Gt2_2m) => "GT2 2 mm",
        }
    }
}

/// What a wheel carries
#[derive(Clone, Debug)]
enum Wears {
    Teeth { teeth: Teeth, count: u32, width: f64 },
    Rope { diameter: f64 },
    /// The end of a rope is tied to it
    End,
}

#[derive(Clone, Debug)]
struct Wheel {
    leaf: usize,
    wears: Wears,
    radius: f64,
    /// On the axis, in the coordinates of the leaf, for each belt or chain beside each other
    lanes: Vec<Vec3>,
    axis: Vec3,
    /// False if only the outside of the part is known and not the place of its teeth
    sure: bool,
}

/// One wheel of a drive
#[derive(Clone, Debug)]
struct Spot {
    leaf: usize,
    center: Vec3,
    axis: Vec3,
    radius: f64,
    /// Direction of the rope around the axis; 0 for its end
    turn: f64,
}

/// Belt that a shop has
#[derive(Clone, Debug, Serialize)]
pub struct Stock {
    pub name: String,
    pub manufacturer: String,
    pub url: String,
    /// The number of teeth that is nearest to the wanted one
    pub count: u32,
    /// Distance of the shafts for it
    pub distance: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct Drive {
    pub kind: Kind,
    /// Joint that is driven
    pub joint: Id,
    pub name: String,
    pub profile: String,
    /// The wheels, and the end of a rope
    pub paths: Vec<Vec<Id>>,
    pub names: Vec<String>,
    pub teeth: Vec<u32>,
    pub width: f64,
    /// Of a belt or a chain: from shaft to shaft. Its length goes to the next whole number of teeth or links.
    pub distance: Option<f64>,
    pub count: Option<u32>,
    /// Teeth or links for exactly this distance
    pub exact: Option<f64>,
    /// Move the shafts apart by this to have no play; below zero the shafts are too far apart for this belt or chain
    pub loose: Option<f64>,
    pub length: f64,
    /// Along the shaft, from one wheel to the other. `None` if the place of the teeth is not known.
    pub offset: Option<f64>,
    pub straight: bool,
    pub stock: Option<Stock>,
    pub mass_kg: Option<f64>,
    /// The project has a part for it
    pub drawn: bool,
    /// More belts are on one of the wheels than fit beside each other
    pub crowded: bool,
    #[serde(skip)]
    spots: Vec<Spot>,
    /// Middle in the robot, for the mass
    #[serde(skip)]
    pub middle: Vec3,
}

/// The line of a drive at one position of the joints
#[derive(Clone, Debug, Serialize)]
pub struct Line {
    pub points: Vec<Vec3>,
    /// Along the shafts
    pub axis: Vec3,
    pub closed: bool,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Drives {
    pub all: Vec<Drive>,
    /// Joints that follow another one like with a belt or a rope, and nothing for it is there
    pub missing: Vec<(Id, String)>,
}

type Key = (Vec<Id>, Id);

/// A wheel in the coordinates of the robot
#[derive(Clone, Copy)]
struct At<'a> {
    wheel: &'a Wheel,
    lane: usize,
    center: Vec3,
    axis: Vec3,
}

/// Teeth and profile from the name of a component in the parts folder of a team or from its data
fn named(name: &str, specs: &serde_json::Map<String, Value>) -> Option<(Teeth, u32, Option<f64>, bool)> {
    let text = name.to_lowercase();
    let words: Vec<&str> = text.split(|c: char| c.is_whitespace() || ",()".contains(c)).filter(|w| !w.is_empty()).collect();
    let has = |list: &[&str]| words.iter().any(|w| list.iter().any(|l| w.starts_with(l)));
    let number = |w: &str, end: &str| w.strip_suffix(end).and_then(|n| n.parse::<u32>().ok());
    let teeth = words.iter().find_map(|w| number(w, "t")).or_else(|| words.windows(2).find(|w| w[1].starts_with("tooth")).and_then(|w| w[0].parse().ok()));
    let teeth = teeth.or_else(|| specs.get("teeth").and_then(Value::as_u64).map(|v| v as u32)).filter(|t| (8..=400).contains(t))?;
    if has(&["#25", "#35"]) && !has(&["gear"]) {
        return Some((Teeth::Chain(if has(&["#25"]) { 6.35 } else { 9.525 }), teeth, None, has(&["çift", "double"])));
    }
    if !has(&["kasnak", "pulley"]) {
        return None;
    }
    let pitch = words.iter().find_map(|w| number(w, "m").or_else(|| number(w, "mm")).filter(|p| [2, 3, 5].contains(p)));
    let pitch = pitch.or_else(|| words.windows(2).find(|w| w[1] == "mm" && ["2", "3", "5"].contains(&w[0])).and_then(|w| w[0].parse().ok()))?;
    let profile = match (has(&["htd"]), has(&["gt2", "gt3"]), pitch) {
        (true, _, 5) => BeltProfile::Htd5m,
        (true, _, 3) => BeltProfile::Htd3m,
        (_, true, 3) => BeltProfile::Gt2_3m,
        (_, true, 2) => BeltProfile::Gt2_2m,
        _ => return None,
    };
    let width = words.windows(2).filter(|w| w[1] == "mm").filter_map(|w| w[0].parse::<f64>().ok()).find(|w| (6.0..=60.0).contains(w));
    Some((Teeth::Belt(profile), teeth, width.or_else(|| specs.get("widthMm").and_then(Value::as_f64)), false))
}

/// Lowest and highest place of the teeth: what is farther from the axis than `radius`
fn rim(body: &Body, radius: f64) -> Option<[f64; 2]> {
    let far = body.positions().into_iter().filter(|p| f64::from(p[0]).hypot(f64::from(p[1])) > radius);
    let [low, high] = far.fold([f64::INFINITY, f64::NEG_INFINITY], |[a, b], p| [a.min(p[2].into()), b.max(p[2].into())]);
    (low < high).then_some([low, high])
}

fn of_part(leaf: usize, p: &Part) -> Option<Wheel> {
    const Z: Vec3 = [0.0, 0.0, 1.0];
    let number = |v: &Value| v.as_f64().filter(|v| *v > 0.0);
    if let Some(r) = p.extra.get(ROPE) {
        let center = serde_json::from_value(r["center"].clone()).ok()?;
        let (wears, radius) = if r["kind"] == "end" { (Wears::End, 0.0) } else { (Wears::Rope { diameter: number(&r["rope"])? }, number(&r["radius"])?) };
        return Some(Wheel { leaf, wears, radius, lanes: vec![center], axis: Z, sure: true });
    }
    if let Some(r) = p.extra.get(RECORD).filter(|r| r["id"] == "spool") {
        let [drum, width, rim, rope] = ["drum", "width", "rim_t", "rope"].map(|k| number(&r["fields"][k]));
        let rope = rope?;
        return Some(Wheel { leaf, wears: Wears::Rope { diameter: rope }, radius: (drum? + rope) / 2.0, lanes: vec![[0.0, 0.0, rim? + width? / 2.0]], axis: Z, sure: true });
    }
    let mut lanes = vec![];
    let mut found = None;
    for f in p.features.iter().filter(|f| f.enabled) {
        let (frame, teeth, count, width) = match &f.kind {
            FeatureKind::Sprocket { frame, teeth, pitch, width, .. } => (frame, Teeth::Chain(*pitch), *teeth, *width),
            FeatureKind::Pulley { frame, teeth, profile, width, .. } => (frame, Teeth::Belt(*profile), *teeth, *width),
            _ => continue,
        };
        let axis = unit(frame.z)?;
        if let Some((t, c, _, a)) = &found && (*t != teeth || *c != count || dot(*a, axis).abs() < 0.9999) {
            continue;
        }
        found = Some((teeth, count, width, axis));
        lanes.push(add(frame.origin, scale(axis, width / 2.0)));
    }
    let (teeth, count, width, axis) = found?;
    Some(Wheel { leaf, wears: Wears::Teeth { teeth, count, width }, radius: teeth.radius(count), lanes, axis, sure: true })
}

fn of_component(leaf: usize, key: &str, library: &Library, body: Option<&Body>) -> Option<Wheel> {
    let c = library.get(key)?;
    let (teeth, count, width, double) = named(&c.name, &c.specs)?;
    let (radius, high) = (teeth.radius(count), c.envelope_mm.map_or(0.0, |e| e[2]));
    // The middle of a component is on its axis, and it stands on Z = 0
    let seen = body.and_then(|b| rim(b, if let Teeth::Chain(_) = teeth { radius } else { radius * 0.97 }));
    let [low, top] = seen.unwrap_or([0.0, high]);
    let wide = width.unwrap_or(match teeth {
        Teeth::Chain(_) => teeth.tooth(),
        Teeth::Belt(_) => top - low,
    });
    let lanes = if double && top - low > 1.8 * teeth.tooth() { vec![low + teeth.tooth() / 2.0, top - teeth.tooth() / 2.0] } else { vec![(low + top) / 2.0] };
    let lanes = lanes.into_iter().map(|z| [0.0, 0.0, z]).collect();
    Some(Wheel { leaf, wears: Wears::Teeth { teeth, count, width: wide }, radius, lanes, axis: [0.0, 0.0, 1.0], sure: seen.is_some() })
}

/// Outside of two wheels in the plane, against the clock around `axis`
fn band(a: (Vec3, f64), b: (Vec3, f64), axis: Vec3) -> Vec<Vec3> {
    let v = sub(b.0, a.0);
    let flat = sub(v, scale(axis, dot(v, axis)));
    let (d, Some(x)) = (length(flat), unit(flat)) else { return vec![] };
    let y = cross(axis, x);
    let lean = ((a.1 - b.1) / d).clamp(-1.0, 1.0).acos();
    let arc = |c: Vec3, r: f64, from: f64, to: f64| {
        let n = ((to - from) / 0.2).ceil().max(1.0) as usize;
        (0..=n).map(move |i| from + (to - from) * i as f64 / n as f64).map(move |t| add(c, add(scale(x, r * t.cos()), scale(y, r * t.sin()))))
    };
    arc(b.0, b.1, -lean, lean).chain(arc(a.0, a.1, lean, TAU - lean)).collect()
}

type P2 = [f64; 2];

/// The line that touches two circles. `turn` is the direction around each one: 1 against the clock, 0 for a point.
fn tangent(a: (P2, f64, f64), b: (P2, f64, f64)) -> [P2; 2] {
    let v = [b.0[0] - a.0[0], b.0[1] - a.0[1]];
    let d = v[0].hypot(v[1]).max(1e-9);
    let u = [v[0] / d, v[1] / d];
    // Going around a circle against the clock, its middle is on the left side
    let (p, q) = (a.1 * a.2, b.1 * b.2);
    let s = ((p - q) / d).clamp(-1.0, 1.0);
    let c = (1.0 - s * s).sqrt();
    let way = [u[0] * c - u[1] * s, u[0] * s + u[1] * c];
    let right = [way[1], -way[0]];
    [[a.0[0] + right[0] * p, a.0[1] + right[1] * p], [b.0[0] + right[0] * q, b.0[1] + right[1] * q]]
}

impl Drive {
    /// Where it is with the leaves at `places`, see [`Scene::places`]
    pub fn line(&self, places: &[Transform]) -> Line {
        let spots: Vec<(Vec3, Vec3, f64, f64)> = self.spots.iter().filter_map(|s| {
            let t = places.get(s.leaf)?;
            Some((t.point(s.center), t.direction(s.axis), s.radius, s.turn))
        }).collect();
        let (Some(first), Some(last)) = (spots.first(), spots.last()) else { return Line { points: vec![], axis: [0.0, 0.0, 1.0], closed: false } };
        let axis = first.1;
        if self.kind != Kind::Rope {
            return Line { points: band((first.0, first.2), (last.0, last.2), axis), axis, closed: true };
        }
        let x = frc_model::math::perpendicular(axis);
        let y = cross(axis, x);
        let flat = |p: Vec3| { let v = sub(p, first.0); [dot(v, x), dot(v, y)] };
        let all: Vec<(P2, f64, f64)> = spots.iter().map(|s| (flat(s.0), s.2, s.3)).collect();
        let runs: Vec<[P2; 2]> = all.windows(2).map(|w| tangent(w[0], w[1])).collect();
        let mut out: Vec<P2> = vec![];
        for (n, run) in runs.iter().enumerate() {
            if n > 0 {
                let (c, r, turn) = all[n];
                let angle = |p: P2| (p[1] - c[1]).atan2(p[0] - c[0]);
                let from = angle(runs[n - 1][1]);
                let mut by = ((angle(run[0]) - from) * turn).rem_euclid(TAU);
                if by > TAU - 0.05 {
                    by = 0.0;
                }
                let steps = (by / 0.2).ceil().max(1.0);
                out.extend((1..steps as usize).map(|i| from + turn * by * i as f64 / steps).map(|t| [c[0] + r * t.cos(), c[1] + r * t.sin()]));
            }
            out.extend(run);
        }
        Line { points: out.into_iter().map(|p| add(first.0, add(scale(x, p[0]), scale(y, p[1])))).collect(), axis, closed: false }
    }

    fn long(&self, places: &[Transform]) -> f64 {
        self.line(places).points.windows(2).map(|w| length(sub(w[1], w[0]))).sum()
    }

    /// Name in the parts list
    pub fn label(&self) -> String {
        match (self.kind, self.count) {
            (Kind::Belt, Some(n)) => format!("{} belt, {} mm wide, {n} teeth", self.profile, self.width),
            (Kind::Chain, Some(n)) => format!("{} chain, {n} links", self.profile),
            _ => format!("Rope {} mm, {:.0} mm long", self.width, self.length),
        }
    }
}

struct Search<'a> {
    document: &'a Document,
    library: &'a Library,
    scene: &'a Scene,
    bodies: &'a [Option<Arc<Body>>],
    joints: Joints<'a>,
    wheels: Vec<Wheel>,
    /// The last joint above each wheel
    of: HashMap<Option<Key>, Vec<usize>>,
    links: RefCell<HashMap<Vec<Id>, Option<Link>>>,
    used: HashMap<(usize, usize), usize>,
    out: Drives,
}

fn flat(v: Vec3, axis: Vec3) -> Vec3 {
    sub(v, scale(axis, dot(v, axis)))
}

impl<'a> Search<'a> {
    /// The last joint above an item
    fn last(&self, path: &[Id]) -> Option<Link> {
        self.links.borrow_mut().entry(path.to_vec()).or_insert_with(|| self.joints.links(path).pop()).clone()
    }

    fn at(&self, n: usize, lane: usize) -> At<'_> {
        let wheel = &self.wheels[n];
        let t = &self.scene.leaves[wheel.leaf].transform;
        At { wheel, lane, center: t.point(wheel.lanes[lane]), axis: t.direction(wheel.axis) }
    }

    /// Wheels that turn with this joint, on its axis
    fn on(&self, link: &Link) -> Vec<usize> {
        let (origin, axis) = link.line();
        let all = self.of.get(&Some(link.key().clone())).into_iter().flatten().copied();
        all.filter(|n| {
            let w = self.at(*n, 0);
            dot(w.axis, axis).abs() > 0.9999 && length(flat(sub(w.center, origin), axis)) < 1.5
        }).collect()
    }

    fn drive(&self, kind: Kind, joint: Id, name: &str, spots: Vec<Spot>) -> Drive {
        let leaves = spots.iter().map(|s| &self.scene.leaves[s.leaf]);
        let count: f64 = spots.len() as f64;
        let middle = scale(spots.iter().fold([0.0; 3], |sum, s| add(sum, self.scene.leaves[s.leaf].transform.point(s.center))), 1.0 / count);
        Drive {
            kind, joint, name: name.into(), profile: String::new(), paths: leaves.clone().map(|l| l.path.clone()).collect(), names: leaves.map(|l| l.name.clone()).collect(),
            teeth: vec![], width: 0.0, distance: None, count: None, exact: None, loose: None, length: 0.0, offset: None, straight: true, stock: None, mass_kg: None,
            drawn: false, crowded: false, spots, middle,
        }
    }

    /// Belts and chains between the wheels of two joints. True if there is one.
    fn bands(&mut self, from: &Link, to: &Link, ratio: f64, joint: Id, name: &str) -> bool {
        let mut found = false;
        for a in self.on(from) {
            for b in self.on(to) {
                let (x, y) = (&self.wheels[a], &self.wheels[b]);
                let (Wears::Teeth { teeth, count: za, width: wa }, Wears::Teeth { teeth: other, count: zb, width: wb }) = (&x.wears, &y.wears) else { continue };
                if teeth != other || (*za as f64 / *zb as f64 / ratio.abs() - 1.0).abs() > 0.01 {
                    continue;
                }
                let (teeth, za, zb, width) = (*teeth, *za, *zb, wa.min(*wb));
                let sure = x.sure && y.sure;
                let radii = [x.radius, y.radius];
                // The place on each wheel that is free, and the straightest line
                let mut best: Option<(usize, f64, [usize; 2])> = None;
                for i in 0..x.lanes.len() {
                    for k in 0..y.lanes.len() {
                        let (p, q) = (self.at(a, i), self.at(b, k));
                        let (v, busy) = (sub(q.center, p.center), [(a, i), (b, k)].iter().filter_map(|w| self.used.get(w)).sum::<usize>());
                        let off = dot(v, p.axis);
                        if off.abs() > BESIDE_MM || length(flat(v, p.axis)) < radii[0] + radii[1] {
                            continue;
                        }
                        if best.is_none_or(|(n, o, _)| (busy, off.abs()) < (n, o.abs())) {
                            best = Some((busy, off, [i, k]));
                        }
                    }
                }
                let Some((_, off, lanes)) = best else { continue };
                let [p, q] = [self.at(a, lanes[0]), self.at(b, lanes[1])];
                let distance = length(flat(sub(q.center, p.center), p.axis));
                let spots = [p, q].map(|w| Spot { leaf: w.wheel.leaf, center: w.wheel.lanes[w.lane], axis: w.wheel.axis, radius: w.wheel.radius, turn: 0.0 }).to_vec();
                let pitch = teeth.pitch();
                let kind = if let Teeth::Chain(_) = teeth { Kind::Chain } else { Kind::Belt };
                let exact = band_length(distance, radii) / pitch;
                let (count, fit) = match kind {
                    Kind::Chain => chain_for(pitch, [za, zb], distance).unwrap_or((exact.round() as u32, distance)),
                    _ => (exact.round() as u32, band_distance(exact.round() * pitch, radii).unwrap_or(distance)),
                };
                let mut d = self.drive(kind, joint, name, spots);
                (d.profile, d.teeth, d.width, d.distance) = (teeth.name().into(), vec![za, zb], width, Some(distance));
                (d.count, d.exact, d.loose, d.length) = (Some(count), Some(exact), Some(fit - distance), count as f64 * pitch);
                (d.offset, d.straight) = (sure.then_some(off), !sure || off.abs() <= STRAIGHT_MM);
                d.drawn = self.drawn(&d, p.axis, distance);
                [(a, lanes[0]), (b, lanes[1])].into_iter().for_each(|w| *self.used.entry(w).or_default() += 1);
                self.out.all.push(d);
                found = true;
            }
        }
        found
    }

    /// True if a part of the project is this belt or chain: the makers draw them
    fn drawn(&self, d: &Drive, axis: Vec3, distance: f64) -> bool {
        self.scene.leaves.iter().any(|l| {
            let Origin::Part(id) = self.scene.shapes[l.shape].origin else { return false };
            let Some(body) = self.bodies.get(l.shape).and_then(|b| b.as_deref()) else { return false };
            let steps: &[&str] = if d.kind == Kind::Belt { &["Belt"] } else { &["Lower plates"] };
            let v = sub(l.transform.point(body.solid.center), d.middle);
            self.document.part(id).is_some_and(|p| p.features.first().is_some_and(|f| steps.contains(&&*f.name)))
                && dot(v, axis).abs() < 15.0 && length(flat(v, axis)) < 0.35 * distance
        })
    }

    /// Rope wheels of a body in the plane of another one, the nearest first
    fn beside(&self, body: &Option<Key>, plane: &At, end: bool) -> Vec<usize> {
        let mut all: Vec<(f64, usize)> = self.of.get(body).into_iter().flatten().filter(|n| matches!(self.wheels[**n].wears, Wears::End) == end).map(|n| {
            let w = self.at(*n, 0);
            let v = sub(w.center, plane.center);
            (dot(w.axis, plane.axis).abs() > 0.9999 && dot(v, plane.axis).abs() < 1.5, length(v), *n)
        }).filter(|(fits, d, _)| *fits && *d > 1e-6).map(|(_, d, n)| (d, n)).collect();
        all.retain(|(_, n)| matches!(self.wheels[*n].wears, Wears::End | Wears::Rope { .. }));
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        all.into_iter().map(|a| a.1).collect()
    }

    fn spot(&self, n: usize) -> Spot {
        let w = &self.wheels[n];
        Spot { leaf: w.leaf, center: w.lanes[0], axis: w.axis, radius: w.radius, turn: 0.0 }
    }

    /// Where the rope is tied to the body that it pulls: a bush in the plane, else the end of the item near the last wheel
    fn end(&self, body: &Option<Key>, item: &[Id], slide: Vec3, plane: &At) -> Option<Spot> {
        if let Some(n) = self.beside(body, plane, true).first() {
            return Some(Spot { radius: 0.0, ..self.spot(*n) });
        }
        let n = self.scene.leaves.iter().position(|l| l.path.starts_with(item))?;
        let (l, b) = (&self.scene.leaves[n], self.bodies.get(self.scene.leaves[n].shape)?.as_deref()?);
        let [low, high] = crate::motion::placed(b, &l.transform);
        let middle = scale(add(low, high), 0.5);
        let half = (0..3).map(|i| slide[i].abs() * (high[i] - low[i]) / 2.0).sum::<f64>();
        let way = dot(sub(plane.center, middle), slide).signum();
        let p = add(middle, scale(slide, way * (half - 8.0).max(0.0)));
        let p = add(p, scale(plane.axis, dot(sub(plane.center, p), plane.axis)));
        Some(Spot { leaf: n, center: l.transform.inverse().point(p), axis: l.transform.inverse().direction(plane.axis), radius: 0.0, turn: 0.0 })
    }

    /// Rope from a spool or a tied end to the item that it pulls. `slides` are the joints that change its length.
    fn rope(&mut self, mut spots: Vec<Spot>, end: Spot, tied: bool, joint: Id, name: &str, slides: &[Id], sense: Option<f64>) {
        spots.push(end);
        // The places at both ends of the way
        let ends = [0, 1].map(|side| {
            let values: HashMap<Id, f64> = self.document.assemblies.iter().flat_map(|a| a.joints.iter().map(move |j| (a, j))).filter(|(_, j)| slides.contains(&j.id)).map(|(a, j)| {
                let (m, ratio) = a.master(j);
                let [low, high] = j.limits.or(m.limits.map(|[a, b]| if ratio < 0.0 { [b * ratio, a * ratio] } else { [a * ratio, b * ratio] })).unwrap_or([0.0, 0.0]);
                (m.id, if side == 0 { low } else { high } / ratio)
            }).collect();
            Scene::places(self.document, &values)
        });
        let n = spots.len();
        let axis = self.scene.leaves[spots[0].leaf].transform.direction(spots[0].axis);
        // The way bends around each guide; the middle of the movement shows to which side
        let middle = |s: &Spot| scale(ends.iter().fold([0.0; 3], |sum, p| add(sum, p[s.leaf].point(s.center))), 0.5);
        let at: Vec<Vec3> = spots.iter().map(middle).collect();
        for i in 1..n - 1 {
            let (before, after) = (sub(at[i], at[i - 1]), sub(at[i + 1], at[i]));
            let own = self.scene.leaves[spots[i].leaf].transform.direction(spots[i].axis);
            spots[i].turn = if dot(cross(before, after), axis) < 0.0 { -1.0 } else { 1.0 };
            spots[i].axis = scale(spots[i].axis, dot(own, axis).signum());
        }
        let kind = Kind::Rope;
        let mut d = self.drive(kind, joint, name, spots);
        if !tied {
            // The spool turns so that the rope gets longer when the item goes away
            d.spots[0].turn = 1.0;
            let longer = d.long(&ends[1]) - d.long(&ends[0]);
            d.spots[0].turn = match sense {
                Some(s) if longer.abs() > 1e-6 => (s * longer).signum(),
                _ => 1.0,
            };
        }
        let seen = ends.iter().map(|p| d.long(p)).fold(d.long(&self.scene.leaves.iter().map(|l| l.transform).collect::<Vec<_>>()), f64::max);
        let more = if tied { 0.0 } else { TURNS * TAU * d.spots[0].radius };
        d.length = ((seen + more + KNOTS_MM) / 100.0).ceil() * 100.0;
        d.width = self.wheels.iter().filter(|w| d.spots.iter().any(|s| s.leaf == w.leaf)).find_map(|w| if let Wears::Rope { diameter } = w.wears { Some(diameter) } else { None }).unwrap_or(0.0);
        self.out.all.push(d);
    }

    fn all(&mut self) {
        // Every place where an assembly with following joints is in the robot
        let mut places: Vec<(Vec<Id>, Id)> = vec![(vec![], self.document.root)];
        let mut n = 0;
        while n < places.len() && places.len() < 10_000 {
            let (path, id) = places[n].clone();
            n += 1;
            let Some(a) = self.document.assembly(id) else { continue };
            for i in &a.instances {
                if let frc_model::Source::Assembly { id } = i.source {
                    places.push(([&path[..], &[i.id]].concat(), id));
                }
            }
        }
        for (path, id) in places {
            let Some(a) = self.document.assembly(id) else { continue };
            let below = |i: Id| [&path[..], &[i]].concat();
            for j in &a.joints {
                let Some((m, f)) = j.follows.and_then(|f| Some((a.joints.iter().find(|m| m.id == f.joint)?, f))) else { continue };
                let (Some(from), Some(to)) = (self.last(&below(m.child)), self.last(&below(j.child))) else { continue };
                if from.key() != &(path.clone(), m.id) || to.key() != &(path.clone(), j.id) {
                    continue;
                }
                let found = match (m.kind, j.kind) {
                    (JointKind::Revolute, JointKind::Revolute) => {
                        // Gears turn against each other, a belt does not
                        if f.ratio * dot(from.line().1, to.line().1) <= 0.0 || dot(from.line().1, to.line().1).abs() < 0.9999 {
                            continue;
                        }
                        self.bands(&from, &to, f.ratio, j.id, &j.name)
                    }
                    (JointKind::Revolute, JointKind::Slider) => self.winch(a, &path, &from, &to, j, f.ratio),
                    (JointKind::Slider, JointKind::Slider) => self.cascade(a, &path, m, j, &to) || continue,
                    _ => continue,
                };
                if !found && !self.out.missing.iter().any(|x| x.0 == j.id) {
                    self.out.missing.push((j.id, j.name.clone()));
                }
            }
        }
        self.side_by_side();
        for d in &mut self.out.all {
            finish(d, self.library);
        }
    }

    fn body_of(&self, path: &[Id]) -> Option<Key> {
        self.last(path).map(|l| l.key().clone())
    }

    fn winch(&mut self, a: &frc_model::Assembly, path: &[Id], from: &Link, to: &Link, j: &frc_model::Joint, ratio: f64) -> bool {
        let Some(&spool) = self.on(from).iter().find(|n| matches!(self.wheels[**n].wears, Wears::Rope { .. })) else { return false };
        let below = |i: Id| [path, &[i]].concat();
        let (base, moved) = (self.body_of(&below(j.parent)), Some(to.key().clone()));
        let slide = to.line().1;
        let first = self.at(spool, 0);
        let sense = Some(ratio.signum() * dot(from.line().1, first.axis).signum());
        let mut guides: Vec<usize> = self.beside(&base, &first, false).into_iter().take(1).collect();
        // A second stage without its own drive hangs on the same rope
        let inner = a.joints.iter().find(|x| x.kind == JointKind::Slider && x.follows.is_none() && x.child != j.child && self.body_of(&below(x.parent)) == moved);
        let mut through = if inner.is_some() && !guides.is_empty() { self.beside(&moved, &first, false) } else { vec![] };
        if let (Some(x), 2) = (inner, through.len()) {
            through.sort_by(|a, b| dot(self.at(*a, 0).center, slide).total_cmp(&dot(self.at(*b, 0).center, slide)));
            guides.extend(through);
            let last = self.at(guides[guides.len() - 1], 0);
            let Some(end) = self.end(&Some((path.to_vec(), x.id)), &below(x.child), slide, &last) else { return false };
            let spots = [spool].iter().chain(&guides).map(|n| self.spot(*n)).collect();
            self.rope(spots, end, false, j.id, &j.name, &[j.id, x.id], sense);
            return true;
        }
        let last = self.at(*guides.last().unwrap_or(&spool), 0);
        let Some(end) = self.end(&moved, &below(j.child), slide, &last) else { return false };
        let spots = [spool].iter().chain(&guides).map(|n| self.spot(*n)).collect();
        self.rope(spots, end, false, j.id, &j.name, &[j.id], sense);
        true
    }

    /// The rope of the second stage: from the frame over a pulley of the first stage
    fn cascade(&mut self, a: &frc_model::Assembly, path: &[Id], m: &frc_model::Joint, j: &frc_model::Joint, to: &Link) -> bool {
        let below = |i: Id| [path, &[i]].concat();
        let (stage, base) = (self.body_of(&below(m.child)), self.body_of(&below(m.parent)));
        if self.body_of(&below(j.parent)) != stage || a.joints.iter().all(|x| x.id != m.id) {
            return false;
        }
        let guides: Vec<usize> = self.of.get(&stage).into_iter().flatten().copied().filter(|n| matches!(self.wheels[*n].wears, Wears::Rope { .. })).collect();
        for g in guides {
            let guide = self.at(g, 0);
            // A shaft of the frame that crosses the plane of the pulley
            let mut bars: Vec<(f64, Spot)> = vec![];
            for (n, l) in self.scene.leaves.iter().enumerate() {
                let shape: &Shape = &self.scene.shapes[l.shape];
                let (origin, axis, long) = match (&shape.origin, shape.steps.first()) {
                    (Origin::Part(_), Some(FeatureKind::HexShaft { frame, length, .. })) => (frame.origin, frame.z, *length),
                    (Origin::Component(key), _) if self.library.get(key).is_some_and(|c| c.category == "shaft") => ([0.0; 3], [0.0, 0.0, 1.0], self.bodies.get(l.shape).and_then(|b| b.as_deref()).map_or(0.0, |b| b.solid.high[2])),
                    _ => continue,
                };
                let (p, z) = (l.transform.point(origin), l.transform.direction(axis));
                let up = dot(sub(guide.center, p), z);
                if dot(z, guide.axis).abs() < 0.9999 || !(0.0..=long).contains(&up) || self.body_of(&l.path) != base {
                    continue;
                }
                let center = add(p, scale(z, up));
                bars.push((length(sub(center, guide.center)), Spot { leaf: n, center: l.transform.inverse().point(center), axis, radius: 0.0, turn: 0.0 }));
            }
            let Some((_, bar)) = bars.into_iter().min_by(|a, b| a.0.total_cmp(&b.0)) else { continue };
            let Some(end) = self.end(&Some(to.key().clone()), &below(j.child), to.line().1, &guide) else { continue };
            let spots = vec![bar, self.spot(g)];
            self.rope(spots, end, true, j.id, &j.name, &[m.id, j.id], None);
            return true;
        }
        false
    }

    /// Two belts on one wide pulley are beside each other, and so are all belts that share a pulley with them
    fn side_by_side(&mut self) {
        let mut on: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for (n, d) in self.out.all.iter().enumerate().filter(|(_, d)| d.kind == Kind::Belt) {
            d.spots.iter().for_each(|s| on.entry(s.leaf).or_default().push(n));
        }
        let wide = |leaf: usize| self.wheels.iter().any(|w| w.leaf == leaf && matches!(w.wears, Wears::Teeth { width, .. } if width >= 2.0 * HALF));
        let mut side: HashMap<usize, f64> = HashMap::new();
        for start in on.values().filter(|b| b.len() > 1).map(|b| b[0]).collect::<Vec<_>>() {
            if side.contains_key(&start) {
                continue;
            }
            let (mut group, mut n) = (vec![(start, 1.0)], 0);
            while let Some(&(belt, s)) = group.get(n) {
                n += 1;
                for leaf in self.out.all[belt].spots.iter().map(|s| s.leaf) {
                    for next in &on[&leaf] {
                        if group.iter().all(|g| g.0 != *next) {
                            group.push((*next, -s));
                        }
                    }
                }
            }
            let leaves: Vec<usize> = group.iter().flat_map(|(b, _)| self.out.all[*b].spots.iter().map(|s| s.leaf)).collect();
            let of = |b: usize| group.iter().find(|g| g.0 == b).map_or(0.0, |g| g.1);
            let fits = leaves.iter().all(|l| wide(*l) && (on[l].len() < 2 || on[l].len() == 2 && of(on[l][0]) != of(on[l][1])));
            for (b, s) in &group {
                side.insert(*b, *s);
                let d = &mut self.out.all[*b];
                if !fits {
                    d.crowded = d.spots.iter().any(|s| on[&s.leaf].len() > 1);
                    continue;
                }
                d.width = HALF;
                for spot in &mut d.spots {
                    // The axes of two wheels can be opposite, so the side is one of the robot
                    let axis = self.scene.leaves[spot.leaf].transform.direction(spot.axis);
                    let sign = axis.iter().find(|v| v.abs() > 0.5).map_or(1.0, |v| v.signum());
                    spot.center = add(spot.center, scale(spot.axis, sign * s * HALF / 2.0));
                }
            }
        }
        // Two chains on one row of teeth
        let busy: Vec<usize> = self.used.iter().filter(|(_, n)| **n > 1).map(|((w, _), _)| self.wheels[*w].leaf).collect();
        for d in self.out.all.iter_mut().filter(|d| d.kind == Kind::Chain) {
            d.crowded = d.spots.iter().any(|s| busy.contains(&s.leaf));
        }
    }
}

/// Mass, and the nearest belt that a shop has
fn finish(d: &mut Drive, library: &Library) {
    let teeth = match (d.kind, &*d.profile) {
        (Kind::Rope, _) => return,
        (Kind::Chain, "#25") => Teeth::Chain(6.35),
        (Kind::Chain, _) => Teeth::Chain(9.525),
        (_, "HTD 5 mm") => Teeth::Belt(BeltProfile::Htd5m),
        (_, "HTD 3 mm") => Teeth::Belt(BeltProfile::Htd3m),
        (_, "GT2 3 mm") => Teeth::Belt(BeltProfile::Gt2_3m),
        _ => Teeth::Belt(BeltProfile::Gt2_2m),
    };
    let radii = [d.teeth[0], d.teeth[1]].map(|z| teeth.radius(z));
    if d.kind == Kind::Belt {
        let family = if d.profile.starts_with("HTD") { "HTD" } else { "GT2" };
        let belts = library.all().filter(|c| c.name.contains(family) && c.number("pitchMm") == Some(teeth.pitch())).filter_map(|c| Some((c, c.number("widthMm")?, c.specs.get("toothCounts")?.as_array()?)));
        // The widest belt that the pulleys take
        let belts: Vec<_> = belts.filter(|b| b.1 <= d.width + 1e-6).collect();
        let widest = belts.iter().map(|b| b.1).fold(0.0, f64::max);
        if widest > 0.0 {
            d.width = widest;
        }
        let exact = d.exact.unwrap_or_default();
        let near = belts.iter().filter(|b| b.1 == widest).flat_map(|(c, _, counts)| counts.iter().filter_map(|n| Some((*c, n.as_u64()? as u32)))).min_by(|a, b| (a.1 as f64 - exact).abs().total_cmp(&(b.1 as f64 - exact).abs()));
        d.stock = near.and_then(|(c, count)| Some(Stock {
            name: c.name.clone(), manufacturer: c.manufacturer.clone(), url: c.cad_url.clone().unwrap_or_default(), count,
            distance: band_distance(count as f64 * teeth.pitch(), radii).filter(|c| *c > radii[0] + radii[1])?,
        }));
    }
    d.mass_kg = Some(teeth.mass(d.width) * d.length / 1000.0);
}

/// All belts, chains and ropes of the robot. The scene has the places of the parts; without bodies the places of the teeth are not
/// known exactly.
pub fn find(document: &Document, library: &Library, scene: &Scene, bodies: &[Option<Arc<Body>>], values: &HashMap<Id, f64>) -> Drives {
    if !document.assemblies.iter().any(|a| a.joints.iter().any(|j| j.follows.is_some())) {
        return Drives::default();
    }
    let wheels: Vec<Wheel> = scene.leaves.iter().enumerate().filter_map(|(n, l)| match &scene.shapes[l.shape].origin {
        Origin::Part(id) => of_part(n, document.part(*id)?),
        Origin::Component(key) => of_component(n, key, library, bodies.get(l.shape).and_then(|b| b.as_deref())),
        Origin::Missing(_) => None,
    }).collect();
    let (joints, _) = Joints::of(document, values, Some(10_000.0));
    let mut s = Search { document, library, scene, bodies, joints, wheels, of: HashMap::new(), links: RefCell::default(), used: HashMap::new(), out: Drives::default() };
    for n in 0..s.wheels.len() {
        let path = scene.leaves[s.wheels[n].leaf].path.clone();
        let key = s.body_of(&path);
        s.of.entry(key).or_default().push(n);
    }
    s.all();
    s.out
}

/// Data of a part that a rope goes around, see [`ROPE`]
pub fn wheel(kind: &str, radius: f64, rope: f64, center: Vec3) -> Value {
    json!({ "kind": kind, "radius": radius, "rope": rope, "center": center })
}
