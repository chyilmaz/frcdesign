//! Where a part can go on another one: its holes on the holes, its shaft in a bore, its bore on a shaft.

use crate::mounts::{Kind, Mount, SCREW, SMALL};
use frc_model::Transform;
use frc_model::math::{Frame, Vec3, add, cross, dot, length, scale, sub};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::f64::consts::{PI, TAU};

/// Holes meet if their axes are not farther apart
const SAME: f64 = 0.4;
/// A clearance hole for a screw is at most this much wider than the thread
const LOOSE: f64 = 1.3;
/// Holes of one side that are compared; the nearest ones to the chosen place
const MOST: usize = 140;
/// Positions that are counted for one pair of sides
const TRIES: usize = 6000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum How {
    /// Screw holes meet
    Holes,
    /// The part goes on a shaft
    OnShaft,
    /// Its shaft goes in a bore
    InBore,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    /// From the coordinates of the part to the ones of the target
    pub at: Transform,
    pub how: How,
    /// Holes that meet, and all holes of this side of the part
    pub holes: [usize; 2],
    /// Diameter or distance across the flats, and the room around the shaft
    pub size: f64,
    pub clearance: f64,
    /// On the shaft or in the bore, as a point and a direction
    pub axis: [Vec3; 2],
    /// The part can also be this far from `at` along the axis
    pub slide: f64,
    pub score: f64,
}

/// Screw holes of one side of a part
struct Side {
    out: Vec3,
    frame: Frame,
    /// In the plane of the side
    points: Vec<([f64; 2], f64)>,
}

fn sides(mounts: &[Mount], near: Option<Vec3>, picked: Option<&Mount>) -> Vec<Side> {
    let small = |m: &&Mount| m.kind == Kind::Hole && !m.hex && (SMALL..=SCREW).contains(&m.size);
    let mut planes: HashMap<[i64; 4], Vec<&Mount>> = HashMap::new();
    for m in mounts.iter().filter(small) {
        let z = m.frame.z;
        planes.entry([z[0] * 1e3, z[1] * 1e3, z[2] * 1e3, dot(z, m.frame.origin) * 10.0].map(|v| v.round() as i64)).or_default().push(m);
    }
    let mut keys: Vec<_> = planes.into_iter().filter(|p| p.1.len() > 1).collect();
    keys.sort_by(|a, b| b.1.len().cmp(&a.1.len()).then(a.0.cmp(&b.0)));
    let mut out = vec![];
    for (_, mut list) in keys {
        if picked.is_some_and(|p| !list.iter().any(|m| *m == p)) {
            continue;
        }
        let middle = scale(list.iter().fold([0.0; 3], |s, m| add(s, m.frame.origin)), 1.0 / list.len() as f64);
        let near = near.unwrap_or(middle);
        list.sort_by(|a, b| length(sub(a.frame.origin, near)).total_cmp(&length(sub(b.frame.origin, near))));
        list.truncate(MOST);
        // The holes give the directions, so a part goes on without a strange angle
        let z = list[0].frame.z;
        let frame = Frame { origin: list[0].frame.origin, z, x: list[0].frame.x };
        let y = cross(z, frame.x);
        let flat = |m: &&Mount| {
            let v = sub(m.frame.origin, frame.origin);
            ([dot(v, frame.x), dot(v, y)], m.size)
        };
        out.push(Side { out: z, points: list.iter().map(flat).collect(), frame });
    }
    out
}

fn turned(p: [f64; 2], angle: f64) -> [f64; 2] {
    let (s, c) = angle.sin_cos();
    [c * p[0] - s * p[1], s * p[0] + c * p[1]]
}

