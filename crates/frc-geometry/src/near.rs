//! A place where two meshes touch or cross. Both trees go down together, so only near triangles are compared.

use crate::tree::Tree;
use frc_model::Transform;
use frc_model::math::{Vec3, add, cross, dot, length, scale, sub};

type Triangle = [Vec3; 3];

/// Nearest point of a triangle to `p`
fn nearest(p: Vec3, [a, b, c]: &Triangle) -> Vec3 {
    let (ab, ac, ap) = (sub(*b, *a), sub(*c, *a), sub(p, *a));
    let (d1, d2) = (dot(ab, ap), dot(ac, ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return *a;
    }
    let bp = sub(p, *b);
    let (d3, d4) = (dot(ab, bp), dot(ac, bp));
    if d3 >= 0.0 && d4 <= d3 {
        return *b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return add(*a, scale(ab, d1 / (d1 - d3)));
    }
    let cp = sub(p, *c);
    let (d5, d6) = (dot(ab, cp), dot(ac, cp));
    if d6 >= 0.0 && d5 <= d6 {
        return *c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return add(*a, scale(ac, d2 / (d2 - d6)));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && d4 - d3 >= 0.0 && d5 - d6 >= 0.0 {
        return add(*b, scale(sub(*c, *b), (d4 - d3) / ((d4 - d3) + (d5 - d6))));
    }
    let sum = 1.0 / (va + vb + vc);
    add(*a, add(scale(ab, vb * sum), scale(ac, vc * sum)))
}

/// Where the piece from `p` to `q` goes through the triangle
fn through(p: Vec3, q: Vec3, [a, b, c]: &Triangle) -> Option<Vec3> {
    let n = cross(sub(*b, *a), sub(*c, *a));
    let (from, to) = (dot(sub(p, *a), n), dot(sub(q, *a), n));
    if from * to > 0.0 || from == to {
        return None;
    }
    let x = add(p, scale(sub(q, p), from / (from - to)));
    let inside = |u: &Vec3, v: &Vec3| dot(cross(sub(*v, *u), sub(x, *u)), n) >= 0.0;
    (inside(a, b) && inside(b, c) && inside(c, a)).then_some(x)
}

/// Nearest points of two pieces of a line
fn pieces(p: Vec3, q: Vec3, r: Vec3, s: Vec3) -> (Vec3, Vec3) {
    let (d1, d2, v) = (sub(q, p), sub(s, r), sub(p, r));
    let (a, e, f, c, b) = (dot(d1, d1), dot(d2, d2), dot(d2, v), dot(d1, v), dot(d1, d2));
    let bottom = a * e - b * b;
    let mut k = if bottom > 1e-12 { ((b * f - c * e) / bottom).clamp(0.0, 1.0) } else { 0.0 };
    let mut l = if e > 0.0 { (b * k + f) / e } else { 0.0 };
    if !(0.0..=1.0).contains(&l) {
        l = l.clamp(0.0, 1.0);
        k = if a > 0.0 { ((b * l - c) / a).clamp(0.0, 1.0) } else { 0.0 };
    }
    (add(p, scale(d1, k)), add(r, scale(d2, l)))
}

fn meet(a: &Triangle, b: &Triangle, gap: f64) -> Option<Vec3> {
    for i in 0..3 {
        let j = (i + 1) % 3;
        if let Some(x) = through(a[i], a[j], b).or_else(|| through(b[i], b[j], a)) {
            return Some(x);
        }
    }
    if gap > 0.0 {
        let close = |x: Vec3, y: Vec3| (length(sub(x, y)) <= gap).then(|| scale(add(x, y), 0.5));
        for i in 0..3 {
            if let Some(x) = close(a[i], nearest(a[i], b)).or_else(|| close(b[i], nearest(b[i], a))) {
                return Some(x);
            }
            for j in 0..3 {
                let (x, y) = pieces(a[i], a[(i + 1) % 3], b[j], b[(j + 1) % 3]);
                if let Some(x) = close(x, y) {
                    return Some(x);
                }
            }
        }
    }
    None
}

/// A point where the surfaces are not farther apart than `gap`, in the coordinates of `a`. With 0 the surfaces must cross;
/// flat faces that only lie on each other do not. `place` puts `b` in the coordinates of `a`.
pub fn near(a: &Tree, b: &Tree, place: &Transform, gap: f64) -> Option<Vec3> {
    if a.cells.is_empty() || b.cells.is_empty() {
        return None;
    }
    let axes = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]].map(|v| place.direction(v));
    // Middle and half size of a cell of `b`, in the coordinates of `a`
    let other = |n: usize| {
        let c = &b.cells[n];
        let half: Vec3 = std::array::from_fn(|i| f64::from(c.high[i] - c.low[i]) / 2.0);
        let middle = place.point(std::array::from_fn(|i| f64::from(c.high[i] + c.low[i]) / 2.0));
        let wide: Vec3 = std::array::from_fn(|i| (0..3).map(|k| axes[k][i].abs() * half[k]).sum());
        (middle, wide)
    };
    let size = |t: &Tree, n: usize| {
        let c = &t.cells[n];
        (0..3).map(|i| c.high[i] - c.low[i]).fold(0.0, f32::max)
    };
    let mut stack = vec![(0usize, 0usize)];
    while let Some((m, n)) = stack.pop() {
        let (ca, cb) = (&a.cells[m], &b.cells[n]);
        let (middle, wide) = other(n);
        let far = |i: usize| middle[i] - wide[i] > f64::from(ca.high[i]) + gap || middle[i] + wide[i] < f64::from(ca.low[i]) - gap;
        if far(0) || far(1) || far(2) {
            continue;
        }
        match (ca.count > 0, cb.count > 0) {
            (true, true) => {
                let list = |t: &Tree, at: u32, count: u32| t.triangles[at as usize..(at + count) as usize].iter().map(|t| t.map(|p| p.map(f64::from))).collect::<Vec<Triangle>>();
                let others: Vec<Triangle> = list(b, cb.at, cb.count).into_iter().map(|t| t.map(|p| place.point(p))).collect();
                for x in list(a, ca.at, ca.count) {
                    for y in &others {
                        let apart = (0..3).any(|i| {
                            let ends = |t: &Triangle| (t[0][i].min(t[1][i]).min(t[2][i]), t[0][i].max(t[1][i]).max(t[2][i]));
                            let ((l1, h1), (l2, h2)) = (ends(&x), ends(y));
                            l1 > h2 + gap || l2 > h1 + gap
                        });
                        if let Some(p) = (!apart).then(|| meet(&x, y, gap)).flatten() {
                            return Some(p);
                        }
                    }
                }
            }
            (true, false) => stack.extend([(m, cb.at as usize), (m, n + 1)]),
            (false, true) => stack.extend([(ca.at as usize, n), (m + 1, n)]),
            // The larger one is divided
            _ if size(a, m) >= size(b, n) => stack.extend([(ca.at as usize, n), (m + 1, n)]),
            _ => stack.extend([(m, cb.at as usize), (m, n + 1)]),
        }
    }
    None
}

