//! Steps of the parts of "FRC Tasarım". Each part keeps the coordinates that it has there, so the places of the project fit.

use frc_model::math::{Vec3, scale};
use frc_model::sketch::{Curve, CurveKind, Point, Sketch};
use frc_model::{Bore, EdgeSet, Feature, FeatureKind, Frame, Mode};
use frc_engine::drives::wheel;
use frc_model::BeltProfile;
use serde::Deserialize;
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::f64::consts::{PI, TAU};

type P2 = [f64; 2];

const PITCH: f64 = 12.7;
const EDGE: f64 = 6.35;
/// The corners of a hexagonal shaft are round: 13.75 mm on a shaft of 12.7 mm
const HEX_CORNER: f64 = 13.75 / 12.7;
const X: Vec3 = [1.0, 0.0, 0.0];
const Y: Vec3 = [0.0, 1.0, 0.0];
const Z: Vec3 = [0.0, 0.0, 1.0];

/// End of a hole. The normal goes out of the material.
#[derive(Clone, Copy, Debug)]
pub struct Spot {
    pub center: Vec3,
    pub normal: Vec3,
    pub thickness: f64,
    pub tapped: bool,
}

/// What this application cannot show like the old one
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Less {
    Maxtube,
    Windows,
    Lettering,
    Maker,
}

