//! Checks of the robot against the limits of a season, and checks of the wiring.
//!
//! A check that cannot be done says so; a missing number is never a pass.

use crate::Library;
use crate::mass;
use crate::scene::{Origin, Scene};
use crate::season::{Limit, Season};
use frc_geometry::Body;
use frc_model::{Document, Electrical, Id, Joint, JointKind, MechanismKind, Source, WireKind};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    Error,
    Warning,
    /// There is not enough data to decide
    Unknown,
    Pass,
}

#[derive(Clone, Debug, Serialize)]
pub struct Finding {
    /// Stable name; the window has the text for it in each language
    pub code: &'static str,
    pub level: Level,
    /// Number in the game manual
    pub rule: Option<String>,
    pub value: Option<f64>,
    pub limit: Option<f64>,
    /// Of `value` and `limit`: mm, kg, A or nothing
    pub unit: &'static str,
    /// Instances that need attention
    pub items: Vec<Id>,
    /// Names or numbers for the text
    pub detail: String,
}

/// Bolt heads and similar parts of 0.25 inch may stand out of the perimeter (R101, R102 of 2026)
const SMALL_PART: f64 = 0.25 * 25.4;
/// Main breaker of an FRC robot
const MAIN_BREAKER: f64 = 120.0;

type P = [f64; 2];

fn cross(o: P, a: P, b: P) -> f64 {
    (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])
}

/// Counter-clockwise convex outline
pub fn hull(mut p: Vec<P>) -> Vec<P> {
    p.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    p.dedup();
    if p.len() < 3 {
        return p;
    }
    let mut out: Vec<P> = vec![];
    let forward: Vec<P> = p.clone();
    p.reverse();
    for side in [forward, p] {
        let start = out.len();
        for q in side {
            while out.len() >= start + 2 && cross(out[out.len() - 2], out[out.len() - 1], q) <= 0.0 {
                out.pop();
            }
            out.push(q);
        }
        out.pop();
    }
    out
}

pub fn perimeter(h: &[P]) -> f64 {
    (0..h.len()).map(|i| (h[i], h[(i + 1) % h.len()])).map(|(a, b)| (a[0] - b[0]).hypot(a[1] - b[1])).sum()
}

/// Distance of a point outside a convex outline, 0 inside
fn outside(h: &[P], p: P) -> f64 {
    if h.len() < 3 {
        return 0.0;
    }
    let mut nearest = f64::MAX;
    let mut out = false;
    for i in 0..h.len() {
        let (a, b) = (h[i], h[(i + 1) % h.len()]);
        out |= cross(a, b, p) < 0.0;
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let t = (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
        nearest = nearest.min((a[0] + t * dx - p[0]).hypot(a[1] + t * dy - p[1]));
    }
    if out { nearest } else { 0.0 }
}

/// Sizes of the robot, from the triangles at their places
#[derive(Clone, Debug, Default, Serialize)]
pub struct Extent {
    pub low: [f64; 3],
    pub high: [f64; 3],
    /// Outline of the fixed parts in the bumper zone
    pub frame: Vec<P>,
    pub frame_perimeter: f64,
    /// Farthest distance outside the frame, and the instances beyond the small-part limit
    pub outside: f64,
    pub outside_items: Vec<Id>,
}

/// `zone` is the height of the bumper zone above the floor in millimetres; the floor is at the lowest point of the robot
pub fn extent(scene: &Scene, bodies: &[Option<Arc<Body>>], zone: Option<[f64; 2]>) -> Extent {
    let shapes: Vec<_> = bodies.iter().map(|b| b.as_ref().map(|b| b.rough())).collect();
    let place = |leaf: &crate::scene::Leaf| -> Vec<[f64; 3]> {
        shapes[leaf.shape].as_ref().map_or(vec![], |(p, _)| p.iter().map(|p| leaf.transform.point(p.map(f64::from))).collect())
    };
    let placed: Vec<Vec<[f64; 3]>> = scene.leaves.iter().map(place).collect();
    let mut out = Extent { low: [f64::MAX; 3], high: [f64::MIN; 3], ..Default::default() };
    for p in placed.iter().flatten() {
        for i in 0..3 {
            out.low[i] = out.low[i].min(p[i]);
            out.high[i] = out.high[i].max(p[i]);
        }
    }
    if out.low[0] > out.high[0] {
        return Extent::default();
    }
    let Some(zone) = zone.map(|z| z.map(|v| v + out.low[2])) else { return out };
    let mut points = vec![];
    for (leaf, p) in scene.leaves.iter().zip(&placed).filter(|(l, _)| !l.moving) {
        let Some((_, triangles)) = &shapes[leaf.shape] else { continue };
        for t in triangles {
            let t = t.map(|i| p[i as usize]);
            points.extend(t.iter().filter(|p| (zone[0]..=zone[1]).contains(&p[2])).map(|p| [p[0], p[1]]));
            // Where a side of the triangle goes through the lower or the upper height
            for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                for z in zone {
                    if (a[2] < z) != (b[2] < z) {
                        let k = (z - a[2]) / (b[2] - a[2]);
                        points.push([a[0] + k * (b[0] - a[0]), a[1] + k * (b[1] - a[1])]);
                    }
                }
            }
        }
        if points.len() > 200_000 {
            points = hull(points);
        }
    }
    out.frame = hull(points);
    out.frame_perimeter = perimeter(&out.frame);
    for (leaf, p) in scene.leaves.iter().zip(&placed) {
        let far = p.iter().map(|p| outside(&out.frame, [p[0], p[1]])).fold(0.0, f64::max);
        out.outside = out.outside.max(far);
        if far > SMALL_PART {
            out.outside_items.extend(leaf.path.last());
        }
    }
    out
}