/// Nearest points of two triangles that do not cross
fn closest(a: &Triangle, b: &Triangle) -> (f64, Vec3, Vec3) {
    let mut best = (f64::INFINITY, a[0], b[0]);
    let mut take = |x: Vec3, y: Vec3| {
        let d = length(sub(x, y));
        if d < best.0 {
            best = (d, x, y);
        }
    };
    for i in 0..3 {
        take(a[i], nearest(a[i], b));
        take(nearest(b[i], a), b[i]);
        for j in 0..3 {
            let (x, y) = pieces(a[i], a[(i + 1) % 3], b[j], b[(j + 1) % 3]);
            take(x, y);
        }
    }
    best
}

/// Smallest distance of two surfaces that is less than `most`, with its points on `a` and on `b`, in the coordinates of `a`.
/// Surfaces that cross have the distance 0.
pub fn distance(a: &Tree, b: &Tree, place: &Transform, most: f64) -> Option<(f64, Vec3, Vec3)> {
    if a.cells.is_empty() || b.cells.is_empty() {
        return None;
    }
    let axes = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]].map(|v| place.direction(v));
    // Distance of the boxes of two cells: never more than the one of their triangles
    let apart = |m: usize, n: usize| {
        let (ca, cb) = (&a.cells[m], &b.cells[n]);
        let half: Vec3 = std::array::from_fn(|i| f64::from(cb.high[i] - cb.low[i]) / 2.0);
        let middle = place.point(std::array::from_fn(|i| f64::from(cb.high[i] + cb.low[i]) / 2.0));
        let gap: Vec3 = std::array::from_fn(|i| {
            let wide: f64 = (0..3).map(|k| axes[k][i].abs() * half[k]).sum();
            (middle[i] - wide - f64::from(ca.high[i])).max(f64::from(ca.low[i]) - middle[i] - wide).max(0.0)
        });
        length(gap)
    };
    let list = |t: &Tree, n: usize| -> Vec<Triangle> { t.triangles[t.cells[n].at as usize..(t.cells[n].at + t.cells[n].count) as usize].iter().map(|t| t.map(|p| p.map(f64::from))).collect() };
    let size = |t: &Tree, n: usize| (0..3).map(|i| t.cells[n].high[i] - t.cells[n].low[i]).fold(0.0, f32::max);
    let mut best: Option<(f64, Vec3, Vec3)> = None;
    let mut stack = vec![(apart(0, 0), 0usize, 0usize)];
    while let Some((low, m, n)) = stack.pop() {
        if low >= best.map_or(most, |b| b.0) {
            continue;
        }
        let (ca, cb) = (&a.cells[m], &b.cells[n]);
        if ca.count > 0 && cb.count > 0 {
            let others: Vec<Triangle> = list(b, n).into_iter().map(|t| t.map(|p| place.point(p))).collect();
            for x in list(a, m) {
                for y in &others {
                    if let Some(p) = meet(&x, y, 0.0) {
                        return Some((0.0, p, p));
                    }
                    let found = closest(&x, y);
                    if found.0 < best.map_or(most, |b| b.0) {
                        best = Some(found);
                    }
                }
            }
            continue;
        }
        let divide = cb.count > 0 || (ca.count == 0 && size(a, m) >= size(b, n));
        let mut next = if divide { [(ca.at as usize, n), (m + 1, n)] } else { [(m, cb.at as usize), (m, n + 1)] }.map(|(m, n)| (apart(m, n), m, n));
        // The nearer one first, so the others are often not needed
        next.sort_by(|x, y| y.0.total_cmp(&x.0));
        stack.extend(next);
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::{Body, Solid};

    fn cube(size: Vec3) -> Tree {
        let p = |i: usize| -> [f32; 3] { std::array::from_fn(|k| if i >> k & 1 == 0 { 0.0 } else { size[k] as f32 }) };
        let sides = [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]];
        let triangles: Vec<[u32; 3]> = sides.iter().flat_map(|[a, b, c, d]| [[*a, *b, *c], [*a, *c, *d]]).collect();
        let mesh = (0..8).flat_map(p).chain([0.0; 24]).flat_map(f32::to_le_bytes).chain(triangles.iter().flatten().flat_map(|i: &u32| i.to_le_bytes())).collect();
        Tree::new(&Body::new(Solid { vertices: 8, triangles: triangles.len(), ..Default::default() }, mesh))
    }

    #[test]
    fn boxes_touch_cross_or_stay_apart() {
        let (a, b) = (cube([100.0, 50.0, 10.0]), cube([10.0; 3]));
        let at = |x, y, z| Transform::translation([x, y, z]);
        // 0.4 mm above the upper face
        assert_eq!(near(&a, &b, &at(40.0, 20.0, 10.4), 0.3), None);
        let p = near(&a, &b, &at(40.0, 20.0, 10.4), 0.5).unwrap();
        assert!((p[2] - 10.2).abs() < 1e-5 && (40.0..=50.0).contains(&p[0]), "{p:?}");
        // On the face: near, but not crossing
        assert!(near(&a, &b, &at(40.0, 20.0, 10.0), 0.01).is_some());
        let p = near(&a, &b, &at(95.0, 20.0, 3.0), 0.0).unwrap();
        assert!((p[0] - 100.0).abs() < 1e-5 || (p[2] - 10.0).abs() < 1e-5, "{p:?}");
        // A turned box whose corner is 0.05 mm in the face, and 0.05 mm away from it
        let turned = |z: f64| Transform { at: [50.0, 25.0, z], ..Transform::turn([1.0, 0.0, 0.0], std::f64::consts::FRAC_PI_4) };
        assert!(near(&a, &b, &turned(9.95), 0.0).is_some());
        assert_eq!(near(&a, &b, &turned(10.05), 0.0), None);
    }

    #[test]
    fn the_distance_of_boxes() {
        let (a, b) = (cube([100.0, 50.0, 10.0]), cube([10.0; 3]));
        let at = |x, y, z| Transform::translation([x, y, z]);
        let (d, p, q) = distance(&a, &b, &at(103.0, 20.0, 14.0), 1000.0).unwrap();
        assert!((d - 5.0).abs() < 1e-5 && (p[0] - 100.0).abs() < 1e-5 && (q[2] - 14.0).abs() < 1e-5, "{d} {p:?} {q:?}");
        assert_eq!(distance(&a, &b, &at(95.0, 20.0, 3.0), 1000.0).unwrap().0, 0.0);
        assert_eq!(distance(&a, &b, &at(300.0, 0.0, 0.0), 150.0), None);
        // The corner of a turned box over the face
        let turned = Transform { at: [50.0, 25.0, 30.0], ..Transform::turn([1.0, 0.0, 0.0], std::f64::consts::FRAC_PI_4) };
        assert!((distance(&a, &b, &turned, 100.0).unwrap().0 - 20.0).abs() < 1e-5);
    }
}
