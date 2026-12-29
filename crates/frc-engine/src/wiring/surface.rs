//! Places for wires on the faces of one part, in its own coordinates, and the ways between them. A wire lies a little above
//! the face. Holes that are large enough give a way through a plate.

use frc_geometry::Body;
use frc_geometry::protocol::Surface as Kind;
use frc_model::math::{Vec3, add, cross, dot, length, scale, sub, unit};
use std::collections::HashMap;

/// Distance of the middle of a wire from the face
pub const LIFT: f64 = 5.0;
/// Between two places on a face
pub const STEP: f64 = 38.0;
/// A narrower face carries no wire, but a wire can go over it, like over the edge of a plate
const NARROW: f64 = 11.0;
const SMALLEST_AREA: f64 = 60.0;
const SHORTEST: f64 = 30.0;
/// Faces of one part, the largest first
const FACES: usize = 100;
/// Something that is nearer in front of a face makes it an inner one, like the inside of a tube
const INSIDE: f64 = 150.0;
/// A hole for a wire with its grommet
pub const HOLE: f64 = 6.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub at: Vec3,
    pub out: Vec3,
    /// Along the face, the long side
    pub along: Vec3,
    /// To each side before the face ends
    pub room: f64,
    pub hole: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Link {
    pub a: u32,
    pub b: u32,
    /// Around the edge of the part
    pub corner: Option<Vec3>,
    /// Through a hole; something can be in it
    pub through: bool,
}

#[derive(Debug, Default)]
pub struct Surface {
    pub spots: Vec<Spot>,
    pub links: Vec<Link>,
}

/// Where a wire bends when it goes from the plane of one place to the plane of another one
pub fn corner(a: Vec3, na: Vec3, b: Vec3, nb: Vec3) -> Option<Vec3> {
    let c = dot(na, nb);
    if c.abs() > 0.8 {
        return None;
    }
    let way = unit(cross(na, nb))?;
    // The point on both planes that is nearest to the middle
    let middle = scale(add(a, b), 0.5);
    let (da, db) = (dot(sub(a, middle), na), dot(sub(b, middle), nb));
    let k = 1.0 - c * c;
    let p = add(middle, add(scale(na, (da - c * db) / k), scale(nb, (db - c * da) / k)));
    // It must not lie far behind one of the places
    let straight = length(sub(a, b));
    (length(sub(p, a)) + length(sub(p, b)) < 1.6 * straight + 4.0 && dot(way, way) > 0.0).then_some(p)
}

type P2 = [f64; 2];

fn within(t: &[P2; 3], p: P2) -> bool {
    let side = |a: P2, b: P2| (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
    let s = [side(t[0], t[1]), side(t[1], t[2]), side(t[2], t[0])];
    s.iter().all(|v| *v >= -1e-6) || s.iter().all(|v| *v <= 1e-6)
}

struct Plane {
    x: Vec3,
    y: Vec3,
    n: Vec3,
    origin: Vec3,
    flat: Vec<[P2; 3]>,
}

/// The directions of the longest side of the face
fn plane(points: &[[f32; 3]], triangles: &[[u32; 3]], normal: Vec3) -> Option<Plane> {
    let mut sides: HashMap<[u32; 2], u32> = HashMap::new();
    for t in triangles {
        for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
            *sides.entry([a.min(b), a.max(b)]).or_default() += 1;
        }
    }
    let p = |i: u32| points[i as usize].map(f64::from);
    let far = |s: &[u32; 2]| length(sub(p(s[0]), p(s[1])));
    let (long, _) = sides.iter().filter(|(_, n)| **n == 1).max_by(|a, b| far(a.0).total_cmp(&far(b.0)).then(b.0.cmp(a.0)))?;
    let x = unit(sub(p(long[1]), p(long[0])))?;
    // The same direction each time, not the one of the mesh
    let x = if x.iter().find(|v| v.abs() > 0.1).is_some_and(|v| *v < 0.0) { scale(x, -1.0) } else { x };
    let (origin, y) = (p(long[0]), cross(normal, x));
    let flat = triangles.iter().map(|t| t.map(|i| { let d = sub(p(i), origin); [dot(d, x), dot(d, y)] })).collect();
    Some(Plane { x, y, n: normal, origin, flat })
}