/// Positions of the joints that are tried first for the reach
const POSITIONS: usize = 100;

/// Highest point and farthest point outside the frame with the joints anywhere between their limits
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reach {
    pub height: f64,
    pub outside: f64,
    /// Positions for the two numbers, as text
    pub height_at: String,
    pub outside_at: String,
}

/// Vertices that are farthest in many directions. The error of the reach is less than 1 % of the size of the part.
fn extremes(body: &Body) -> Vec<[f64; 3]> {
    let (points, _) = body.rough();
    let mut chosen = std::collections::BTreeSet::new();
    // Even directions on a sphere, by the golden angle
    for n in 0..200 {
        let z: f64 = 1.0 - (2 * n + 1) as f64 / 200.0;
        let (r, a) = ((1.0 - z * z).sqrt(), n as f64 * 2.399963229728653);
        let d = [(r * a.cos()) as f32, (r * a.sin()) as f32, z as f32];
        let along = |p: &[f32; 3]| p[0] * d[0] + p[1] * d[1] + p[2] * d[2];
        chosen.extend(points.iter().enumerate().max_by(|a, b| along(a.1).total_cmp(&along(b.1))).map(|(i, _)| i));
    }
    chosen.into_iter().map(|i| points[i].map(f64::from)).collect()
}

/// `None` if no joint with limits can move. `drawn` is the extent of the robot as it is.
pub fn reach(document: &Document, library: &Library, scene: &Scene, bodies: &[Option<Arc<Body>>], drawn: &Extent) -> Option<Reach> {
    let joints: Vec<(&Joint, [f64; 2])> = document
        .assemblies
        .iter()
        .flat_map(|a| &a.joints)
        .filter(|j| j.kind != JointKind::Fixed && j.follows.is_none())
        .filter_map(|j| Some((j, j.limits.filter(|l| l[1] > l[0])?)))
        .collect();
    if joints.is_empty() || !scene.leaves.iter().any(|l| l.moving) {
        return None;
    }
    let mut points: HashMap<usize, Vec<[f64; 3]>> = HashMap::new();
    for l in scene.leaves.iter().filter(|l| l.moving) {
        if let Some(b) = &bodies[l.shape] {
            points.entry(l.shape).or_insert_with(|| extremes(b));
        }
    }
    // Height above the floor and distance outside the frame; `at` is from 0 to 1 between the limits
    let measure = |at: &[f64]| -> [f64; 2] {
        let values = joints.iter().zip(at).map(|((j, [low, high]), k)| (j.id, low + (high - low) * k)).collect();
        let mut out = [f64::MIN, 0.0f64];
        // The order of the leaves and shapes does not depend on the positions
        for l in Scene::of(document, library, &values).leaves.iter().filter(|l| l.moving) {
            for p in points.get(&l.shape).into_iter().flatten().map(|p| l.transform.point(*p)) {
                out = [out[0].max(p[2] - drawn.low[2]), out[1].max(outside(&drawn.frame, [p[0], p[1]]))];
            }
        }
        out
    };
    // Even positions first: the parts of n times an irrational number, another one for each joint
    let step = |n: usize| ((n * n + n + 41) as f64).sqrt().fract();
    let mut starts: Vec<Vec<f64>> = (1..=POSITIONS).map(|i| (0..joints.len()).map(|n| (i as f64 * step(n)).fract()).collect()).collect();
    starts.push(joints.iter().map(|(j, [low, high])| ((j.value - low) / (high - low)).clamp(0.0, 1.0)).collect());
    let found: Vec<[f64; 2]> = starts.iter().map(|at| measure(at)).collect();
    // Then the best ones get better, one joint after the other. A slider is farthest at one of its ends.
    let best = |goal: usize| {
        let mut order: Vec<usize> = (0..starts.len()).collect();
        order.sort_by(|a, b| found[*b][goal].total_cmp(&found[*a][goal]));
        let mut best = (f64::MIN, vec![]);
        for start in order.into_iter().take(3).chain([starts.len() - 1]) {
            let (mut at, mut value) = (starts[start].clone(), found[start][goal]);
            for _ in 0..4 {
                let before = value;
                for n in 0..joints.len() {
                    let parts = if joints[n].0.kind == JointKind::Revolute { 72 } else { 1 };
                    let mut next = at.clone();
                    for k in 0..=parts {
                        next[n] = k as f64 / parts as f64;
                        let v = measure(&next)[goal];
                        if v > value + 1e-6 {
                            (value, at[n]) = (v, next[n]);
                        }
                    }
                }
                if value - before < 0.1 {
                    break;
                }
            }
            if value > best.0 {
                best = (value, at);
            }
        }
        best
    };
    let text = |at: &[f64]| joints.iter().zip(at).map(|((j, [low, high]), k)| format!("{} {:.0}", j.name, low + (high - low) * k)).collect::<Vec<_>>().join(", ");
    let mut out = Reach { height: drawn.high[2] - drawn.low[2], outside: drawn.outside, ..Default::default() };
    let (up, far) = (best(0), best(1));
    if up.0 > out.height + 0.01 {
        (out.height, out.height_at) = (up.0, text(&up.1));
    }
    if far.0 > out.outside + 0.01 {
        (out.outside, out.outside_at) = (far.0, text(&far.1));
    }
    Some(out)
}

