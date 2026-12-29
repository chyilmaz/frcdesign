//! Sorts items in the same place: a screw in its thread and a hub in its gear are meant so, a tube through a battery is not.
//!
//! Only the geometry decides, never a name alone. What nobody can know from a simple shape is a class of its own, and equal
//! pairs are one row.

use crate::library::Component;
use crate::mounts::{Kind, Mount};
use crate::overlap::Report;
use crate::works::{Robot, toothed};
use frc_model::Id;
use frc_model::math::{Vec3, dot, length, scale, sub};
use serde::Serialize;
use std::collections::HashMap;
use std::f64::consts::PI;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Class {
    Problem,
    /// One item is a bought part with a simple shape
    Unsure,
    Intended,
}

/// Pairs that are the same thing at several places
#[derive(Clone, Debug, Serialize)]
pub struct Group {
    pub class: Class,
    /// Stable name; the window has the text for it
    pub reason: &'static str,
    pub names: [String; 2],
    /// The largest one of the group
    pub volume_mm3: f64,
    pub pairs: Vec<[Vec<Id>; 2]>,
}

/// A line that a round item turns around, with both ends along it
struct Line {
    at: Vec3,
    way: Vec3,
    ends: [f64; 2],
}

impl Line {
    /// Distance of a point from the line, and its place along it
    fn of(&self, p: Vec3) -> (f64, f64) {
        let v = sub(p, self.at);
        let along = dot(v, self.way);
        (length(sub(v, scale(self.way, along))), along)
    }

    /// Length that both have on this line; nothing if the axes are not the same
    fn shared(&self, m: &Mount) -> Option<f64> {
        let (far, a) = self.of(m.frame.origin);
        let b = self.of(m.base()).1;
        (far < 0.5 && dot(self.way, m.frame.z).abs() > 0.999).then(|| self.ends[1].min(a.max(b)) - self.ends[0].max(a.min(b))).filter(|l| *l > 0.05)
    }
}

/// Press fits and splines go into each other less than this, on average around the bore
const DEEP: f64 = 1.0;
/// Bought parts that are only a box or a cylinder without the file of the maker
const SIMPLE: [&str; 8] = ["motor", "swerve_module", "electronics", "power", "motor_controller", "pneumatics", "sensor", "gearbox"];

fn number(c: Option<&Component>, key: &str) -> Option<f64> {
    c.and_then(|c| c.number(key))
}

fn simple(r: &Robot, n: usize) -> bool {
    r.component(n).is_some_and(|c| c.cad.is_none() && SIMPLE.contains(&&*c.category))
}

/// The thread of a screw below its head
fn screw(r: &Robot, n: usize) -> Option<(Line, f64)> {
    let c = r.component(n);
    let (d, long) = (number(c, "threadDiameterMm")?, number(c, "lengthMm")?);
    let t = &r.scene.leaves[n].transform;
    r.is(n, "fastener").then(|| (Line { at: t.at, way: t.direction([0.0, 0.0, 1.0]), ends: [-long, 0.0] }, d))
}

/// `a` is a screw: is it in its hole or in its nut?
fn thread(r: &Robot, a: usize, b: usize, volume: f64) -> Option<(Class, &'static str)> {
    let (line, d) = screw(r, a)?;
    if r.is(b, "fastener") {
        let t = &r.scene.leaves[b].transform;
        let nut = number(r.component(b), "lengthMm").is_none();
        return (nut && line.of(t.at).0 < 0.5 && dot(line.way, t.direction([0.0, 0.0, 1.0])).abs() > 0.999).then_some((Class::Intended, "nut"));
    }
    let holes: Vec<(f64, f64)> = r.mounts[b].iter().filter(|m| m.kind == Kind::Hole && !m.hex).filter_map(|m| Some((m.size, line.shared(m)?))).collect();
    if holes.is_empty() {
        return simple(r, b).then_some((Class::Unsure, "no_screw_holes"));
    }
    if holes.iter().any(|h| h.0 < 0.7 * d) {
        return Some((Class::Problem, "hole_small"));
    }
    // Each hole is in the list from both of its ends
    let most: f64 = holes.iter().filter(|h| h.0 < d).map(|h| PI / 4.0 * (d * d - h.0 * h.0) * h.1).sum::<f64>() / 2.0;
    (volume <= 1.2 * most + 2.0).then_some((Class::Intended, "thread"))
}

