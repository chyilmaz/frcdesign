//! Places where another part can be joined: round and hex holes and shafts, from the solid and from documented numbers.

use crate::library::{Component, STOCK_LENGTH, Shape};
use frc_geometry::protocol::{Body, Curve, Solid, Surface};
use frc_model::Transform;
use frc_model::math::{Frame, Vec3, add, cross, dot, length, perpendicular, scale, sub, unit};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::OnceLock;

/// Holes from here to [`SCREW`] can be a pattern for screws
pub const SMALL: f64 = 2.5;
pub const SCREW: f64 = 12.0;
/// More flat faces are the file of a complete product, and its hex sockets are not places for a shaft
const MANY: usize = 4000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Hole,
    Shaft,
}

/// One end of a hole or of a shaft
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Mount {
    pub kind: Kind,
    /// Not round: a hexagon or a spline
    pub hex: bool,
    pub spline: bool,
    /// Diameter, or the distance across the flats
    pub size: f64,
    /// Z goes out of the hole, or to the free end of the shaft; X goes to a flat side of a hexagon
    pub frame: Frame,
    /// To the other end
    pub depth: f64,
    /// The shaft starts at a wider face, for example the front of a motor
    pub shoulder: bool,
    /// It is in the solid, and not only in the documented numbers
    pub drawn: bool,
}

impl Mount {
    pub fn placed(&self, t: &Transform) -> Mount {
        Mount { frame: Frame { origin: t.point(self.frame.origin), z: t.direction(self.frame.z), x: t.direction(self.frame.x) }, ..*self }
    }

    /// Middle between both ends
    pub fn middle(&self) -> Vec3 {
        add(self.frame.origin, scale(self.frame.z, -self.depth / 2.0))
    }

    pub fn base(&self) -> Vec3 {
        add(self.frame.origin, scale(self.frame.z, -self.depth))
    }

    pub fn radius(&self) -> f64 {
        self.size / 2.0
    }

    /// Distance of a point from the axis, and its distance from the origin along it
    pub fn away(&self, p: Vec3) -> (f64, f64) {
        let v = sub(p, self.frame.origin);
        let along = dot(v, self.frame.z);
        (length(sub(v, scale(self.frame.z, along))), along)
    }

    pub fn same_axis(&self, o: &Mount, far: f64) -> bool {
        dot(self.frame.z, o.frame.z).abs() > 0.9998 && self.away(o.frame.origin).0 < far
    }

    /// Room of a shaft in a hole; `None` if the two do not go together
    pub fn clearance(&self, o: &Mount) -> Option<f64> {
        let (hole, shaft) = match (self.kind, o.kind) {
            (Kind::Hole, Kind::Shaft) => (self, o),
            (Kind::Shaft, Kind::Hole) => (o, self),
            _ => return None,
        };
        let c = hole.size - shaft.size;
        (hole.hex == shaft.hex && hole.spline == shaft.spline && (-0.06..=0.35).contains(&c)).then_some(c)
    }
}

fn both(kind: Kind, hex: bool, size: f64, middle: Vec3, z: Vec3, x: Vec3, depth: f64, drawn: bool) -> [Mount; 2] {
    [1.0, -1.0].map(|s| Mount { kind, hex, spline: false, size, frame: Frame { origin: add(middle, scale(z, s * depth / 2.0)), z: scale(z, s), x }, depth, shoulder: false, drawn })
}

/// Round holes and round shafts with a complete wall
fn round(solid: &Solid) -> Vec<Mount> {
    let mut out: Vec<Mount> = vec![];
    // Circles by their centre, because a file of a maker has thousands
    let cell = |p: Vec3, axis: Vec3| -> [i64; 3] {
        let v = sub(p, scale(axis, dot(p, axis)));
        v.map(|v| (v * 100.0).round() as i64)
    };
    let mut circles: HashMap<[i64; 3], Vec<(Vec3, Vec3, f64)>> = HashMap::new();
    for e in &solid.edges {
        if let Curve::Circle { center, axis, radius } = e.curve {
            circles.entry(cell(center, axis)).or_default().push((center, axis, radius));
        }
    }
    for f in &solid.faces {
        let Surface::Cylinder { center, axis, radius, hole, .. } = f.surface else { continue };
        let Some(axis) = unit(axis) else { continue };
        let at = cell(center, axis);
        let (mut low, mut high) = (f64::NEG_INFINITY, f64::INFINITY);
        for near in (-1..=1).flat_map(|x| (-1..=1).flat_map(move |y| (-1..=1).map(move |z| [x, y, z]))) {
            for (c, a, r) in circles.get(&[0, 1, 2].map(|i| at[i] + near[i])).into_iter().flatten() {
                let v = sub(*c, center);
                let along = dot(v, axis);
                if length(sub(v, scale(axis, along))) < 1e-3 && length(cross(*a, axis)) < 1e-6 && (r - radius).abs() < 1e-3 {
                    if along < 0.0 { low = low.max(along) } else { high = high.min(along) }
                }
            }
        }
        let wall = std::f64::consts::TAU * radius * (high - low);
        if !low.is_finite() || !high.is_finite() {
            continue;
        }
        // Some files have a hole as two halves, and both give the same ends
        let part = f.area / wall;
        // A bore with a key way has a gap in its wall
        if !(part < 1.02 && part > if hole { 0.8 } else { 0.98 } || (part - 0.5).abs() < 0.02) {
            continue;
        }
        let middle = add(center, scale(axis, (low + high) / 2.0));
        let kind = if hole { Kind::Hole } else { Kind::Shaft };
        if !out.iter().any(|m| m.kind == kind && (m.size - 2.0 * radius).abs() < 1e-3 && length(sub(m.middle(), middle)) < 1e-2) {
            out.extend(both(kind, false, 2.0 * radius, middle, axis, perpendicular(axis), high - low, true));
        }
    }
    out
}

