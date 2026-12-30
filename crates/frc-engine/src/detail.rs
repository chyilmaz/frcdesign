//! Pictures of bought components for a team that does not have the files of their makers: housings, rims, rollers, plates and
//! terminals in several colours. The outer dimensions, bores and screw holes are the documented ones. Everything between them
//! is only for the picture and is never a source for a dimension; no part of it is outside of the documented envelope.

use crate::library::{Component, Shape, Slot};
use frc_model::math::Vec3;
use frc_model::part::Body;
use frc_model::{Bore, EdgeSet, FeatureKind, Frame, Id, Mode};
use std::f64::consts::{FRAC_1_SQRT_2, PI, TAU};

const BLACK: &str = "#1d2024";
const DARK: &str = "#2b2f35";
const GREY: &str = "#454b53";
const RUBBER: &str = "#33373d";
const STEEL: &str = "#878e97";
const SILVER: &str = "#b4bac2";
const BRASS: &str = "#c39a3c";
const ORANGE: &str = "#e2701d";
const RED: &str = "#b3362c";
const UP: Vec3 = [0.0, 0.0, 1.0];

fn at(x: f64, y: f64, z: f64) -> Frame {
    Frame { origin: [x, y, z], ..Frame::default() }
}

fn cylinder(frame: Frame, diameter: f64, length: f64, bore: Bore, mode: Mode) -> FeatureKind {
    FeatureKind::Cylinder { frame, diameter, length, bore, mode }
}

fn round(diameter: f64) -> Bore {
    Bore::Round { diameter }
}

fn block([x, y, z]: Vec3, size: Vec3, mode: Mode) -> FeatureKind {
    FeatureKind::Box { frame: at(x, y, z), size, mode }
}

/// Box on Z = `z` around the Z axis
fn centred([w, d, h]: Vec3, z: f64, mode: Mode) -> FeatureKind {
    block([-w / 2.0, -d / 2.0, z], [w, d, h], mode)
}

fn corners(radius: f64) -> FeatureKind {
    FeatureKind::Fillet { edges: EdgeSet::Parallel { direction: UP }, radius }
}

fn body(color: &str, steps: Vec<FeatureKind>) -> Body {
    Body { color: color.into(), steps }
}

/// Repeats the last step about an axis
fn around(steps: &mut Vec<FeatureKind>, center: Vec3, axis: Vec3, count: u32) {
    steps.push(FeatureKind::CircularPattern { feature: Id::from_number(steps.len() as u128 - 1), center, axis, count, angle: 360.0 });
}

fn along(steps: &mut Vec<FeatureKind>, direction: Vec3, spacing: f64, count: u32) {
    if count > 1 {
        steps.push(FeatureKind::LinearPattern { feature: Id::from_number(steps.len() as u128 - 1), direction, spacing, count, second: None });
    }
}

/// The largest diameter of a bore
fn widest(b: Bore) -> f64 {
    match b {
        Bore::None => 0.0,
        Bore::Round { diameter } => diameter,
        Bore::Hex { across_flats } => across_flats / 30f64.to_radians().cos(),
    }
}

/// `None` for a component whose envelope is already its picture. `holes` are its documented holes.
pub(crate) fn of(c: &Component, bore: Bore, holes: &[FeatureKind]) -> Option<Vec<FeatureKind>> {
    let bodies = match (&c.shape, &*c.category) {
        (Some(Shape::Cylinder { diameter, length }), "motor") if c.id.starts_with("gobilda") => geared(*diameter, *length, holes),
        (Some(Shape::Cylinder { diameter, length }), "motor" | "motor_controller") => motor(c, *diameter, *length, holes),
        (Some(Shape::Cylinder { diameter, length }), "electronics") => light(*diameter, *length),
        (Some(Shape::Cylinder { diameter, length }), "bearing") => bearing(&[[*diameter, *length]], bore)?,
        (Some(Shape::Turned { steps }), "bearing") => bearing(steps, bore)?,
        (Some(Shape::Wheel { diameter, width, .. }), _) => wheel(c, *diameter, *width, bore, holes),
        (Some(Shape::Swerve { footprint, height, wheel_diameter, slot }), _) => swerve(*footprint, *height, *wheel_diameter, c.number("wheelWidthMm").unwrap_or(38.0), slot.as_ref()),
        (Some(Shape::Screw { diameter, length, head_diameter, head_height }), _) => return Some(screw(*diameter, *length, *head_diameter, *head_height)),
        (Some(Shape::Box { size }), "gearbox") => gearbox(*size, holes),
        (Some(Shape::Box { size }), "motor") => servo(*size),
        (Some(Shape::Box { size }), _) if c.id == "viair-90c" => compressor(*size),
        (Some(Shape::Box { size }), "power") if c.id == "mk-es17-12" || c.id.contains("battery") => battery(*size),
        (Some(Shape::Box { size }), "motor_controller") => controller(&c.id, *size),
        (Some(Shape::Box { size }), "power" | "electronics" | "pneumatics" | "sensor") => device(&c.category, *size),
        _ => return None,
    };
    Some(vec![FeatureKind::Bodies { bodies }])
}

