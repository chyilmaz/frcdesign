//! Small shapes and dimensions that all makers use.

use super::*;
use frc_model::sketch::{CurveKind, Segment, Sketch, arc_of};
use std::f64::consts::{PI, TAU};

pub type P = [f64; 2];

pub const IN: f64 = 25.4;
/// Free hole of a #10 screw, 0.201 in
pub const HOLE: f64 = 5.1;
/// Thread of a #10-32 screw
pub const THREAD: f64 = 4.826;
/// Hole of a bearing with 1.125 in outside
pub const BEARING: f64 = 28.575;
pub const ALU: &str = "aluminium_6061";
pub const PRINT: &str = "petg";

pub fn up(x: f64, y: f64, z: f64) -> Frame {
    Frame { origin: [x, y, z], ..Frame::default() }
}

/// Normal to +Y with X to the right, so the Y axis of the frame points down to -Z
pub fn side(x: f64, y: f64, z: f64) -> Frame {
    Frame { origin: [x, y, z], z: [0.0, 1.0, 0.0], x: [1.0, 0.0, 0.0] }
}

/// Normal to -Y: X to the right and Y of the frame up, as a person sees it from the front
pub fn front(x: f64, y: f64, z: f64) -> Frame {
    Frame { origin: [x, y, z], z: [0.0, -1.0, 0.0], x: [1.0, 0.0, 0.0] }
}

/// Normal to +X, the X axis of the frame to +Y and its Y axis to +Z
pub fn right(x: f64, y: f64, z: f64) -> Frame {
    Frame { origin: [x, y, z], z: [1.0, 0.0, 0.0], x: [0.0, 1.0, 0.0] }
}

pub fn shift(x: f64, y: f64, z: f64) -> Transform {
    Transform::translation([x, y, z])
}

pub fn block(frame: Frame, size: [f64; 3], mode: Mode) -> FeatureKind {
    FeatureKind::Box { frame, size, mode }
}

/// Block with its middle at x, y and its low side at z
pub fn centred(x: f64, y: f64, z: f64, [w, d, h]: [f64; 3], mode: Mode) -> FeatureKind {
    block(up(x - w / 2.0, y - d / 2.0, z), [w, d, h], mode)
}

pub fn rod(frame: Frame, diameter: f64, length: f64, bore: Bore) -> FeatureKind {
    FeatureKind::Cylinder { frame, diameter, length, bore, mode: Mode::Add }
}

pub fn bored(frame: Frame, diameter: f64, length: f64) -> FeatureKind {
    FeatureKind::Cylinder { frame, diameter, length, bore: Bore::None, mode: Mode::Cut }
}

pub fn holes(frame: Frame, points: Vec<P>, diameter: f64) -> FeatureKind {
    FeatureKind::Hole { frame, points, diameter, depth: None, counterbore: None }
}

pub fn blind(frame: Frame, points: Vec<P>, diameter: f64, depth: f64) -> FeatureKind {
    FeatureKind::Hole { frame, points, diameter, depth: Some(depth), counterbore: None }
}

pub fn extrude(frame: Frame, sketch: Sketch, depth: f64, mode: Mode) -> FeatureKind {
    FeatureKind::Extrude { frame, sketch, depth, symmetric: false, mode }
}

pub fn corners(radius: f64) -> FeatureKind {
    FeatureKind::Fillet { edges: EdgeSet::Parallel { direction: [0.0, 0.0, 1.0] }, radius }
}

pub fn ring(count: u32, circle: f64, start: f64) -> Vec<P> {
    (0..count).map(|i| polar(circle / 2.0, start.to_radians() + TAU * i as f64 / count as f64)).collect()
}

pub fn polar(r: f64, a: f64) -> P {
    [r * a.cos(), r * a.sin()]
}

