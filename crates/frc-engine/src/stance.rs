//! How the robot stands: when it tips over, and what a movement pushes below the floor. Also plates that are too thin.

use crate::checks::{Level, P, hull};
use crate::legal::positions;
use crate::mass;
use crate::mechanism::{self, Motor};
use crate::mounts::Kind;
use crate::scene::Scene;
use crate::works::{Fix, Issue, Limits, Report, Robot, issue, round};
use frc_model::math::{Vec3, sub};
use frc_model::{Command, Feature, FeatureKind, Id, Joint, JointKind, MechanismKind, Mode, Part, Transform};
use serde::Serialize;
use serde_json::json;
use std::collections::HashMap;

const G: f64 = 9.80665;

/// The robot on its wheels
#[derive(Clone, Debug, Serialize)]
pub struct Stance {
    /// Where the wheels touch the floor, around the robot
    pub feet: Vec<P>,
    pub center: Vec3,
    pub floor: f64,
    /// Distance of the centre of mass from the nearest edge; negative when the robot falls over by itself
    pub margin_mm: f64,
    /// Direction of that edge, seen from above
    pub toward: P,
    /// m/s² that lifts the wheels on the other side
    pub tips_at: f64,
}

/// Lowest point and the place under it, for the items at other places
fn lowest(r: &Robot, n: usize, t: &Transform) -> Option<Vec3> {
    r.body(n)?.positions().iter().map(|p| t.point(p.map(f64::from))).min_by(|a, b| a[2].total_cmp(&b[2]))
}

pub fn stance(r: &Robot) -> Option<Stance> {
    let modules: Vec<usize> = r.shown().filter(|n| r.is(*n, "swerve_module")).collect();
    let wheels: Vec<usize> = if modules.is_empty() { r.shown().filter(|n| r.is(*n, "wheel")).collect() } else { modules };
    let low: Vec<(usize, Vec3)> = wheels.iter().filter_map(|n| Some((*n, lowest(r, *n, &r.scene.leaves[*n].transform)?))).collect();
    let floor = low.iter().map(|l| l.1[2]).reduce(f64::min)?;
    let feet: Vec<P> = low.iter().filter(|l| l.1[2] < floor + 3.0).filter_map(|(n, _)| {
        // The middle of what touches the floor
        let t = &r.scene.leaves[*n].transform;
        let down: Vec<Vec3> = r.body(*n)?.positions().iter().map(|p| t.point(p.map(f64::from))).filter(|p| p[2] < floor + 3.0).collect();
        Some([0, 1].map(|i| down.iter().map(|p| p[i]).sum::<f64>() / down.len() as f64))
    }).collect();
    let feet = hull(feet);
    if feet.len() < 3 {
        return None;
    }
    let mass = mass::report(r.document, r.library, r.scene, r.bodies);
    let c = mass.center;
    if mass.mass_kg <= 0.0 || c[2] <= floor {
        return None;
    }
    let edge = |i: usize| {
        let (a, b) = (feet[i], feet[(i + 1) % feet.len()]);
        let long = (b[0] - a[0]).hypot(b[1] - a[1]);
        let out = [(b[1] - a[1]) / long, (a[0] - b[0]) / long];
        ((a[0] - c[0]) * out[0] + (a[1] - c[1]) * out[1], out)
    };
    let (margin_mm, toward) = (0..feet.len()).map(edge).min_by(|a, b| a.0.total_cmp(&b.0))?;
    Some(Stance { center: c, floor, margin_mm, toward, tips_at: G * margin_mm / (c[2] - floor), feet })
}

pub(crate) fn check(r: &Robot, limits: &Limits, out: &mut Report) {
    if let Some(s) = stance(r) {
        out.checked.push(("tips", s.feet.len()));
        let args = |v: f64| vec![json!(round(s.tips_at, 1)), json!(round(v, 1)), json!(round(s.margin_mm, 0)), json!(round(s.center[2] - s.floor, 0))];
        if s.margin_mm <= 0.0 {
            out.issues.push(Issue { args: args(0.0), ..issue("falls_over", Level::Error) });
        } else if let Some((m, most)) = pull(r) && most > s.tips_at {
            out.issues.push(Issue { args: args(most), mechanism: Some(m), ..issue("tips", Level::Warning) });
        }
        sinks(r, s.floor, limits, out);
    } else {
        out.checked.push(("tips", 0));
    }
    plates(r, limits, out);
}

/// Greatest acceleration of the drivetrain in m/s²: the force of its motors, but not more than the wheels hold
fn pull(r: &Robot) -> Option<(Id, f64)> {
    let m = r.document.mechanisms.iter().find(|m| matches!(m.kind, MechanismKind::Drivetrain { .. }))?;
    let MechanismKind::Drivetrain { friction, .. } = m.kind else { return None };
    let run = mechanism::run(m, &Motor::of(r.library.get(&m.motor)?)?);
    let fastest = run.samples.windows(2).filter(|w| w[1].t > w[0].t).map(|w| (w[1].speed - w[0].speed) / (w[1].t - w[0].t)).fold(0.0, f64::max);
    Some((m.id, fastest.min(friction * G)))
}

