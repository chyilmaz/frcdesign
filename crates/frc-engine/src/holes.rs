//! Round holes: their ends, and the turn that brings the holes of two parts together.

use frc_geometry::protocol::{Body, Curve, Solid, Surface};
use frc_model::Transform;
use frc_model::math::{Vec3, add, cross, dot, length, perpendicular, scale, sub, unit};
use serde::Serialize;
use std::collections::HashMap;

/// Two holes are one hole for a screw if their axes are not farther apart
const SAME: f64 = 0.3;
/// Largest hole that a screw or a pin goes through; a larger one is for a bearing or to save weight
const LARGEST: f64 = 20.0;

/// The end that a person at `eye` sees of the hole with `point` on its wall
pub fn rim_at(rims: &[Rim], point: Vec3, eye: Vec3) -> Option<Rim> {
    let away = |r: &Rim| {
        let v = sub(point, r.center);
        let along = dot(v, r.out);
        ((length(sub(v, scale(r.out, along))) - r.radius).abs(), along.abs())
    };
    let wall = rims.iter().filter(|r| away(r).0 < 0.5 && away(r).1 < r.depth + 0.5);
    let turned = |r: &&Rim| dot(sub(eye, r.center), r.out) > 0.0;
    wall.filter(turned).min_by(|a, b| away(a).1.total_cmp(&away(b).1)).copied()
}

/// True if the solid has material on the way from `from` to `to`, for example the bottom of a blind hole
pub fn blocked(body: &Body, at: &Transform, from: Vec3, to: Vec3) -> bool {
    let back = at.inverse();
    body.tree().blocks(back.point(from), back.point(to))
}

/// Several holes on one axis that one screw can go through
#[derive(Clone, Debug, PartialEq)]
pub struct Stack {
    /// End of the first hole, where the head of a screw goes; `out` points to the head
    pub head: Vec3,
    pub out: Vec3,
    /// From end to end
    pub grip: f64,
    /// Of the narrowest hole
    pub diameter: f64,
    /// The items, without repeats
    pub items: Vec<usize>,
}

/// Finds holes of different items that continue each other. `items` has the hole ends of each item, in one coordinate system.
pub fn stacks(items: &[(usize, Vec<Rim>)]) -> Vec<Stack> {
    struct Hole {
        item: usize,
        rim: Rim,
        used: bool,
    }
    // One entry for each hole, with the end that points up or to a positive direction
    let positive = |v: Vec3| [v[2], v[1], v[0]].into_iter().find(|c| c.abs() > 1e-6).is_some_and(|c| c > 0.0);
    let mut holes: Vec<Hole> = items
        .iter()
        .flat_map(|(item, rims)| rims.iter().filter(|r| r.radius * 2.0 <= LARGEST && positive(r.out)).map(|r| Hole { item: *item, rim: *r, used: false }))
        .collect();
    holes.sort_by(|a, b| a.rim.center[0].total_cmp(&b.rim.center[0]));
    let mut out = vec![];
    for i in 0..holes.len() {
        if holes[i].used {
            continue;
        }
        let first = holes[i].rim;
        // Low end, high end, radius and item of all holes on this axis
        let mut line = vec![];
        for h in holes.iter_mut().skip(i).filter(|h| !h.used) {
            let v = sub(h.rim.center, first.center);
            let along = dot(v, first.out);
            if dot(h.rim.out, first.out) > 0.9999 && length(sub(v, scale(first.out, along))) < SAME {
                h.used = true;
                line.push((along - h.rim.depth, along, h.rim.radius, h.item));
            }
        }
        line.sort_by(|a, b| b.1.total_cmp(&a.1));
        let mut group: Vec<(f64, f64, f64, usize)> = vec![];
        let mut finish = |group: &mut Vec<(f64, f64, f64, usize)>| {
            let mut found: Vec<usize> = group.iter().map(|h| h.3).collect();
            found.sort_unstable();
            found.dedup();
            if found.len() > 1 {
                let low = group.iter().map(|h| h.0).fold(f64::INFINITY, f64::min);
                let radius = group.iter().map(|h| h.2).fold(f64::INFINITY, f64::min);
                out.push(Stack { head: add(first.center, scale(first.out, group[0].1)), out: first.out, grip: group[0].1 - low, diameter: 2.0 * radius, items: found });
            }
            group.clear();
        };
        for h in line {
            let end = group.iter().map(|g| g.0).fold(f64::INFINITY, f64::min);
            // A gap inside one item is the inside of a tube, and the screw goes across
            if !group.is_empty() && end - h.1 > 0.05 && !group.iter().any(|g| g.3 == h.3) {
                finish(&mut group);
            }
            group.push(h);
        }
        finish(&mut group);
    }
    out
}

