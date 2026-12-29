//! Stress in a flat plate with its holes and pockets, by finite elements. In the plane: triangles with six nodes. Out of the
//! plane: the thin plate of Kirchhoff, with the conditions of Batoz (DKT). Small movements and a steady load; no impact, no
//! fatigue, no buckling, and the screws are not in it. So it is an estimate.

use crate::materials::Material;
use crate::solve::System;
use frc_geometry::Body;
use frc_geometry::protocol::Surface;
use frc_model::math::{Vec3, add, cross, dot, scale, sub};
use serde::Serialize;
use std::collections::HashMap;

type P = [f64; 2];

/// Side of a flat part: its outline and everything that is cut out of it
#[derive(Clone, Debug)]
pub struct Side {
    pub origin: Vec3,
    pub x: Vec3,
    pub normal: Vec3,
    pub thickness: f64,
    pub loops: Vec<Vec<P>>,
    /// Round loops: which one, middle and diameter
    pub holes: Vec<Hole>,
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct Hole {
    #[serde(skip)]
    pub outline: usize,
    pub at: P,
    pub diameter: f64,
}

fn far(a: P, b: P) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

fn area(l: &[P]) -> f64 {
    l.iter().zip(l.iter().cycle().skip(1)).map(|(a, b)| a[0] * b[1] - a[1] * b[0]).sum::<f64>() / 2.0
}

fn inside(loops: &[Vec<P>], p: P) -> bool {
    let mut odd = false;
    for l in loops {
        for (a, b) in l.iter().zip(l.iter().cycle().skip(1)) {
            if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0] {
                odd = !odd;
            }
        }
    }
    odd
}

fn to_piece(p: P, a: P, b: P) -> f64 {
    let d = [b[0] - a[0], b[1] - a[1]];
    let k = (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / (d[0] * d[0] + d[1] * d[1]).max(1e-30)).clamp(0.0, 1.0);
    far(p, [a[0] + k * d[0], a[1] + k * d[1]])
}

impl Side {
    /// The largest flat face of a part. An error for something that is not a plate.
    pub fn of(body: &Body) -> Result<Side, String> {
        let points = body.positions();
        let triangles = body.triangles();
        let mut from = 0;
        let mut best = None::<(f64, usize, usize, Vec3, Vec3, Vec3)>;
        for f in &body.solid.faces {
            let to = from + f.triangles as usize;
            if let Surface::Plane { center, normal, x } = f.surface
                && best.is_none_or(|b| f.area > b.0 * 1.0001)
            {
                best = Some((f.area, from, to, center, normal, x));
            }
            from = to;
        }
        let (size, from, to, origin, normal, x) = best.ok_or("the part has no flat face")?;
        let thickness = {
            let along = points.iter().map(|p| dot(sub(p.map(f64::from), origin), normal));
            along.clone().fold(f64::MIN, f64::max) - along.fold(f64::MAX, f64::min)
        };
        if !(thickness > 0.0) || (body.solid.volume / (size * thickness) - 1.0).abs() > 0.12 {
            return Err("the strength with holes is only calculated for a flat plate with one thickness".into());
        }
        if size.sqrt() < 3.0 * thickness {
            return Err("the part is too thick for the calculation of a plate".into());
        }
        let y = cross(normal, x);
        // Corners of the mesh can be double, so the place decides
        let cell = |i: u32| points[i as usize].map(|v| (f64::from(v) * 1e4).round() as i64);
        let flat = |i: u32| {
            let v = sub(points[i as usize].map(f64::from), origin);
            [dot(v, x), dot(v, y)]
        };
        // A side of only one triangle is on the outline
        let mut sides: HashMap<([i64; 3], [i64; 3]), (P, P)> = HashMap::new();
        for t in &triangles[from..to] {
            for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                if sides.remove(&(cell(b), cell(a))).is_none() {
                    sides.insert((cell(a), cell(b)), (flat(a), flat(b)));
                }
            }
        }
        let mut next: HashMap<[i64; 3], ([i64; 3], P)> = sides.iter().map(|((a, b), (p, _))| (*a, (*b, *p))).collect();
        let mut starts: Vec<[i64; 3]> = next.keys().copied().collect();
        starts.sort_unstable();
        let mut loops = vec![];
        for s in starts {
            let (mut l, mut at) = (vec![], s);
            while let Some((b, p)) = next.remove(&at) {
                l.push(p);
                at = b;
            }
            if l.len() > 2 {
                loops.push(l);
            }
        }
        loops.sort_by(|a, b| area(b).abs().total_cmp(&area(a).abs()));
        let holes = loops.iter().enumerate().skip(1).filter_map(|(n, l)| {
            let at = scale2(l.iter().fold([0.0; 2], |s, p| [s[0] + p[0], s[1] + p[1]]), 1.0 / l.len() as f64);
            let r = l.iter().map(|p| far(*p, at)).sum::<f64>() / l.len() as f64;
            (l.len() >= 8 && l.iter().all(|p| (far(*p, at) - r).abs() < 0.02 * r + 0.01)).then_some(Hole { outline: n, at, diameter: (r * 2e3).round() / 1e3 })
        }).collect();
        Ok(Side { origin, x, normal, thickness, loops, holes })
    }

    pub fn point(&self, p: P) -> Vec3 {
        add(self.origin, add(scale(self.x, p[0]), scale(cross(self.normal, self.x), p[1])))
    }
}