fn motor(c: &Component, d: f64, l: f64, holes: &[FeatureKind]) -> Vec<Body> {
    let deep = c.mount().map_or(0.0, |m| m.depth_mm.unwrap_or(10.0));
    let front = (deep + 2.0).max(0.12 * l).min(0.4 * l);
    let back = 0.14 * l;
    let long = l - front - back;
    let mut face = vec![cylinder(at(0.0, 0.0, 0.0), d, front, Bore::None, Mode::Add)];
    face.extend(holes.iter().cloned());
    face.push(FeatureKind::Chamfer { edges: EdgeSet::Near { points: vec![[d / 2.0, 0.0, 0.0]] }, distance: 0.02 * d });
    let look = Look::of(&c.id);
    let mut can = vec![cylinder(at(0.0, 0.0, front), 0.985 * d, long, Bore::None, Mode::Add)];
    if look.fins {
        can.push(block([0.47 * d, -0.022 * d, front + 0.08 * long], [d, 0.044 * d, 0.84 * long], Mode::Cut));
        around(&mut can, [0.0; 3], UP, 20);
    } else {
        // Seam between the housing and its rear part
        can.push(cylinder(at(0.0, 0.0, front + 0.1 * long), d, 0.8, round(0.96 * d), Mode::Cut));
    }
    let top = l - back;
    // Groove for the coloured ring
    can.push(cylinder(at(0.0, 0.0, top - 0.05 * l), d, 0.025 * l, round(0.9 * d), Mode::Cut));
    let edge = |distance: f64| FeatureKind::Chamfer { edges: EdgeSet::Near { points: vec![[d / 2.0, 0.0, l]] }, distance };
    let mut cap = vec![cylinder(at(0.0, 0.0, top), d, back, Bore::None, Mode::Add)];
    let mut more = vec![];
    match look.cap {
        Cap::Electronics => {
            // Flat side with the terminals, cooling slots in rows
            cap.extend([edge((0.05 * d).min(0.45 * back)), block([-d, 0.43 * d, top - 1.0], [2.0 * d, d, back + 2.0], Mode::Cut)]);
            for k in 0..4 {
                let y = (0.1 + 0.075 * f64::from(k)) * d;
                let half = ((0.44 * d).powi(2) - y * y).max(0.0).sqrt();
                cap.push(block([-half, -y - 0.04 * d, l - 0.35 * back], [2.0 * half, 0.04 * d, back], Mode::Cut));
            }
            let terminal = |x: f64, mode| block([x * d, 0.4 * d, top + 0.2 * back], [0.12 * d, 0.03 * d, 0.45 * back], mode);
            cap.extend([-0.17, 0.05].map(|x| terminal(x, Mode::Cut)));
            more.push(body(BLACK, [-0.17, 0.05].map(|x| terminal(x, Mode::Add)).into()));
            more.push(body(look.accent, vec![block([-0.3 * d, 0.06 * d, l - 0.1 * back], [0.6 * d, 0.13 * d, 0.1 * back], Mode::Add)]));
            cap.push(block([-0.3 * d, 0.06 * d, l - 0.1 * back], [0.6 * d, 0.13 * d, back], Mode::Cut));
        }
        Cap::Bell => {
            cap.push(edge((0.07 * d).min(0.45 * back)));
            cap.push(cylinder(at(0.3 * d, 0.0, l - 0.5 * back), 0.13 * d, back, Bore::None, Mode::Cut));
            around(&mut cap, [0.0; 3], UP, 6);
            cap.push(cylinder(at(0.0, 0.0, l - 0.3 * back), 0.26 * d, back, Bore::None, Mode::Cut));
            more.push(body(SILVER, vec![cylinder(at(0.0, 0.0, l - 0.3 * back), 0.2 * d, 0.2 * back, Bore::None, Mode::Add)]));
        }
        Cap::Plain => {
            cap.push(edge((0.05 * d).min(0.2 * back)));
            // Bearing seat, two long bolts and the exit of the leads
            cap.push(cylinder(at(0.0, 0.0, l - 0.25 * back), 0.98 * d, back, round(0.34 * d), Mode::Cut));
            let bolts = [-0.36, 0.36].map(|x| cylinder(at(x * d, 0.0, l - 0.25 * back), 0.09 * d, 0.2 * back, Bore::None, Mode::Add));
            more.push(body(SILVER, bolts.into()));
            more.push(body(RED, vec![cylinder(at(-0.07 * d, 0.36 * d, l - 0.25 * back), 0.07 * d, 0.25 * back, Bore::None, Mode::Add)]));
            more.push(body(BLACK, vec![cylinder(at(0.07 * d, 0.36 * d, l - 0.25 * back), 0.07 * d, 0.25 * back, Bore::None, Mode::Add)]));
        }
    }
    more.push(body(look.accent, vec![cylinder(at(0.0, 0.0, top - 0.05 * l), 0.99 * d, 0.025 * l, round(0.9 * d), Mode::Add)]));
    let mut out = vec![body(SILVER, face), body(BLACK, can), body(DARK, cap)];
    out.extend(more);
    out
}