/// One end of a round hole
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Rim {
    pub center: Vec3,
    /// Out of the material
    pub out: Vec3,
    pub radius: f64,
    /// Distance to the other end
    pub depth: f64,
}

impl Rim {
    pub fn placed(&self, t: &Transform) -> Rim {
        Rim { center: t.point(self.center), out: t.direction(self.out), ..*self }
    }
}

/// Both ends of every round hole. A blind hole has its bottom as the second end.
pub fn rims(solid: &Solid) -> Vec<Rim> {
    let mut out: Vec<Rim> = vec![];
    // Many files of makers have a hole as two half faces
    let round = |v: Vec3| v.map(|c| (c * 1e3).round() as i64);
    let mut places: HashMap<([i64; 3], i64), usize> = HashMap::new();
    let mut walls: Vec<(Vec3, Vec3, f64, f64)> = vec![];
    for f in &solid.faces {
        let Surface::Cylinder { center, axis, radius, hole: true, .. } = f.surface else { continue };
        let Some(axis) = unit(axis) else { continue };
        let i = *places.entry((round(center), (radius * 1e3).round() as i64)).or_insert(walls.len());
        match walls.get_mut(i) {
            Some(wall) if dot(wall.1, axis).abs() > 0.999999 => wall.3 += f.area,
            _ => walls.push((center, axis, radius, f.area)),
        }
    }
    for (center, axis, radius, area) in walls {
        // Ends of the face: its circles, as distances along the axis
        let ends = solid.edges.iter().filter_map(|e| match e.curve {
            Curve::Circle { center: c, axis: a, radius: r } => {
                let v = sub(c, center);
                let along = dot(v, axis);
                let on_axis = length(sub(v, scale(axis, along))) < 1e-4 && length(cross(a, axis)) < 1e-6 && (r - radius).abs() < 1e-4;
                on_axis.then_some(along)
            }
            _ => None,
        });
        // The face is between the circles that are nearest to its middle
        let (mut low, mut high) = (f64::NEG_INFINITY, f64::INFINITY);
        for v in ends {
            if v < 0.0 { low = low.max(v) } else { high = high.min(v) }
        }
        // A corner that is round inside has no complete circle
        let whole = (area - std::f64::consts::TAU * radius * (high - low)).abs() < 0.02 * area;
        if !low.is_finite() || !high.is_finite() || !whole {
            continue;
        }
        let depth = high - low;
        out.push(Rim { center: add(center, scale(axis, high)), out: axis, radius, depth });
        out.push(Rim { center: add(center, scale(axis, low)), out: scale(axis, -1.0), radius, depth });
    }
    out
}

/// How the moving part must turn about the joined hole, so that more of its holes meet holes of the other part
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct Turn {
    /// Degrees about `at.out`
    pub degrees: f64,
    /// Holes that meet, without the first one
    pub others: usize,
}