/// Two items on one axis, one in the other, with a depth that a press fit or a spline has
fn pressed(r: &Robot, a: usize, b: usize, volume: f64) -> bool {
    let from = |m: &Mount| Line { at: m.frame.origin, way: m.frame.z, ends: [-m.depth, 0.0] };
    let shallow = |d: f64, long: f64| volume <= DEEP * PI * d * long;
    let drawn = r.mounts[a].iter().filter(|m| m.kind == Kind::Hole).any(|h| {
        r.mounts[b].iter().filter(|s| s.kind == Kind::Shaft && s.size > h.size - 1.0 && s.size < h.size * 1.16 + 2.0 * DEEP).any(|s| from(h).shared(s).is_some_and(|l| shallow(h.size, l)))
    });
    if drawn {
        return true;
    }
    // A spline has no complete cylinder, so the bore of one and the outside of the other one count
    let round = |n: usize| r.component(n).is_some_and(|c| ["power_transmission", "wheel", "bearing", "shaft", "gearbox"].contains(&&*c.category));
    if !round(a) || !round(b) {
        return false;
    }
    let axis = |n: usize| {
        let (body, t) = (r.body(n)?, &r.scene.leaves[n].transform);
        // The axis of the body that has the same size in the two other directions
        let size: Vec3 = std::array::from_fn(|i| body.solid.high[i] - body.solid.low[i]);
        let k = (0..3).find(|k| { let (x, y) = (size[(k + 1) % 3], size[(k + 2) % 3]); (x - y).abs() < 0.03 * x.max(y) })?;
        let middle: Vec3 = std::array::from_fn(|i| (body.solid.high[i] + body.solid.low[i]) / 2.0);
        let way = t.direction(std::array::from_fn(|i| if i == k { 1.0 } else { 0.0 }));
        Some((Line { at: t.point(middle), way, ends: [-size[k] / 2.0, size[k] / 2.0] }, size[(k + 1) % 3]))
    };
    let (Some((x, dx)), Some((y, dy))) = (axis(a), axis(b)) else { return false };
    let (far, along) = x.of(y.at);
    let long = x.ends[1].min(along + y.ends[1]) - x.ends[0].max(along + y.ends[0]);
    far < 0.3 && dot(x.way, y.way).abs() > 0.999 && long > 1.0 && shallow(dx.min(dy), long)
}

/// Gears at the distance that their teeth need
fn mesh(a: usize, b: usize, gears: &HashMap<usize, Vec<(Vec3, Vec3, f64, f64)>>) -> bool {
    let (Some(x), Some(y)) = (gears.get(&a), gears.get(&b)) else { return false };
    x.iter().any(|(p, way, d, m)| y.iter().any(|(q, _, e, _)| {
        let v = sub(*q, *p);
        let distance = length(sub(v, scale(*way, dot(v, *way))));
        distance > (d + e) / 2.0 - 0.1 && distance < (d + e) / 2.0 + 2.0 * m
    }))
}

/// Name without the number at its end
fn plain(name: &str) -> &str {
    name.trim_end_matches(|c: char| c.is_ascii_digit()).trim_end_matches([' ', '-', '_', '#']).trim_end()
}

/// Problems first, then the largest one
pub fn sort(r: &Robot, report: &Report) -> Vec<Group> {
    let index: HashMap<&[Id], usize> = r.scene.leaves.iter().enumerate().map(|(n, l)| (&l.path[..], n)).collect();
    let mut gears: HashMap<usize, Vec<_>> = HashMap::new();
    for g in toothed(r, false) {
        gears.entry(g.leaf).or_default().push((g.center, g.axis, g.teeth * g.step, g.step));
    }
    let mut out: Vec<Group> = vec![];
    let mut known: HashMap<(Class, &'static str, [String; 2]), usize> = HashMap::new();
    for p in &report.pairs {
        let (Some(&a), Some(&b)) = (index.get(&p.paths[0][..]), index.get(&p.paths[1][..])) else { continue };
        let v = p.volume_mm3;
        let (class, reason) = if let Some(found) = thread(r, a, b, v).or_else(|| thread(r, b, a, v)) {
            found
        } else if mesh(a, b, &gears) {
            (Class::Intended, "teeth")
        } else if pressed(r, a, b, v) || pressed(r, b, a, v) {
            (Class::Intended, "pressed")
        } else if simple(r, a) || simple(r, b) {
            (Class::Unsure, "simple_shape")
        } else {
            (Class::Problem, "same_place")
        };
        let short = |n: &String| { let s = plain(n); if s.is_empty() { n.clone() } else { s.to_owned() } };
        let mut names = [short(&p.names[0]), short(&p.names[1])];
        let mut paths = p.paths.clone();
        if names[0] > names[1] {
            names.reverse();
            paths.reverse();
        }
        let at = *known.entry((class, reason, names.clone())).or_insert_with(|| {
            out.push(Group { class, reason, names, volume_mm3: v, pairs: vec![] });
            out.len() - 1
        });
        out[at].volume_mm3 = out[at].volume_mm3.max(v);
        out[at].pairs.push(paths);
    }
    // One pair keeps the full names
    for g in out.iter_mut().filter(|g| g.pairs.len() == 1) {
        for (name, path) in g.names.iter_mut().zip(&g.pairs[0]) {
            if let Some(n) = index.get(&path[..]) {
                *name = r.scene.leaves[*n].name.clone();
            }
        }
    }
    out.sort_by(|a, b| a.class.cmp(&b.class).then(b.volume_mm3.total_cmp(&a.volume_mm3)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_at_the_end_are_not_part_of_a_name() {
        assert_eq!((plain("Guide bar 12"), plain("#10-32 x 0.50 in Screw"), plain("Plate-3")), ("Guide bar", "#10-32 x 0.50 in Screw", "Plate"));
    }
}
