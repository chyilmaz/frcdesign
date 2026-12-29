//! Checks of the robot against the limits of a season, and checks of the wiring.
//!
//! A check that cannot be done says so; a missing number is never a pass.

use crate::Library;
use crate::mass;
use crate::scene::{Aside, Origin, Scene};
use crate::season::{Limit, Season};
use frc_geometry::Body;
use frc_model::{Document, Electrical, Id, Joint, JointKind, Source, Transform, WireKind};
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
pub(crate) const SMALL_PART: f64 = 0.25 * 25.4;
/// Main breaker of an FRC robot
const MAIN_BREAKER: f64 = 120.0;

pub(crate) type P = [f64; 2];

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
pub(crate) fn outside(h: &[P], p: P) -> f64 {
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
    let boxes: Vec<[[f64; 3]; 2]> = placed
        .iter()
        .map(|p| p.iter().fold([[f64::MAX; 3], [f64::MIN; 3]], |[l, h], p| [std::array::from_fn(|i| l[i].min(p[i])), std::array::from_fn(|i| h[i].max(p[i]))]))
        .collect();
    let mut out = Extent { low: [f64::MAX; 3], high: [f64::MIN; 3], ..Default::default() };
    for [low, high] in boxes.iter().zip(&scene.leaves).filter(|(_, l)| l.aside != Some(Aside::Outside)).map(|(b, _)| b) {
        for i in 0..3 {
            out.low[i] = out.low[i].min(low[i]);
            out.high[i] = out.high[i].max(high[i]);
        }
    }
    if out.low[0] > out.high[0] {
        return Extent::default();
    }
    let Some(zone) = zone.map(|z| z.map(|v| v + out.low[2])) else { return out };
    // Nearly everything is inside, and its box shows that at once
    let inside = |frame: &[P], [low, high]: &[[f64; 3]; 2]| {
        frame.len() > 2 && [[low[0], low[1]], [low[0], high[1]], [high[0], low[1]], [high[0], high[1]]].iter().all(|c| outside(frame, *c) == 0.0)
    };
    for ((leaf, p), size) in scene.leaves.iter().zip(&placed).zip(&boxes).filter(|((l, _), _)| !l.moving && l.aside.is_none()) {
        let Some((_, triangles)) = &shapes[leaf.shape] else { continue };
        if size[0][2] > zone[1] || size[1][2] < zone[0] || inside(&out.frame, size) {
            continue;
        }
        let mut points = std::mem::take(&mut out.frame);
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
        out.frame = hull(points);
    }
    out.frame_perimeter = perimeter(&out.frame);
    for ((leaf, p), size) in scene.leaves.iter().zip(&placed).zip(&boxes) {
        if out.frame.len() < 3 || leaf.aside.is_some() || inside(&out.frame, size) {
            continue;
        }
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
    /// Mechanisms that can be over different sides of the frame at the same time
    pub different: Vec<String>,
    /// Without a frame: points around the whole movement
    pub around: Vec<P>,
}

/// Points that are farthest in many directions. The error of the reach is less than 1 % of the size of the part.
pub(crate) fn extremes(points: &[[f64; 3]]) -> Vec<[f64; 3]> {
    let mut chosen = std::collections::BTreeSet::new();
    // Even directions on a sphere, by the golden angle
    for n in 0..200 {
        let z: f64 = 1.0 - (2 * n + 1) as f64 / 200.0;
        let (r, a) = ((1.0 - z * z).sqrt(), n as f64 * 2.399963229728653);
        let d = [r * a.cos(), r * a.sin(), z];
        let along = |p: &[f64; 3]| p[0] * d[0] + p[1] * d[1] + p[2] * d[2];
        chosen.extend(points.iter().enumerate().max_by(|a, b| along(a.1).total_cmp(&along(b.1))).map(|(i, _)| i));
    }
    chosen.into_iter().map(|i| points[i]).collect()
}

/// One movement on the way from the robot to an item: `before`, then the joint at `ratio` times the position of the free joint
#[derive(Clone)]
struct Movement<'a> {
    before: Transform,
    joint: &'a Joint,
    free: Id,
    ratio: f64,
}

/// Items that move as one body, for example an arm with everything on it
struct Moving<'a> {
    way: Vec<Movement<'a>>,
    points: Vec<[f64; 3]>,
}