fn scale2(p: P, k: f64) -> P {
    [p[0] * k, p[1] * k]
}

/// Triangles with their corners against the clock
#[derive(Clone, Debug, Default)]
pub struct Mesh {
    pub nodes: Vec<P>,
    pub triangles: Vec<[usize; 3]>,
    /// Loop of a node on the outline
    pub edge: Vec<Option<usize>>,
}

/// More than 0 if `d` is in the circle through the corners
fn in_circle(a: P, b: P, c: P, d: P) -> f64 {
    let [ax, ay, bx, by, cx, cy] = [a[0] - d[0], a[1] - d[1], b[0] - d[0], b[1] - d[1], c[0] - d[0], c[1] - d[1]];
    (ax * ax + ay * ay) * (bx * cy - cx * by) - (bx * bx + by * by) * (ax * cy - cx * ay) + (cx * cx + cy * cy) * (ax * by - bx * ay)
}

/// Triangles of Delaunay
fn delaunay(points: &[P]) -> Vec<[usize; 3]> {
    let (mut low, mut high) = ([f64::MAX; 2], [f64::MIN; 2]);
    for p in points {
        for i in 0..2 {
            (low[i], high[i]) = (low[i].min(p[i]), high[i].max(p[i]));
        }
    }
    let (n, size) = (points.len(), far(low, high).max(1.0) * 50.0);
    let middle = [(low[0] + high[0]) / 2.0, (low[1] + high[1]) / 2.0];
    let mut all = points.to_vec();
    all.extend([[middle[0] - size, middle[1] - size], [middle[0] + size, middle[1] - size], [middle[0], middle[1] + size]]);
    let mut order: Vec<usize> = (0..n).collect();
    // From left to right, so a finished triangle is never looked at again
    order.sort_by(|a, b| points[*a][0].total_cmp(&points[*b][0]).then(points[*a][1].total_cmp(&points[*b][1])));
    let right = |t: &[usize; 3]| {
        let [a, b, c] = t.map(|i| all[i]);
        let d = 2.0 * ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]));
        let (e, f) = (far(a, b).powi(2), far(a, c).powi(2));
        let u = [((c[1] - a[1]) * e - (b[1] - a[1]) * f) / d, ((b[0] - a[0]) * f - (c[0] - a[0]) * e) / d];
        a[0] + u[0] + u[0].hypot(u[1])
    };
    let first = [n, n + 1, n + 2];
    let mut open = vec![(first, right(&first))];
    let mut done = vec![];
    for i in order {
        let p = all[i];
        let mut sides: Vec<(usize, usize)> = vec![];
        let mut k = 0;
        while k < open.len() {
            let (t, r) = open[k];
            if r < p[0] - 1e-6 {
                done.push(t);
                open.swap_remove(k);
            } else if in_circle(all[t[0]], all[t[1]], all[t[2]], p) > 0.0 {
                sides.extend([(t[0], t[1]), (t[1], t[2]), (t[2], t[0])]);
                open.swap_remove(k);
            } else {
                k += 1;
            }
        }
        for (a, b) in sides.iter().filter(|(a, b)| !sides.contains(&(*b, *a))) {
            let t = [*a, *b, i];
            if turn(all[*a], all[*b], p) > 1e-12 {
                open.push((t, right(&t)));
            }
        }
    }
    done.extend(open.into_iter().map(|t| t.0));
    done.retain(|t| t.iter().all(|i| *i < n));
    done
}

/// Twice the area
fn turn(a: P, b: P, c: P) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