/// Six flat faces around one axis
fn hexes(solid: &Solid) -> Vec<Mount> {
    let planes: Vec<(Vec3, Vec3)> = solid.faces.iter().filter_map(|f| if let Surface::Plane { center, normal, .. } = f.surface { Some((center, normal)) } else { None }).collect();
    let mut out: Vec<Mount> = vec![];
    if planes.len() < 6 || planes.len() > MANY {
        return out;
    }
    let mut used = vec![false; planes.len()];
    for i in 0..planes.len() {
        if used[i] {
            continue;
        }
        let (ci, ni) = planes[i];
        for j in i + 1..planes.len() {
            // Opposite sides, with the middle between them on the axis
            let (cj, nj) = planes[j];
            if used[j] || dot(ni, nj) > -1.0 + 1e-6 {
                continue;
            }
            let (across, middle) = (dot(sub(ci, cj), ni), scale(add(ci, cj), 0.5));
            if !(3.0..60.0).contains(&across.abs()) || length(sub(sub(ci, cj), scale(ni, across))) > 0.05 {
                continue;
            }
            let half = across / 2.0;
            // Another side at 60 degrees gives the axis
            let on = |k: usize, n: Vec3| dot(planes[k].1, n) > 1.0 - 1e-6 && (dot(sub(planes[k].0, middle), n) - half).abs() < 0.02;
            let Some(axis) = (0..planes.len()).filter(|k| !used[*k] && (dot(planes[*k].1, ni) - 0.5).abs() < 1e-6).find_map(|k| {
                let axis = unit(cross(ni, planes[k].1))?;
                on(k, planes[k].1).then_some(axis)
            }) else {
                continue;
            };
            let sides: Vec<usize> = (0..6).filter_map(|s| {
                let n = Transform::turn(axis, f64::from(s) * std::f64::consts::FRAC_PI_3).direction(ni);
                (0..planes.len()).find(|k| on(*k, n) && dot(sub(planes[*k].0, middle), axis).abs() < 0.5)
            }).collect();
            if sides.len() != 6 {
                continue;
            }
            // Corners, also when they are cut to a round
            let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
            for e in solid.edges.iter().filter(|e| matches!(e.curve, Curve::Line)) {
                let ends = [e.start, e.end].map(|p| {
                    let v = sub(p, middle);
                    let along = dot(v, axis);
                    (along, length(sub(v, scale(axis, along))))
                });
                let corner = half.abs() / (std::f64::consts::PI / 6.0).cos();
                if ends.iter().all(|e| (half.abs() - 0.01..corner + 0.02).contains(&e.1)) && (ends[0].1 - ends[1].1).abs() < 0.01 && (ends[0].0 - ends[1].0).abs() > 0.5 {
                    low = low.min(ends[0].0).min(ends[1].0);
                    high = high.max(ends[0].0).max(ends[1].0);
                }
            }
            if high - low < 1.0 {
                continue;
            }
            for s in sides {
                used[s] = true;
            }
            let kind = if half > 0.0 { Kind::Shaft } else { Kind::Hole };
            out.extend(both(kind, true, across.abs(), add(middle, scale(axis, (low + high) / 2.0)), axis, ni, high - low, true));
            break;
        }
    }
    out
}

