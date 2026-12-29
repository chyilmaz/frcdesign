//! Rays through the mesh of a body. A tree of boxes finds the triangles, so large files of makers are fast too.

use crate::protocol::Body;
use frc_model::Transform;
use frc_model::math::Vec3;

const LEAF: usize = 4;

pub(crate) struct Cell {
    pub(crate) low: [f32; 3],
    pub(crate) high: [f32; 3],
    /// First triangle of a leaf, or the second child; the first child is the next cell
    pub(crate) at: u32,
    /// Triangles of a leaf; 0 for a cell with children
    pub(crate) count: u32,
}

pub struct Tree {
    pub(crate) cells: Vec<Cell>,
    pub(crate) triangles: Vec<[[f32; 3]; 3]>,
}

impl Tree {
    pub fn new(body: &Body) -> Tree {
        let points = body.positions();
        let mut triangles: Vec<[[f32; 3]; 3]> = body.triangles().iter().map(|t| t.map(|i| points[i as usize])).collect();
        let mut tree = Tree { cells: Vec::with_capacity(triangles.len() / LEAF * 2 + 1), triangles: vec![] };
        if !triangles.is_empty() {
            let count = triangles.len();
            tree.split(&mut triangles, 0, count);
        }
        tree.triangles = triangles;
        tree
    }

    fn split(&mut self, all: &mut [[[f32; 3]; 3]], from: usize, to: usize) {
        let part = &mut all[from..to];
        let (mut low, mut high, mut near, mut far) = ([f32::MAX; 3], [f32::MIN; 3], [f32::MAX; 3], [f32::MIN; 3]);
        let middle = |t: &[[f32; 3]; 3], i: usize| t[0][i] + t[1][i] + t[2][i];
        for t in part.iter() {
            for i in 0..3 {
                for p in t {
                    (low[i], high[i]) = (low[i].min(p[i]), high[i].max(p[i]));
                }
                (near[i], far[i]) = (near[i].min(middle(t, i)), far[i].max(middle(t, i)));
            }
        }
        let me = self.cells.len();
        self.cells.push(Cell { low, high, at: from as u32, count: (to - from) as u32 });
        if to - from <= LEAF {
            return;
        }
        let axis = (0..3).max_by(|a, b| (far[*a] - near[*a]).total_cmp(&(far[*b] - near[*b]))).unwrap_or(0);
        let half = (to - from) / 2;
        part.select_nth_unstable_by(half, |a, b| middle(a, axis).total_cmp(&middle(b, axis)));
        self.cells[me].count = 0;
        self.split(all, from, from + half);
        self.cells[me].at = self.cells.len() as u32;
        self.split(all, from + half, to);
    }

    /// Calls `hit` with the distance along `way` and true where the ray goes into the material, for each triangle on the line
    fn cross(&self, from: Vec3, way: Vec3, range: [f64; 2], mut hit: impl FnMut(f64, bool)) {
        if self.cells.is_empty() {
            return;
        }
        let turned = way.map(|v| 1.0 / v);
        let (mut stack, mut depth) = ([0u32; 64], 1);
        while depth > 0 {
            depth -= 1;
            let me = stack[depth] as usize;
            let c = &self.cells[me];
            let mut span = range;
            for i in 0..3 {
                // A little wider, because the corners are rounded to f32
                let (a, b) = ((f64::from(c.low[i]) - 1e-4 - from[i]) * turned[i], (f64::from(c.high[i]) + 1e-4 - from[i]) * turned[i]);
                span = [span[0].max(a.min(b)), span[1].min(a.max(b))];
            }
            if span[0] > span[1] {
                continue;
            }
            if c.count == 0 {
                (stack[depth], stack[depth + 1]) = (c.at, me as u32 + 1);
                depth += 2;
                continue;
            }
            for t in &self.triangles[c.at as usize..(c.at + c.count) as usize] {
                let [a, b, c] = t.map(|p| -> Vec3 { std::array::from_fn(|i| f64::from(p[i]) - from[i]) });
                // Volumes of the ray with the three sides. A side that two triangles share gives the same number with the
                // other sign, so a ray never slips between them.
                let side = |p: Vec3, q: Vec3| way[0] * (p[1] * q[2] - p[2] * q[1]) + way[1] * (p[2] * q[0] - p[0] * q[2]) + way[2] * (p[0] * q[1] - p[1] * q[0]);
                let (u, v, w) = (side(b, c), side(c, a), side(a, b));
                if (u < 0.0 || v < 0.0 || w < 0.0) && (u > 0.0 || v > 0.0 || w > 0.0) {
                    continue;
                }
                let sum = u + v + w;
                if sum == 0.0 {
                    continue;
                }
                let n = [0, 1, 2].map(|i| (u * a[i] + v * b[i] + w * c[i]) / sum);
                let k = (n[0] * way[0] + n[1] * way[1] + n[2] * way[2]) / (way[0] * way[0] + way[1] * way[1] + way[2] * way[2]);
                if (range[0]..=range[1]).contains(&k) {
                    // `sum` is the direction times twice the normal
                    hit(k, sum < 0.0);
                }
            }
        }
    }