pub(crate) fn finding(code: &'static str, level: Level) -> Finding {
    Finding { code, level, rule: None, value: None, limit: None, unit: "", items: vec![], detail: String::new() }
}

/// Compares a value with a limit; `None` for a limit that this season does not have
fn compare(code: &'static str, value: f64, limit: &Option<Limit>, unit: &'static str) -> Option<Finding> {
    let limit = limit.as_ref()?;
    let most = limit.metric();
    // Rounding of the drawing must not fail a robot that is exactly at the limit
    let level = if value > most * (1.0 + 1e-6) { Level::Error } else if value > 0.97 * most { Level::Warning } else { Level::Pass };
    Some(Finding { rule: Some(limit.rule.clone()), value: Some(value), limit: Some(most), unit, ..finding(code, level) })
}

pub fn check(document: &Document, library: &Library, scene: &Scene, bodies: &[Option<Arc<Body>>], season: Option<&Season>) -> Vec<Finding> {
    let mut out = vec![];
    let broken: Vec<Id> = scene.leaves.iter().filter(|l| bodies[l.shape].is_none()).filter_map(|l| l.path.last().copied()).collect();
    if !broken.is_empty() {
        out.push(Finding { items: broken, ..finding("no_geometry", Level::Unknown) });
    }
    let missing: Vec<&str> = scene.shapes.iter().filter_map(|s| if let Origin::Missing(k) = &s.origin { Some(&**k) } else { None }).collect();
    if !missing.is_empty() {
        out.push(Finding { detail: missing.join(", "), ..finding("not_in_library", Level::Unknown) });
    }
    match season {
        None => out.push(finding("no_season", Level::Unknown)),
        Some(s) if !scene.leaves.is_empty() => robot(document, library, scene, bodies, s, &mut out),
        Some(_) => {}
    }
    wiring(document, library, scene, season, &mut out);
    out.sort_by_key(|f| f.level);
    out
}