impl Surface {
    pub fn of(body: &Body) -> Surface {
        let mut out = Surface::default();
        let (points, triangles) = (body.positions(), body.triangles());
        let mut start = 0;
        let mut faces = vec![];
        for f in &body.solid.faces {
            let range = start..start + f.triangles as usize;
            start = range.end;
            match f.surface {
                Kind::Plane { normal, .. } if f.area > SMALLEST_AREA => faces.push((f.area, normal, range)),
                Kind::Cylinder { center, axis, radius, hole: true, .. } if radius >= HOLE && f.area < 2.0 * std::f64::consts::PI * radius * 30.0 => {
                    let along = triangles[range].iter().flatten().map(|i| dot(sub(points[*i as usize].map(f64::from), center), axis));
                    let (low, high) = along.fold((0.0f64, 0.0f64), |(l, h), v| (l.min(v), h.max(v)));
                    // A half of a hole gives the other half too, so only one of them is used
                    let same = |s: &Spot| s.hole && length(sub(s.at, add(center, scale(axis, high + LIFT)))) < 1.0;
                    if high - low > 0.5 && !out.spots.iter().any(same) {
                        let n = out.spots.len() as u32;
                        let side = frc_model::math::perpendicular(axis);
                        for (at, out_) in [(high + LIFT, axis), (low - LIFT, scale(axis, -1.0))] {
                            out.spots.push(Spot { at: add(center, scale(axis, at)), out: out_, along: side, room: radius, hole: true });
                        }
                        out.links.push(Link { a: n, b: n + 1, corner: None, through: true });
                    }
                }
                _ => {}
            }
        }
        let holes = out.spots.len();
        faces.sort_by(|a, b| b.0.total_cmp(&a.0));
        faces.truncate(FACES);
        let mut first = vec![];
        for (_, normal, range) in faces {
            first.push(out.spots.len());
            if let Some(p) = plane(&points, &triangles[range], normal) {
                out.face(body, &p);
            }
        }
        first.push(out.spots.len());
        out.around(body, &first, holes);
        out
    }

    fn face(&mut self, body: &Body, p: &Plane) {
        let (mut low, mut high) = ([f64::MAX; 2], [f64::MIN; 2]);
        for q in p.flat.iter().flatten() {
            for i in 0..2 {
                (low[i], high[i]) = (low[i].min(q[i]), high[i].max(q[i]));
            }
        }
        let size = [high[0] - low[0], high[1] - low[1]];
        let edge = size[1].min(size[0]) < NARROW;
        if size[1].max(size[0]) < SHORTEST {
            return;
        }
        let row = |i: usize| -> Vec<f64> {
            if size[i] < 60.0 && !(edge && size[i] > 45.0) {
                return vec![low[i] + size[i] / 2.0];
            }
            let parts = ((size[i] - 25.4) / STEP).ceil().max(1.0);
            (0..=parts as usize).map(|n| low[i] + 12.7 + (size[i] - 25.4) * n as f64 / parts).collect()
        };
        let on = |q: P2| p.flat.iter().any(|t| within(t, q));
        let at = |q: P2, up: f64| add(add(p.origin, scale(p.n, up)), add(scale(p.x, q[0]), scale(p.y, q[1])));
        let tree = body.tree();
        let inner = |q: P2| [[0.0, 0.0], [6.0, 0.0], [0.0, 6.0]].iter().any(|d| {
            let q = [q[0] + d[0], q[1] + d[1]];
            tree.blocks(at(q, 0.3), at(q, INSIDE))
        });
        let (rows, columns) = (row(1), row(0));
        let mut known: HashMap<(usize, usize), u32> = HashMap::new();
        for (j, y) in rows.iter().enumerate() {
            for (i, x) in columns.iter().enumerate() {
                // A little beside a hole
                let found = [[0.0, 0.0], [6.4, 0.0], [-6.4, 0.0], [0.0, 6.4], [0.0, -6.4]].iter().map(|d| [x + d[0], y + d[1]]).find(|q| on(*q));
                let Some(q) = found.filter(|q| !inner(*q)) else { continue };
                let room = if edge { 20.0 } else if rows.len() == 1 { size[1] / 2.0 } else { (y - low[1]).min(high[1] - y).max(12.7) };
                let me = self.spots.len() as u32;
                known.insert((i, j), me);
                self.spots.push(Spot { at: at(q, LIFT), out: p.n, along: p.x, room, hole: false });
                for before in [i.checked_sub(1).map(|i| (i, j)), j.checked_sub(1).map(|j| (i, j))].into_iter().flatten() {
                    if let Some(n) = known.get(&before).filter(|_| !edge) {
                        self.links.push(Link { a: *n, b: me, corner: None, through: false });
                    }
                }
            }
        }
    }