/// Outlines as a sketch that the person can change
pub fn sketch(loops: &[Vec<Segment>]) -> Sketch {
    let mut s = Sketch::default();
    for l in loops {
        let start: Vec<u32> = l.iter().map(|x| match x {
            Segment::Line { from, .. } | Segment::Arc { from, .. } | Segment::Bezier { from, .. } => s.add_point(*from),
            Segment::Circle { center, .. } => s.add_point(*center),
        }).collect();
        for (i, x) in l.iter().enumerate() {
            let (a, b) = (start[i], start[(i + 1) % l.len()]);
            match *x {
                Segment::Line { .. } | Segment::Bezier { .. } => { s.add_curve(CurveKind::Line { a, b }); }
                Segment::Arc { from, mid, to } => {
                    let Some((c, _, _, sweep)) = arc_of(from, mid, to) else { s.add_curve(CurveKind::Line { a, b }); continue };
                    let center = s.add_point(c);
                    // An arc of a sketch goes counter-clockwise
                    s.add_curve(if sweep > 0.0 { CurveKind::Arc { center, a, b } } else { CurveKind::Arc { center, a: b, b: a } });
                }
                Segment::Circle { radius, .. } => { s.add_curve(CurveKind::Circle { center: a, radius }); }
            }
        }
    }
    s
}

pub fn lines(points: &[P]) -> Vec<Segment> {
    (0..points.len()).map(|i| Segment::Line { from: points[i], to: points[(i + 1) % points.len()] }).collect()
}

/// Polygon whose corners are round; a radius of zero stays sharp
pub fn rounded(points: &[(P, f64)]) -> Vec<Segment> {
    let n = points.len();
    let mut out: Vec<Segment> = vec![];
    let mut first = None;
    let mut last: Option<P> = None;
    for i in 0..n {
        let ((a, _), (p, r), (b, _)) = (points[(i + n - 1) % n], points[i], points[(i + 1) % n]);
        let to = |q: P| { let l = (q[0] - p[0]).hypot(q[1] - p[1]); [(q[0] - p[0]) / l, (q[1] - p[1]) / l] };
        let (u, v) = (to(a), to(b));
        let half = (u[0] * v[0] + u[1] * v[1]).clamp(-1.0, 1.0).acos() / 2.0;
        let (start, arc, end) = if r > 1e-9 && half < PI / 2.0 - 1e-6 {
            let way = r / half.tan();
            let (s, e) = ([p[0] + u[0] * way, p[1] + u[1] * way], [p[0] + v[0] * way, p[1] + v[1] * way]);
            let m = [u[0] + v[0], u[1] + v[1]];
            let l = m[0].hypot(m[1]);
            let near = r / half.sin() - r;
            (s, Some([p[0] + m[0] / l * near, p[1] + m[1] / l * near]), e)
        } else {
            (p, None, p)
        };
        if let Some(l) = last {
            if (l[0] - start[0]).hypot(l[1] - start[1]) > 1e-6 {
                out.push(Segment::Line { from: l, to: start });
            }
        }
        first.get_or_insert(start);
        if let Some(mid) = arc {
            out.push(Segment::Arc { from: start, mid, to: end });
        }
        last = Some(end);
    }
    if let (Some(l), Some(f)) = (last, first) {
        if (l[0] - f[0]).hypot(l[1] - f[1]) > 1e-6 {
            out.push(Segment::Line { from: l, to: f });
        }
    }
    out
}

pub fn round_box(x: f64, y: f64, w: f64, h: f64, r: f64) -> Vec<Segment> {
    let r = r.min(w / 2.0 - 0.01).min(h / 2.0 - 0.01).max(0.0);
    rounded(&[([x, y], r), ([x + w, y], r), ([x + w, y + h], r), ([x, y + h], r)])
}

/// Slot from `a` to `b` between the centres of its round ends
pub fn slot(a: P, b: P, width: f64) -> Vec<Segment> {
    around(&[(a, width / 2.0), (b, width / 2.0)])
}

