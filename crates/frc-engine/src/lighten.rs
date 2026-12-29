//! Lighter plates and tubes: triangular pockets through the part, with ribs between them. Every edge of the part keeps the
//! margin, so holes, sides and what is on the back stay as they are.

use frc_geometry::Body;
use frc_geometry::protocol::{Curve as Edge, Surface};
use frc_model::math::{Vec3, cross, dot, length, sub};
use frc_model::sketch::{Curve, CurveKind, Point, Sketch};
use frc_model::{FeatureKind, Frame, Mode};
use serde::Deserialize;

#[derive(Clone, Copy, Debug, Deserialize)]
pub struct Pattern {
    /// Material that stays around every edge
    pub margin: f64,
    /// Width between two pockets
    pub rib: f64,
    /// Side of the triangles, from the middle of a rib to the middle of the next one
    pub side: f64,
    /// Radius of the corners, not less than the one of the tool
    pub radius: f64,
}

type P2 = [f64; 2];
type Triangle = [P2; 3];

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
    let (mut walls, mut outline, mut depth) = (vec![], vec![], 0.0f64);
    for (edge, points) in body.solid.edges.iter().zip(body.edge_lines()) {
        let points: Vec<Vec3> = points.iter().map(|p| p.map(f64::from)).collect();
        let on_face = points.iter().all(|p| dot(sub(*p, origin), normal).abs() < 1e-3);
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
    Ok(Side { frame, walls, outline, depth })
}

impl Side {
    /// `core` is the pocket without its round border of the width `away - margin`
    fn free(&self, core: &Triangle, away: f64) -> bool {
        let sides = [[core[0], core[1]], [core[1], core[2]], [core[2], core[0]]];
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

/// Straight sides, with an arc around each corner
fn draw(cores: &[Triangle], radius: f64) -> Sketch {
    let mut s = Sketch::default();
    let mut id = 0;
    let mut next = || {
        id += 1;
        id
    };
    for core in cores {
        let mut ends = vec![];
        for i in 0..3 {
            let [before, p, after] = [core[(i + 2) % 3], core[i], core[(i + 1) % 3]];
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
        for i in 0..3 {
            s.curves.push(Curve { id: next(), kind: CurveKind::Line { a: ends[i].1, b: ends[(i + 1) % 3].0 }, construction: false });
        }
    }
    s
}

/// A cut with the pockets, and their number. `face` is the side to use; `None` takes the largest one.
pub fn lighten(body: &Body, face: Option<usize>, p: &Pattern) -> Result<(FeatureKind, usize), String> {
    if ![p.margin, p.rib, p.side, p.radius].iter().all(|v| v.is_finite() && *v > 0.0) {
        return Err("the sizes must be larger than zero".into());
    }
    let inset = p.rib / 2.0 + p.radius;
    // The middle of a triangle is this far from its sides
    if inset + 0.5 > p.side * 3f64.sqrt() / 6.0 {
        return Err("the triangles are too small for the rib and the radius".into());
    }
    let s = side(body, face)?;
    let (mut low, mut high) = ([f64::MAX; 2], [f64::MIN; 2]);
    for q in s.outline.iter().flatten() {
        for i in 0..2 {
            (low[i], high[i]) = (low[i].min(q[i]), high[i].max(q[i]));
        }
    }
    let row = p.side * 3f64.sqrt() / 2.0;
    if s.outline.is_empty() || (high[0] - low[0]) * (high[1] - low[1]) / (p.side * row / 2.0) > 4.0 * MOST as f64 {
        return Err("the triangles are too small for this part".into());
    }
    let mut best: Vec<Triangle> = vec![];
    for turned in [false, true] {
        // The pattern before it is turned: x = y, y = -x
        let (from, to) = if turned { ([low[1], -high[0]], [high[1], -low[0]]) } else { (low, high) };
        let (columns, rows) = (((to[0] - from[0]) / p.side) as i32 + 2, ((to[1] - from[1]) / row) as i32 + 1);
        for t in 0..TRIES * TRIES {
            let shift = [(t % TRIES) as f64 / TRIES as f64 * p.side, (t / TRIES) as f64 / TRIES as f64 * row];
            let mut found = vec![];
            for j in -1..=rows {
                for i in -2..=columns {
                    let odd = j.rem_euclid(2) as f64 / 2.0;
                    let at = [from[0] + shift[0] + (i as f64 + odd) * p.side, from[1] + shift[1] + j as f64 * row];
                    let cores = [true, false].map(|up| triangle(at, p.side, up, turned, inset));
                    found.extend(cores.into_iter().filter(|c| s.free(c, p.margin + p.radius)));
                }
            }
            if found.len() > best.len() {
                best = found;
            }
        }
    }
    match best.len() {
        0 => Err("no pocket has space; make the triangles or the margin smaller".into()),
        n if n > MOST => Err("the triangles are too small for this part".into()),
        n => {
            // A little longer on both ends, so no thin skin stays
            let origin = std::array::from_fn(|i| s.frame.origin[i] - s.frame.z[i]);
            let frame = Frame { origin, ..s.frame };
            Ok((FeatureKind::Extrude { frame, sketch: draw(&best, p.radius), depth: s.depth + 2.0, symmetric: false, mode: Mode::Cut }, n))
        }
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
    fn distance_of_two_lines() {
        assert_eq!(between([[0.0, 0.0], [10.0, 0.0]], [[5.0, -1.0], [5.0, 1.0]]), 0.0);
        assert_eq!(between([[0.0, 0.0], [10.0, 0.0]], [[13.0, 4.0], [20.0, 4.0]]), 5.0);
    }
}