/// Rear side of a motor
enum Cap {
    /// With its own controller
    Electronics,
    /// Round holes that let the air in
    Bell,
    /// Brushed motor in a steel can
    Plain,
}

struct Look {
    cap: Cap,
    fins: bool,
    accent: &'static str,
}

impl Look {
    fn of(id: &str) -> Look {
        let (cap, fins, accent) = match id {
            _ if id.contains("kraken") => (Cap::Electronics, false, "#2c7fd6"),
            _ if id.contains("falcon") || id.contains("minion") => (Cap::Electronics, id.contains("falcon"), "#43b649"),
            _ if id.contains("neo") || id.contains("flex") => (Cap::Bell, id.contains("vortex"), ORANGE),
            _ if id.contains("cim") => (Cap::Plain, false, STEEL),
            _ => (Cap::Bell, false, STEEL),
        };
        Look { cap, fins, accent }
    }
}

/// Motor with a planetary gearbox in front
fn geared(d: f64, l: f64, holes: &[FeatureKind]) -> Vec<Body> {
    let (ring, can) = (0.36 * l, 0.5 * l);
    let mut front = vec![cylinder(at(0.0, 0.0, 0.0), d, ring, Bore::None, Mode::Add)];
    front.extend(holes.iter().cloned());
    front.push(cylinder(at(0.0, 0.0, 0.62 * ring), d + 2.0, 1.2, round(d - 1.6), Mode::Cut));
    vec![
        body(SILVER, front),
        body(DARK, vec![cylinder(at(0.0, 0.0, ring), 0.95 * d, can, Bore::None, Mode::Add)]),
        body(BLACK, vec![
            cylinder(at(0.0, 0.0, ring + can), 0.88 * d, l - ring - can, Bore::None, Mode::Add),
            FeatureKind::Chamfer { edges: EdgeSet::Near { points: vec![[0.44 * d, 0.0, l]] }, distance: 1.0 },
        ]),
    ]
}

/// Signal light
fn light(d: f64, l: f64) -> Vec<Body> {
    let base = 0.36 * l;
    let mut foot = vec![cylinder(at(0.0, 0.0, 0.0), d, base, Bore::None, Mode::Add), block([0.48 * d, -0.03 * d, 0.3 * base], [d, 0.06 * d, base], Mode::Cut)];
    around(&mut foot, [0.0; 3], UP, 24);
    vec![
        body(BLACK, foot),
        body(ORANGE, vec![
            cylinder(at(0.0, 0.0, base), 0.92 * d, l - base, Bore::None, Mode::Add),
            FeatureKind::Fillet { edges: EdgeSet::Near { points: vec![[0.46 * d, 0.0, l]] }, radius: 0.2 * d },
        ]),
    ]
}

fn bearing(steps: &[[f64; 2]], bore: Bore) -> Option<Vec<Body>> {
    let (hole, d) = (widest(bore), steps[0][0]);
    if hole <= 0.0 || d - hole < 4.0 {
        return None;
    }
    let l: f64 = steps.iter().map(|s| s[1]).sum();
    let (inner, outer) = (hole + 0.3 * (d - hole), d - 0.24 * (d - hole));
    let mut z = 0.0;
    let ring = steps.iter().map(|[d, h]| { z += h; cylinder(at(0.0, 0.0, z - h), *d, *h, round(outer), Mode::Add) }).collect();
    let shield = cylinder(at(0.0, 0.0, 0.06 * l), outer, 0.88 * l, round(inner), Mode::Add);
    Some(vec![body(SILVER, ring), body(GREY, vec![shield]), body(SILVER, vec![cylinder(at(0.0, 0.0, 0.0), inner, l, bore, Mode::Add)])])
}

/// Head with a hexagonal socket. The size of the socket is not documented.
fn screw(d: f64, l: f64, head: f64, height: f64) -> Vec<FeatureKind> {
    vec![
        cylinder(at(0.0, 0.0, 0.0), head, 0.45 * height, Bore::None, Mode::Add),
        cylinder(at(0.0, 0.0, 0.45 * height), head, 0.55 * height, Bore::Hex { across_flats: 0.45 * head }, Mode::Add),
        cylinder(at(0.0, 0.0, -l), d, l, Bore::None, Mode::Add),
    ]
}

/// Rollers with their axes on a circle about Z. `lean` is the angle between an axis and the plane of the wheel.
fn rollers(count: u32, from_axis: f64, z: f64, diameter: f64, length: f64, lean: f64, first: f64) -> Body {
    let (s, c) = first.sin_cos();
    let (up, flat) = lean.sin_cos();
    let axis = [-s * flat, c * flat, up];
    let start = |i: usize, p: [f64; 3]| p[i] - axis[i] * length / 2.0;
    let middle = [c * from_axis, s * from_axis, z];
    let frame = Frame { origin: std::array::from_fn(|i| start(i, middle)), z: axis, x: [c, s, 0.0] };
    let mut steps = vec![cylinder(frame, diameter, length, Bore::None, Mode::Add)];
    around(&mut steps, [0.0; 3], UP, count);
    body(RUBBER, steps)
}