/// Triangles for the area in the first loop without the others, small at the holes. `count` is the wanted number.
pub fn mesh(loops: &[Vec<P>], holes: &[Hole], count: usize) -> Result<Mesh, String> {
    let whole = area(&loops[0]).abs() - loops[1..].iter().map(|l| area(l).abs()).sum::<f64>();
    let most = (whole / count as f64 * 1.6).sqrt();
    let rims: Vec<(P, f64, f64)> = holes.iter().map(|h| (h.at, h.diameter / 2.0, most.min(h.diameter * 0.2))).collect();
    let size = |p: P| rims.iter().map(|(c, r, s)| s + 0.3 * (far(p, *c) - r).max(0.0)).fold(most, f64::min);
    // The outline: corners stay, and between them there are even pieces
    let mut rim: Vec<Vec<P>> = vec![];
    for l in loops {
        let n = l.len();
        let corner = |i: usize| {
            let (a, b, c) = (l[(i + n - 1) % n], l[i], l[(i + 1) % n]);
            let (u, v) = ([b[0] - a[0], b[1] - a[1]], [c[0] - b[0], c[1] - b[1]]);
            (u[0] * v[1] - u[1] * v[0]).atan2(u[0] * v[0] + u[1] * v[1]).abs() > 0.45
        };
        let mut corners: Vec<usize> = (0..n).filter(|i| corner(*i)).collect();
        if corners.is_empty() {
            corners.push(0);
        }
        let mut out = vec![];
        for (k, from) in corners.iter().enumerate() {
            let to = corners.get(k + 1).copied().unwrap_or(corners[0] + n);
            let line: Vec<P> = (*from..=to).map(|i| l[i % n]).collect();
            let long: f64 = line.windows(2).map(|w| far(w[0], w[1])).sum();
            // Number of pieces from the sizes along the line
            let wanted: f64 = line.windows(2).map(|w| {
                let parts = (far(w[0], w[1]) / most).ceil().max(1.0) as usize * 4;
                (0..parts).map(|i| (i as f64 + 0.5) / parts as f64).map(|q| far(w[0], w[1]) / parts as f64 / size([w[0][0] + q * (w[1][0] - w[0][0]), w[0][1] + q * (w[1][1] - w[0][1])])).sum::<f64>()
            }).sum();
            let least = if corners.len() == 1 { 8 } else { 1 };
            let pieces = (wanted.ceil() as usize).max(least);
            let (mut at, mut passed) = (0, 0.0);
            for i in 0..pieces {
                let want = long * i as f64 / pieces as f64;
                while passed + far(line[at], line[at + 1]) < want - 1e-9 {
                    passed += far(line[at], line[at + 1]);
                    at += 1;
                }
                let q = (want - passed) / far(line[at], line[at + 1]).max(1e-12);
                out.push([line[at][0] + q * (line[at + 1][0] - line[at][0]), line[at][1] + q * (line[at + 1][1] - line[at][1])]);
            }
        }
        rim.push(out);
    }
    // Inside: a net of squares, divided where the size is small
    let (mut low, mut high) = ([f64::MAX; 2], [f64::MIN; 2]);
    for p in &rim[0] {
        for i in 0..2 {
            (low[i], high[i]) = (low[i].min(p[i]), high[i].max(p[i]));
        }
    }
    let mut stack = vec![(low, (high[0] - low[0]).max(high[1] - low[1]))];
    let mut free = vec![];
    while let Some((at, side)) = stack.pop() {
        let middle = [at[0] + side / 2.0, at[1] + side / 2.0];
        let near = rims.iter().map(|(c, r, s)| s + 0.3 * (far(middle, *c) - r - side * 0.71).max(0.0)).fold(most, f64::min);
        if side > near * 1.15 {
            let h = side / 2.0;
            stack.extend([[0.0, 0.0], [h, 0.0], [0.0, h], [h, h]].map(|o| ([at[0] + o[0], at[1] + o[1]], h)));
        } else if at[0] < high[0] && at[1] < high[1] && inside(&rim, middle) {
            // A little beside a regular net, so no four points are on one circle
            let q = (middle[0] * 12.9898 + middle[1] * 78.233).sin() * 0.04 * side;
            free.push(([middle[0] + q, middle[1] - q * 0.7], size(middle)));
        }
    }
    for _ in 0..8 {
        let mut nodes = vec![];
        let mut edge = vec![];
        for (n, l) in rim.iter().enumerate() {
            nodes.extend(l);
            edge.extend(l.iter().map(|_| Some(n)));
        }
        let pieces: Vec<(P, P)> = rim.iter().flat_map(|l| l.iter().copied().zip(l.iter().copied().cycle().skip(1))).collect();
        let start = nodes.len();
        for (p, s) in &free {
            if pieces.iter().all(|(a, b)| to_piece(*p, *a, *b) > 0.55 * s.min(far(*a, *b).max(0.5 * s))) {
                nodes.push(*p);
                edge.push(None);
            }
        }
        let keep = |nodes: &[P], t: &[usize; 3]| {
            let [a, b, c] = t.map(|i| nodes[i]);
            turn(a, b, c) > 1e-6 * most * most && inside(&rim, [(a[0] + b[0] + c[0]) / 3.0, (a[1] + b[1] + c[1]) / 3.0])
        };
        let mut triangles = delaunay(&nodes);
        for _ in 0..3 {
            // Each free point goes to the middle of its neighbours
            let mut sum = vec![([0.0, 0.0], 0.0); nodes.len()];
            for t in triangles.iter().filter(|t| keep(&nodes, t)) {
                for k in 0..3 {
                    for j in [t[(k + 1) % 3], t[(k + 2) % 3]] {
                        let (s, w) = &mut sum[t[k]];
                        (s[0], s[1], *w) = (s[0] + nodes[j][0], s[1] + nodes[j][1], *w + 1.0);
                    }
                }
            }
            for i in start..nodes.len() {
                if sum[i].1 > 0.0 {
                    nodes[i] = scale2(sum[i].0, 1.0 / sum[i].1);
                }
            }
            triangles = delaunay(&nodes);
        }
        triangles.retain(|t| keep(&nodes, t));
        // Each piece of the outline must be the side of a triangle; if not, it is divided
        let used: std::collections::HashSet<(usize, usize)> = triangles.iter().flat_map(|t| [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])]).flat_map(|(a, b)| [(a, b), (b, a)]).collect();
        let (mut n, mut missing) = (0, false);
        let mut finer = vec![];
        for l in &rim {
            let mut out = vec![];
            for i in 0..l.len() {
                let j = (i + 1) % l.len();
                out.push(l[i]);
                if !used.contains(&(n + i, n + j)) {
                    missing = true;
                    out.push([(l[i][0] + l[j][0]) / 2.0, (l[i][1] + l[j][1]) / 2.0]);
                }
            }
            n += l.len();
            finer.push(out);
        }
        if !missing {
            return Ok(Mesh { nodes, triangles, edge });
        }
        rim = finer;
    }
    Err("the outline of the part is too fine for this calculation".into())
}