    /// True if there is material between the points
    pub fn blocks(&self, from: Vec3, to: Vec3) -> bool {
        let mut any = false;
        self.cross(from, [0, 1, 2].map(|i| to[i] - from[i]), [0.0, 1.0], |_, _| any = true);
        any
    }

    /// Where a line goes into the material the first time and out again, as distances along `way`
    pub fn first(&self, from: Vec3, way: Vec3) -> Option<[f64; 2]> {
        let mut hits = vec![];
        self.cross(from, way, [0.0, f64::INFINITY], |k, into| hits.push((k, into)));
        hits.sort_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)));
        let (near, into) = *hits.first()?;
        let (far, _) = *hits.iter().find(|h| !h.1)?;
        into.then_some([near, far])
    }

    /// True if the point is in the material. Three lines decide, because the surface of a maker file can be a little open.
    pub fn holds(&self, p: Vec3) -> bool {
        let votes = [[0.271, 0.137, 0.953], [-0.913, 0.331, 0.237], [0.179, -0.947, 0.267]].into_iter().filter(|way| {
            let mut depth = 0;
            self.cross(p, *way, [0.0, f64::INFINITY], |_, into| depth += if into { -1 } else { 1 });
            depth > 0
        });
        votes.count() > 1
    }

    /// Pieces of the line that are in the material. `None` if the surface is open there.
    fn inside(&self, from: Vec3, way: Vec3, hits: &mut Vec<(f64, bool)>, out: &mut Vec<[f64; 2]>) -> Option<()> {
        hits.clear();
        out.clear();
        self.cross(from, way, [f64::NEG_INFINITY, f64::INFINITY], |k, into| hits.push((k, into)));
        hits.sort_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)));
        let mut depth = 0;
        for (k, into) in hits {
            depth += if *into { 1 } else { -1 };
            match (depth, *into) {
                (1, true) => out.push([*k, f64::INFINITY]),
                (0, false) => out.last_mut()?[1] = *k,
                (..0, _) => return None,
                _ => {}
            }
        }
        (depth == 0).then_some(())
    }
}

/// Lines on each side of the shared box
const LINES: usize = 64;
/// Shorter shared pieces come from the flat triangles of round parts that touch
const SHORTEST: f64 = 0.15;