/// `at` is the end of the hole in the resting part, and `moving` are the ends in the joined position. All are in the same
/// coordinates. The answer has the most holes, and of these the smallest turn.
pub fn best_turn(at: &Rim, moving: &[Rim], resting: &[Rim]) -> Turn {
    // Holes in the plane of the contact, as distance and angle about the axis
    let x = perpendicular(at.out);
    let y = cross(at.out, x);
    let plane = |list: &[Rim], side: f64| -> Vec<(f64, f64)> {
        let mut out: Vec<(f64, f64)> = vec![];
        for r in list.iter().filter(|r| r.radius * 2.0 <= LARGEST && dot(r.out, at.out) * side > 0.9999) {
            let v = sub(r.center, at.center);
            let far = (dot(v, x).powi(2) + dot(v, y).powi(2)).sqrt();
            if dot(v, at.out).abs() < 0.05 && far > SAME {
                out.push((far, dot(v, y).atan2(dot(v, x))));
            }
        }
        out
    };
    let (a, b) = (plane(moving, -1.0), plane(resting, 1.0));
    let meet = |turn: f64| {
        // Distance between the two axes
        let near = |p: &(f64, f64), q: &(f64, f64)| (p.0 * p.0 + q.0 * q.0 - 2.0 * p.0 * q.0 * (p.1 + turn - q.1).cos()).max(0.0).sqrt() < SAME;
        a.iter().filter(|p| b.iter().any(|q| near(p, q))).count()
    };
    let mut best = Turn { degrees: 0.0, others: meet(0.0) };
    for p in &a {
        for q in b.iter().filter(|q| (p.0 - q.0).abs() < SAME) {
            let turn = (q.1 - p.1 + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI;
            let (others, degrees) = (meet(turn), turn.to_degrees());
            if others > best.others || others == best.others && degrees.abs() < best.degrees.abs() - 1e-9 {
                best = Turn { degrees, others };
            }
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    fn holes(points: &[[f64; 2]], out: f64) -> Vec<Rim> {
        points.iter().map(|p| Rim { center: [p[0], p[1], 5.0], out: [0.0, 0.0, out], radius: 2.5, depth: 5.0 }).collect()
    }

    #[test]
    fn the_part_turns_to_the_position_with_most_holes() {
        let resting = holes(&[[0.0, 0.0], [20.0, 0.0], [20.0, 30.0], [0.0, 30.0]], 1.0);
        // The same pattern, turned by -70 degrees
        let (s, c) = (-70f64).to_radians().sin_cos();
        let moving: Vec<[f64; 2]> = [[0.0, 0.0], [20.0, 0.0], [20.0, 30.0], [0.0, 30.0]].iter().map(|p: &[f64; 2]| [c * p[0] - s * p[1], s * p[0] + c * p[1]]).collect();
        let t = best_turn(&resting[0], &holes(&moving, -1.0), &resting);
        assert!((t.degrees - 70.0).abs() < 1e-6 && t.others == 3, "{t:?}");
    }

    #[test]
    fn holes_that_continue_each_other_make_a_stack() {
        let hole = |x: f64, top: f64, depth: f64, d: f64| {
            let r = Rim { center: [x, 0.0, top], out: [0.0, 0.0, 1.0], radius: d / 2.0, depth };
            [r, Rim { center: [x, 0.0, top - depth], out: [0.0, 0.0, -1.0], ..r }]
        };
        // A plate of 6 mm on a tube with walls of 2 mm, and a separate plate far below
        let plate = [hole(0.0, 6.0, 6.0, 5.2), hole(50.0, 6.0, 6.0, 5.2)].concat();
        let tube = [hole(0.05, 0.0, 2.0, 5.0), hole(0.05, -23.4, 2.0, 5.0)].concat();
        let far = hole(0.0, -80.0, 5.0, 5.0).to_vec();
        let found = stacks(&[(7, plate), (8, tube), (9, far)]);
        assert_eq!(found.len(), 1, "{found:?}");
        let s = &found[0];
        assert_eq!((&s.items[..], s.diameter, s.out), (&[7, 8][..], 5.0, [0.0, 0.0, 1.0]));
        assert!((s.head[2] - 6.0).abs() < 1e-9 && (s.grip - 31.4).abs() < 1e-9, "{s:?}");
    }

    #[test]
    fn a_hole_can_have_two_half_faces() {
        use frc_geometry::protocol::{Edge, Face};
        let half = |hole: bool| Face {
            surface: Surface::Cylinder { center: [1.0, 2.0, 3.0], axis: [0.0, 0.0, 1.0], x: [1.0, 0.0, 0.0], radius: 2.5, hole },
            area: std::f64::consts::PI * 2.5 * 6.0,
            triangles: 0,
            color: 0,
        };
        let edge = |z: f64| Edge { curve: Curve::Circle { center: [1.0, 2.0, z], axis: [0.0, 0.0, 1.0], radius: 2.5 }, start: [0.0; 3], middle: [0.0; 3], end: [0.0; 3], points: 0 };
        let mut solid = Solid { faces: vec![half(true), half(true)], edges: vec![edge(0.0), edge(0.0), edge(6.0), edge(6.0)], ..Solid::default() };
        let found = rims(&solid);
        assert_eq!(found.len(), 2, "{found:?}");
        assert_eq!((found[0].center, found[0].depth), ([1.0, 2.0, 6.0], 6.0));
        // A round corner has only one half
        solid.faces.pop();
        assert!(rims(&solid).is_empty());
    }

    #[test]
    fn nothing_turns_without_a_reason() {
        let resting = holes(&[[0.0, 0.0], [20.0, 0.0]], 1.0);
        assert_eq!(best_turn(&resting[0], &holes(&[[0.0, 0.0], [35.0, 0.0]], -1.0), &resting), Turn::default());
        // Already in place
        let t = best_turn(&resting[0], &holes(&[[0.0, 0.0], [20.0, 0.0]], -1.0), &resting);
        assert_eq!((t.degrees, t.others), (0.0, 1));
        // Two patterns fit; the nearer one is used
        let square = holes(&[[0.0, 0.0], [20.0, 0.0], [0.0, 20.0], [-20.0, 0.0], [0.0, -20.0]], 1.0);
        let (s, c) = 10f64.to_radians().sin_cos();
        let t = best_turn(&square[0], &holes(&[[0.0, 0.0], [20.0 * c, 20.0 * s]], -1.0), &square);
        assert!((t.degrees + 10.0).abs() < 1e-6, "{t:?}");
    }
}