#[derive(Default)]
pub struct Made {
    pub steps: Vec<Feature>,
    pub color: Option<&'static str>,
    /// The old application does not calculate a mass for it
    pub no_mass: bool,
    pub less: Vec<Less>,
    /// Bumpers, game pieces and the field are not the robot
    pub aside: Option<&'static str>,
    /// Spool, guide pulley or end of a rope
    pub rope: Option<Value>,
    spots: HashMap<String, Spot>,
    shaft: Option<f64>,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Kind {
    #[serde(rename_all = "camelCase")]
    Profile {
        width: f64,
        height: f64,
        wall: f64,
        length: f64,
        #[serde(default)]
        section: String,
        #[serde(default = "five")]
        hole_diameter: f64,
        #[serde(default = "pitch")]
        hole_pitch: f64,
        #[serde(default = "edge")]
        hole_edge: f64,
        #[serde(default = "all")]
        hole_faces: String,
    },
    #[serde(rename_all = "camelCase")]
    Plate {
        width: f64,
        depth: f64,
        thickness: f64,
        #[serde(default)]
        bore: f64,
        #[serde(default)]
        bolt_circle: f64,
        #[serde(default = "every_45")]
        bolt_step: f64,
        #[serde(default = "five")]
        hole_diameter: f64,
    },
    Custom(Custom),
    #[serde(rename_all = "camelCase")]
    Bracket { size: f64, height: f64, thickness: f64, #[serde(default = "five")] hole_diameter: f64 },
    #[serde(rename_all = "camelCase")]
    Gusset { size: f64, arm_width: f64, thickness: f64, #[serde(default = "five")] hole_diameter: f64 },
    Shaft { shape: String, across: f64, #[serde(default)] bore: f64, length: f64, #[serde(default)] tapped: bool },
    Model { maker: String, values: Map<String, Value>, centroid: Vec3 },
    Library { item: String },
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Custom {
    #[serde(default)]
    rough: bool,
    width: f64,
    depth: f64,
    thickness: f64,
    #[serde(default)]
    corner_radius: f64,
    #[serde(default)]
    holes: Vec<Group>,
    #[serde(default)]
    pockets: Vec<Pocket>,
    lighten: Option<Value>,
    notch: Option<Notch>,
    #[serde(default)]
    cuts: Vec<Cut>,
    points: Option<Vec<P2>>,
}

#[derive(Deserialize)]
#[serde(tag = "type")]
enum Group {
    #[serde(rename = "izgara")]
    Grid { x: f64, y: f64, nx: usize, ny: usize, dx: f64, dy: f64, d: f64 },
    #[serde(rename = "cember")]
    Circle { x: f64, y: f64, circle: f64, n: usize, angle: f64, d: f64 },
    #[serde(rename = "oval")]
    Slot { x: f64, y: f64, length: f64, angle: f64, d: f64 },
}

#[derive(Deserialize)]
struct Pocket { x: f64, y: f64, w: f64, h: f64, r: f64 }
#[derive(Deserialize)]
struct Notch { w: f64, h: f64 }
#[derive(Deserialize)]
struct Cut { corner: usize, x: f64, y: f64 }

fn five() -> f64 { 5.0 }
fn pitch() -> f64 { PITCH }
fn edge() -> f64 { EDGE }
fn all() -> String { "hepsi".into() }
fn every_45() -> f64 { 45.0 }

/// Holes from one end to the other end
fn along(length: f64, pitch: f64, edge: f64) -> Vec<f64> {
    if pitch < 0.1 {
        return vec![];
    }
    (0..2000).map(|i| edge + i as f64 * pitch).take_while(|v| *v <= length - edge + 1e-9).collect()
}

/// Rows of holes across a face
fn across(width: f64) -> Vec<f64> {
    along(width, PITCH, PITCH)
}

fn on(origin: Vec3, z: Vec3, x: Vec3) -> Frame {
    Frame { origin, z, x }
}

fn up(x: f64, y: f64, z: f64) -> Frame {
    on([x, y, z], Z, X)
}

/// The corners are on the Y axis
fn hexagon(across_flats: f64) -> Vec<P2> {
    let r = across_flats / 3f64.sqrt();
    (0..6).map(|i| ((i as f64 + 0.5) * PI / 3.0).sin_cos()).map(|(s, c)| [r * c, r * s]).collect()
}

fn rectangle(x: f64, y: f64, w: f64, h: f64) -> Vec<P2> {
    vec![[x, y], [x + w, y], [x + w, y + h], [x, y + h]]
}

/// Closed outline, counter-clockwise, with round corners. A short side makes the radius of its corners smaller.
fn rounded(corners: &[P2], radius: f64) -> Sketch {
    let n = corners.len();
    let minus = |a: P2, b: P2| [a[0] - b[0], a[1] - b[1]];
    // (from, to, centre) of the arc, and whether the corner goes into the outline
    let ends: Vec<(P2, P2, Option<(P2, bool)>)> = (0..n)
        .map(|i| {
            let at = corners[i];
            let (a, b) = (minus(at, corners[(i + n - 1) % n]), minus(corners[(i + 1) % n], at));
            let (la, lb) = (a[0].hypot(a[1]), b[0].hypot(b[1]));
            let (u, v) = ([a[0] / la, a[1] / la], [b[0] / lb, b[1] / lb]);
            let turn = (u[0] * v[1] - u[1] * v[0]).atan2(u[0] * v[0] + u[1] * v[1]);
            let tan = (turn.abs() / 2.0).tan();
            let back = (radius * tan).min(la / 2.0).min(lb / 2.0);
            if tan < 1e-6 || back / tan < 0.01 {
                return (at, at, None);
            }
            let r = back / tan * turn.signum();
            let from = [at[0] - u[0] * back, at[1] - u[1] * back];
            (from, [at[0] + v[0] * back, at[1] + v[1] * back], Some(([from[0] - u[1] * r, from[1] + u[0] * r], turn < 0.0)))
        })
        .collect();
    let mut s = Sketch::default();
    let mut ids = 1..;
    let mut id = || ids.next().expect("the range has no end");
    let mut put = |s: &mut Sketch, p: P2| {
        let last = s.points.iter().find(|q| (q.x - p[0]).hypot(q.y - p[1]) < 1e-4).map(|q| q.id);
        last.unwrap_or_else(|| {
            let id = id();
            s.points.push(Point { id, x: p[0], y: p[1] });
            id
        })
    };
    let mut curves = vec![];
    for (i, (from, to, arc)) in ends.iter().enumerate() {
        let (a, b, next) = (put(&mut s, *from), put(&mut s, *to), put(&mut s, ends[(i + 1) % n].0));
        if let Some((center, inside)) = arc {
            let center = put(&mut s, *center);
            curves.push(if *inside { CurveKind::Arc { center, a: b, b: a } } else { CurveKind::Arc { center, a, b } });
        }
        if b != next {
            curves.push(CurveKind::Line { a: b, b: next });
        }
    }
    let first = s.points.len() as u32 + 1;
    s.curves = curves.into_iter().zip(first..).map(|(kind, id)| Curve { id, kind, construction: false }).collect();
    s
}

impl Made {
    fn put(&mut self, name: &str, kind: FeatureKind) {
        self.steps.push(Feature::new(name, kind));
    }

    /// Between two corners
    fn block(&mut self, name: &str, low: Vec3, high: Vec3, mode: Mode) {
        let frame = Frame { origin: low, ..Frame::default() };
        self.put(name, FeatureKind::Box { frame, size: [0, 1, 2].map(|i| high[i] - low[i]), mode });
    }

    fn bar(&mut self, name: &str, frame: Frame, diameter: f64, length: f64, mode: Mode) {
        self.put(name, FeatureKind::Cylinder { frame, diameter, length, bore: Bore::None, mode });
    }

    fn extrude(&mut self, name: &str, frame: Frame, sketch: Sketch, depth: f64, mode: Mode) {
        self.put(name, FeatureKind::Extrude { frame, sketch, depth, symmetric: false, mode });
    }

    /// Plate with round corners and its low corner at x, y
    fn slab(&mut self, name: &str, [x, y, z]: Vec3, [w, h, t]: Vec3, radius: f64, mode: Mode) {
        let r = radius.min(w / 2.0).min(h / 2.0);
        self.extrude(name, up(0.0, 0.0, z), rounded(&rectangle(x, y, w, h), r), t, mode);
    }

    /// Triangles or other outlines in X and Z, from `y` over the width `w`
    fn side(&mut self, name: &str, points: &[P2], y: f64, w: f64) {
        self.extrude(name, on([0.0, y + w, 0.0], [0.0, -1.0, 0.0], X), Sketch::polygon(points), w, Mode::Add);
    }

    fn holes(&mut self, name: &str, frame: Frame, points: &[P2], diameter: f64) {
        for points in points.chunks(2000) {
            self.put(name, FeatureKind::Hole { frame, points: points.to_vec(), diameter, depth: None, counterbore: None });
        }
    }

    /// Hexagonal or round hole along Z
    fn bore(&mut self, b: &Mount, [x, y]: P2, height: f64) {
        if b.hex {
            self.extrude("Bore", up(x, y, 0.0), Sketch::polygon(&hexagon(b.size)), height, Mode::Cut);
        } else {
            self.holes("Bore", up(x, y, height), &[[0.0, 0.0]], b.size);
        }
    }

    fn spot(&mut self, key: String, center: Vec3, normal: Vec3, thickness: f64) {
        self.spots.insert(key, Spot { center, normal, thickness, tapped: false });
    }

    /// Both ends of a hole along Z
    fn pair(&mut self, key: &str, [x, y]: P2, low: f64, high: f64) {
        self.spot(format!("+Z:{key}"), [x, y, high], Z, high - low);
        self.spot(format!("-Z:{key}"), [x, y, low], scale(Z, -1.0), high - low);
    }

    #[cfg(test)]
    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.spots.keys().map(String::as_str)
    }

    /// Place of a hole from its name in the file
    pub fn find(&self, key: &str) -> Option<Spot> {
        if let Some(s) = self.spots.get(key) {
            return Some(*s);
        }
        // A seat on a shaft has its distance from the end in hundredths of a millimetre
        let length = self.shaft?;
        let mut parts = key.strip_prefix("e0:")?.split(':');
        let (at, sign): (f64, f64) = (parts.next()?.parse().ok()?, parts.next()?.parse().ok()?);
        (-0.02..=length + 0.02).contains(&(at / 100.0)).then_some(Spot { center: [0.0, 0.0, at / 100.0], normal: [0.0, 0.0, sign], thickness: 0.0, tapped: false })
    }
}

/// `None` for a part of the library
pub fn made(kind: &Kind) -> Option<Made> {
    let mut m = Made::default();
    match kind {
        Kind::Library { .. } => return None,
        Kind::Profile { width: w, height: h, wall, length, section, hole_diameter, hole_pitch, hole_edge, hole_faces } => {
            m.put("Tube", FeatureKind::Tube { frame: up(w / 2.0, h / 2.0, 0.0), width: *w, height: *h, wall: *wall, length: *length });
            if section == "maxtube" {
                m.less.push(Less::Maxtube);
            }
            let rows = along(*length, *hole_pitch, *hole_edge);
            let of = |face: &str, size: f64| if hole_faces == "hepsi" || hole_faces == face { across(size) } else { vec![] };
            for (face, far, normal, x, rows_across) in [("Y", *h, Y, Z, of("y", *w)), ("X", *w, X, Y, of("x", *h))] {
                if rows.is_empty() || rows_across.is_empty() {
                    continue;
                }
                let mut points = vec![];
                for (k, z) in rows.iter().enumerate() {
                    for (j, a) in rows_across.iter().enumerate() {
                        points.push(if face == "Y" { [*z, *a] } else { [*a, *z] });
                        let at = |out: f64| if face == "Y" { [*a, out, *z] } else { [out, *a, *z] };
                        m.spot(format!("+{face}:{j}:{k}"), at(far), normal, *wall);
                        m.spot(format!("-{face}:{j}:{k}"), at(0.0), scale(normal, -1.0), *wall);
                    }
                }
                m.holes(if face == "Y" { "Holes in the width" } else { "Holes in the height" }, on(scale(normal, far), normal, x), &points, *hole_diameter);
            }
        }
        Kind::Plate { width: w, depth, thickness: t, bore, bolt_circle, bolt_step, hole_diameter: d } => {
            m.extrude("Plate", Frame::default(), Sketch::rectangle([0.0, 0.0], *w, *depth), *t, Mode::Add);
            let (middle, top) = ([w / 2.0, depth / 2.0], up(0.0, 0.0, *t));
            // Name, place and diameter of the holes that are not in the grid
            let mut own: Vec<(String, P2, f64)> = vec![];
            if *bore > 0.0 {
                m.holes("Bore", top, &[middle], *bore);
                own.push(("orta".into(), middle, *bore));
            }
            if *bolt_circle > 0.0 && *bolt_step >= 1.0 {
                let list = circle(middle, *bolt_circle, (360.0 / bolt_step).round() as usize, 0.0);
                m.holes("Bolt circle", top, &list, *d);
                own.extend(list.iter().enumerate().map(|(i, p)| (format!("m{i}"), *p, *d)));
            }
            let from_middle = |l: f64| {
                let n = ((l / 2.0 - EDGE + 1e-9) / PITCH).floor() as i32;
                (-n..=n).map(|i| l / 2.0 + i as f64 * PITCH).collect::<Vec<_>>()
            };
            let (xs, ys) = if own.is_empty() { (along(*w, PITCH, EDGE), across(*depth)) } else { (from_middle(*w), from_middle(*depth)) };
            let mut grid = vec![];
            for (k, x) in xs.iter().enumerate() {
                for (j, y) in ys.iter().enumerate() {
                    if own.iter().all(|(_, o, od)| (o[0] - x).hypot(o[1] - y) >= (od + d) / 2.0 + 3.0) {
                        grid.push([*x, *y]);
                        m.pair(&format!("{k}:{j}"), [*x, *y], 0.0, *t);
                    }
                }
            }
            m.holes("Holes", top, &grid, *d);
            for (key, at, _) in own {
                m.pair(&key, at, 0.0, *t);
            }
        }
        Kind::Custom(c) => custom(&mut m, c),
        Kind::Bracket { size, height, thickness: t, hole_diameter: d } => {
            m.block("First leg", [0.0; 3], [*size, *t, *height], Mode::Add);
            m.block("Second leg", [0.0; 3], [*t, *size, *height], Mode::Add);
            let (mut first, mut second) = (vec![], vec![]);
            for (k, a) in along(*size, PITCH, EDGE).into_iter().filter(|a| a - d / 2.0 > t + 1.0).enumerate() {
                for (j, c) in across(*height).into_iter().enumerate() {
                    first.push([c, a]);
                    second.push([a, c]);
                    for (sign, near) in [("-", 0.0), ("+", *t)] {
                        let out = if near == 0.0 { -1.0 } else { 1.0 };
                        m.spot(format!("{sign}Y:{k}:{j}"), [a, near, c], [0.0, out, 0.0], *t);
                        m.spot(format!("{sign}X:{k}:{j}"), [near, a, c], [out, 0.0, 0.0], *t);
                    }
                }
            }
            m.holes("Holes in the first leg", on([0.0, *t, 0.0], Y, Z), &first, *d);
            m.holes("Holes in the second leg", on([*t, 0.0, 0.0], X, Y), &second, *d);
        }
        Kind::Gusset { size: s, arm_width: w, thickness: t, hole_diameter: d } => {
            m.extrude("Plate", Frame::default(), Sketch::polygon(&[[0.0, 0.0], [*s, 0.0], [*s, *w], [*w, *w], [*w, *s], [0.0, *s]]), *t, Mode::Add);
            let mut points = vec![];
            for c in across(*w) {
                points.extend(along(*s, PITCH, EDGE).into_iter().map(|a| [a, c]));
                points.extend(along(s - w, PITCH, EDGE).into_iter().map(|a| [c, w + a]));
            }
            for (i, p) in points.iter().enumerate() {
                m.pair(&i.to_string(), *p, 0.0, *t);
            }
            m.holes("Holes", up(0.0, 0.0, *t), &points, *d);
        }
        Kind::Shaft { shape, across, bore, length, tapped } => {
            let bore = if *bore > 0.0 { Bore::Round { diameter: *bore } } else { Bore::None };
            if shape == "altigen" {
                m.put("Shaft", FeatureKind::HexShaft { frame: on([0.0; 3], Z, Y), across_flats: *across, length: *length, bore });
                m.bar("Round corners", Frame::default(), across * HEX_CORNER, *length, Mode::Intersect);
            } else {
                m.put("Shaft", FeatureKind::Cylinder { frame: Frame::default(), diameter: *across, length: *length, bore, mode: Mode::Add });
            }
            m.shaft = Some(*length);
            if *tapped {
                for (key, z, out) in [("uc+", *length, 1.0), ("uc-", 0.0, -1.0)] {
                    let normal = [0.0, 0.0, out];
                    let frame = on([0.0, 0.0, z], normal, X);
                    m.put("Thread #10-32", FeatureKind::Hole { frame, points: vec![[0.0, 0.0]], diameter: 4.04, depth: Some(12.7), counterbore: None });
                    m.spots.insert(key.into(), Spot { center: frame.origin, normal, thickness: 12.7, tapped: true });
                }
            }
        }
        Kind::Model { maker, values, centroid } => model(&mut m, maker, &Values(values), *centroid),
    }
    Some(m)
}

fn circle([x, y]: P2, diameter: f64, n: usize, start: f64) -> Vec<P2> {
    (0..n).map(|i| (start.to_radians() + i as f64 * TAU / n as f64).sin_cos()).map(|(s, c)| [x + diameter / 2.0 * c, y + diameter / 2.0 * s]).collect()
}

fn custom(m: &mut Made, p: &Custom) {
    let (w, h, t) = (p.width, p.depth, p.thickness);
    m.no_mass = p.rough;
    if p.points.is_none() && p.notch.is_none() && p.cuts.is_empty() && 2.0 * p.corner_radius < w.min(h) - 0.1 {
        // The usual plate stays easy to change
        m.extrude("Plate", Frame::default(), Sketch::rectangle([0.0, 0.0], w, h), t, Mode::Add);
        if p.corner_radius >= 0.01 {
            m.put("Round corners", FeatureKind::Fillet { edges: EdgeSet::Parallel { direction: Z }, radius: p.corner_radius });
        }
    } else {
        let corners = p.points.clone().unwrap_or_else(|| {
            let cut = |i: usize| p.cuts.iter().find(|c| c.corner == i).map_or([0.0; 2], |c| [c.x, c.y]);
            let [a, b, c, d] = [0, 1, 2, 3].map(cut);
            let mut all = vec![[0.0, a[1]], [a[0], 0.0], [w - b[0], 0.0], [w, b[1]]];
            match &p.notch {
                Some(n) => all.extend([[w, h - n.h], [w - n.w, h - n.h], [w - n.w, h]]),
                None => all.extend([[w, h - c[1]], [w - c[0], h]]),
            }
            all.extend([[d[0], h], [0.0, h - d[1]]]);
            all
        });
        let n = corners.len();
        let next = |i: usize| corners[(i + 1) % n];
        let corners: Vec<P2> = (0..n).filter(|i| (corners[*i][0] - next(*i)[0]).hypot(corners[*i][1] - next(*i)[1]) > 1e-6).map(|i| corners[i]).collect();
        m.extrude("Plate", Frame::default(), rounded(&corners, p.corner_radius), t, Mode::Add);
    }
    let top = up(0.0, 0.0, t);
    for (g, group) in p.holes.iter().enumerate() {
        let (points, d) = match *group {
            Group::Grid { x, y, nx, ny, dx, dy, d } => ((0..nx * ny).map(|i| [x + (i % nx) as f64 * dx, y + (i / nx) as f64 * dy]).collect(), d),
            Group::Circle { x, y, circle: size, n, angle, d } => (circle([x, y], size, n, angle), d),
            Group::Slot { x, y, length, angle, d } => {
                let (s, c) = angle.to_radians().sin_cos();
                let half = ((length - d) / 2.0).max(0.0);
                let ends = [[x - half * c, y - half * s], [x + half * c, y + half * s]];
                m.pair(&format!("o{g}:0"), [x, y], 0.0, t);
                m.pair(&format!("o{g}:1"), ends[0], 0.0, t);
                m.pair(&format!("o{g}:2"), ends[1], 0.0, t);
                if half < 0.01 {
                    m.holes("Hole", top, &[[x, y]], d);
                } else {
                    let frame = on([x, y, 0.0], Z, [c, s, 0.0]);
                    m.extrude("Slot", frame, rounded(&rectangle(-half - d / 2.0, -d / 2.0, 2.0 * half + d, d), d / 2.0), t, Mode::Cut);
                }
                continue;
            }
        };
        for (i, at) in points.iter().enumerate() {
            m.pair(&format!("g{g}:{i}"), *at, 0.0, t);
        }
        m.holes(if points.len() == 1 { "Hole" } else { "Holes" }, top, &points, d);
    }
    for c in &p.pockets {
        m.slab("Pocket", [c.x, c.y, 0.0], [c.w, c.h, t], c.r, Mode::Cut);
    }
    if p.lighten.is_some() {
        m.less.push(Less::Windows);
    }
}

struct Values<'a>(&'a Map<String, Value>);

impl Values<'_> {
    /// A value that older files do not have is off
    fn get(&self, key: &str) -> f64 {
        self.0.get(key).and_then(|v| v.as_f64().or_else(|| v.as_str()?.parse().ok())).unwrap_or(0.0)
    }
}

/// Hole for a shaft in a wheel
struct Mount {
    hex: bool,
    size: f64,
}

impl Mount {
    fn of(v: &Values) -> Mount {
        match v.get("gobek") as i64 {
            i @ 0..=2 => Mount { hex: true, size: [12.7, 9.525, 5.0][i as usize] + v.get("pay") },
            _ => Mount { hex: false, size: v.get("delik") + v.get("pay") },
        }
    }
}

const ADD: Mode = Mode::Add;
const CUT: Mode = Mode::Cut;

/// Shapes that the old application makes from a name and some values
fn model(m: &mut Made, maker: &str, v: &Values, centroid: Vec3) {
    let get = |key: &str| v.get(key);
    let (en, boy, et, delik) = (get("en"), get("boy"), get("et"), get("delik"));
    match maker {
        "ara" => {
            let (d, flange) = (get("dis"), get("flans"));
            let hex = get("sekil") == 1.0;
            let c = flange.max(if hex { 2.0 * d / 3f64.sqrt() } else { d }) / 2.0;
            let frame = up(c, c, 0.0);
            if hex {
                m.put("Spacer", FeatureKind::HexShaft { frame: Frame { x: Y, ..frame }, across_flats: d, length: boy, bore: Bore::None });
            } else {
                m.bar("Spacer", frame, d, boy, ADD);
            }
            if flange > 0.0 {
                m.bar("Flange", frame, flange, get("flans_et"), ADD);
            }
            m.holes("Hole", up(0.0, 0.0, boy), &[[c, c]], delik);
            m.pair("orta", [c, c], 0.0, boy);
            m.rope = Some(wheel("end", 0.0, 0.0, [c, c, boy / 2.0]));
        }
        "makara" => {
            let (r, high, bore) = (get("cap") / 2.0 + get("kenar"), en + 4.0, Mount::of(v));
            m.bar("Drum", up(r, r, 0.0), get("cap"), high, ADD);
            for z in [0.0, high - 2.0] {
                m.bar("Rim", up(r, r, z), 2.0 * r, 2.0, ADD);
            }
            m.bore(&bore, [r, r], high);
            m.pair("vida", [r, r], 0.0, high);
            m.pair("mil", [r, r], 0.0, high);
            m.rope = Some(wheel("spool", (get("cap") + get("ip")) / 2.0, get("ip"), [r, r, high / 2.0]));
        }
        "disli" | "kasnak" => {
            // The middle of the wheel is also its centre of mass
            let (c, n) = ([centroid[0], centroid[1]], get("dis"));
            let at = |z: f64| up(c[0], c[1], z);
            let body = if maker == "disli" {
                let kind = get("olcu") as usize;
                let module_mm = [25.4 / 20.0, 25.4 / 32.0, 0.8, 1.0, 1.5, 2.0][kind.min(5)];
                let pressure_angle = if kind == 0 { 14.5 } else { 20.0 };
                m.put("Gear", FeatureKind::Gear { frame: at(0.0), teeth: n as u32, module_mm, width: en, pressure_angle, backlash: 0.0, bore: Bore::None });
                en
            } else {
                let profile = [BeltProfile::Htd5m, BeltProfile::Gt2_3m, BeltProfile::Htd3m, BeltProfile::Gt2_2m][(get("profil") as usize).min(3)];
                let (flange, wide) = (get("flans"), en + 1.0);
                let (edge, tip) = (if flange > 0.0 { 1.5 } else { 0.0 }, profile.outside(n as u32));
                let high = wide + 2.0 * edge;
                m.put("Pulley", FeatureKind::Pulley { frame: at(edge), teeth: n as u32, profile, width: wide, clearance: get("bosluk"), bore: Bore::None });
                if flange > 0.0 {
                    for z in [0.0, high - edge] {
                        m.bar("Flange", at(z), 2.0 * (tip + flange), edge, ADD);
                    }
                }
                high
            };
            let hub = get("gobek_boy");
            if hub > 0.0 {
                m.bar("Hub", at(0.0), get("gobek_cap"), body + hub, ADD);
            }
            m.bore(&Mount::of(v), c, body + hub);
            m.pair("mil", c, 0.0, body + hub);
            if get("cember") == 1.0 {
                let bolts = circle(c, 47.625, 6, 30.0);
                m.holes("Bolt circle", up(0.0, 0.0, body), &bolts, 5.1);
                for (i, p) in bolts.iter().enumerate() {
                    m.pair(&format!("c{i}"), *p, 0.0, body);
                }
            }
        }
        "asansor" => {
            let (bearing, axle) = (get("rulman"), get("mil"));
            let rim = axle / 2.0 + 5.0;
            let rows = get("sira");
            let x = get("profil") + get("bosluk") - bearing / 2.0;
            let y = rows * PITCH + bearing / 2.0 + 1.0;
            let rollers = [[x, y], [x, y + bearing + get("aralik")]];
            let columns = (get("profil") / 25.4).round().max(1.0) as usize;
            let mounts: Vec<P2> = (0..rows as usize).flat_map(|i| (0..columns).map(move |k| [PITCH + k as f64 * 25.4, EDGE + i as f64 * PITCH])).collect();
            m.slab("Plate", [0.0; 3], [x + rim, rollers[1][1] + rim, et], 3.0, ADD);
            for (key, name, points, d) in [("v", "Holes", &mounts[..], delik), ("r", "Holes for the bearings", &rollers[..], axle)] {
                m.holes(name, up(0.0, 0.0, et), points, d);
                for (i, p) in points.iter().enumerate() {
                    m.pair(&format!("{key}{i}"), *p, 0.0, et);
                }
            }
        }
        "kosebent" => {
            let (a, b) = (get("a"), get("b"));
            m.block("Base leg", [0.0; 3], [a, en, et], ADD);
            m.block("Upright leg", [0.0; 3], [et, en, b], ADD);
            if get("destek") == 0.0 {
                for y in [0.0, en - et] {
                    m.side("Rib", &[[0.0, 0.0], [a, 0.0], [a, et], [et, b], [0.0, b]], y, et);
                }
            }
            let places = |l: f64| (0..get("n") as usize).map(|i| l - EDGE - i as f64 * PITCH).collect::<Vec<_>>();
            let (base, upright) = (places(a), places(b));
            m.holes("Holes in the base", up(0.0, 0.0, et), &base.iter().map(|x| [*x, en / 2.0]).collect::<Vec<_>>(), delik);
            m.holes("Holes in the upright leg", on([et, 0.0, 0.0], X, Y), &upright.iter().map(|z| [en / 2.0, *z]).collect::<Vec<_>>(), delik);
            for (i, x) in base.iter().enumerate() {
                m.pair(&format!("t{i}"), [*x, en / 2.0], 0.0, et);
            }
            for (i, z) in upright.iter().enumerate() {
                m.spot(format!("+X:d{i}"), [et, en / 2.0, *z], X, et);
                m.spot(format!("-X:d{i}"), [0.0, en / 2.0, *z], scale(X, -1.0), et);
            }
        }
        "tapa" => {
            let (cap, inside) = (get("baslik"), et + get("bosluk"));
            let o = if cap > 0.0 { inside } else { 0.0 };
            let (w, h, deep) = (en - 2.0 * inside, boy - 2.0 * inside, cap + get("derinlik"));
            m.slab("Plug", [o, o, 0.0], [w, h, deep], 0.5, ADD);
            if cap > 0.0 {
                m.slab("Cap", [0.0; 3], [en, boy, cap], 1.0, ADD);
            }
            if delik > 0.0 {
                let c = [o + w / 2.0, o + h / 2.0];
                m.holes("Hole", up(0.0, 0.0, deep), &[c], delik);
                m.pair("orta", c, 0.0, deep);
            }
        }
        "klips" => {
            let (d, z) = (get("cap"), et + get("cap") / 2.0);
            let lug = if delik > 0.0 { 2.0 * delik + 4.0 } else { 0.0 };
            let (step, n) = (d + et, get("adet") as usize);
            let centers: Vec<f64> = (0..n).map(|i| lug + d / 2.0 + et + i as f64 * step).collect();
            let gap = d * get("agiz") / 200.0;
            let top = z + ((d / 2.0 + et).powi(2) - gap * gap).max(0.0).sqrt();
            let along = |x: f64| on([x, 0.0, z], Y, X);
            m.block("Base", [0.0; 3], [lug + d + 2.0 * et + (n as f64 - 1.0) * step, en, et], ADD);
            for x in &centers {
                m.bar("Ring", along(*x), d + 2.0 * et, en, ADD);
            }
            for x in &centers {
                m.bar("Cable", along(*x), d, en, CUT);
                m.block("Mouth", [x - gap, 0.0, z], [x + gap, en, top + 1.0], CUT);
            }
            if delik > 0.0 {
                m.holes("Hole", up(0.0, 0.0, et), &[[lug / 2.0, en / 2.0]], delik);
                m.pair("vida", [lug / 2.0, en / 2.0], 0.0, et);
            }
        }
        "acili" => tilted(m, v),
        "kelepce" => {
            let (d, gap) = (get("cap"), get("pay") / 2.0);
            let lug = 2.0 * delik + 4.0;
            let w = d + 2.0 * et + 2.0 * lug;
            let along = on([w / 2.0, 0.0, -gap], Y, X);
            m.bar("Arch", along, d + 2.0 * et, en, ADD);
            m.block("Half", [0.0; 3], [w, en, d / 2.0 + et], Mode::Intersect);
            m.block("Base", [0.0; 3], [w, en, et], ADD);
            m.bar("Pipe", along, d, en, CUT);
            let points = [[lug / 2.0, en / 2.0], [w - lug / 2.0, en / 2.0]];
            m.holes("Holes", up(0.0, 0.0, et), &points, delik);
            for (i, p) in points.iter().enumerate() {
                m.pair(&format!("k{i}"), *p, 0.0, et);
            }
        }
        "topuz" => {
            // Hole, width across flats and height of the nut for M3, M4, M5, #10-32 and 1/4-20
            let [hole, flats, nut] = [[3.4, 5.5, 4.0], [4.5, 7.0, 5.0], [5.5, 8.0, 5.0], [5.1, 9.53, 5.9], [6.8, 11.11, 7.9]][(get("vida") as usize).min(4)];
            let (r, high, n) = (get("cap") / 2.0, get("yukseklik"), get("girinti").max(1.0));
            m.bar("Knob", up(r, r, 0.0), 2.0 * r, high, ADD);
            let grip = (r / 2.0).min(PI * r / n / 1.6);
            let at = (0.72 * r + grip).max(r + 0.35 * grip);
            m.holes("Grips", up(0.0, 0.0, high), &circle([r, r], 2.0 * at, n as usize, 180.0 / n), 2.0 * grip);
            m.extrude("Nut", up(r, r, 0.0), Sketch::polygon(&hexagon(flats + get("bosluk"))), nut, CUT);
            m.holes("Hole", up(0.0, 0.0, high), &[[r, r]], hole);
            m.pair("orta", [r, r], 0.0, high);
        }
        "kutu" => case(m, v),
        "tepsi" => {
            let (columns, rows, high, r) = (get("sutun"), get("sira"), get("yukseklik"), get("kose"));
            m.slab("Tray", [0.0; 3], [en, boy, high], r, ADD);
            let (w, h) = ((en - et * (columns + 1.0)) / columns, (boy - et * (rows + 1.0)) / rows);
            for i in 0..(columns * rows) as usize {
                let (k, j) = ((i % columns as usize) as f64, (i / columns as usize) as f64);
                m.slab("Cell", [et + k * (w + et), et + j * (h + et), et], [w, h, high - et], (r - et).max(0.0), CUT);
            }
        }
        "tampon" => {
            let (k, high) = (get("kalinlik"), get("yukseklik"));
            let [x, y] = [en, boy].map(|l| l + 2.0 * (get("pay") + k));
            m.slab("Bumper", [0.0; 3], [x, y, high], (0.6 * k).min(40.0), ADD);
            m.block("Frame", [k, k, 0.0], [x - k, y - k, high], CUT);
            m.no_mass = true;
            m.aside = Some("bumper");
            m.color = Some(if get("renk") == 1.0 { "#1f3f7a" } else { "#8f1f24" });
        }
        "oyun" => {
            let (d, high) = (get("cap"), get("yukseklik"));
            let round = |sketch| FeatureKind::Revolve { frame: on([d / 2.0; 3], [0.0, -1.0, 0.0], X), sketch, angle: 360.0, mode: ADD };
            match get("sekil") as i64 {
                1 => m.slab("Block", [0.0; 3], [en, boy, high], 0.04 * en.min(boy), ADD),
                2 => {
                    let t = get("halka");
                    let mut kind = round(Sketch::circle([(d - t) / 2.0, 0.0], t / 2.0));
                    if let FeatureKind::Revolve { frame, .. } = &mut kind {
                        frame.origin[2] = t / 2.0;
                    }
                    m.put("Ring", kind);
                }
                _ => {
                    let points = [(1, [0.0, 0.0]), (2, [0.0, -d / 2.0]), (3, [0.0, d / 2.0])].map(|(id, [x, y])| Point { id, x, y });
                    let curves = [(4, CurveKind::Arc { center: 1, a: 2, b: 3 }), (5, CurveKind::Line { a: 3, b: 2 })];
                    let curves = curves.map(|(id, kind)| Curve { id, kind, construction: false });
                    m.put("Ball", round(Sketch { points: points.into(), curves: curves.into(), constraints: vec![] }));
                }
            }
            m.aside = Some("outside");
            m.no_mass = true;
        }
        "saha" => {
            let (d, high) = (get("cap"), get("yukseklik"));
            match get("sekil") as i64 {
                1 => m.bar("Pipe", on([d / 2.0, 0.0, d / 2.0], Y, X), d, boy, ADD),
                2 => m.bar("Pipe", up(d / 2.0, d / 2.0, 0.0), d, high, ADD),
                3 => m.side("Ramp", &[[0.0, 0.0], [en, 0.0], [en, high]], 0.0, boy),
                _ => m.block("Block", [0.0; 3], [en, boy, high], ADD),
            }
            m.aside = Some("outside");
            m.no_mass = true;
        }
        "silindir" => {
            let (body, d, rod) = (get("govde"), get("dis"), get("cubuk"));
            let ear = 2.4 * delik;
            let rod_part = get("parca") == 1.0;
            let w = if rod_part { rod.max(ear) } else { d };
            let length = body - 6.0 + get("cikinti");
            let z = if rod_part { length } else { 0.0 };
            let [low, high] = [(w - ear) / 2.0, (w + ear) / 2.0];
            if rod_part {
                m.bar("Rod", up(w / 2.0, w / 2.0, 0.0), rod, length, ADD);
            } else {
                m.bar("Tube", up(w / 2.0, w / 2.0, ear), d, body, ADD);
                m.bar("Space", up(w / 2.0, w / 2.0, ear + 3.0), get("ic"), body - 6.0, CUT);
                m.bar("Hole for the rod", up(w / 2.0, w / 2.0, ear + body - 4.0), rod + 0.2, 4.0, CUT);
            }
            m.block("Eye", [low, low, z], [high, high, z + ear], ADD);
            m.holes("Hole", on([0.0, high, 0.0], Y, Z), &[[z + ear / 2.0, w / 2.0]], delik);
            m.spot("+Y:uc".into(), [w / 2.0, high, z + ear / 2.0], Y, ear);
            m.spot("-Y:uc".into(), [w / 2.0, low, z + ear / 2.0], scale(Y, -1.0), ear);
            m.no_mass = true;
        }
        "plaka" | "anahtarlik" => {
            let t = get("kalinlik");
            m.slab("Plate", [0.0; 3], [en, boy, t], get("kose"), ADD);
            if maker == "anahtarlik" {
                m.holes("Hole", up(0.0, 0.0, t), &[[get("halka") / 2.0 + 2.5, boy / 2.0]], get("halka"));
            } else if delik > 0.0 {
                let points = [[delik + 2.0, boy / 2.0], [en - delik - 2.0, boy / 2.0]];
                m.holes("Holes", up(0.0, 0.0, t), &points, delik);
                for (i, p) in points.iter().enumerate() {
                    m.pair(&format!("p{i}"), *p, 0.0, t);
                }
            }
            m.less.push(Less::Lettering);
        }
        _ => {
            // A block about the centre of mass shows where it was
            m.block("Unknown shape", [0.0; 3], centroid.map(|v| (2.0 * v).max(1.0)), ADD);
            m.no_mass = true;
            m.less.push(Less::Maker);
        }
    }
}

/// Holder with a face that leans back
fn tilted(m: &mut Made, v: &Values) {
    let get = |key: &str| v.get(key);
    let (w, deep, high, t, base) = (get("en"), get("derinlik"), get("yukseklik"), get("et"), get("taban_delik"));
    let (s, c) = get("aci").to_radians().sin_cos();
    // Outlines in Y and Z
    let side = |m: &mut Made, name: &str, points: &[P2], x: f64, w: f64| m.extrude(name, on([x, 0.0, 0.0], X, Y), Sketch::polygon(points), w, ADD);
    side(m, "Base", &[[0.0, 0.0], [deep, 0.0], [deep, t], [0.0, t]], 0.0, w);
    // The lower end of the face is cut flat on the floor
    side(m, "Face", &[[0.0, 0.0], [t / c, 0.0], [high * s + t * c, high * c - t * s], [high * s, high * c]], 0.0, w);
    if get("destek") == 0.0 {
        for x in [0.0, w - t] {
            side(m, "Rib", &[[0.0, 0.0], [deep, 0.0], [deep, t], [0.8 * high * s, 0.8 * high * c]], x, t);
        }
    }
    let y = deep - base - 3.0;
    let points = [[w / 2.0 - EDGE, y], [w / 2.0 + EDGE, y]];
    m.holes("Holes in the base", up(0.0, 0.0, t), &points, base);
    for (i, p) in points.iter().enumerate() {
        m.pair(&format!("t{i}"), *p, 0.0, t);
    }
    // From the front into the face. The frame has X along the width and Y up the face.
    let middle = (high + t * s / c + t / c) / 2.0;
    let row = |n: f64| if n > 0.0 { vec![-n / 2.0, n / 2.0] } else { vec![0.0] };
    let points = row(get("aralik_x")).into_iter().flat_map(|x| row(get("aralik_z")).into_iter().map(move |z| [w / 2.0 + x, middle + z])).collect();
    let frame = on([0.0; 3], [0.0, -c, s], X);
    m.put("Holes in the face", FeatureKind::Hole { frame, points, diameter: get("yuz_delik"), depth: Some(t + 1.0), counterbore: None });
}

/// Case for electronics, or its lid
fn case(m: &mut Made, v: &Values) {
    const POST: f64 = 7.0;
    let get = |key: &str| v.get(key);
    let (en, boy, t) = (get("en"), get("boy"), get("et"));
    let (w, d) = (en + 2.0 * t, boy + 2.0 * t);
    let e = t + POST / 2.0 - 0.5;
    let posts = [[e, e], [w - e, e], [w - e, d - e], [e, d - e]];
    if get("parca") == 1.0 {
        let o = t + 0.3;
        m.slab("Lip", [o, o, t], [en - 0.6, boy - 0.6, 2.0], 2.0, ADD);
        m.slab("Inside of the lip", [o + 1.6, o + 1.6, t], [en - 3.8, boy - 3.8, 2.0], 1.0, CUT);
        m.holes("Space for the posts", up(0.0, 0.0, t + 2.0), &posts, POST + 1.2);
        m.slab("Lid", [0.0; 3], [w, d, t], 3.0, ADD);
        m.holes("Holes", up(0.0, 0.0, t + 2.0), &posts, get("kapak_vida"));
        return;
    }
    let high = get("yukseklik") + t;
    m.slab("Case", [0.0; 3], [w, d, high], 3.0, ADD);
    m.slab("Inside", [t, t, t], [en, boy, high - t], 1.0, CUT);
    for [x, y] in posts {
        m.bar("Post", up(x, y, t - 0.5), POST, high - t + 0.5, ADD);
    }
    m.slab("Outside", [0.0; 3], [w, d, high], 3.0, Mode::Intersect);
    let deep = high - t.max(high - 12.0);
    m.put("Holes in the posts", FeatureKind::Hole { frame: up(0.0, 0.0, high), points: posts.into(), diameter: get("vida"), depth: Some(deep), counterbore: None });
    if get("kablo") > 0.0 {
        let frame = on([w / 2.0, 0.0, t + get("yukseklik") / 2.0], [0.0, -1.0, 0.0], X);
        m.put("Hole for cables", FeatureKind::Hole { frame, points: vec![[0.0, 0.0]], diameter: get("kablo"), depth: Some(t + 0.5), counterbore: None });
    }
    if get("taban") > 0.0 {
        let span = ((en - 2.0 * POST - 10.0) / PITCH).floor() * PITCH;
        let c = en / 2.0 + t;
        let points = if span >= PITCH { vec![[c - span / 2.0, boy / 2.0 + t], [c + span / 2.0, boy / 2.0 + t]] } else { vec![[c, boy / 2.0 + t]] };
        m.holes("Holes in the base", up(0.0, 0.0, t), &points, get("taban"));
        for (i, p) in points.iter().enumerate() {
            m.pair(&format!("m{i}"), *p, 0.0, t);
        }
    }
}