/// Volume that two bodies share, in mm³, from parallel lines through both meshes. `place` puts `b` in the coordinates of
/// `a`, and `low` and `high` are the box where both can be. `None` if the surfaces are too open to know it.
pub fn shared(a: &Tree, b: &Tree, place: &Transform, low: Vec3, high: Vec3) -> Option<f64> {
    let size = [0, 1, 2].map(|i| high[i] - low[i]);
    let along = (0..3).min_by(|a, b| size[*a].total_cmp(&size[*b])).unwrap_or(2);
    let (u, v) = ((along + 1) % 3, (along + 2) % 3);
    let back = place.inverse();
    let mut way = [0.0; 3];
    way[along] = 1.0;
    let other = back.direction(way);
    let (mut hits, mut one, mut two) = (vec![], vec![], vec![]);
    let (mut sum, mut lost) = (0.0, 0);
    for i in 0..LINES {
        for j in 0..LINES {
            let mut from = low;
            // Not on a line of a regular drawing
            from[u] += size[u] * (i as f64 + 0.5 + 0.0137) / LINES as f64;
            from[v] += size[v] * (j as f64 + 0.5 - 0.0191) / LINES as f64;
            let known = a.inside(from, way, &mut hits, &mut one);
            if known.is_some() && one.is_empty() {
                continue;
            }
            if known.and_then(|_| b.inside(back.point(from), other, &mut hits, &mut two)).is_none() {
                lost += 1;
                continue;
            }
            for x in &one {
                for y in &two {
                    let long = x[1].min(y[1]) - x[0].max(y[0]);
                    if long > SHORTEST {
                        sum += long;
                    }
                }
            }
        }
    }
    let cells = LINES * LINES;
    (lost * 4 < cells).then(|| sum * size[u] * size[v] / (cells - lost) as f64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::Solid;

    /// A box as a body
    fn cube(low: Vec3, high: Vec3, open: bool) -> Tree {
        let p = |i: usize| -> [f32; 3] { std::array::from_fn(|k| if i >> k & 1 == 0 { low[k] } else { high[k] } as f32) };
        let sides = [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]];
        let used = if open { &sides[1..] } else { &sides[..] };
        let triangles: Vec<[u32; 3]> = used.iter().flat_map(|[a, b, c, d]| [[*a, *b, *c], [*a, *c, *d]]).collect();
        let mesh = (0..8).flat_map(p).chain([0.0; 24]).flat_map(f32::to_le_bytes).chain(triangles.iter().flatten().flat_map(|i| i.to_le_bytes())).collect();
        Tree::new(&Body::new(Solid { vertices: 8, triangles: triangles.len(), ..Default::default() }, mesh))
    }

    #[test]
    fn the_shared_volume_of_boxes() {
        let (a, b) = (cube([0.0; 3], [40.0, 30.0, 20.0], false), cube([0.0; 3], [10.0; 3], false));
        let at = Transform::translation([35.0, 25.0, 5.0]);
        let v = shared(&a, &b, &at, [35.0, 25.0, 5.0], [40.0, 30.0, 15.0]).unwrap();
        assert!((v - 250.0).abs() < 1e-3, "{v}");
        // A turned box; the exact volume is the whole small box
        let turned = Transform { at: [20.0, 12.0, 4.0], ..Transform::turn([0.0, 0.0, 1.0], 0.6) };
        let v = shared(&a, &b, &turned, [14.0, 12.0, 4.0], [28.5, 26.0, 14.0]).unwrap();
        assert!((v / 1000.0 - 1.0).abs() < 0.02, "{v}");
        // Boxes that touch share nothing
        assert_eq!(shared(&a, &b, &Transform::translation([40.0, 0.0, 0.0]), [39.99, 0.0, 0.0], [40.0, 10.0, 10.0]), Some(0.0));
        assert_eq!(shared(&cube([0.0; 3], [40.0, 30.0, 20.0], true), &b, &at, [35.0, 25.0, 5.0], [40.0, 30.0, 6.0]), None);
    }

    #[test]
    fn a_line_is_blocked_by_material() {
        let a = cube([0.0; 3], [40.0, 30.0, 20.0], false);
        assert!(a.holds([5.0, 5.0, 5.0]) && !a.holds([5.0, 5.0, -5.0]) && !a.holds([45.0, 5.0, 5.0]));
        assert!(a.first([5.0, 5.0, -5.0], [0.0, 0.0, 1.0]).is_some_and(|[n, f]| (n - 5.0).abs() < 1e-6 && (f - 25.0).abs() < 1e-6));
        assert!(a.blocks([5.0, 5.0, -5.0], [5.0, 5.0, 5.0]) && !a.blocks([5.0, 5.0, -5.0], [5.0, 5.0, -1.0]) && !a.blocks([45.0, 5.0, -5.0], [45.0, 5.0, 25.0]));
    }
}