fn wheel(c: &Component, d: f64, w: f64, bore: Bore, holes: &[FeatureKind]) -> Vec<Body> {
    let bore = if widest(bore) > 0.0 { bore } else if let Some(Shape::Wheel { bore: Some(b), .. }) = c.shape { round(b) } else { round(0.12 * d) };
    let r = d / 2.0;
    let pattern = c.mount().map_or(0.0, |m| m.circle_mm + m.thread_diameter_mm);
    let hub = (widest(bore) + 9.0).max(pattern + 5.0).max(0.34 * d);
    let mut out = if c.id.contains("mecanum") {
        mecanum(r, w, hub, bore, holes)
    } else if c.id.contains("omni") {
        omni(r, w, hub, bore, holes)
    } else {
        // A soft wheel is one piece of rubber on a hub
        let soft = c.id.contains("compliant") || c.id.contains("squish");
        let rim = if soft { hub } else { 0.8 * d };
        let mut core = vec![cylinder(at(0.0, 0.0, 0.0), rim, w, bore, Mode::Add)];
        let mut tyre = vec![cylinder(at(0.0, 0.0, 0.0), d, w, round(rim), Mode::Add)];
        let room = if soft { 0.86 * d - hub } else { 0.92 * rim - hub } / 2.0;
        let windows = |steps: &mut Vec<FeatureKind>, count: u32, part: f64| {
            let middle = hub / 2.0 + room / 2.0;
            let wide = part * TAU * (hub / 2.0 + 0.2 * room) / f64::from(count);
            steps.push(block([middle - 0.42 * room, -wide / 2.0, -1.0], [0.84 * room, wide, w + 2.0], Mode::Cut));
            around(steps, [0.0; 3], UP, count);
        };
        if room > 3.0 {
            if soft {
                windows(&mut tyre, 10, 0.62);
            } else {
                for z in [-0.1, 0.68 * w + 0.1] {
                    core.push(cylinder(at(0.0, 0.0, z), 0.92 * rim, 0.32 * w, round(hub), Mode::Cut));
                }
                windows(&mut core, 6, 0.6);
            }
        }
        core.extend(holes.iter().cloned());
        if !soft && !c.id.contains("colson") {
            // Tread
            tyre.push(block([r - 0.015 * d, -0.014 * d, -1.0], [0.1 * d, 0.028 * d, w + 2.0], Mode::Cut));
            around(&mut tyre, [0.0; 3], UP, 30);
        } else if !soft {
            tyre.push(FeatureKind::Fillet { edges: EdgeSet::Near { points: vec![[r, 0.0, 0.0], [r, 0.0, w]] }, radius: 0.06 * w });
        }
        vec![body(if soft { GREY } else { STEEL }, core), body(RUBBER, tyre)]
    };
    if out.is_empty() {
        out.push(body(RUBBER, vec![cylinder(at(0.0, 0.0, 0.0), d, w, bore, Mode::Add)]));
    }
    out
}

fn omni(r: f64, w: f64, hub: f64, bore: Bore, holes: &[FeatureKind]) -> Vec<Body> {
    let (count, rows) = (10, if w < 20.0 { 1 } else { 2 });
    let high = w / f64::from(rows);
    let across = (0.26 * r).min(0.86 * high);
    // The corners of the rollers touch the documented diameter
    let mut from_axis = r - across / 2.0;
    let mut long = 0.0;
    for _ in 0..8 {
        long = 1.3 * from_axis * (PI / f64::from(count)).tan();
        from_axis = (r * r - long * long / 4.0).sqrt() - across / 2.0;
    }
    let disc = 2.0 * (from_axis - across / 2.0 - 0.4);
    if disc < hub {
        return vec![];
    }
    let mut core = vec![cylinder(at(0.0, 0.0, 0.0), disc, w, bore, Mode::Add)];
    let mut out = vec![];
    for row in 0..rows {
        let z = high * (f64::from(row) + 0.5);
        let half = PI / f64::from(count);
        let first = if row == 1 { half } else { 0.0 };
        out.push(rollers(count, from_axis, z, across, long, 0.0, first));
        // Forks between the rollers
        let (s, c) = (first + half).sin_cos();
        let gap = 0.35 * (2.0 * from_axis * half.tan() - long);
        let start = disc / 2.0 - 1.0;
        let origin = [c * start + s * gap / 2.0, s * start - c * gap / 2.0, z - 0.45 * high];
        core.push(FeatureKind::Box { frame: Frame { origin, z: UP, x: [c, s, 0.0] }, size: [from_axis + 0.2 * across - start, gap, 0.9 * high], mode: Mode::Add });
        around(&mut core, [0.0; 3], UP, count);
    }
    let room = (0.9 * disc - hub) / 2.0;
    if room > 4.0 {
        let wide = 0.6 * PI * hub / 6.0;
        core.push(block([hub / 2.0, -wide / 2.0, -1.0], [room, wide, w + 2.0], Mode::Cut));
        around(&mut core, [0.0; 3], UP, 6);
    }
    core.extend(holes.iter().cloned());
    out.insert(0, body(STEEL, core));
    out
}