/// The movements down to an item, and its place after the last one
fn way<'a>(document: &'a Document, path: &[Id], free: &HashMap<Id, [f64; 2]>) -> Option<(Vec<Movement<'a>>, Transform)> {
    let (mut out, mut place) = (vec![], Transform::default());
    let mut assembly = document.assembly(document.root)?;
    for id in path {
        let mut chain = vec![];
        let mut at = *id;
        while let Some(j) = assembly.joints.iter().find(|j| j.child == at).filter(|_| chain.len() <= assembly.joints.len()) {
            chain.push(j);
            at = j.parent;
        }
        let rest = |id: Id| assembly.instance(id).map(|i| i.transform);
        place = place.then_local(&rest(at)?);
        for j in chain.into_iter().rev() {
            let (mut driver, mut ratio) = (j, 1.0);
            for _ in 0..assembly.joints.len() {
                let Some((f, next)) = driver.follows.and_then(|f| Some((f, assembly.joints.iter().find(|j| j.id == f.joint)?))) else { break };
                (driver, ratio) = (next, ratio * f.ratio);
            }
            if j.kind != JointKind::Fixed && free.contains_key(&driver.id) {
                out.push(Movement { before: std::mem::take(&mut place), joint: j, free: driver.id, ratio });
            } else {
                place = place.then_local(&j.motion(ratio * driver.value));
            }
            place = place.then_local(&rest(j.parent)?.inverse().then_local(&rest(j.child)?));
        }
        if let Source::Assembly { id } = &assembly.instance(*id)?.source {
            assembly = document.assembly(*id)?;
        }
    }
    Some((out, place))
}

/// The place of a body with its joints at positions from 0 to 1
fn placed(body: &Moving, joints: &[(Id, bool, [f64; 2], f64)], at: &[f64]) -> Transform {
    let mut place = Transform::default();
    for m in &body.way {
        let n = joints.iter().position(|j| j.0 == m.free).expect("the joints are the ones of this way");
        let [low, high] = joints[n].2;
        place = place.then_local(&m.before).then_local(&m.joint.motion(m.ratio * (low + (high - low) * at[n])));
    }
    place
}

/// The best value of one body, with the positions of its joints
fn farthest(body: &Moving, joints: &[(Id, bool, [f64; 2], f64)], measure: impl Fn(&[f64; 3]) -> f64) -> (f64, Vec<f64>) {
    let value = |at: &[f64]| {
        let place = placed(body, joints, at);
        body.points.iter().map(|p| measure(&place.point(*p))).fold(f64::MIN, f64::max)
    };
    // Even positions first: the parts of n times an irrational number, another one for each joint
    let step = |n: usize| ((n * n + n + 41) as f64).sqrt().fract();
    let mut starts: Vec<Vec<f64>> = (1..=POSITIONS).map(|i| (0..joints.len()).map(|n| (i as f64 * step(n)).fract()).collect()).collect();
    starts.push(joints.iter().map(|(_, _, [low, high], now)| ((now - low) / (high - low)).clamp(0.0, 1.0)).collect());
    let mut found: Vec<(f64, Vec<f64>)> = starts.into_iter().map(|at| (value(&at), at)).collect();
    let drawn = found.last().cloned();
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    // Then the best ones get better, one joint after the other. A slider is farthest at one of its ends.
    let mut best = (f64::MIN, vec![]);
    for (mut now, mut at) in found.into_iter().take(3).chain(drawn) {
        for _ in 0..4 {
            let before = now;
            for n in 0..joints.len() {
                let parts = if joints[n].1 { 72 } else { 1 };
                let mut next = at.clone();
                for k in 0..=parts {
                    next[n] = k as f64 / parts as f64;
                    let v = value(&next);
                    if v > now + 1e-6 {
                        (now, at[n]) = (v, next[n]);
                    }
                }
            }
            if now - before < 0.1 {
                break;
            }
        }
        if now > best.0 {
            best = (now, at);
        }
    }
    best
}