    /// Ways from each face to the others, around the edges and to the holes
    fn around(&mut self, body: &Body, first: &[usize], holes: usize) {
        let tree = body.tree();
        let faces: Vec<std::ops::Range<usize>> = first.windows(2).map(|w| w[0]..w[1]).collect();
        let mut links = vec![];
        let mut seen = std::collections::HashSet::new();
        for (f, from) in faces.iter().enumerate() {
            for (g, to) in faces.iter().enumerate() {
                if f == g {
                    continue;
                }
                for a in from.clone() {
                    let s = self.spots[a];
                    let near = to.clone().map(|b| (length(sub(self.spots[b].at, s.at)), b)).filter(|(d, _)| *d < 1.6 * STEP).min_by(|x, y| x.0.total_cmp(&y.0));
                    let Some((_, b)) = near else { continue };
                    if !seen.insert([a.min(b), a.max(b)]) {
                        continue;
                    }
                    let e = self.spots[b];
                    let bend = corner(s.at, s.out, e.at, e.out);
                    let free = match bend {
                        Some(c) => !tree.blocks(s.at, c) && !tree.blocks(c, e.at),
                        None => dot(s.out, e.out) > 0.0 && !tree.blocks(s.at, e.at),
                    };
                    if free {
                        links.push(Link { a: a as u32, b: b as u32, corner: bend, through: false });
                    }
                }
            }
        }
        for h in 0..holes {
            let s = self.spots[h];
            let mut near: Vec<(f64, usize)> = (holes..self.spots.len()).filter(|b| dot(self.spots[*b].out, s.out) > 0.9).map(|b| (length(sub(self.spots[b].at, s.at)), b)).filter(|(d, _)| *d < 1.6 * STEP).collect();
            near.sort_by(|a, b| a.0.total_cmp(&b.0));
            for (_, b) in near.into_iter().take(3).filter(|(_, b)| !tree.blocks(s.at, self.spots[*b].at)) {
                links.push(Link { a: h as u32, b: b as u32, corner: None, through: false });
            }
        }
        self.links.extend(links);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wire_bends_where_the_planes_meet() {
        // From the top of a box around its edge to the side
        let c = corner([80.0, 0.0, 5.0], [0.0, 0.0, 1.0], [105.0, 0.0, -20.0], [1.0, 0.0, 0.0]).unwrap();
        assert!(length(sub(c, [105.0, 0.0, 5.0])) < 1e-9, "{c:?}");
        assert_eq!(corner([0.0; 3], [0.0, 0.0, 1.0], [10.0, 0.0, 0.0], [0.0, 0.0, 1.0]), None);
    }
}
