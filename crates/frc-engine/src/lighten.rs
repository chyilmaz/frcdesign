//! Lighter plates and tubes: pockets through the part, with ribs between them. Every edge of the part keeps the margin, so
//! holes, sides and what is on the back stay as they are. The ribs are an even pattern, or they go from hole to hole, where
//! the forces are.

use frc_geometry::Body;
use frc_geometry::protocol::{Curve as Edge, Surface};
use frc_model::math::{Vec3, cross, dot, length, sub};
use frc_model::sketch::{Curve, CurveKind, Point, Sketch};
use frc_model::{FeatureKind, Frame, Mode};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ribs {
    /// Equal triangles
    #[default]
    Even,
    /// From hole to hole and to the border
    Holes,
    /// Equal hexagons
    Honeycomb,
    /// Round holes in the same places
    Round,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pattern {
    #[serde(default)]
    pub ribs: Ribs,
    /// Material that stays around every edge
    pub margin: f64,
    /// Width between two pockets
    pub rib: f64,
    /// Side of the triangles, from the middle of a rib to the middle of the next one. Hexagons and round holes are 2/3 of
    /// it apart, so all patterns have pockets of about the same area.
    pub side: f64,
    /// Radius of the corners, not less than the one of the tool
    pub radius: f64,
    /// Material that stays around a hole of the face, if it is not the margin. Only for ribs between holes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pad: Option<f64>,
}

type P2 = [f64; 2];
type Triangle = [P2; 3];
type Outline = Vec<P2>;

/// Middle and radius
type Hole = (P2, f64);

/// More pockets make the part slow
const MOST: usize = 300;
/// Places of the pattern that are tried in each direction
const TRIES: usize = 6;

fn minus(a: P2, b: P2) -> P2 {
    [a[0] - b[0], a[1] - b[1]]
}

fn turn(a: P2, b: P2) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

fn to_segment(p: P2, [a, b]: [P2; 2]) -> f64 {
    let (d, v) = (minus(b, a), minus(p, a));
    let l2 = d[0] * d[0] + d[1] * d[1];
    let t = if l2 > 0.0 { ((v[0] * d[0] + v[1] * d[1]) / l2).clamp(0.0, 1.0) } else { 0.0 };
    (v[0] - t * d[0]).hypot(v[1] - t * d[1])
}

fn between([a, b]: [P2; 2], [c, d]: [P2; 2]) -> f64 {
    let side = |a, b, p| turn(minus(b, a), minus(p, a));
    if side(a, b, c) * side(a, b, d) < 0.0 && side(c, d, a) * side(c, d, b) < 0.0 {
        return 0.0;
    }
    to_segment(a, [c, d]).min(to_segment(b, [c, d])).min(to_segment(c, [a, b])).min(to_segment(d, [a, b]))
}

/// Edge of the part on the plane, and how far its straight pieces are from the real curve
struct Wall {
    line: [P2; 2],
    slack: f64,
}

struct Side {
    /// Looks into the part
    frame: Frame,
    /// All edges, also the ones that are deeper
    walls: Vec<Wall>,
    /// The edges of the face itself
    outline: Vec<[P2; 2]>,
    /// Round holes in the face
    holes: Vec<Hole>,
    depth: f64,
}

fn side(body: &Body, face: Option<usize>) -> Result<Side, String> {
    let flat = |i: usize| match body.solid.faces.get(i)?.surface {
        Surface::Plane { center, normal, x } => Some((center, normal, x)),
        _ => None,
    };
    let largest = || (0..body.solid.faces.len()).filter(|i| flat(*i).is_some()).max_by(|a, b| body.solid.faces[*a].area.total_cmp(&body.solid.faces[*b].area));
    let (origin, normal, x) = face.or_else(largest).and_then(flat).ok_or("the part has no flat face for this")?;
    let frame = Frame { origin, z: normal.map(|v| -v), x };
    let y = cross(frame.z, x);
    let flatten = |p: Vec3| [dot(sub(p, origin), x), dot(sub(p, origin), y)];
    let (mut walls, mut outline, mut holes, mut depth) = (vec![], vec![], vec![], 0.0f64);
    for (edge, points) in body.solid.edges.iter().zip(body.edge_lines()) {
        let points: Vec<Vec3> = points.iter().map(|p| p.map(f64::from)).collect();
        let on_face = points.iter().all(|p| dot(sub(*p, origin), normal).abs() < 1e-3);
        if on_face
            && let Edge::Circle { center, radius, .. } = edge.curve
            && points.first().zip(points.last()).is_some_and(|(a, b)| length(sub(*a, *b)) < 1e-3)
        {
            holes.push((flatten(center), radius));
        }
        for w in points.windows(2) {
            let slack = match edge.curve {
                Edge::Circle { center, radius, .. } => {
                    let middle = std::array::from_fn(|i| (w[0][i] + w[1][i]) / 2.0);
                    (radius - length(sub(middle, center))).max(0.0)
                }
                _ => 0.0,
            };
            let line = [flatten(w[0]), flatten(w[1])];
            walls.push(Wall { line, slack });
            if on_face {
                outline.push(line);
            }
        }
        depth = points.iter().map(|p| dot(sub(*p, origin), frame.z)).fold(depth, f64::max);
    }
    // A circle around everything is the border of a round plate
    holes.retain(|(c, r): &Hole| !outline.iter().flatten().all(|q: &P2| (q[0] - c[0]).hypot(q[1] - c[1]) < r + 0.01));
    Ok(Side { frame, walls, outline, holes, depth })
}

impl Side {
    /// `core` is the pocket without its round border of the width `away - margin`
    fn free(&self, core: &[P2], away: f64) -> bool {
        let sides: Vec<[P2; 2]> = sides(core).collect();
        let within = |p: P2| sides.iter().all(|[a, b]| turn(minus(*b, *a), minus(p, *a)) >= 0.0);
        let far = |w: &Wall| !within(w.line[0]) && sides.iter().all(|s| between(*s, w.line) >= away + w.slack);
        // A line from the corner to the right crosses the outline an odd number of times
        let [x, y] = core[0];
        let crosses = |[a, b]: &[P2; 2]| (a[1] > y) != (b[1] > y) && x < a[0] + (y - a[1]) / (b[1] - a[1]) * (b[0] - a[0]);
        self.outline.iter().filter(|l| crosses(l)).count() % 2 == 1 && self.walls.iter().all(far)
    }
}

/// The three corners, counter-clockwise, moved to the inside by `inset`
fn triangle(at: P2, side: f64, up: bool, turned: bool, inset: f64) -> Triangle {
    let high = side * 3f64.sqrt() / 2.0;
    let points = if up { [[0.0, 0.0], [side, 0.0], [side / 2.0, high]] } else { [[side, 0.0], [side * 1.5, high], [side / 2.0, high]] };
    let middle: P2 = std::array::from_fn(|i| points.iter().map(|p| p[i]).sum::<f64>() / 3.0);
    let scale = 1.0 - inset / (high / 3.0);
    let mut corners = points.map(|p| std::array::from_fn(|i| at[i] + middle[i] + (p[i] - middle[i]) * scale));
    if turned {
        corners = corners.map(|[x, y]: P2| [-y, x]);
    }
    corners
}

/// A regular shape with `n` corners, `inner` from the middle to its sides
fn regular(at: P2, inner: f64, n: usize, turned: bool) -> Outline {
    let step = std::f64::consts::TAU / n as f64;
    let out = inner / (step / 2.0).cos();
    let corner = |i: usize| {
        let (sin, cos) = (step * i as f64 + step / 2.0).sin_cos();
        let [x, y] = [at[0] + out * cos, at[1] + out * sin];
        if turned { [-y, x] } else { [x, y] }
    };
    (0..n).map(corner).collect()
}

fn circles(middles: &[P2], radius: f64) -> Sketch {
    let mut s = Sketch::default();
    for (i, [x, y]) in middles.iter().enumerate() {
        let id = 2 * i as u32 + 1;
        s.points.push(Point { id, x: *x, y: *y });
        s.curves.push(Curve { id: id + 1, kind: CurveKind::Circle { center: id, radius }, construction: false });
    }
    s
}

/// Straight sides, with an arc around each corner
fn draw(cores: &[impl AsRef<[P2]>], radius: f64) -> Sketch {
    let mut s = Sketch::default();
    let mut id = 0;
    let mut next = || {
        id += 1;
        id
    };
    for core in cores {
        let core = core.as_ref();
        let n = core.len();
        let mut ends = vec![];
        for i in 0..n {
            let [before, p, after] = [core[(i + n - 1) % n], core[i], core[(i + 1) % n]];
            // The outside is on the right of each side
            let out = |a: P2, b: P2| {
                let d = minus(b, a);
                let l = d[0].hypot(d[1]);
                [p[0] + d[1] / l * radius, p[1] - d[0] / l * radius]
            };
            let mut put = |[x, y]: P2| {
                let id = next();
                s.points.push(Point { id, x, y });
                id
            };
            let (center, a, b) = (put(p), put(out(before, p)), put(out(p, after)));
            s.curves.push(Curve { id: next(), kind: CurveKind::Arc { center, a, b }, construction: false });
            ends.push((a, b));
        }
        for i in 0..n {
            s.curves.push(Curve { id: next(), kind: CurveKind::Line { a: ends[i].1, b: ends[(i + 1) % n].0 }, construction: false });
        }
    }
    s
}

/// The part of a convex shape where `n · x` is `d` or more
fn clip(shape: &[P2], n: P2, d: f64) -> Vec<P2> {
    let over = |p: P2| n[0] * p[0] + n[1] * p[1] - d;
    let mut out = vec![];
    for (i, a) in shape.iter().enumerate() {
        let b = shape[(i + 1) % shape.len()];
        let (u, v) = (over(*a), over(b));
        if u >= 0.0 {
            out.push(*a);
        }
        if (u >= 0.0) != (v >= 0.0) {
            out.push(std::array::from_fn(|k| a[k] + (b[k] - a[k]) * u / (u - v)));
        }
    }
    out
}

fn foot(p: P2, [a, b]: [P2; 2]) -> P2 {
    let (d, v) = (minus(b, a), minus(p, a));
    let l2 = d[0] * d[0] + d[1] * d[1];
    let t = if l2 > 0.0 { ((v[0] * d[0] + v[1] * d[1]) / l2).clamp(0.0, 1.0) } else { 0.0 };
    [a[0] + t * d[0], a[1] + t * d[1]]
}

fn sides(shape: &[P2]) -> impl Iterator<Item = [P2; 2]> {
    shape.iter().enumerate().map(|(i, a)| [*a, shape[(i + 1) % shape.len()]])
}

/// Cuts a convex shape until it is `away` from the line. Both are convex, so one straight cut at the nearest place is enough.
fn keep_away(shape: Vec<P2>, line: [P2; 2], away: f64) -> Vec<P2> {
    if shape.len() < 3 {
        return vec![];
    }
    let mut near = (f64::MAX, [0.0; 2], [0.0; 2]);
    for s in sides(&shape) {
        if between(s, line) == 0.0 {
            return vec![];
        }
        let pairs = s.map(|p| (p, foot(p, line))).into_iter().chain(line.map(|q| (foot(q, s), q)));
        for (p, q) in pairs {
            let d = minus(p, q);
            let l = d[0].hypot(d[1]);
            if l < near.0 {
                near = (l, p, q);
            }
        }
    }
    let (l, p, q) = near;
    // The line can be completely inside
    let within = sides(&shape).all(|[a, b]| turn(minus(b, a), minus(line[0], a)) >= 0.0);
    if within || l < 1e-9 {
        return vec![];
    }
    if l >= away {
        return shape;
    }
    let n = [(p[0] - q[0]) / l, (p[1] - q[1]) / l];
    clip(&shape, n, n[0] * q[0] + n[1] * q[1] + away)
}

/// Triangles between points, so that no point is in the circle of a triangle (Delaunay). Counter-clockwise.
fn mesh(points: &[P2]) -> Vec<[usize; 3]> {
    let n = points.len();
    // Points of an even grid are on common circles; a movement of some micrometres decides
    let mut p: Vec<P2> = points.iter().enumerate().map(|(i, q)| [q[0] + (i as f64 * 0.618).fract() * 2e-3, q[1] + (i as f64 * 0.755).fract() * 2e-3]).collect();
    let far = 1e3 + 50.0 * points.iter().flatten().fold(0.0f64, |m, v| m.max(v.abs()));
    p.extend([[-far, -far], [far, -far], [0.0, far]]);
    let circle = |t: [usize; 3]| -> (P2, f64) {
        let (a, b, c) = (p[t[0]], minus(p[t[1]], p[t[0]]), minus(p[t[2]], p[t[0]]));
        let d = 2.0 * turn(b, c);
        let (bb, cc) = (b[0] * b[0] + b[1] * b[1], c[0] * c[0] + c[1] * c[1]);
        let m = [(c[1] * bb - b[1] * cc) / d, (b[0] * cc - c[0] * bb) / d];
        ([a[0] + m[0], a[1] + m[1]], m[0] * m[0] + m[1] * m[1])
    };
    let first = [n, n + 1, n + 2];
    let mut all = vec![(first, circle(first))];
    for (i, q) in p[..n].iter().enumerate() {
        let (hit, rest): (Vec<_>, Vec<_>) = all.into_iter().partition(|(_, (c, r2))| (q[0] - c[0]).powi(2) + (q[1] - c[1]).powi(2) < *r2);
        all = rest;
        let edges: Vec<[usize; 2]> = hit.iter().flat_map(|(t, _)| [[t[0], t[1]], [t[1], t[2]], [t[2], t[0]]]).collect();
        for [a, b] in edges.iter().filter(|[a, b]| !edges.contains(&[*b, *a])) {
            let t = [*a, *b, i];
            all.push((t, circle(t)));
        }
    }
    all.into_iter().map(|t| t.0).filter(|t| t.iter().all(|i| *i < n)).collect()
}

/// Corners that change the shape by less than a quarter of a millimetre go away; this makes a pocket only smaller
fn simpler(mut shape: Vec<P2>) -> Vec<P2> {
    while shape.len() > 3 {
        let n = shape.len();
        let height = |i: usize| to_segment(shape[i], [shape[(i + n - 1) % n], shape[(i + 1) % n]]);
        let Some((i, h)) = (0..n).map(|i| (i, height(i))).min_by(|a, b| a.1.total_cmp(&b.1)) else { break };
        if h > 0.25 {
            break;
        }
        shape.remove(i);
    }
    shape
}

fn area(shape: &[P2]) -> f64 {
    sides(shape).map(|[a, b]| turn(a, b)).sum::<f64>() / 2.0
}

/// Pockets between ribs that go from hole to hole
fn between_holes(s: &Side, p: &Pattern) -> Vec<Vec<P2>> {
    let hole_wall = |l: &[P2; 2]| s.holes.iter().any(|(c, r)| l.iter().all(|q| ((q[0] - c[0]).hypot(q[1] - c[1]) - r).abs() < 0.01));
    let border: Vec<[P2; 2]> = s.outline.iter().filter(|l| !hole_wall(l)).copied().collect();
    let apart = |a: P2, b: P2| (a[0] - b[0]).hypot(a[1] - b[1]);
    let mut nodes: Vec<P2> = s.holes.iter().map(|h| h.0).collect();
    // Corners of the border first, then points along the long sides
    let mut ends: Vec<[P2; 2]> = border.clone();
    ends.sort_by(|a, b| apart(b[0], b[1]).total_cmp(&apart(a[0], a[1])));
    let own = nodes.len();
    let free = |nodes: &[P2], q: P2, d: f64| nodes[own..].iter().all(|n| apart(*n, q) >= d);
    for q in ends.iter().flatten() {
        if free(&nodes, *q, p.side * 0.5) {
            nodes.push(*q);
        }
    }
    for [a, b] in &ends {
        let n = (apart(*a, *b) / p.side).round() as usize;
        for i in 1..n {
            let q = std::array::from_fn(|k| a[k] + (b[k] - a[k]) * i as f64 / n as f64);
            if free(&nodes, q, p.side * 0.5) {
                nodes.push(q);
            }
        }
    }
    let inside = |[x, y]: P2| s.outline.iter().filter(|[a, b]| (a[1] > y) != (b[1] > y) && x < a[0] + (y - a[1]) / (b[1] - a[1]) * (b[0] - a[0])).count() % 2 == 1;
    let (mut low, mut high) = ([f64::MAX; 2], [f64::MIN; 2]);
    for q in border.iter().flatten() {
        (low, high) = (std::array::from_fn(|i| low[i].min(q[i])), std::array::from_fn(|i| high[i].max(q[i])));
    }
    // Even points where no hole is near
    let (columns, rows) = (((high[0] - low[0]) / p.side).round().max(1.0), ((high[1] - low[1]) / (p.side * 0.866)).round().max(1.0));
    for j in 0..=rows as usize {
        for i in 0..=columns as usize {
            let q = [low[0] + (i as f64 + (j % 2) as f64 / 2.0) * (high[0] - low[0]) / columns, low[1] + j as f64 * (high[1] - low[1]) / rows];
            if inside(q) && border.iter().all(|l| to_segment(q, *l) > p.side * 0.45) && nodes.iter().all(|n| apart(*n, q) > p.side * 0.6) {
                nodes.push(q);
            }
        }
    }

    let pad = p.pad.unwrap_or(p.margin);
    let least = (p.side * p.side * 0.06).max(40.0);
    let pocket = |t: [usize; 3]| -> Option<Vec<P2>> {
        let corners = t.map(|i| nodes[i]);
        let middle = std::array::from_fn(|k| corners.iter().map(|c| c[k]).sum::<f64>() / 3.0);
        if area(&corners) < 1.0 || !inside(middle) && s.holes.iter().all(|(c, r)| apart(*c, middle) > *r) {
            return None;
        }
        let mut shape = corners.to_vec();
        for [a, b] in sides(&corners) {
            let l = apart(a, b);
            let n = [(a[1] - b[1]) / l, (b[0] - a[0]) / l];
            shape = clip(&shape, n, n[0] * a[0] + n[1] * a[1] + p.rib / 2.0 + p.radius);
        }
        for (c, r) in &s.holes {
            shape = keep_away(shape, [*c, *c], r + pad + p.radius);
        }
        for w in s.walls.iter().filter(|w| !hole_wall(&w.line)) {
            shape = keep_away(shape, w.line, p.margin + p.radius + w.slack);
        }
        let shape = simpler(shape);
        // With its round border. A small or a thin pocket is much work and saves nothing.
        let whole = |s: &[P2]| area(s) + sides(s).map(|[a, b]| apart(a, b)).sum::<f64>() * p.radius + std::f64::consts::PI * p.radius * p.radius;
        (shape.len() > 2 && area(&shape) > 1.0 && sides(&shape).all(|[a, b]| apart(a, b) > 0.05) && whole(&shape) >= least).then_some(shape)
    };
    mesh(&nodes).into_iter().filter_map(pocket).collect()
}

/// The flat face of a body at a place that was stored before; the numbers of the faces change with every step
pub fn face_at(body: &Body, center: Vec3, normal: Vec3) -> Option<usize> {
    let same = |s: &Surface| matches!(s, Surface::Plane { center: c, normal: n, .. } if dot(*n, normal) > 0.9999 && dot(sub(*c, center), normal).abs() < 0.01);
    (0..body.solid.faces.len()).filter(|i| same(&body.solid.faces[*i].surface)).max_by(|a, b| body.solid.faces[*a].area.total_cmp(&body.solid.faces[*b].area))
}

/// Middle and direction of a flat face; `None` takes the largest one
pub fn place_of(body: &Body, face: Option<usize>) -> Option<(Vec3, Vec3)> {
    let flat = |i: usize| match body.solid.faces.get(i)?.surface {
        Surface::Plane { center, normal, .. } => Some((center, normal)),
        _ => None,
    };
    let largest = || (0..body.solid.faces.len()).filter(|i| flat(*i).is_some()).max_by(|a, b| body.solid.faces[*a].area.total_cmp(&body.solid.faces[*b].area));
    face.or_else(largest).and_then(flat)
}

/// A cut with the pockets, and their number. `face` is the side to use; `None` takes the largest one.
pub fn lighten(body: &Body, face: Option<usize>, p: &Pattern) -> Result<(FeatureKind, usize), String> {
    if ![p.margin, p.rib, p.side, p.radius, p.pad.unwrap_or(1.0)].iter().all(|v| v.is_finite() && *v > 0.0) {
        return Err("the sizes must be larger than zero".into());
    }
    let inset = p.rib / 2.0 + p.radius;
    // Hexagons and round holes stand in rows as the triangles do, but closer
    let cells = matches!(p.ribs, Ribs::Honeycomb | Ribs::Round);
    let pitch = if cells { p.side / 1.5 } else { p.side };
    // The middle of a pocket is this far from its sides
    let inner = if cells { pitch / 2.0 } else { p.side * 3f64.sqrt() / 6.0 };
    if inset + 0.5 > inner {
        return Err("the pockets are too small for the rib and the radius".into());
    }
    let s = side(body, face)?;
    let (mut low, mut high) = ([f64::MAX; 2], [f64::MIN; 2]);
    for q in s.outline.iter().flatten() {
        for i in 0..2 {
            (low[i], high[i]) = (low[i].min(q[i]), high[i].max(q[i]));
        }
    }
    let row = pitch * 3f64.sqrt() / 2.0;
    if s.outline.is_empty() || (high[0] - low[0]) * (high[1] - low[1]) / (pitch * row / 2.0) > 4.0 * MOST as f64 {
        return Err("the pockets are too small for this part".into());
    }
    // A little longer on both ends, so no thin skin stays
    let cut = |sketch| {
        let origin = std::array::from_fn(|i| s.frame.origin[i] - s.frame.z[i]);
        FeatureKind::Extrude { frame: Frame { origin, ..s.frame }, sketch, depth: s.depth + 2.0, symmetric: false, mode: Mode::Cut }
    };
    if p.ribs == Ribs::Holes {
        if s.holes.len() > MOST {
            return Err("the face has too many holes for this".into());
        }
        let found = between_holes(&s, p);
        return match found.len() {
            0 => Err("no pocket has space; make the ribs or the margin smaller".into()),
            n if n > MOST => Err("the pockets are too small for this part".into()),
            n => Ok((cut(draw(&found, p.radius)), n)),
        };
    }
    let mut best: Vec<Outline> = vec![];
    for turned in [false, true] {
        // The pattern before it is turned: x = y, y = -x
        let (from, to) = if turned { ([low[1], -high[0]], [high[1], -low[0]]) } else { (low, high) };
        let (columns, rows) = (((to[0] - from[0]) / pitch) as i32 + 2, ((to[1] - from[1]) / row) as i32 + 1);
        for t in 0..TRIES * TRIES {
            let shift = [(t % TRIES) as f64 / TRIES as f64 * pitch, (t / TRIES) as f64 / TRIES as f64 * row];
            let mut found = vec![];
            for j in -1..=rows {
                for i in -2..=columns {
                    let odd = j.rem_euclid(2) as f64 / 2.0;
                    let at = [from[0] + shift[0] + (i as f64 + odd) * pitch, from[1] + shift[1] + j as f64 * row];
                    let cores = match p.ribs {
                        Ribs::Honeycomb => vec![regular(at, inner - inset, 6, turned)],
                        // Many corners on the circle stand for it
                        Ribs::Round => vec![regular(at, inner - p.rib / 2.0, 16, turned)],
                        _ => [true, false].map(|up| triangle(at, p.side, up, turned, inset).to_vec()).into(),
                    };
                    let away = if p.ribs == Ribs::Round { p.margin } else { p.margin + p.radius };
                    found.extend(cores.into_iter().filter(|c| s.free(c, away)));
                }
            }
            if found.len() > best.len() {
                best = found;
            }
        }
    }
    match best.len() {
        0 => Err("no pocket has space; make the pockets or the margin smaller".into()),
        n if n > MOST => Err("the pockets are too small for this part".into()),
        n if p.ribs == Ribs::Round => {
            let middles: Vec<P2> = best.iter().map(|c| std::array::from_fn(|i| c.iter().map(|q| q[i]).sum::<f64>() / c.len() as f64)).collect();
            Ok((cut(circles(&middles, inner - p.rib / 2.0)), n))
        }
        n => Ok((cut(draw(&best, p.radius)), n)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pocket_has_round_corners_and_the_right_area() {
        let core = triangle([0.0, 0.0], 60.0, true, false, 3.0 + 4.0);
        // The side gets shorter by 2 √3 for each millimetre
        let side = (core[1][0] - core[0][0]).abs();
        assert!((side - (60.0 - 2.0 * 3f64.sqrt() * 7.0)).abs() < 1e-9);
        assert_eq!(draw(&[core], 4.0).regions().unwrap().len(), 1);
        for (up, turned) in [(true, true), (false, false), (false, true)] {
            let c = triangle([5.0, 5.0], 60.0, up, turned, 7.0);
            assert!(turn(minus(c[1], c[0]), minus(c[2], c[0])) > 0.0);
        }
    }

    #[test]
    fn a_shape_goes_away_from_a_point() {
        let square = vec![[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]];
        let cut = keep_away(square.clone(), [[-1.0, 5.0]; 2], 3.0);
        assert!((area(&cut) - 80.0).abs() < 1e-9);
        assert_eq!(keep_away(square.clone(), [[-5.0, 5.0]; 2], 3.0), square);
        assert!(keep_away(square, [[5.0, 5.0]; 2], 3.0).is_empty());
    }

    #[test]
    fn the_mesh_covers_a_grid_once() {
        let points: Vec<P2> = (0..30).map(|i| [(i % 6) as f64 * 10.0, (i / 6) as f64 * 10.0]).collect();
        let all = mesh(&points);
        assert_eq!(all.len(), 40);
        assert!((all.iter().map(|t| area(&t.map(|i| points[i]))).sum::<f64>() - 2000.0).abs() < 1e-6);
    }

    #[test]
    fn distance_of_two_lines() {
        assert_eq!(between([[0.0, 0.0], [10.0, 0.0]], [[5.0, -1.0], [5.0, 1.0]]), 0.0);
        assert_eq!(between([[0.0, 0.0], [10.0, 0.0]], [[13.0, 4.0], [20.0, 4.0]]), 5.0);
    }
}