fn mecanum(r: f64, w: f64, hub: f64, bore: Bore, holes: &[FeatureKind]) -> Vec<Body> {
    let (count, plate) = (9, 2.5);
    let across = 0.27 * r;
    let long = (w - 2.0 * plate - 1.0) / FRAC_1_SQRT_2 - across;
    if long < across {
        return vec![];
    }
    let side = (long + across) / 2.0 * FRAC_1_SQRT_2;
    let from_axis = (r * r - side * side).sqrt() - across / 2.0;
    let inner = 2.0 * (from_axis - across / 2.0 - 0.6);
    let mut core = vec![
        cylinder(at(0.0, 0.0, 0.0), inner.min(hub.max(0.5 * inner)), w, bore, Mode::Add),
        cylinder(at(0.0, 0.0, 0.0), 2.0 * from_axis, plate, bore, Mode::Add),
        cylinder(at(0.0, 0.0, w - plate), 2.0 * from_axis, plate, bore, Mode::Add),
    ];
    core.extend(holes.iter().cloned());
    vec![body(STEEL, core), rollers(count, from_axis, w / 2.0, across, long, PI / 4.0, 0.0)]
}

fn gearbox([w, d, l]: Vec3, holes: &[FeatureKind]) -> Vec<Body> {
    // The output side has the holes and the socket
    let deep = holes.iter().filter_map(|h| if let FeatureKind::Hole { depth, .. } = h { *depth } else { None }).fold(5.0, f64::max);
    let (front, back) = ((deep + 1.0).min(0.5 * l), 0.12 * l);
    let radius = 0.12 * w.min(d);
    let mut face = vec![centred([w, d, front], 0.0, Mode::Add), corners(radius)];
    face.extend(holes.iter().cloned());
    // Rings with a groove between them
    let long = l - front - back;
    let count = (long / 6.0).round().max(1.0);
    let step = long / count;
    let mut stages = vec![centred([w - 3.0, d - 3.0, long], front, Mode::Add), centred([w, d, 0.7 * step], front + 0.15 * step, Mode::Add)];
    along(&mut stages, UP, step, count as u32);
    stages.push(corners(radius));
    vec![body(SILVER, face), body(GREY, stages), body(STEEL, vec![centred([w, d, back], l - back, Mode::Add), corners(radius)])]
}

fn servo([w, d, h]: Vec3) -> Vec<Body> {
    let (case, wide) = (0.86 * h, 0.75 * w);
    let mut ears = vec![centred([w, d, 0.07 * h], 0.62 * h, Mode::Add), centred([wide, d, h], 0.0, Mode::Cut)];
    ears.push(FeatureKind::Hole { frame: at(0.0, 0.0, 0.69 * h), points: vec![[-0.45 * w, 0.0], [0.45 * w, 0.0]], diameter: 0.045 * w, depth: None, counterbore: None });
    vec![
        body(BLACK, vec![centred([wide, d, case], 0.0, Mode::Add), corners(0.08 * d)]),
        body(DARK, ears),
        body(BRASS, vec![cylinder(at(0.2 * w, 0.0, case), 0.4 * d, h - case, Bore::None, Mode::Add)]),
    ]
}

fn compressor([w, d, h]: Vec3) -> Vec<Body> {
    let foot = 0.06 * h;
    let wide = d.min(0.52 * h);
    let (low, head) = (foot + wide / 2.0, 0.34 * w);
    let along_x = |x: f64| Frame { origin: [x, 0.0, low], z: [1.0, 0.0, 0.0], x: [0.0, 1.0, 0.0] };
    let mut fins = vec![centred([0.7 * head, 0.6 * d, 0.94 * h - foot - wide], foot + wide, Mode::Add), centred([0.95 * head, 0.9 * d, 0.03 * h], foot + wide + 0.03 * h, Mode::Add)];
    along(&mut fins, UP, 0.06 * h, 5);
    let shift = |k: FeatureKind| match k {
        FeatureKind::Box { frame, size, mode } => FeatureKind::Box { frame: Frame { origin: [frame.origin[0] + (w - head) / 2.0, frame.origin[1], frame.origin[2]], ..frame }, size, mode },
        k => k,
    };
    vec![
        body(BLACK, vec![centred([w, d, foot], 0.0, Mode::Add), corners(4.0)]),
        body(SILVER, vec![cylinder(along_x(-w / 2.0), 0.96 * wide, w - head, Bore::None, Mode::Add)]),
        body(DARK, vec![shift(centred([head, d, wide], foot, Mode::Add)), corners(4.0)]),
        body(STEEL, fins.into_iter().map(shift).collect()),
        body(BLACK, vec![shift(centred([head, d, 0.06 * h], 0.94 * h, Mode::Add)), corners(4.0)]),
    ]
}