/// Items that a joint between its limits, or a saved pose, brings below the floor
fn sinks(r: &Robot, floor: f64, limits: &Limits, out: &mut Report) {
    const STEPS: usize = 12;
    let most = limits.get("sink_mm");
    let still = floor - 0.05;
    let moving: Vec<usize> = r.shown().filter(|n| r.scene.leaves[*n].moving && r.scene.leaves[*n].aside.is_none() && r.body(*n).is_some()).collect();
    let corners = |n: usize, t: &Transform| {
        let b = &r.body(n)?.solid;
        (0..8).map(|c| t.point(std::array::from_fn(|i| if c >> i & 1 == 0 { b.low[i] } else { b.high[i] }))[2]).reduce(f64::min)
    };
    // What is below now is another finding
    let above: Vec<usize> = moving.into_iter().filter(|n| lowest(r, *n, &r.scene.leaves[*n].transform).is_some_and(|p| p[2] >= still)).collect();
    let look = |values: &HashMap<Id, f64>| {
        let places = Scene::places(r.document, values);
        let mut found: Vec<(usize, f64)> = above.iter().filter(|n| corners(**n, &places[**n]).is_some_and(|z| z < floor - most)).filter_map(|n| Some((*n, floor - lowest(r, *n, &places[*n])?[2]))).filter(|f| f.1 > most).collect();
        found.sort_by(|a, b| b.1.total_cmp(&a.1));
        found
    };
    let mut count = 0;
    for (a, j) in r.document.assemblies.iter().flat_map(|a| a.joints.iter().map(move |j| (a, j))) {
        let Some([low, high]) = j.limits.filter(|l| j.kind != JointKind::Fixed && j.follows.is_none() && l[1] > l[0]) else { continue };
        count += 1;
        let at = |k: usize| low + (high - low) * k as f64 / STEPS as f64;
        let all: Vec<(f64, Vec<(usize, f64)>)> = (0..=STEPS).map(|k| (at(k), look(&HashMap::from([(j.id, at(k))])))).collect();
        let Some((value, worst)) = all.iter().filter(|p| !p.1.is_empty()).max_by(|a, b| a.1[0].1.total_cmp(&b.1[0].1)) else { continue };
        // From the position of the drawing to both sides, as far as nothing is below the floor
        let good = |to: f64| {
            let (mut a, mut b) = (j.value, to);
            if (1..=STEPS).all(|k| look(&HashMap::from([(j.id, a + (to - a) * k as f64 / STEPS as f64)])).is_empty()) {
                return to;
            }
            for _ in 0..12 {
                let m = (a + b) / 2.0;
                if look(&HashMap::from([(j.id, m)])).is_empty() { a = m } else { b = m }
            }
            a
        };
        let range = [round(good(low), 1), round(good(high), 1)];
        let fix = (range[1] > range[0]).then(|| Fix { label: "Stop it above the floor", command: Command::PutJoint { assembly: a.id, joint: Joint { limits: Some(range), ..j.clone() } } });
        let args = vec![json!(r.name(worst[0].0)), json!(round(worst[0].1, 0)), json!(j.name), json!(round(*value, 1))];
        out.issues.push(Issue { items: worst.iter().take(40).map(|w| r.path(w.0)).collect(), args, limit: Some("sink_mm"), fix, ..issue("below_floor", Level::Error) });
    }
    for p in positions(r.document) {
        count += 1;
        let found = look(&p.values);
        if let Some(worst) = found.first() {
            let args = vec![json!(r.name(worst.0)), json!(round(worst.1, 0)), json!(p.name)];
            out.issues.push(Issue { items: found.iter().take(40).map(|w| r.path(w.0)).collect(), args, limit: Some("sink_mm"), ..issue("pose_below_floor", Level::Error) });
        }
    }
    out.checked.push(("below_floor", count));
}

/// Sheets that shops sell, in mm: 1/16, 1/8, 3/16, 1/4, 3/8 and 1/2 in
pub const SHEETS: [f64; 6] = [1.5875, 3.175, 4.7625, 6.35, 9.525, 12.7];