/// Angle, shift and number of holes that meet, best first. The first point of `rest` must meet if `first`.
fn patterns(rest: &[([f64; 2], f64)], item: &[([f64; 2], f64)], first: bool) -> Vec<(f64, [f64; 2], usize)> {
    let far = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]);
    let fits = |a: f64, b: f64| (a - b).abs() <= LOOSE;
    let cell = |v: f64| (v / SAME).floor() as i64;
    let mut by_length: HashMap<i64, Vec<(usize, usize)>> = HashMap::new();
    for i in 0..rest.len() {
        for j in (0..rest.len()).filter(|j| *j != i) {
            by_length.entry(cell(far(rest[i].0, rest[j].0))).or_default().push((i, j));
        }
    }
    let mut grid: HashMap<[i64; 2], Vec<usize>> = HashMap::new();
    for (i, p) in rest.iter().enumerate() {
        grid.entry(p.0.map(cell)).or_default().push(i);
    }
    let count = |angle: f64, by: [f64; 2]| {
        item.iter().filter(|(p, d)| {
            let q = turned(*p, angle);
            let q = [q[0] + by[0], q[1] + by[1]];
            let c = q.map(cell);
            (-1..=1).any(|x| (-1..=1).any(|y| grid.get(&[c[0] + x, c[1] + y]).into_iter().flatten().any(|i| far(rest[*i].0, q) < SAME && fits(rest[*i].1, *d))))
        }).count()
    };
    let mut pairs: Vec<(usize, usize, f64)> = (0..item.len()).flat_map(|i| (i + 1..item.len()).map(move |j| (i, j))).map(|(i, j)| (i, j, far(item[i].0, item[j].0))).collect();
    pairs.sort_by(|a, b| b.2.total_cmp(&a.2));
    pairs.truncate(if first { 400 } else { 60 });
    let (mut seen, mut out) = (HashSet::new(), vec![]);
    'all: for (i, j, long) in pairs.into_iter().filter(|p| p.2 > 1.0) {
        for n in -1..=1 {
            for (a, b) in by_length.get(&(cell(long) + n)).into_iter().flatten() {
                // A chosen hole can be either end
                if first && *a != 0 && *b != 0 {
                    continue;
                }
                let (p, q, a, b) = (item[i], item[j], rest[*a], rest[*b]);
                if (far(a.0, b.0) - long).abs() > SAME || !fits(p.1, a.1) || !fits(q.1, b.1) {
                    continue;
                }
                let angle = ((b.0[1] - a.0[1]).atan2(b.0[0] - a.0[0]) - (q.0[1] - p.0[1]).atan2(q.0[0] - p.0[0]) + PI).rem_euclid(TAU) - PI;
                let middle = turned([(p.0[0] + q.0[0]) / 2.0, (p.0[1] + q.0[1]) / 2.0], angle);
                let by = [0, 1].map(|k| (a.0[k] + b.0[k]) / 2.0 - middle[k]);
                if seen.insert([(angle * 200.0).round() as i64, (by[0] * 4.0).round() as i64, (by[1] * 4.0).round() as i64]) {
                    out.push((angle, by, count(angle, by)));
                    if out.len() >= TRIES {
                        break 'all;
                    }
                }
            }
        }
    }
    // With equal numbers the part stays near the first hole and in line with the axes
    let bent = |angle: f64| (angle / (PI / 2.0) - (angle / (PI / 2.0)).round()).abs();
    let middle = [0, 1].map(|k| item.iter().map(|p| p.0[k]).sum::<f64>() / item.len().max(1) as f64);
    let away = |o: &(f64, [f64; 2], usize)| {
        let m = turned(middle, o.0);
        (m[0] + o.1[0]).hypot(m[1] + o.1[1]) + 20.0 * bent(o.0) + 0.1 * o.0.abs()
    };
    out.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| away(a).total_cmp(&away(b))));
    out
}