fn battery([w, d, h]: Vec3) -> Vec<Body> {
    let (case, lid) = (0.84 * h, 0.09 * h);
    let radius = 0.05 * w.min(d);
    let post = |x: f64| block([x - 0.05 * w, -0.4 * d, case + lid], [0.1 * w, 0.2 * d, h - case - lid], Mode::Add);
    vec![
        body(BLACK, vec![centred([w, d, case], 0.0, Mode::Add), corners(radius)]),
        body(GREY, vec![centred([0.98 * w, 0.98 * d, lid], case, Mode::Add), corners(radius)]),
        body(RED, vec![post(-0.38 * w)]),
        body(STEEL, vec![post(0.38 * w)]),
    ]
}

/// Motor controller: flat case with a label and the stubs of its leads
fn controller(id: &str, [w, d, h]: Vec3) -> Vec<Body> {
    let accent = if id.starts_with("rev") { ORANGE } else { "#43b649" };
    // The leads leave at both ends, inside of the documented length
    let (body_w, lead) = (0.88 * w, 0.06 * w);
    let mut lid = vec![centred([0.8 * body_w, 0.84 * d, 0.25 * h], 0.72 * h, Mode::Add), corners(0.06 * d)];
    // Cooling slots beside the label
    lid.push(block([-0.36 * body_w, -0.36 * d, 0.86 * h], [0.05 * body_w, 0.72 * d, h], Mode::Cut));
    along(&mut lid, [1.0, 0.0, 0.0], 0.09 * body_w, 3);
    let wires = |color: &str, x: f64, places: &[f64]| {
        let along_x = |y: f64| Frame { origin: [x, y * d, 0.36 * h], z: [1.0, 0.0, 0.0], x: [0.0, 1.0, 0.0] };
        body(color, places.iter().map(|y| cylinder(along_x(*y), 0.16 * d, lead, Bore::None, Mode::Add)).collect())
    };
    let (left, right) = (-body_w / 2.0 - lead, body_w / 2.0);
    vec![
        body(BLACK, vec![centred([body_w, d, 0.72 * h], 0.0, Mode::Add), corners(0.1 * d)]),
        body(DARK, lid),
        body(accent, vec![block([-0.06 * body_w, -0.3 * d, 0.97 * h], [0.4 * body_w, 0.1 * d, 0.03 * h], Mode::Add)]),
        body(SILVER, vec![block([-0.06 * body_w, -0.08 * d, 0.97 * h], [0.4 * body_w, 0.3 * d, 0.03 * h], Mode::Add)]),
        wires(RED, left, &[-0.2]),
        wires(BLACK, left, &[0.2]),
        wires(RED, right, &[-0.27]),
        wires(SILVER, right, &[0.0]),
        wires(BLACK, right, &[0.27]),
    ]
}

/// Housing with a lid between two rows of terminals
fn device(category: &str, [w, d, h]: Vec3) -> Vec<Body> {
    let small = w.min(d);
    let case = 0.72 * h;
    let radius = (0.06 * small).min(5.0);
    // The rows are along the longer side
    let turned = d > w;
    let (long, wide) = (w.max(d), small);
    let lay = |[x, y, z]: Vec3, [a, b, c]: Vec3, mode| if turned { block([-y - b, x, z], [b, a, c], mode) } else { block([x, y, z], [a, b, c], mode) };
    let row = if small > 24.0 { 0.17 * wide } else { 0.0 };
    let mut out = vec![
        body(BLACK, vec![centred([w, d, case], 0.0, Mode::Add), corners(radius)]),
        body(if category == "pneumatics" { "#3d5870" } else { GREY }, vec![
            lay([-0.47 * long, row - 0.47 * wide, case], [0.94 * long, 0.94 * wide - 2.0 * row, h - case], Mode::Add), corners((0.5 * radius).max(0.5)),
        ]),
    ];
    if row > 0.0 {
        let count = (0.86 * long / 9.0).floor().clamp(2.0, 14.0);
        let pitch = 0.86 * long / count;
        for y in [-0.46 * wide, 0.46 * wide - 0.8 * row] {
            let mut steps = vec![lay([-0.43 * long, y, case], [0.74 * pitch, 0.8 * row, 0.8 * (h - case)], Mode::Add)];
            along(&mut steps, if turned { [0.0, 1.0, 0.0] } else { [1.0, 0.0, 0.0] }, pitch, count as u32);
            out.push(body(if category == "power" { BRASS } else { SILVER }, steps));
        }
    }
    out
}