fn robot(document: &Document, library: &Library, scene: &Scene, bodies: &[Option<Arc<Body>>], season: &Season, out: &mut Vec<Finding>) {
    let m = mass::report(document, library, scene, bodies);
    match compare("weight", m.mass_without_battery_kg, &season.weight, "kg") {
        None => out.push(finding("weight_not_published", Level::Unknown)),
        // Too heavy stays too heavy, but a pass needs every mass
        Some(f) if !m.unknown.is_empty() && f.level != Level::Error => {
            out.push(Finding { level: Level::Unknown, items: m.unknown, code: "weight_incomplete", ..f });
        }
        Some(f) => out.push(f),
    }
    let e = extent(scene, bodies, season.bumper_zone_in.map(|z| z.map(|v| v * 25.4)));
    let height = e.high[2] - e.low[2];
    // The drawing shows one position; the program cannot know if it is the starting one
    out.extend(compare("start_height", height, &season.start_height, "mm"));
    out.extend(compare("height", height, &season.height, "mm"));
    if season.perimeter.is_some() {
        if e.frame.len() < 3 {
            out.push(finding("no_frame", Level::Unknown));
        } else {
            out.extend(compare("perimeter", e.frame_perimeter, &season.perimeter, "mm"));
            if e.outside > SMALL_PART {
                let f = compare("extension", e.outside, &season.extension, "mm").unwrap_or(finding("extension", Level::Unknown));
                let level = if f.level == Level::Pass { Level::Warning } else { f.level };
                out.push(Finding { level, items: e.outside_items.clone(), ..f });
            }
        }
    }
    if let Some(r) = reach(document, library, scene, bodies, &e) {
        // The robot program can keep a mechanism inside the limit, so this is not a failure
        let soft = |f: Finding, detail: String| Finding { level: if f.level == Level::Error { Level::Warning } else { f.level }, detail, ..f };
        out.extend(compare("reach_height", r.height, &season.height, "mm").map(|f| soft(f, r.height_at)));
        if e.frame.len() >= 3 && r.outside > SMALL_PART {
            out.extend(compare("reach_extension", r.outside, &season.extension, "mm").map(|f| soft(f, r.outside_at)));
        }
    }
    let drive: u32 = document.mechanisms.iter().filter(|m| matches!(m.kind, MechanismKind::Drivetrain { .. })).map(|m| m.motors).sum();
    if drive > 0 {
        out.extend(compare("drive_motors", drive as f64, &season.drive_motors, "").map(|f| {
            // Exactly the allowed number is normal
            let level = if f.level == Level::Warning { Level::Pass } else { f.level };
            Finding { level, ..f }
        }));
    }
}