/// Best places first. `target` has the coordinates of the result. `near` is the place that the person chose, and `picked`
/// limits the answer to one hole or shaft of the target.
pub fn places(target: &[Mount], item: &[Mount], near: Option<Vec3>, picked: Option<&Mount>) -> Vec<Place> {
    let mut out: Vec<Place> = vec![];
    let half = Transform::turn([1.0, 0.0, 0.0], PI);
    for rest in sides(target, near, picked) {
        // The other end of a chosen hole is another side, so the part goes where the person looked
        let first = picked.is_some();
        for own in sides(item, None, None) {
            let base = Transform::from_frame(&rest.frame).then_local(&half).then_local(&Transform::from_frame(&own.frame).inverse());
            let points: Vec<_> = own.points.iter().map(|(p, d)| ([p[0], -p[1]], *d)).collect();
            let y = cross(rest.out, rest.frame.x);
            for (angle, by, holes) in patterns(&rest.points, &points, first).into_iter().filter(|p| p.2 > 1).take(3) {
                let shift = add(scale(rest.frame.x, by[0]), scale(y, by[1]));
                let at = Transform::translation(shift).then_local(&Transform::turn_about(rest.frame.origin, rest.out, angle)).then_local(&base);
                // A boss in the middle of the pattern is a second proof
                let moved: Vec<Mount> = item.iter().filter(|m| m.kind == Kind::Shaft && m.shoulder).map(|m| m.placed(&at)).collect();
                let boss = moved.iter().any(|m| target.iter().any(|t| t.clearance(m).is_some() && t.same_axis(m, 0.2) && dot(t.frame.z, m.frame.z) < 0.0));
                let all = points.len();
                // Two holes of many can meet by chance
                let chance = if holes == 2 && all > 3 { 5.0 } else { 0.0 };
                let score = 6.0 + 5.0 * holes as f64 / all as f64 + holes.min(8) as f64 / 2.0 + if boss { 4.0 } else { 0.0 } - chance;
                out.push(Place { at, how: How::Holes, holes: [holes, all], size: rest.points[0].1, clearance: 0.0, axis: [rest.frame.origin, rest.out], slide: 0.0, score });
            }
        }
    }
    for t in target.iter().filter(|t| picked.is_none_or(|p| p == *t || p.kind == t.kind && p.same_axis(t, 0.01) && p.size == t.size)) {
        for m in item.iter().filter(|m| m.size > SMALL) {
            let Some(clearance) = t.clearance(m) else { continue };
            // Screws go through these; a pin or the shaft of a small motor has no hole pattern beside it
            if t.size < 4.6 && !m.shoulder && !t.shoulder {
                continue;
            }
            let (shaft, hole) = if m.kind == Kind::Shaft { (m, t) } else { (t, m) };
            let long = shaft.depth > 2.0 * hole.depth + 1.0;
            let to_base = shaft.shoulder;
            // Both ends of a long shaft or of a bore on it give the same place
            let positive = |v: Vec3| [v[2], v[1], v[0]].into_iter().find(|c| c.abs() > 1e-6).is_some_and(|c| c > 0.0);
            if long && !to_base && (!positive(t.frame.z) || !positive(m.frame.z)) {
                continue;
            }
            let face = Frame { origin: [0.0; 3], z: scale(t.frame.z, -1.0), x: t.frame.x };
            let turn = Transform::from_frame(&face).then_local(&Transform::from_frame(&Frame { origin: [0.0; 3], ..m.frame }).inverse());
            let (from, to) = match (long && !to_base, m.kind) {
                (true, _) => {
                    let to = match near.filter(|_| t.kind == Kind::Shaft) {
                        Some(p) => add(t.frame.origin, scale(t.frame.z, t.away(p).1.clamp(-t.depth, 0.0))),
                        None => t.middle(),
                    };
                    (m.middle(), to)
                }
                // The wide face of the shaft is at the end of the hole
                (_, Kind::Shaft) => (m.base(), t.frame.origin),
                (_, Kind::Hole) => (m.frame.origin, t.base()),
            };
            let at = Transform { at: sub(to, turn.direction(from)), ..turn };
            let slide = if long && !to_base { (shaft.depth - hole.depth) / 2.0 } else { 0.0 };
            let how = if m.kind == Kind::Shaft { How::InBore } else { How::OnShaft };
            let near_part = near.map_or(0.0, |p| (length(sub(p, t.frame.origin)) / 1e3).min(1.0));
            let score = 10.0 - 4.0 * clearance.abs() + if t.size > 15.0 || t.hex { 1.5 } else { 0.0 } - near_part;
            out.push(Place { at, how, holes: [0, 0], size: t.size, clearance, axis: [t.middle(), t.frame.z], slide, score });
        }
    }
    out.sort_by(|a, b| b.score.total_cmp(&a.score));
    let mut unique: Vec<Place> = vec![];
    for p in out {
        let same = |q: &Place| length(sub(q.at.at, p.at.at)) < 0.05 && (0..4).map(|i| q.at.rotation[i] * p.at.rotation[i]).sum::<f64>().abs() > 0.999_99;
        if !unique.iter().any(same) {
            unique.push(p);
        }
    }
    unique
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hole(at: Vec3, z: Vec3, size: f64, depth: f64) -> Mount {
        Mount { kind: Kind::Hole, hex: false, spline: false, size, frame: Frame { origin: at, z, x: frc_model::math::perpendicular(z) }, depth, shoulder: false, drawn: true }
    }
    const UP: Vec3 = [0.0, 0.0, 1.0];
    const DOWN: Vec3 = [0.0, 0.0, -1.0];

    #[test]
    fn a_motor_goes_on_its_pattern() {
        // A plate of 6 mm with 4 holes on 50.8 mm, turned by 17 degrees, and a hole for the boss
        let mut plate: Vec<Mount> = (0..4).map(|n| (17.0 + 90.0 * f64::from(n)).to_radians()).map(|a| hole([100.0 + 25.4 * a.cos(), 40.0 + 25.4 * a.sin(), 6.0], UP, 5.1, 6.0)).collect();
        plate.push(hole([100.0, 40.0, 6.0], UP, 19.1, 6.0));
        plate.push(hole([0.0, 0.0, 6.0], UP, 5.1, 6.0));
        let library = crate::Library::builtin();
        let kraken = crate::mounts::documented(library.get("wcp-kraken-x60").unwrap(), None, &[]);
        let found = places(&plate, &kraken, None, None);
        let best = &found[0];
        assert_eq!((best.how, best.holes), (How::Holes, [4, 11]));
        assert!(length(sub(best.at.at, [100.0, 40.0, 6.0])) < 1e-6, "{best:?}");
        // The body is on the other side of the plate than its shaft
        assert!(length(sub(best.at.direction(UP), UP)) < 1e-9);
        // The boss alone also gives a place, with a lower score
        assert!(found.iter().any(|p| p.how == How::InBore && length(sub(p.at.at, [100.0, 40.0, 6.0])) < 1e-6 && p.score < best.score));
        // The small motor has another circle
        let small = crate::mounts::documented(library.get("wcp-kraken-x44").unwrap(), None, &[]);
        assert!(places(&plate[..4], &small, None, None).iter().all(|p| p.holes[0] < 4));
    }

    #[test]
    fn a_bearing_goes_flush_in_a_plate_and_a_shaft_through_it() {
        let library = crate::Library::builtin();
        let bearing = crate::mounts::documented(library.get("ttb-bearing-1-2-hex").unwrap(), None, &[]);
        let plate = [hole([10.0, 20.0, 6.0], UP, 28.6, 6.0), hole([10.0, 20.0, 0.0], DOWN, 28.6, 6.0)];
        let found = places(&plate, &bearing, None, None);
        assert_eq!(found[0].how, How::InBore);
        // From above: the upper face of the bearing is flush, or it starts at the lower face
        let spans: Vec<[f64; 2]> = found.iter().map(|p| [p.at.point([0.0; 3])[2], p.at.point([0.0, 0.0, 7.87])[2]]).map(|[a, b]| [a.min(b), a.max(b)]).collect();
        assert!(spans.iter().any(|s| (s[1] - 6.0).abs() < 1e-9) && spans.iter().any(|s| s[0].abs() < 1e-9), "{spans:?}");
        let shaft = crate::mounts::documented(library.get("wcp-hex-shaft-1-2").unwrap(), Some(200.0), &[]);
        let placed: Vec<Mount> = bearing.iter().map(|m| m.placed(&found[0].at)).collect();
        let through = places(&placed, &shaft, None, None);
        assert_eq!((through.len(), through[0].how, through[0].clearance), (1, How::InBore, 0.0));
        assert!((through[0].slide - (200.0 - 7.87) / 2.0).abs() < 1e-9);
        let round = crate::mounts::documented(library.get("ttb-bearing-10-25").unwrap(), None, &[]);
        assert!(places(&placed, &round, None, None).is_empty());
    }

    #[test]
    fn a_part_goes_on_the_chosen_hole_of_a_grid() {
        let grid: Vec<Mount> = (0..40).flat_map(|x| (0..2).map(move |y| hole([12.7 * f64::from(x), 12.7 * f64::from(y), 25.4], UP, 5.0, 1.6))).collect();
        let gusset: Vec<Mount> = [[0.0, 0.0], [12.7, 0.0], [25.4, 0.0], [0.0, 12.7]].map(|p| hole([p[0], p[1], 3.0], UP, 5.0, 3.0)).to_vec();
        let picked = grid[41];
        let found = places(&grid, &gusset, Some(picked.frame.origin), Some(&picked));
        assert_eq!(found[0].holes, [4, 4]);
        let meet = gusset.iter().any(|m| length(sub(found[0].at.point(m.frame.origin), picked.frame.origin)) < 1e-6);
        assert!(meet, "{:?}", found[0]);
    }
}