/// Two circles of the diameter `d` in a rectangle, outside of a circle with the radius `r` about the origin, near to it
fn beside([low, high]: [[f64; 2]; 2], r: f64, d: f64) -> Option<[[f64; 2]; 2]> {
    let half = d / 2.0 + 1.0;
    let line = |i: usize| (0..=80).map(move |n| low[i] + half + 3.0 * f64::from(n)).filter(move |v| *v <= high[i] - half);
    let free: Vec<[f64; 2]> = line(0).flat_map(|x| line(1).map(move |y| [x, y])).filter(|p| p[0].hypot(p[1]) > r + half).collect();
    let mut best: Option<(f64, [[f64; 2]; 2])> = None;
    for (n, a) in free.iter().enumerate() {
        for b in &free[n + 1..] {
            // The same on both sides of the diagonal looks best
            let sum = a[0].hypot(a[1]) + b[0].hypot(b[1]) + 0.2 * (a[0] - b[1]).hypot(a[1] - b[0]);
            if (a[0] - b[0]).hypot(a[1] - b[1]) > d + 3.0 && best.is_none_or(|b| sum < b.0) {
                best = Some((sum, [*a, *b]));
            }
        }
    }
    best.map(|b| b.1)
}

/// The wheel stands on Z = 0 at the origin; the module is made for the front left corner, so it goes to -X and -Y
fn swerve([x, y]: [f64; 2], h: f64, wheel: f64, wide: f64, slot: Option<&Slot>) -> Vec<Body> {
    let rw = wheel / 2.0;
    let (lower, upper, low, high, most) = match slot {
        Some(s) => {
            let inner = s.to_edge - s.flange;
            (s.lower, s.upper, [s.to_edge - x, s.to_edge - y], [inner, inner], s.to_edge - 4.0)
        }
        None => {
            let a = 1.2 * rw;
            let b = (0.6 * h).max(a + 26.0);
            ([a, a + 7.0], [b, b + 6.0], [-x / 2.0, -y / 2.0], [x / 2.0, y / 2.0], x.min(y) / 2.0 - 4.0)
        }
    };
    // Room of the turning wheel at a height
    let turning = |z: f64| {
        let v = (z - rw).abs();
        if v >= rw { 0.0 } else { (rw * rw - v * v).sqrt().hypot(wide / 2.0) }
    };
    let room = |[a, b]: [f64; 2]| if a < rw && b > rw { rw.hypot(wide / 2.0) } else { turning(a).max(turning(b)) };
    let circle = |[x, y]: [f64; 2], z: f64, d: f64, l: f64, bore, mode| cylinder(at(x, y, z), d, l, bore, mode);
    let plate = |[a, b]: [f64; 2], hole: f64| {
        let t = b - a;
        let mut steps = vec![block([low[0], low[1], a], [high[0] - low[0], high[1] - low[1], t], Mode::Add)];
        if let Some(s) = slot {
            let from = s.to_edge - s.leg;
            steps.push(block([from, high[1], a], [s.leg, s.flange, t], Mode::Add));
            steps.push(block([high[0], from, a], [s.flange, s.leg, t], Mode::Add));
            let points: Vec<[f64; 2]> = s.holes.iter().flat_map(|h| [[s.to_edge - h, s.to_edge - s.flange / 2.0], [s.to_edge - s.flange / 2.0, s.to_edge - h]]).collect();
            steps.push(FeatureKind::Hole { frame: at(0.0, 0.0, b), points, diameter: 4.826, depth: None, counterbore: None });
        }
        steps.push(circle([0.0; 2], a - 1.0, 2.0 * hole, t + 2.0, Bore::None, Mode::Cut));
        steps
    };

    let free = room(lower) + 1.5;
    let hole = (free + 7.0).min(most);
    let mut out = vec![body(SILVER, plate(lower, hole.max(free)))];
    if hole - free > 2.5 {
        out.push(body(GREY, vec![circle([0.0; 2], lower[0], 2.0 * hole - 0.6, lower[1] - lower[0], round(2.0 * free), Mode::Add)]));
    }
    // Gear that steers, below the upper plate
    let gear = [upper[0] - 10.0, upper[0] - 2.0];
    let teeth = ((most - 5.0).min(rw + 5.0) - 2.0).floor();
    let inside = room(gear) + 2.0;
    let outside = if teeth - inside > 6.0 && gear[0] > lower[1] {
        out.push(body(GREY, vec![FeatureKind::Gear { frame: at(0.0, 0.0, gear[0]), teeth: teeth as u32, module_mm: 2.0, width: 8.0, pressure_angle: 20.0, backlash: 0.0, bore: round(2.0 * inside) }]));
        teeth + 2.0
    } else {
        0.0
    }
    .max(rw.hypot(wide / 2.0));
    // Forks that hold the axle
    let (from, to) = (lower[0].min(rw - 10.0), lower[1].max(rw + 12.0).min(gear[0] - 1.0));
    let (near, thick) = (wide / 2.0 + 2.0, 5.0);
    let reach = (free * free - (near + thick).powi(2)).max(0.0).sqrt() - 1.0;
    if reach > 10.0 && to > from {
        let fork = |y: f64| vec![block([-reach, y, from], [2.0 * reach, thick, to - from], Mode::Add)];
        out.extend([body(STEEL, fork(near)), body(STEEL, fork(-near - thick))]);
    }
    let axle = |d: f64, long: f64, bore, mode| cylinder(Frame { origin: [0.0, long / 2.0, rw], z: [0.0, -1.0, 0.0], x: [1.0, 0.0, 0.0] }, d, long, bore, mode);
    let mut rim = vec![axle(0.78 * wheel, wide, round(10.0), Mode::Add)];
    rim.push(FeatureKind::Box { frame: Frame { origin: [0.13 * wheel, wide, rw - 0.07 * wheel], z: UP, x: [1.0, 0.0, 0.0] }, size: [0.21 * wheel, 1.0, 0.14 * wheel], mode: Mode::Cut });
    if let Some(FeatureKind::Box { frame, size, .. }) = rim.last_mut() {
        (frame.origin[1], size[1]) = (-wide, 2.0 * wide);
    }
    around(&mut rim, [0.0, 0.0, rw], [0.0, 1.0, 0.0], 6);
    out.push(body(SILVER, rim));
    out.push(body(BLACK, vec![axle(wheel, wide, round(0.78 * wheel), Mode::Add)]));
    out.push(body(STEEL, vec![axle(10.0, wide + 3.0, Bore::None, Mode::Add)]));

    // Motors beside the wheel, or on the upper plate of a small module
    let truss = [h - 7.0, h];
    let mut top = plate(upper, room(upper).max(12.0) + 1.0);
    let sizes = [60.0, 52.0, 44.0, 37.0];
    let places = sizes.iter().find_map(|d| beside([low, high], outside, *d).map(|p| (*d, p, lower[1] + 2.0)));
    let places = places.or_else(|| sizes.iter().find_map(|d| beside([low, high], -1.0 - d / 2.0, *d).map(|p| (*d, p, upper[1]))));
    if let Some((d, centers, from)) = places {
        let to = truss[0] - 6.0;
        for p in centers {
            if from < upper[0] {
                top.push(circle(p, upper[0] - 1.0, d + 1.0, upper[1] - upper[0] + 2.0, Bore::None, Mode::Cut));
            }
            let mut can = vec![circle(p, from, 0.97 * d, to - from, Bore::None, Mode::Add), block([p[0] + 0.45 * d, p[1] - 0.025 * d, from + 6.0], [d, 0.05 * d, (to - from - 12.0).max(1.0)], Mode::Cut)];
            around(&mut can, [p[0], p[1], 0.0], UP, 16);
            out.push(body(BLACK, can));
            out.push(body(STEEL, vec![circle(p, to, 0.6 * d, 6.0, Bore::None, Mode::Add)]));
        }
        let column = [0.0; 2];
        let start = upper[1].max(wheel) + 2.0;
        let alone = centers.iter().all(|p| p[0].hypot(p[1]) > d / 2.0 + 31.0);
        if alone && truss[0] - start > 12.0 {
            out.push(body(GREY, vec![FeatureKind::Gear { frame: at(0.0, 0.0, truss[0] - 10.0), teeth: 28, module_mm: 2.0, width: 8.0, pressure_angle: 20.0, backlash: 0.0, bore: Bore::None }]));
            out.push(body(DARK, vec![circle(column, start, 34.0, truss[0] - 10.0 - start, Bore::None, Mode::Add)]));
        }
        // A light plate over all of them
        let mut all = vec![centers[0], centers[1]];
        all.extend(alone.then_some(column));
        let t = truss[1] - truss[0];
        let mut steps: Vec<FeatureKind> = all.iter().map(|p| circle(*p, truss[0], d.min(2.0 * high[0].min(high[1])), t, Bore::None, Mode::Add)).collect();
        for (i, a) in all.iter().enumerate() {
            for b in &all[i + 1..] {
                let (u, v) = (b[0] - a[0], b[1] - a[1]);
                let long = u.hypot(v);
                let (c, s) = (u / long, v / long);
                let origin = [a[0] + s * 7.0, a[1] - c * 7.0, truss[0]];
                steps.push(FeatureKind::Box { frame: Frame { origin, z: UP, x: [c, s, 0.0] }, size: [long, 14.0, t], mode: Mode::Add });
            }
        }
        for p in &all {
            steps.push(circle(*p, truss[0] - 1.0, 0.5 * d, t + 2.0, Bore::None, Mode::Cut));
        }
        out.push(body(SILVER, steps));
        // Posts in the corners that are free
        let posts: Vec<[f64; 2]> = [[low[0], low[1]], [low[0], high[1]], [high[0], low[1]]].iter().map(|p| [0, 1].map(|i| if p[i] == low[i] { p[i] + 7.0 } else { p[i] - 7.0 }))
            .filter(|p| p[0].hypot(p[1]) > outside + 6.0 && centers.iter().all(|c| (c[0] - p[0]).hypot(c[1] - p[1]) > d / 2.0 + 6.0)).collect();
        for p in posts {
            out.push(body(STEEL, vec![circle(p, lower[1], 9.0, upper[0] - lower[1], Bore::None, Mode::Add)]));
        }
    }
    out.push(body(SILVER, top));
    out
}