/// `None` if no joint with limits can move. `drawn` is the extent of the robot as it is.
///
/// Items that move together are one body, and only the joints on the way to a body count for it. So the work grows with the
/// number of moving bodies and not with items times joints.
pub fn reach(document: &Document, scene: &Scene, bodies: &[Option<Arc<Body>>], drawn: &Extent) -> Option<Reach> {
    let free: HashMap<Id, &Joint> = document
        .assemblies
        .iter()
        .flat_map(|a| &a.joints)
        .filter(|j| j.kind != JointKind::Fixed && j.follows.is_none() && j.limits.is_some_and(|l| l[1] > l[0]))
        .map(|j| (j.id, j))
        .collect();
    let limits = free.iter().map(|(id, j)| (*id, j.limits.expect("only joints with limits"))).collect();
    let mut shapes: HashMap<usize, Vec<[f64; 3]>> = HashMap::new();
    let mut moving: HashMap<Vec<Id>, Moving> = HashMap::new();
    for leaf in scene.leaves.iter().filter(|l| l.moving && l.aside.is_none()) {
        let Some((way, place)) = way(document, &leaf.path, &limits).filter(|w| !w.0.is_empty()) else { continue };
        let Some(body) = &bodies[leaf.shape] else { continue };
        let points = shapes.entry(leaf.shape).or_insert_with(|| extremes(&body.rough().0.iter().map(|p| p.map(f64::from)).collect::<Vec<_>>()));
        // The same joint can be in the robot more than once, so the assemblies on the way are part of the name
        let last = way.last().expect("the way is not empty").joint.id;
        let depth = leaf.path.iter().position(|id| document.instance(*id).is_some_and(|(a, _)| a.joints.iter().any(|j| j.id == last))).unwrap_or(0);
        let key = leaf.path[..depth].iter().copied().chain(way.iter().map(|m| m.joint.id)).collect();
        moving.entry(key).or_insert_with(|| Moving { way, points: vec![] }).points.extend(points.iter().map(|p| place.point(*p)));
    }
    if moving.is_empty() {
        return None;
    }
    let work: Vec<Moving> = moving.into_values().map(|m| Moving { points: extremes(&m.points), ..m }).collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let text = |joints: &[(Id, bool, [f64; 2], f64)], at: &[f64]| {
        joints.iter().zip(at).map(|((id, _, [low, high], _), k)| format!("{} {:.0}", free[id].name, low + (high - low) * k)).collect::<Vec<_>>().join(", ")
    };
    let one = || {
        let mut best = Reach { height: f64::MIN, outside: f64::MIN, ..Default::default() };
        // The side of the frame for each first joint
        let mut over: Vec<(Id, usize)> = vec![];
        while let Some(m) = work.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
            let mut joints: Vec<(Id, bool, [f64; 2], f64)> = vec![];
            for w in &m.way {
                if joints.iter().all(|j| j.0 != w.free) {
                    joints.push((w.free, free[&w.free].kind == JointKind::Revolute, limits[&w.free], free[&w.free].value));
                }
            }
            let (up, at) = farthest(m, &joints, |p| p[2] - drawn.low[2]);
            if up > best.height {
                (best.height, best.height_at) = (up, text(&joints, &at));
            }
            let (out, at) = farthest(m, &joints, |p| outside(&drawn.frame, [p[0], p[1]]));
            if out > SMALL_PART {
                let place = placed(m, &joints, &at);
                let far = m.points.iter().map(|p| place.point(*p)).map(|p| [p[0], p[1]]).max_by(|a, b| outside(&drawn.frame, *a).total_cmp(&outside(&drawn.frame, *b)));
                over.extend(far.and_then(|p| crate::legal::side_of(&drawn.frame, p)).map(|side| (m.way[0].free, side)));
            }
            if out > best.outside {
                (best.outside, best.outside_at) = (out, text(&joints, &at));
            }
            // Without a frame the size from above counts
            if drawn.frame.is_empty() {
                for k in 0..8 {
                    let (y, x) = (f64::from(k) * std::f64::consts::FRAC_PI_4).sin_cos();
                    let (_, at) = farthest(m, &joints, |p| p[0] * x + p[1] * y);
                    let place = placed(m, &joints, &at);
                    best.around.extend(m.points.iter().map(|p| place.point(*p)).map(|p| [p[0], p[1]]));
                }
            }
        }
        (best, over)
    };
    let found: Vec<(Reach, Vec<(Id, usize)>)> = std::thread::scope(|s| {
        let threads: Vec<_> = (0..work.len().min(8)).map(|_| s.spawn(one)).collect();
        threads.into_iter().map(|t| t.join().expect("the search does not panic")).collect()
    });
    let mut out = Reach { height: drawn.high[2] - drawn.low[2], outside: drawn.outside, ..Default::default() };
    let mut over: Vec<(Id, usize)> = found.iter().flat_map(|f| f.1.iter().copied()).collect();
    over.sort_by_key(|o| o.0.to_string());
    over.dedup();
    let names: Vec<String> = over.iter().filter(|a| over.iter().any(|b| a.0 != b.0 && a.1 != b.1)).map(|o| free[&o.0].name.clone()).collect();
    names.into_iter().for_each(|n| if !out.different.contains(&n) { out.different.push(n) });
    for (r, _) in found {
        out.around.extend(r.around);
        if r.height > out.height + 0.01 {
            (out.height, out.height_at) = (r.height, r.height_at);
        }
        if r.outside > out.outside + 0.01 {
            (out.outside, out.outside_at) = (r.outside, r.outside_at);
        }
    }
    Some(out)
}