/// Places of a solid. The closed end of a blind hole is left out.
pub fn of(body: &Body) -> Vec<Mount> {
    let mut all = round(&body.solid);
    all.extend(hexes(&body.solid));
    let tree = body.tree();
    let through = |m: &Mount, beside: f64, before: f64, behind: f64| {
        let p = add(m.frame.origin, scale(m.frame.x, beside));
        tree.blocks(add(p, scale(m.frame.z, before)), add(p, scale(m.frame.z, behind)))
    };
    all.retain(|m| m.kind == Kind::Shaft || !through(m, 0.137 * m.size, -0.2, 0.05));
    for m in all.iter_mut().filter(|m| m.kind == Kind::Shaft) {
        m.shoulder = through(m, 0.5 * m.size + 0.6 + if m.hex { 0.1 * m.size } else { 0.0 }, 0.05 - m.depth, -0.2 - m.depth);
    }
    all
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Holes {
    count: u32,
    step_deg: f64,
    circle_mm: f64,
    diameter_mm: f64,
    depth_mm: f64,
}

#[derive(Deserialize)]
struct Round {
    #[serde(rename = "diameterMm")]
    diameter: f64,
    #[serde(alias = "heightMm", alias = "lengthMm")]
    length: Option<f64>,
    #[serde(default)]
    spline: bool,
}

#[derive(Deserialize)]
struct Front {
    holes: Option<Holes>,
    boss: Option<Round>,
    shaft: Option<Round>,
}

/// Front sides of motors, each with its source in the file
fn fronts() -> &'static HashMap<String, Front> {
    static ALL: OnceLock<HashMap<String, Front>> = OnceLock::new();
    ALL.get_or_init(|| serde_json::from_str(include_str!("../../../data/library/mounts.json")).expect("tested by `motors_have_a_front`"))
}

const UP: Vec3 = [0.0, 0.0, 1.0];
const X: Vec3 = [1.0, 0.0, 0.0];