fn wiring(document: &Document, library: &Library, scene: &Scene, season: Option<&Season>, out: &mut Vec<Finding>) {
    let mut by_number: HashMap<(String, String, u8), Vec<(Id, String)>> = HashMap::new();
    let (mut without, mut devices) = (vec![], 0);
    let mut channels: HashMap<u8, Vec<Id>> = HashMap::new();
    let mut wired: HashSet<(u8, Id)> = HashSet::new();
    for leaf in &scene.leaves {
        let Some(&id) = leaf.path.last() else { continue };
        let Some((_, instance)) = document.instance(id) else { continue };
        let Source::Component { key, .. } = &instance.source else { continue };
        let Some(c) = library.get(key) else { continue };
        let e = instance.electrical.clone().unwrap_or_default();
        if let Some(n) = e.channel {
            channels.entry(n).or_default().push(id);
        }
        if !c.is_can_device() {
            continue;
        }
        devices += 1;
        let Electrical { can_id, can_bus, .. } = e;
        match can_id {
            None => without.push(id),
            // Devices of another kind or maker may have the same number
            Some(n) => by_number
                .entry((can_bus.unwrap_or_default(), format!("{} {}", c.manufacturer, c.category), n))
                .or_default()
                .push((id, instance.name.clone())),
        }
    }
    for ((bus, _, n), list) in by_number.into_iter().filter(|(_, l)| l.len() > 1) {
        let names: Vec<String> = list.iter().map(|(_, n)| n.clone()).collect();
        let bus = if bus.is_empty() { String::new() } else { format!(" ({bus})") };
        let items = list.iter().map(|(id, _)| *id).collect();
        out.push(Finding { items, value: Some(n as f64), detail: format!("{}{bus}", names.join(", ")), ..finding("can_duplicate", Level::Error) });
    }
    if !without.is_empty() {
        out.push(Finding { items: without, ..finding("can_missing", Level::Warning) });
    } else if devices > 0 && !out.iter().any(|f| f.code == "can_duplicate") {
        out.push(Finding { value: Some(devices as f64), ..finding("can_ok", Level::Pass) });
    }
    // One terminal takes one wire, also if both go to the same device
    for w in document.wires.iter().filter(|w| w.kind == WireKind::Power) {
        if let Some(n) = w.channel {
            let list = channels.entry(n).or_default();
            // The channel of the device and of its wire are the same thing
            match list.iter().position(|id| *id == w.to.instance && !wired.contains(&(n, *id))) {
                Some(_) => wired.insert((n, w.to.instance)),
                None => { list.push(w.to.instance); wired.insert((n, w.to.instance)) }
            };
        }
    }
    for (n, items) in channels.into_iter().filter(|(_, l)| l.len() > 1) {
        out.push(Finding { items, value: Some(n as f64), ..finding("channel_shared", Level::Warning) });
    }

    let mut wires_ok = 0;
    // The main wires have their own check, see `wiring::check`
    for w in document.wires.iter().filter(|w| !matches!(w.kind, WireKind::Positive | WireKind::Negative)) {
        let ends = vec![w.from.instance, w.to.instance];
        let Some(breaker) = w.breaker_a else { continue };
        if let Some(limit) = season.and_then(|s| s.breaker.as_ref()).filter(|l| breaker > l.value) {
            out.push(Finding {
                rule: Some(limit.rule.clone()), value: Some(breaker), limit: Some(limit.value), unit: "A", items: ends.clone(), detail: w.name.clone(),
                ..finding("breaker_too_large", Level::Error)
            });
        }
        // The first row that covers this breaker has the thinnest wire
        let Some(row) = season.and_then(|s| s.wires.iter().find(|r| breaker <= r.breaker_a)) else { continue };
        let rule = season.and_then(|s| s.wire_rule.clone());
        let base = Finding { rule, limit: Some(row.awg as f64), items: ends, detail: w.name.clone(), ..finding("wire_unknown", Level::Unknown) };
        match w.awg {
            None => out.push(base),
            Some(awg) if awg > row.awg => out.push(Finding { code: "wire_too_thin", level: Level::Error, value: Some(awg as f64), ..base }),
            Some(_) => wires_ok += 1,
        }
    }
    if wires_ok > 0 {
        out.push(Finding { value: Some(wires_ok as f64), ..finding("wires_ok", Level::Pass) });
    }

    let supply: f64 = document.mechanisms.iter().map(|m| m.motors as f64 * m.current_limit_a).sum();
    if supply > 0.0 {
        // A breaker takes more than its number for some seconds, so this is advice and not a rule
        let level = if supply > 2.0 * MAIN_BREAKER { Level::Warning } else { Level::Pass };
        out.push(Finding { value: Some(supply), unit: "A", ..finding("current_budget", level) });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hull_ignores_inner_points() {
        let mut p: Vec<P> = vec![[0.0, 0.0], [700.0, 0.0], [700.0, 600.0], [0.0, 600.0], [350.0, 0.0]];
        p.extend((0..50).map(|i| [10.0 + i as f64, 20.0 + 3.0 * i as f64]));
        let h = hull(p);
        assert_eq!((h.len(), perimeter(&h)), (4, 2600.0));
        assert_eq!(outside(&h, [750.0, 300.0]), 50.0);
        assert_eq!(outside(&h, [100.0, 300.0]), 0.0);
        assert!((outside(&h, [703.0, 604.0]) - 5.0).abs() < 1e-9);
    }

    #[test]
    fn a_limit_in_inches_is_compared_in_millimetres() {
        let limit = Some(Limit { value: 110.0, unit: "in".into(), rule: "R104".into() });
        let level = |v| compare("perimeter", v, &limit, "mm").unwrap().level;
        assert_eq!((level(2794.0), level(2795.0), level(2600.0)), (Level::Warning, Level::Error, Level::Pass));
        assert!(compare("perimeter", 1.0, &None, "mm").is_none());
    }
}