/// The plate with another thickness. Its lower face stays; steps on the upper face and cuts through it go along.
/// Nothing, when the first step is not a simple plate.
pub fn thicker(part: &Part, to: f64) -> Option<Part> {
    let first = part.features.iter().find(|f| f.enabled)?;
    let (axis, old, at) = match &first.kind {
        FeatureKind::Extrude { frame, depth, symmetric: false, mode: Mode::Add, .. } if *depth > 0.0 => (frame.z, *depth, frame.origin),
        FeatureKind::Box { frame, size, mode: Mode::Add } if size[2] > 0.0 && size[2] < size[0].min(size[1]) => (frame.z, size[2], frame.origin),
        _ => return None,
    };
    let by = to - old;
    let high = |p: Vec3| (0..3).map(|i| (p[i] - at[i]) * axis[i]).sum::<f64>();
    let id = first.id;
    let change = |f: &Feature| {
        let mut f = f.clone();
        if f.id == id {
            match &mut f.kind {
                FeatureKind::Extrude { depth, .. } => *depth = to,
                FeatureKind::Box { size, .. } => size[2] = to,
                _ => {}
            }
            return f;
        }
        let lift = |origin: &mut Vec3| if high(*origin) > old - 1e-3 { (0..3).for_each(|i| origin[i] += by * axis[i]) };
        match &mut f.kind {
            FeatureKind::Extrude { frame, depth, mode, .. } => {
                lift(&mut frame.origin);
                if *mode == Mode::Cut && *depth >= old - 1e-3 { *depth += by }
            }
            FeatureKind::Cylinder { frame, length, mode, .. } => {
                lift(&mut frame.origin);
                if *mode == Mode::Cut && *length >= old - 1e-3 { *length += by }
            }
            FeatureKind::Hole { frame, depth, .. } => {
                lift(&mut frame.origin);
                if let Some(d) = depth && *d >= old - 1e-3 { *d += by }
            }
            FeatureKind::Box { frame, size, mode } => {
                lift(&mut frame.origin);
                if *mode == Mode::Cut && size[2] >= old - 1e-3 { size[2] += by }
            }
            _ => {}
        }
        f
    };
    Some(Part { features: part.features.iter().map(change).collect(), ..part.clone() })
}

/// True for a sheet of a material that is not metal
fn plastic(material: &str) -> bool {
    !["aluminium", "steel", "titanium"].iter().any(|m| material.starts_with(m))
}

fn plates(r: &Robot, limits: &Limits, out: &mut Report) {
    let heavy: Vec<usize> = r.shown().filter(|n| r.is(*n, "motor") || r.is(*n, "bearing") || r.is(*n, "gearbox")).collect();
    let boxes: HashMap<usize, [Vec3; 2]> = heavy.iter().filter_map(|n| Some((*n, r.boxed(*n)?))).collect();
    let span = limits.get("plate_span");
    let mut known: Vec<Id> = vec![];
    let mut count = 0;
    for n in r.shown().filter(|n| r.scene.leaves[*n].aside.is_none()) {
        let Some((p, b)) = r.part(n).zip(r.body(n)) else { continue };
        let mut size = sub(b.solid.high, b.solid.low);
        size.sort_by(f64::total_cmp);
        let [t, wide, long] = size;
        // A flat part that is full of material: the volume is near its thickness times an area
        if !(0.4..=13.0).contains(&t) || wide < 8.0 * t || b.solid.volume < 0.12 * t * wide * long || known.contains(&p.id) || p.material == "rubber" || p.material.is_empty() {
            continue;
        }
        count += 1;
        let least = limits.get(if plastic(&p.material) { "plate_plastic_mm" } else { "plate_metal_mm" });
        let carries = |m: &&usize| {
            let Some((a, b)) = r.boxed(n).zip(boxes.get(m)) else { return false };
            (0..3).all(|i| a[0][i] <= b[1][i] + 0.5 && b[0][i] <= a[1][i] + 0.5) && if r.is(**m, "bearing") {
                r.mounts[n].iter().any(|h| h.kind == Kind::Hole && h.size > 12.0 && r.mounts[**m].iter().any(|s| h.same_axis(s, 0.3)))
            } else {
                r.touch(n, **m, 0.3)
            }
        };
        let level = Level::Warning;
        let better = |need: f64| {
            let to = SHEETS.into_iter().find(|s| *s >= need - 0.01)?;
            Some(Fix { label: "Use a thicker sheet", command: Command::PutPart { part: thicker(p, to)?, place: None } })
        };
        if p.material != "steel" && t < least - 0.01 && let Some(m) = heavy.iter().find(carries) {
            known.push(p.id);
            let args = vec![json!(r.name(n)), json!(round(t, 2)), json!(r.name(*m)), json!(least)];
            let limit = Some(if plastic(&p.material) { "plate_plastic_mm" } else { "plate_metal_mm" });
            out.issues.push(Issue { items: vec![r.path(n), r.path(*m)], args, limit, fix: better(least), ..issue("plate_thin", level) });
        } else if long / t > span {
            known.push(p.id);
            let args = vec![json!(r.name(n)), json!(round(long, 0)), json!(round(t, 2)), json!(round(long / span, 1))];
            out.issues.push(Issue { items: vec![r.path(n)], args, limit: Some("plate_span"), fix: better(long / span), ..issue("plate_slender", level) });
        }
    }
    out.checked.push(("plate_thin", count));
}