pub(crate) fn finding(code: &'static str, level: Level) -> Finding {
    Finding { code, level, rule: None, value: None, limit: None, unit: "", items: vec![], detail: String::new() }
}

/// Compares a value with a limit; `None` for a limit that this season does not have
pub(crate) fn compare(code: &'static str, value: f64, limit: &Option<Limit>, unit: &'static str) -> Option<Finding> {
    let limit = limit.as_ref()?;
    let most = limit.metric();
    // Rounding of the drawing must not fail a robot that is exactly at the limit
    let level = if value > most * (1.0 + 1e-6) { Level::Error } else if value > 0.97 * most { Level::Warning } else { Level::Pass };
    Some(Finding { rule: Some(limit.rule.clone()), value: Some(value), limit: Some(most), unit, ..finding(code, level) })
}

/// The same for the least value
pub(crate) fn at_least(code: &'static str, value: f64, limit: &Option<Limit>, unit: &'static str) -> Option<Finding> {
    let limit = limit.as_ref()?;
    let least = limit.metric();
    // One tenth of a millimetre is nothing on foam and fabric
    let level = if value < least - 0.1 { Level::Error } else { Level::Pass };
    Some(Finding { rule: Some(limit.rule.clone()), value: Some(value), limit: Some(least), unit, ..finding(code, level) })
}

/// Extent with the bumper zone of a season
pub fn extent_in(scene: &Scene, bodies: &[Option<Arc<Body>>], season: Option<&Season>) -> Extent {
    extent(scene, bodies, season.and_then(Season::zone))
}

pub fn check(document: &Document, library: &Library, scene: &Scene, bodies: &[Option<Arc<Body>>], season: Option<&Season>) -> Vec<Finding> {
    let known = (mass::report(document, library, scene, bodies), extent_in(scene, bodies, season));
    check_with(document, library, scene, bodies, season, &known)
}

/// The same for a caller that has the mass and the extent already
pub fn check_with(document: &Document, library: &Library, scene: &Scene, bodies: &[Option<Arc<Body>>], season: Option<&Season>, known: &(mass::MassReport, Extent)) -> Vec<Finding> {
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
        Some(s) if !scene.leaves.is_empty() => robot(document, library, scene, bodies, s, known, &mut out),
        Some(_) => {}
    }
    wiring(document, library, scene, season, &mut out);
    out.sort_by_key(|f| f.level);
    out
}

fn robot(document: &Document, library: &Library, scene: &Scene, bodies: &[Option<Arc<Body>>], season: &Season, (m, e): &(mass::MassReport, Extent), out: &mut Vec<Finding>) {
    let unknown: Vec<Id> = m.unknown.iter().filter(|id| !scene.leaves.iter().any(|l| l.aside.is_some() && l.path.last() == Some(id))).copied().collect();
    match (compare("weight", m.mass_without_battery_kg, &season.weight, "kg"), &season.no_weight_limit) {
        (None, Some(rule)) => out.push(Finding { rule: Some(rule.clone()), value: Some(m.mass_kg), unit: "kg", ..finding("no_weight_limit", Level::Pass) }),
        (None, None) => out.push(finding("weight_not_published", Level::Unknown)),
        // Too heavy stays too heavy, but a pass needs every mass
        (Some(f), _) if !unknown.is_empty() && f.level != Level::Error => {
            out.push(Finding { level: Level::Unknown, items: unknown, code: "weight_incomplete", ..f });
        }
        (Some(f), _) => out.push(f),
    }
    if season.perimeter.is_some() {
        if e.frame.len() < 3 {
            out.push(finding("no_frame", Level::Unknown));
        } else {
            out.extend(compare("perimeter", e.frame_perimeter, &season.perimeter, "mm"));
        }
    }
    let reach = reach(document, scene, bodies, e);
    if let Some(r) = &reach {
        // The robot program can keep a mechanism inside the limit, so this is not a failure
        let soft = |f: Finding, detail: &str| Finding { level: if f.level == Level::Error { Level::Warning } else { f.level }, detail: detail.into(), ..f };
        out.extend(compare("reach_height", r.height, &season.height, "mm").map(|f| soft(f, &r.height_at)));
        if e.frame.len() >= 3 && r.outside > SMALL_PART {
            out.extend(compare("reach_extension", r.outside, &season.extension, "mm").map(|f| soft(f, &r.outside_at)));
        }
    }
    let rules = crate::legal::Rules { document, library, scene, bodies, season, mass: m, extent: e };
    out.extend(rules.check(&crate::legal::positions(document), reach.as_ref()));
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