/// Movements that are held and forces, at the corners of the mesh. For each node: two in the plane, then the one out of it.
pub struct Load {
    pub held: Vec<[bool; 3]>,
    pub forces: Vec<Vec3>,
}

#[derive(Clone, Debug, Default)]
pub struct Stress {
    /// The larger one of both sides, by von Mises, for each corner
    pub mises: Vec<f64>,
    pub moved: Vec<Vec3>,
}

/// Slopes of the six shape functions: the corners, then the middles of the sides 0-1, 1-2 and 2-0
fn slopes(t: [P; 3], l: [f64; 3]) -> [P; 6] {
    let double = turn(t[0], t[1], t[2]);
    let g: [P; 3] = std::array::from_fn(|i| {
        let (b, c) = (t[(i + 1) % 3], t[(i + 2) % 3]);
        [(b[1] - c[1]) / double, (c[0] - b[0]) / double]
    });
    std::array::from_fn(|n| {
        std::array::from_fn(|x| {
            if n < 3 { (4.0 * l[n] - 1.0) * g[n][x] } else {
                let (i, j) = (n - 3, (n - 2) % 3);
                4.0 * (l[i] * g[j][x] + l[j] * g[i][x])
            }
        })
    })
}

/// Rows of the strain (xx, yy, xy) for each unknown of an element
type Strain = Vec<[f64; 3]>;

fn in_plane(t: [P; 3], l: [f64; 3]) -> Strain {
    slopes(t, l).iter().flat_map(|[x, y]| [[*x, 0.0, *y], [0.0, *y, *x]]).collect()
}

