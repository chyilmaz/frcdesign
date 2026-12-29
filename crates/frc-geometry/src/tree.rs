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

    /// True if there is material between the points
    pub fn blocks(&self, from: Vec3, to: Vec3) -> bool {
        let way: Vec3 = std::array::from_fn(|i| to[i] - from[i]);
        if self.cells.is_empty() {
            return false;
        }
        let turned = way.map(|v| 1.0 / v);
        let (mut stack, mut depth) = ([0u32; 64], 1);
        while depth > 0 {
            depth -= 1;
            let me = stack[depth] as usize;
            let c = &self.cells[me];
            let mut span = [0.0f64, 1.0];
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
                // The three sides as in `columns`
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
                if (0.0..=1.0).contains(&k) {
                    return true;
                }
            }
        }
        false
    }

    /// Where a grid of lines along one axis goes through the surface: each triangle is projected once, so this does not
    /// search the tree for each line. `place` puts the mesh in the coordinates of the grid.
    fn columns(&self, grid: &Grid, place: Option<&Transform>) -> Columns {
        let Grid { along, u, v, low, size } = *grid;
        let mut out: Vec<(u32, f64, bool)> = vec![];
        let axes = place.map(|t| [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]].map(|v| t.direction(v)));
        let mut stack = if self.cells.is_empty() { vec![] } else { vec![0usize] };
        while let Some(n) = stack.pop() {
            let c = &self.cells[n];
            let (mut middle, mut half): (Vec3, Vec3) = ([0.0; 3], [0.0; 3]);
            for i in 0..3 {
                (middle[i], half[i]) = (f64::from(c.high[i] + c.low[i]) / 2.0, f64::from(c.high[i] - c.low[i]) / 2.0);
            }
            if let (Some(t), Some(axes)) = (place, &axes) {
                (middle, half) = (t.point(middle), std::array::from_fn(|i| (0..3).map(|k| axes[k][i].abs() * half[k]).sum()));
            }
            // A little wider, because the corners are rounded to f32
            if [u, v].iter().any(|i| middle[*i] - half[*i] - 1e-3 > low[*i] + size[*i] || middle[*i] + half[*i] + 1e-3 < low[*i]) {
                continue;
            }
            if c.count == 0 {
                stack.extend([c.at as usize, n + 1]);
                continue;
            }
            for t in &self.triangles[c.at as usize..(c.at + c.count) as usize] {
                let t = t.map(|p| {
                    let p = p.map(f64::from);
                    place.map_or(p, |t| t.point(p))
                });
                let [(i0, i1), (j0, j1)] = [(u, SHIFT[0]), (v, SHIFT[1])].map(|(i, shift)| {
                    let at = |x: f64| (x - low[i]) / size[i] * LINES as f64 - shift;
                    let (a, b) = (t[0][i].min(t[1][i]).min(t[2][i]), t[0][i].max(t[1][i]).max(t[2][i]));
                    ((at(a) - 1e-6).ceil().max(0.0) as usize, (at(b) + 1e-6).floor().min(LINES as f64 - 1.0))
                });
                if i1 < 0.0 || j1 < 0.0 {
                    continue;
                }
                for i in i0..=i1 as usize {
                    let x = grid.at(0, i);
                    for j in j0..=j1 as usize {
                        let y = grid.at(1, j);
                        let [a, b, c] = t.map(|p| [p[u] - x, p[v] - y]);
                        // Volumes of the line with the three sides. A side that two triangles share gives the same number
                        // with the other sign, so a line never slips between them.
                        let side = |p: [f64; 2], q: [f64; 2]| p[0] * q[1] - p[1] * q[0];
                        let (l, m, n) = (side(b, c), side(c, a), side(a, b));
                        if (l < 0.0 || m < 0.0 || n < 0.0) && (l > 0.0 || m > 0.0 || n > 0.0) {
                            continue;
                        }
                        let sum = l + m + n;
                        if sum != 0.0 {
                            out.push(((i * LINES + j) as u32, (l * t[0][along] + m * t[1][along] + n * t[2][along]) / sum, sum < 0.0));
                        }
                    }
                }
            }
        }
        Columns::new(out)
    }
}

/// Lines on each side of the shared box
const LINES: usize = 64;
/// Not on a line of a regular drawing
const SHIFT: [f64; 2] = [0.5 + 0.0137, 0.5 - 0.0191];
/// Shorter shared pieces come from the flat triangles of round parts that touch
const SHORTEST: f64 = 0.15;

/// Parallel lines through a box
#[derive(Clone, Copy)]
struct Grid {
    along: usize,
    u: usize,
    v: usize,
    low: Vec3,
    size: Vec3,
}

impl Grid {
    fn at(&self, side: usize, n: usize) -> f64 {
        let i = [self.u, self.v][side];
        self.low[i] + self.size[i] * (n as f64 + SHIFT[side]) / LINES as f64
    }
}

/// Hits of all lines, the ones of a line together
struct Columns {
    from: Vec<u32>,
    hits: Vec<(f64, bool)>,
}

impl Columns {
    fn new(all: Vec<(u32, f64, bool)>) -> Columns {
        let mut from = vec![0u32; LINES * LINES + 1];
        all.iter().for_each(|h| from[h.0 as usize + 1] += 1);
        for n in 1..from.len() {
            from[n] += from[n - 1];
        }
        let (mut next, mut hits) = (from.clone(), vec![(0.0, false); all.len()]);
        for (line, k, into) in all {
            let at = &mut next[line as usize];
            hits[*at as usize] = (k, into);
            *at += 1;
        }
        Columns { from, hits }
    }

    /// Pieces of a line that are in the material. `None` if the surface is open there.
    fn inside(&mut self, line: usize, out: &mut Vec<[f64; 2]>) -> Option<()> {
        out.clear();
        let hits = &mut self.hits[self.from[line] as usize..self.from[line + 1] as usize];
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

/// Volume that two bodies share, in mm³, from parallel lines through both meshes. `place` puts `b` in the coordinates of
/// `a`, and `low` and `high` are the box where both can be. `None` if the surfaces are too open to know it.
pub fn shared(a: &Tree, b: &Tree, place: &Transform, low: Vec3, high: Vec3) -> Option<f64> {
    let size = [0, 1, 2].map(|i| high[i] - low[i]);
    let along = (0..3).min_by(|a, b| size[*a].total_cmp(&size[*b])).unwrap_or(2);
    let (u, v) = ((along + 1) % 3, (along + 2) % 3);
    let grid = Grid { along, u, v, low, size };
    let (mut first, mut second) = (a.columns(&grid, None), None);
    let (mut one, mut two) = (vec![], vec![]);
    let (mut sum, mut lost) = (0.0, 0);
    for line in 0..LINES * LINES {
        let known = first.inside(line, &mut one);
        if known.is_some() && one.is_empty() {
            continue;
        }
        if known.and_then(|_| second.get_or_insert_with(|| b.columns(&grid, Some(place))).inside(line, &mut two)).is_none() {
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
        assert!(a.blocks([5.0, 5.0, -5.0], [5.0, 5.0, 5.0]) && !a.blocks([5.0, 5.0, -5.0], [5.0, 5.0, -1.0]) && !a.blocks([45.0, 5.0, -5.0], [45.0, 5.0, 25.0]));
    }
}