/// Places from the documented numbers. `drawn` are the ones of the file of the maker, if the team has it.
pub fn documented(c: &Component, long: Option<f64>, drawn: &[Mount]) -> Vec<Mount> {
    let mut out = vec![];
    let through = |kind, hex, size: f64, depth: f64, d| both(kind, hex, size, [0.0, 0.0, depth / 2.0], UP, X, depth, d);
    let bored = ["boreHexMm", "boreMm", "boreSplineMm"].iter().any(|k| c.number(k).is_some());
    let own = c.cad.is_none() || c.has_length();
    let wide = match c.shape {
        Some(Shape::Cylinder { length, .. }) => Some(length),
        Some(Shape::Wheel { width, .. }) => Some(width),
        Some(Shape::Turned { ref steps }) => Some(steps.iter().map(|s| s[1]).sum()),
        Some(Shape::Hex { across_flats, length }) if own => {
            out.extend(through(Kind::Shaft, true, across_flats, length, true));
            Some(length)
        }
        _ => c.envelope_mm.map(|e| e[2]),
    };
    let long = long.unwrap_or(STOCK_LENGTH);
    match c.shape {
        Some(Shape::HexShaft { across_flats }) => out.extend(both(Kind::Shaft, true, across_flats, [0.0, 0.0, long / 2.0], UP, X, long, true)),
        Some(Shape::Cylinder { diameter, length }) if own && (c.category == "bearing" || c.category == "shaft" && !bored) => {
            let spline = c.specs.contains_key("spline");
            out.extend(through(Kind::Shaft, spline, diameter, length, true).map(|m| Mount { spline, ..m }));
        }
        // The body of a bearing with a flange
        Some(Shape::Turned { ref steps }) if own && c.category == "bearing" => {
            let [size, depth] = steps[0];
            out.push(Mount { kind: Kind::Shaft, hex: false, spline: false, size, frame: Frame { origin: [0.0; 3], z: [0.0, 0.0, -1.0], x: X }, depth, shoulder: true, drawn: true });
        }
        Some(Shape::Wheel { width, bore: Some(bore), .. }) if own && c.number("boreHexMm").is_none() => out.extend(through(Kind::Hole, false, bore, width, true)),
        _ => {}
    }
    if let (true, Some(d)) = (c.has_length(), c.number("roundDiameterMm")) {
        out.extend(through(Kind::Shaft, false, d, long, false));
    }
    if let Some(wide) = wide.filter(|_| c.category != "fastener" || matches!(c.shape, Some(Shape::Cylinder { .. } | Shape::Hex { .. }))) {
        for (key, hex, spline) in [("boreHexMm", true, false), ("boreMm", false, false), ("boreSplineMm", true, true)] {
            if let Some(size) = c.number(key).filter(|s| !drawn.iter().any(|m| m.kind == Kind::Hole && (m.hex, m.spline) == (hex, spline) && (m.size - s).abs() < 0.3)) {
                out.extend(through(Kind::Hole, hex, size, wide, false).map(|m| Mount { spline, ..m }));
            }
        }
    }
    // The front of a motor is at Z = 0 and looks down. A variant has the front of its motor.
    if let Some(f) = fronts().get(&c.id).or_else(|| fronts().get(c.id.strip_suffix("-foc")?)).filter(|_| own) {
        let down = |x: f64, y: f64, z: f64| Frame { origin: [x, y, z], z: [0.0, 0.0, -1.0], x: X };
        let mount = |kind, size, frame, depth, shoulder| Mount { kind, hex: false, spline: false, size, frame, depth, shoulder, drawn: false };
        if let Some(h) = &f.holes {
            for n in 0..h.count {
                let (s, c) = (f64::from(n) * h.step_deg).to_radians().sin_cos();
                out.push(mount(Kind::Hole, h.diameter_mm, down(c * h.circle_mm / 2.0, s * h.circle_mm / 2.0, 0.0), h.depth_mm, false));
            }
        }
        let boss = f.boss.as_ref().map_or(0.0, |b| b.length.unwrap_or(0.0));
        out.extend(f.boss.as_ref().map(|b| mount(Kind::Shaft, b.diameter, down(0.0, 0.0, -boss), boss, true)));
        out.extend(f.shaft.as_ref().map(|s| {
            let l = s.length.unwrap_or(0.0);
            Mount { hex: s.spline, spline: s.spline, ..mount(Kind::Shaft, s.diameter, down(0.0, 0.0, -l), l, true) }
        }));
    }
    // The ones that a person or a list gave, unless the shape has the same one
    for p in &c.points {
        let z = unit(p.z).unwrap_or(UP);
        let m = Mount { kind: p.kind, hex: p.hex || p.spline, spline: p.spline, size: p.size, frame: Frame { origin: p.at, z, x: perpendicular(z) }, depth: p.depth, shoulder: p.kind == Kind::Shaft, drawn: false };
        let same = |o: &Mount| o.kind == m.kind && (o.hex, o.spline) == (m.hex, m.spline) && (o.size - m.size).abs() < 0.3 && dot(o.frame.z, z) > 0.999 && length(sub(o.frame.origin, p.at)) < 1.0;
        if !drawn.iter().chain(&out).any(same) {
            out.push(m);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Library;

    #[test]
    fn motors_have_a_front() {
        let library = Library::builtin();
        for id in fronts().keys() {
            assert_eq!(library.get(id).unwrap().category, "motor", "{id}");
        }
        let kraken = documented(library.get("wcp-kraken-x60-foc").unwrap(), None, &[]);
        let holes: Vec<&Mount> = kraken.iter().filter(|m| m.kind == Kind::Hole).collect();
        assert_eq!(holes.len(), 11);
        assert!(holes.iter().all(|m| (length(m.frame.origin) - 25.4).abs() < 1e-9 && m.frame.z == [0.0, 0.0, -1.0]));
        let boss = kraken.iter().find(|m| m.kind == Kind::Shaft).unwrap();
        assert!(boss.shoulder && boss.base() == [0.0; 3] && (boss.size, boss.depth) == (19.05, 4.76));
    }

    #[test]
    fn a_flanged_bearing_goes_in_up_to_its_flange() {
        let library = Library::builtin();
        let m = documented(library.get("wcp-bearing-1-2-hex").unwrap(), None, &[]);
        let body = m.iter().find(|m| m.kind == Kind::Shaft).unwrap();
        assert!(body.shoulder && (body.size, body.depth) == (28.57, 6.3) && (body.base()[2] - 6.3).abs() < 1e-9, "{body:?}");
        assert!(m.iter().any(|m| m.kind == Kind::Hole && m.hex && (m.depth - 7.95).abs() < 1e-9));
    }

    #[test]
    fn bearings_take_a_shaft_and_go_in_a_plate() {
        let library = Library::builtin();
        let m = documented(library.get("ttb-bearing-1-2-hex").unwrap(), None, &[]);
        let find = |kind, hex| m.iter().filter(|m| m.kind == kind && m.hex == hex).map(|m| (m.size, m.drawn)).collect::<Vec<_>>();
        assert_eq!(find(Kind::Shaft, false), [(28.57, true); 2]);
        assert_eq!(find(Kind::Hole, true), [(12.7, false); 2]);
        let shaft = documented(library.get("rev-rounded-hex-shaft-1-2").unwrap(), Some(200.0), &[]);
        assert_eq!(shaft.iter().map(|m| (m.hex, m.size, m.depth)).collect::<Vec<_>>(), [(true, 12.7, 200.0), (true, 12.7, 200.0), (false, 13.75, 200.0), (false, 13.75, 200.0)]);
        let bore = m.iter().find(|m| m.kind == Kind::Hole).unwrap();
        assert_eq!(shaft[0].clearance(bore), Some(0.0));
        assert_eq!(shaft[2].clearance(bore), None);
    }
}