/// The shortest band around circles: arcs and the lines that touch two of them
pub fn around(circles: &[(P, f64)]) -> Vec<Segment> {
    let reach = |i: usize, a: f64| circles[i].0[0] * a.cos() + circles[i].0[1] * a.sin() + circles[i].1;
    const STEPS: usize = 7200;
    // Which circle is farthest in each direction
    let far = |k: usize| (0..circles.len()).max_by(|i, j| reach(*i, TAU * (k as f64 + 0.37) / STEPS as f64).total_cmp(&reach(*j, TAU * (k as f64 + 0.37) / STEPS as f64))).unwrap_or(0);
    let mut order: Vec<usize> = vec![];
    for k in 0..STEPS {
        let i = far(k);
        if order.last() != Some(&i) {
            order.push(i);
        }
    }
    if order.len() > 1 && order.first() == order.last() {
        order.pop();
    }
    if order.len() < 2 {
        let (center, radius) = circles[order[0]];
        return vec![Segment::Circle { center, radius }];
    }
    // Direction of the line from circle i to circle j, seen from both centres
    let n = order.len();
    let normal = |k: usize| {
        let ((a, ra), (b, rb)) = (circles[order[k % n]], circles[order[(k + 1) % n]]);
        let d = [b[0] - a[0], b[1] - a[1]];
        d[1].atan2(d[0]) - ((ra - rb) / d[0].hypot(d[1])).clamp(-1.0, 1.0).acos()
    };
    let at = |i: usize, a: f64| { let (c, r) = circles[order[i % n]]; [c[0] + r * a.cos(), c[1] + r * a.sin()] };
    let mut out = vec![];
    for k in 0..n {
        let (from, to) = (normal(k + n - 1), normal(k));
        let sweep = (to - from).rem_euclid(TAU);
        if circles[order[k]].1 > 1e-6 && sweep > 1e-6 {
            out.push(Segment::Arc { from: at(k, from), mid: at(k, from + sweep / 2.0), to: at(k, to) });
        }
        out.push(Segment::Line { from: at(k, to), to: at(k + 1, to) });
    }
    out
}

/// Fields for the hole on the axis
pub fn bore_fields(start: &'static str) -> Vec<Field> {
    let options = [("none", "None"), ("hex_1_2", "1/2 in hex"), ("hex_3_8", "3/8 in hex"), ("hex_5", "5 mm hex"), ("round_8", "8 mm round"), ("round", "Round, own size")];
    vec![
        choice("bore", "Hole for the shaft", &options, start, "The shape of the hole on the axis."),
        mm("bore_mm", "Hole diameter", [1.0, 200.0], 10.0, "Only for a round hole of your own size.").when("bore", &["round"]),
        mm("fit", "Extra width of the hole", [0.0, 1.0], 0.0, "0 for a machined part. A 3D print needs about 0.2 mm."),
    ]
}

/// The hole in a part whose solid core has the diameter `room`
pub fn bore(v: &Values, room: f64) -> Done<Bore> {
    let fit = v.mm("fit");
    let bore = match v.text("bore") {
        "hex_1_2" => Bore::Hex { across_flats: 12.7 + fit },
        "hex_3_8" => Bore::Hex { across_flats: 9.525 + fit },
        "hex_5" => Bore::Hex { across_flats: 5.0 + fit },
        "round_8" => Bore::Round { diameter: 8.0 + fit },
        "round" => Bore::Round { diameter: v.mm("bore_mm") + fit },
        _ => Bore::None,
    };
    let wide = match bore {
        Bore::None => return Ok(bore),
        Bore::Hex { across_flats } => across_flats / 30f64.to_radians().cos(),
        Bore::Round { diameter } => diameter,
    };
    need(wide + 1.0 <= room, "Hole for the shaft: it is too large for this part")?;
    Ok(bore)
}

/// Fields for the screws around the axis
pub fn circle_fields() -> Vec<Field> {
    let options = [("none", "None"), ("c1875", "1.875 in circle, 6 holes (AndyMark)"), ("c2000", "2 in circle, 6 holes (REV, WCP)"), ("own", "Own circle")];
    vec![
        choice("circle", "Screw holes around the axis", &options, "none", "To screw the part on a hub or on another part. The holes are for #10 screws."),
        mm("circle_mm", "Diameter of the circle", [6.0, 400.0], 40.0, "Through the middles of the holes.").when("circle", &["own"]),
        count("circle_n", "Number of holes", [2, 36], 6, "The holes have equal distances.").when("circle", &["own"]),
        mm("circle_d", "Diameter of each hole", [1.0, 20.0], HOLE, "5.1 mm is a free hole for a #10 screw.").when("circle", &["own"]),
    ]
}

/// Middle of the circle, number and diameter of the holes
pub fn circle(v: &Values) -> Option<(f64, u32, f64)> {
    match v.text("circle") {
        "c1875" => Some((1.875 * IN, 6, HOLE)),
        "c2000" => Some((2.0 * IN, 6, HOLE)),
        "own" => Some((v.mm("circle_mm"), v.count("circle_n"), v.mm("circle_d"))),
        _ => None,
    }
}

pub fn need(ok: bool, text: &str) -> Done {
    if ok { Ok(()) } else { Err(text.into()) }
}