/// Curvature for the movement and the two slopes of each corner
fn bending(t: [P; 3], l: [f64; 3]) -> Strain {
    let s = slopes(t, l);
    (0..9).map(|k| {
        let (corner, what) = (k / 3, k % 3);
        // Slopes at the six nodes when only this unknown is 1
        let mut g = [[0.0; 2]; 6];
        if what > 0 {
            g[corner][what - 1] = 1.0;
        }
        for m in 0..3 {
            let (i, j) = (m, (m + 1) % 3);
            let long = far(t[i], t[j]);
            let d = [(t[j][0] - t[i][0]) / long, (t[j][1] - t[i][1]) / long];
            let w = |n: usize| f64::from(u8::from(n == corner && what == 0));
            let along = |n: usize| g[n][0] * d[0] + g[n][1] * d[1];
            let beside = |n: usize| -g[n][0] * d[1] + g[n][1] * d[0];
            // Along the side the movement is a cubic line, and beside it the slope is straight
            let (a, b) = (1.5 * (w(j) - w(i)) / long - 0.25 * (along(i) + along(j)), 0.5 * (beside(i) + beside(j)));
            g[3 + m] = [a * d[0] - b * d[1], a * d[1] + b * d[0]];
        }
        (0..6).fold([0.0; 3], |e, n| [e[0] + s[n][0] * g[n][0], e[1] + s[n][1] * g[n][1], e[2] + s[n][1] * g[n][0] + s[n][0] * g[n][1]])
    }).collect()
}

fn stiffness(strain: impl Fn([f64; 3]) -> Strain, d: [[f64; 3]; 3], area: f64) -> Vec<f64> {
    let mut k = vec![];
    // The middles of the sides are exact for a square
    for l in [[0.5, 0.5, 0.0], [0.0, 0.5, 0.5], [0.5, 0.0, 0.5]] {
        let b = strain(l);
        let n = b.len();
        k.resize(n * n, 0.0);
        for i in 0..n {
            let s: [f64; 3] = std::array::from_fn(|r| (0..3).map(|c| d[r][c] * b[i][c]).sum());
            for j in 0..n {
                k[i * n + j] += area / 3.0 * (0..3).map(|r| s[r] * b[j][r]).sum::<f64>();
            }
        }
    }
    k
}

/// `young` and results in MPa, everything else in mm and N
pub fn solve(m: &Mesh, thickness: f64, young: f64, poisson: f64, load: &Load) -> Result<Stress, String> {
    let n = m.nodes.len();
    let e = young / (1.0 - poisson * poisson);
    let law = [[e, e * poisson, 0.0], [e * poisson, e, 0.0], [0.0, 0.0, young / 2.0 / (1.0 + poisson)]];
    let times = |k: f64| law.map(|r| r.map(|v| v * k));
    let free = "the held holes do not hold the part; choose at least one more";
    let corners = |t: &[usize; 3]| t.map(|i| m.nodes[i]);
    let flat = load.forces.iter().any(|f| f[0] != 0.0 || f[1] != 0.0);
    let out = load.forces.iter().any(|f| f[2] != 0.0);
    // Stress of each side at the corners, as a mean of the triangles there
    let mut sums = vec![[[0.0; 3]; 2]; n];
    let mut weight = vec![0.0; n];
    let mut moved = vec![[0.0; 3]; n];
    let mut plane: Option<(Vec<[usize; 6]>, Vec<f64>)> = None;
    if flat {
        let mut middles: HashMap<(usize, usize), usize> = HashMap::new();
        let six: Vec<[usize; 6]> = m.triangles.iter().map(|t| {
            let mut middle = |a: usize, b: usize| {
                let next = n + middles.len();
                *middles.entry((a.min(b), a.max(b))).or_insert(next)
            };
            [t[0], t[1], t[2], middle(t[0], t[1]), middle(t[1], t[2]), middle(t[2], t[0])]
        }).collect();
        let count = n + middles.len();
        let mut held = vec![false; count * 2];
        for (i, h) in load.held.iter().enumerate() {
            (held[i * 2], held[i * 2 + 1]) = (h[0], h[1]);
        }
        for ((a, b), k) in &middles {
            // The middle of a held side is held too
            if m.edge[*a].is_some() && m.edge[*a] == m.edge[*b] {
                for x in 0..2 {
                    held[k * 2 + x] = load.held[*a][x] && load.held[*b][x];
                }
            }
        }
        let unknowns: Vec<Vec<usize>> = six.iter().map(|t| t.iter().flat_map(|i| [i * 2, i * 2 + 1]).collect()).collect();
        let mut system = System::new(count * 2, &unknowns, &held);
        for (t, u) in m.triangles.iter().zip(&unknowns) {
            let c = corners(t);
            system.add(u, &stiffness(|l| in_plane(c, l), times(thickness), turn(c[0], c[1], c[2]) / 2.0));
        }
        let mut f = vec![0.0; count * 2];
        for (i, v) in load.forces.iter().enumerate() {
            (f[i * 2], f[i * 2 + 1]) = (v[0], v[1]);
        }
        let x = system.factor().ok_or(free)?.solve(&f);
        for i in 0..n {
            (moved[i][0], moved[i][1]) = (x[i * 2], x[i * 2 + 1]);
        }
        plane = Some((six, x));
    }
    let mut bend: Option<Vec<f64>> = None;
    if out {
        let unknowns: Vec<Vec<usize>> = m.triangles.iter().map(|t| t.iter().flat_map(|i| [i * 3, i * 3 + 1, i * 3 + 2]).collect()).collect();
        let held: Vec<bool> = load.held.iter().flat_map(|h| [h[2], false, false]).collect();
        let mut system = System::new(n * 3, &unknowns, &held);
        for (t, u) in m.triangles.iter().zip(&unknowns) {
            let c = corners(t);
            system.add(u, &stiffness(|l| bending(c, l), times(thickness.powi(3) / 12.0), turn(c[0], c[1], c[2]) / 2.0));
        }
        let f: Vec<f64> = load.forces.iter().flat_map(|v| [v[2], 0.0, 0.0]).collect();
        let x = system.factor().ok_or(free)?.solve(&f);
        for i in 0..n {
            moved[i][2] = x[i * 3];
        }
        bend = Some(x);
    }
    for (k, t) in m.triangles.iter().enumerate() {
        let c = corners(t);
        let size = turn(c[0], c[1], c[2]);
        for (corner, i) in t.iter().enumerate() {
            let mut l = [0.0; 3];
            l[corner] = 1.0;
            let strain = |b: Strain, x: &mut dyn Iterator<Item = f64>| b.iter().zip(x).fold([0.0; 3], |s, (b, x)| std::array::from_fn(|r| s[r] + b[r] * x));
            let a = plane.as_ref().map_or([0.0; 3], |(six, x)| strain(in_plane(c, l), &mut six[k].iter().flat_map(|i| [x[i * 2], x[i * 2 + 1]])));
            let b = bend.as_ref().map_or([0.0; 3], |x| strain(bending(c, l), &mut t.iter().flat_map(|i| [x[i * 3], x[i * 3 + 1], x[i * 3 + 2]])));
            for (side, z) in [(0, thickness / 2.0), (1, -thickness / 2.0)] {
                let e: [f64; 3] = std::array::from_fn(|r| a[r] - z * b[r]);
                for r in 0..3 {
                    sums[*i][side][r] += size * (0..3).map(|c| law[r][c] * e[c]).sum::<f64>();
                }
            }
            weight[*i] += size;
        }
    }
    let mises = sums.iter().zip(&weight).map(|(s, w)| s.map(|[x, y, q]| (x * x - x * y + y * y + 3.0 * q * q).max(0.0).sqrt() / w.max(1e-12)).into_iter().fold(0.0, f64::max)).collect();
    Ok(Stress { mises, moved })
}

#[derive(Clone, Debug, Serialize)]
pub struct Answer {
    pub stress_mpa: f64,
    /// Place of the largest stress, on the side
    pub at: P,
    /// Yield strength divided by the largest stress, also at the walls of the holes
    pub safety: f64,
    pub deflection_mm: f64,
    /// A screw presses on the wall of the hole that has the most
    pub bearing_mpa: f64,
    pub yield_mpa: f64,
    pub nodes: Vec<P>,
    pub triangles: Vec<[usize; 3]>,
    pub stress: Vec<f64>,
}

/// Poisson's ratio of metals is from 0.27 to 0.34; the result changes by less than 2 %
const POISSON: f64 = 0.33;
const TRIANGLES: usize = 3000;

/// `held` and `loaded` are numbers in `side.holes`. `force` in N is for all loaded holes together: along X and Y of the side,
/// and out of it.
pub fn check(side: &Side, material: &Material, held: &[usize], loaded: &[usize], force: Vec3) -> Result<Answer, String> {
    let (young, strength) = material.stiffness_gpa.zip(material.yield_mpa).ok_or("the strength of this material is not known here")?;
    let hole = |list: &[usize]| list.iter().map(|n| side.holes.get(*n).copied()).collect::<Option<Vec<Hole>>>().ok_or("this hole does not exist");
    let (held, loaded) = (hole(held)?, hole(loaded)?);
    if held.is_empty() || loaded.is_empty() {
        return Err("choose the holes that are held and the holes with the load".into());
    }
    if !force.iter().all(|v| v.is_finite()) || force == [0.0; 3] {
        return Err("the force must be larger than zero".into());
    }
    let m = mesh(&side.loops, &side.holes, TRIANGLES)?;
    let mut load = Load { held: vec![[false; 3]; m.nodes.len()], forces: vec![[0.0; 3]; m.nodes.len()] };
    for (i, e) in m.edge.iter().enumerate() {
        if held.iter().any(|h| Some(h.outline) == *e) {
            load.held[i] = [true; 3];
        }
    }
    let flat = force[0].hypot(force[1]);
    for h in &loaded {
        let rim: Vec<usize> = (0..m.nodes.len()).filter(|i| m.edge[*i] == Some(h.outline)).collect();
        // The screw presses on the half of the wall that is in front of it, most in the middle
        let push: Vec<f64> = rim.iter().map(|i| if flat > 0.0 { (((m.nodes[*i][0] - h.at[0]) * force[0] + (m.nodes[*i][1] - h.at[1]) * force[1]) / flat).max(0.0) } else { 0.0 }).collect();
        let sum: f64 = push.iter().sum();
        for (i, p) in rim.iter().zip(&push) {
            let k = if sum > 0.0 { p / sum } else { 0.0 } / loaded.len() as f64;
            load.forces[*i] = add(load.forces[*i], [force[0] * k, force[1] * k, force[2] / (rim.len() * loaded.len()) as f64]);
        }
    }
    let s = solve(&m, side.thickness, young * 1e3, POISSON, &load)?;
    let (most, stress_mpa) = s.mises.iter().copied().enumerate().max_by(|a, b| a.1.total_cmp(&b.1)).ok_or("the part is empty")?;
    let bearing_mpa = [&loaded, &held].iter().map(|l| l.iter().map(|h| flat / l.len() as f64 / (h.diameter * side.thickness)).fold(0.0, f64::max)).fold(0.0, f64::max);
    Ok(Answer {
        stress_mpa, at: m.nodes[most], safety: strength / stress_mpa.max(bearing_mpa), deflection_mm: s.moved.iter().map(|v| dot(*v, *v).sqrt()).fold(0.0, f64::max), bearing_mpa, yield_mpa: strength,
        nodes: m.nodes, triangles: m.triangles, stress: s.mises,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rectangle(w: f64, h: f64) -> Vec<P> {
        vec![[0.0, 0.0], [w, 0.0], [w, h], [0.0, h]]
    }

    fn circle(at: P, r: f64) -> (Vec<P>, Hole) {
        let points = (0..96).map(|k| -f64::from(k) * std::f64::consts::TAU / 96.0).map(|a| [at[0] + r * a.cos(), at[1] + r * a.sin()]).collect();
        (points, Hole { outline: 1, at, diameter: 2.0 * r })
    }

    /// Forces of an even stress on the side X = `x`: each piece gives half to both ends
    fn pull(m: &Mesh, x: f64, by: Vec3) -> Vec<Vec3> {
        let mut side: Vec<usize> = (0..m.nodes.len()).filter(|i| (m.nodes[*i][0] - x).abs() < 1e-6).collect();
        side.sort_by(|a, b| m.nodes[*a][1].total_cmp(&m.nodes[*b][1]));
        let long = m.nodes[side[side.len() - 1]][1] - m.nodes[side[0]][1];
        let mut out = vec![[0.0; 3]; m.nodes.len()];
        for w in side.windows(2) {
            let part = (m.nodes[w[1]][1] - m.nodes[w[0]][1]) / long / 2.0;
            for i in w {
                out[*i] = add(out[*i], scale(by, part));
            }
        }
        out
    }

    #[test]
    fn the_triangles_fill_the_plate() {
        let (c, h) = circle([40.0, 30.0], 10.0);
        let m = mesh(&[rectangle(100.0, 60.0), c.clone()], &[h], 800).unwrap();
        let sum: f64 = m.triangles.iter().map(|t| turn(m.nodes[t[0]], m.nodes[t[1]], m.nodes[t[2]]) / 2.0).sum();
        assert!((sum / (6000.0 - area(&c).abs()) - 1.0).abs() < 0.01, "{sum}");
        // No thin triangle: the smallest angle is above 18 degrees
        let angle = |t: &[usize; 3], k: usize| {
            let [a, b, c] = [t[k], t[(k + 1) % 3], t[(k + 2) % 3]].map(|i| m.nodes[i]);
            turn(a, b, c).atan2((b[0] - a[0]) * (c[0] - a[0]) + (b[1] - a[1]) * (c[1] - a[1])).to_degrees()
        };
        let least = m.triangles.iter().flat_map(|t| (0..3).map(move |k| angle(t, k))).fold(90.0, f64::min);
        assert!(least > 18.0 && (400..1600).contains(&m.triangles.len()), "{least} {}", m.triangles.len());
    }

    #[test]
    fn a_hole_makes_the_stress_three_times_larger() {
        // Howland, d / W = 0.2: 3.14 times the stress of the whole width
        let (c, h) = circle([125.0, 50.0], 10.0);
        let m = mesh(&[rectangle(250.0, 100.0), c], &[h], 2500).unwrap();
        let mut held = vec![[false; 3]; m.nodes.len()];
        for (i, p) in m.nodes.iter().enumerate() {
            held[i] = [p[0] < 1e-6, p[0] < 1e-6 && p[1] < 1e-6, false];
        }
        // 10 MPa with 5 mm
        let s = solve(&m, 5.0, 70e3, 0.33, &Load { held, forces: pull(&m, 250.0, [5000.0, 0.0, 0.0]) }).unwrap();
        let most = s.mises.iter().copied().fold(0.0, f64::max);
        assert!((most / 10.0 - 3.14).abs() < 0.1, "{most}");
        // Far from the hole the stress is even
        let calm = m.nodes.iter().zip(&s.mises).filter(|(p, _)| (195.0..210.0).contains(&p[0])).map(|n| *n.1).collect::<Vec<_>>();
        assert!(calm.iter().all(|v| (v / 10.0 - 1.0).abs() < 0.05), "{calm:?}");
    }

    #[test]
    fn a_plate_that_sticks_out_bends_like_a_beam() {
        let m = mesh(&[rectangle(200.0, 20.0)], &[], 500).unwrap();
        let held: Vec<[bool; 3]> = m.nodes.iter().map(|p| [p[0] < 1e-6; 3]).collect();
        // In the plane: 100 N, h = 20, t = 5. Deflection F L³ / (3 E I) with I = 3333.3 mm⁴, and the shear with 6/5 F L / (G A)
        let s = solve(&m, 5.0, 70e3, 0.3, &Load { held: held.clone(), forces: pull(&m, 200.0, [0.0, 100.0, 0.0]) }).unwrap();
        let end = m.nodes.iter().zip(&s.moved).find(|(p, _)| p[0] > 199.99 && p[1] < 0.01).unwrap().1;
        let i = 5.0 * 20f64.powi(3) / 12.0;
        let exact = 100.0 * 200f64.powi(3) / (3.0 * 70e3 * i) + 1.2 * 100.0 * 200.0 / (70e3 / 2.6 * 100.0);
        assert!((end[1] / exact - 1.0).abs() < 0.01, "{} {exact}", end[1]);
        // Half way: M / W = 100 * 100 / 333.3 = 30 MPa at the edge
        let at = |x: f64| m.nodes.iter().zip(&s.mises).filter(|(p, _)| p[1] < 1e-6).min_by(|a, b| (a.0[0] - x).abs().total_cmp(&(b.0[0] - x).abs())).map(|n| (n.0[0], *n.1)).unwrap();
        let (x, v) = at(100.0);
        assert!((v / (100.0 * (200.0 - x) / (5.0 * 400.0 / 6.0)) - 1.0).abs() < 0.03, "{x} {v}");
        // Out of the plane, with the slope held only by the width of a clamped strip
        let mut load = Load { held, forces: pull(&m, 200.0, [0.0, 0.0, 10.0]) };
        for (h, p) in load.held.iter_mut().zip(&m.nodes) {
            h[2] = p[0] < 1e-6 || p[0] > 99.0 && p[0] < 101.0;
        }
        assert!(solve(&m, 5.0, 70e3, 0.3, &load).is_ok());
        load.held.iter_mut().for_each(|h| h[2] = false);
        assert!(solve(&m, 5.0, 70e3, 0.3, &load).unwrap_err().contains("held holes"));
    }

    #[test]
    fn a_square_plate_on_its_edge_bends_as_in_the_textbook() {
        // Timoshenko: simply supported square, force in the middle: w = 0.0116 F a² / D
        let mut m = mesh(&[rectangle(200.0, 200.0)], &[], 1500).unwrap();
        let middle = (0..m.nodes.len()).min_by(|a, b| far(m.nodes[*a], [100.0, 100.0]).total_cmp(&far(m.nodes[*b], [100.0, 100.0]))).unwrap();
        m.nodes[middle] = [100.0, 100.0];
        let held = m.edge.iter().map(|e| [e.is_some(); 3]).collect();
        let mut forces = vec![[0.0; 3]; m.nodes.len()];
        forces[middle] = [0.0, 0.0, 100.0];
        let s = solve(&m, 3.0, 70e3, 0.3, &Load { held, forces }).unwrap();
        let d = 70e3 * 27.0 / (12.0 * 0.91);
        let k = s.moved[middle][2] * d / (100.0 * 200.0 * 200.0);
        assert!((k / 0.0116 - 1.0).abs() < 0.02, "{k}");
    }
}
