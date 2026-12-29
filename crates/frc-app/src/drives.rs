//! Motors of a drawing without mechanisms: what each one moves comes from the joints that follow each other. The loads are
//! usual ones, because a drawing does not say them.

use frc_engine::library::{Component, Library};
use frc_engine::mechanism::Motor;
use frc_engine::scene::{Origin, Scene};
use frc_geometry::Body;
use frc_model::{Assembly, Document, Id, Joint, JointKind, Mechanism, MechanismKind, Source, Transform};
use std::sync::Arc;

const NEO: &str = "rev-neo-v1-1";
const KRAKEN: &str = "wcp-kraken-x60";

fn motor_named(name: &str, library: &Library) -> Option<String> {
    let name = name.to_lowercase();
    let known = [("vortex", "rev-neo-vortex"), ("neo 550", "rev-neo-550"), ("neo", NEO), ("x44", "wcp-kraken-x44"), ("kraken", KRAKEN), ("falcon", "ctre-falcon-500")];
    known.iter().find(|(word, _)| name.contains(word)).map(|(_, key)| key.to_string()).filter(|k| library.get(k).and_then(Motor::of).is_some())
}

/// The motor of an item and the ratio of the gearbox that is one piece with it
fn motor_of(name: &str, source: &Source, library: &Library) -> Option<(String, f64)> {
    let Source::Component { key, .. } = source else { return None };
    if library.get(key).and_then(Motor::of).is_some() {
        return Some((key.clone(), 1.0));
    }
    // A MAXPlanetary with a NEO: 5:1 in each stage, which is what the file of the maker shows
    let stages = key.to_lowercase().contains("maxplanetary").then(|| key.split("-Stage").next()?.chars().last()?.to_digit(10)).flatten()?;
    Some((motor_named(name, library)?, 5f64.powi(stages as i32)))
}

/// The joint that a joint follows in the end, and its turns (or degrees for each mm) for one of that joint
fn leader<'a>(a: &'a Assembly, joint: &'a Joint) -> (&'a Joint, f64) {
    let (mut at, mut ratio) = (joint, 1.0);
    for _ in 0..a.joints.len() {
        let Some(f) = &at.follows else { break };
        let Some(next) = a.joints.iter().find(|j| j.id == f.joint) else { break };
        (at, ratio) = (next, ratio * f.ratio);
    }
    (at, ratio.abs())
}

pub fn mechanisms(document: &Document, library: &Library) -> Vec<Mechanism> {
    let mut out: Vec<Mechanism> = vec![];
    for a in &document.assemblies {
        for j in a.joints.iter().filter(|j| j.kind == JointKind::Revolute) {
            let item = |id: Id| a.instances.iter().find(|i| i.id == id);
            let Some((motor, gears)) = [j.parent, j.child].into_iter().filter_map(item).find_map(|i| motor_of(&i.name, &i.source, library)) else { continue };
            let (mut lead, mut turns) = leader(a, j);
            // A rope: the slider follows the drum
            if let Some(s) = a.joints.iter().find(|s| s.kind == JointKind::Slider && s.follows.as_ref().is_some_and(|f| f.joint == lead.id && f.ratio != 0.0)) {
                turns /= s.follows.as_ref().map_or(1.0, |f| f.ratio.abs());
                lead = s;
            }
            if !(turns.is_finite() && turns > 0.0) {
                continue;
            }
            if let Some(same) = out.iter_mut().find(|m| m.joint == Some(lead.id)) {
                same.motors += 1;
                continue;
            }
            let ratio = turns * gears;
            let name = lead.name.to_lowercase();
            let (ratio, kind) = match (lead.kind, lead.limits) {
                // `turns` is in degrees for each mm here
                (JointKind::Slider, limits) => {
                    let [low, high] = limits.unwrap_or([0.0, 300.0]);
                    (gears, MechanismKind::Elevator { spool_diameter_mm: 360.0 / std::f64::consts::PI / turns, load_kg: 2.0, travel_mm: high - low, stages: 1 })
                }
                (_, Some([low, high])) => {
                    // The drawing shows an arm where it works
                    let near = (lead.value - low).abs() <= (lead.value - high).abs();
                    let [from, to] = if near { [high, low] } else { [low, high] };
                    // The kit of the gearbox has cartridges of 3:1, 4:1 and 5:1. The file shows 5:1 in every place, but nobody
                    // builds an arm that needs seconds for its way, so it has the fast ones here.
                    let ratio = ratio * 0.6f64.powi(gears.log(5.0).round() as i32);
                    (ratio, MechanismKind::Arm { cg_distance_mm: 200.0, load_kg: 3.0, from_deg: from, to_deg: to })
                }
                _ => {
                    let free = library.get(&motor).and_then(Motor::of).map_or(600.0, |m| m.free_speed) * 60.0 / std::f64::consts::TAU / ratio;
                    let fast = ["shoot", "fly", "launch", "atıcı", "volan"].iter().any(|w| name.contains(w));
                    (ratio, MechanismKind::Flywheel { inertia_kg_m2: if fast { 0.006 } else { 0.002 }, target_rpm: (0.9 * free).round() })
                }
            };
            out.push(Mechanism { id: Id::new(), name: lead.name.clone(), motor, motors: 1, ratio, efficiency: 0.9, current_limit_a: 40.0, joint: Some(lead.id), kind, extra: Default::default() });
        }
    }
    out
}

/// The drivetrain of a robot on swerve modules
pub fn drivetrain(library: &Library, scene: &Scene, bodies: &[Option<Arc<Body>>]) -> Option<Mechanism> {
    let mut found: Option<(&Component, String)> = None;
    let mut middles: Vec<[f64; 2]> = vec![];
    for leaf in &scene.leaves {
        let Origin::Component(key) = &scene.shapes[leaf.shape].origin else { continue };
        let Some(c) = library.get(key).filter(|c| c.category == "swerve_module") else { continue };
        let Some(b) = &bodies[leaf.shape] else { continue };
        let p = leaf.transform.point([0, 1, 2].map(|i| (b.solid.low[i] + b.solid.high[i]) / 2.0));
        middles.push([p[0], p[1]]);
        found.get_or_insert((c, leaf.name.clone()));
    }
    let (c, name) = found.filter(|_| middles.len() == 4)?;
    let span = |i: usize| middles.iter().map(|m| m[i]).fold(f64::MIN, f64::max) - middles.iter().map(|m| m[i]).fold(f64::MAX, f64::min);
    let ratios: Vec<f64> = c.specs.get("driveRatios")?.as_array()?.iter().filter_map(|r| r["ratio"].as_f64()).collect();
    // The kit has more than one ratio and the drawing does not say which; the second one is a usual choice
    let ratio = *ratios.get(1).or(ratios.first())?;
    let motor = motor_named(&name, library).unwrap_or_else(|| KRAKEN.into());
    let wheel_diameter_mm = c.number("wheelDiameterMm").unwrap_or(101.6);
    let kind = MechanismKind::Drivetrain { wheel_diameter_mm, robot_mass_kg: 60.0, friction: 1.0, wheel_base_mm: span(0), track_width_mm: span(1), cg_height_mm: 200.0 };
    Some(Mechanism { id: Id::new(), name: "Drivetrain".into(), motor, motors: 4, ratio, efficiency: 0.9, current_limit_a: 60.0, joint: None, kind, extra: Default::default() })
}

/// The front of a robot of the older application is at -Y and here it is at +X
pub fn forward(document: &mut Document) {
    let turn = Transform::turn([0.0, 0.0, 1.0], std::f64::consts::FRAC_PI_2);
    let root = document.root;
    if let Some(a) = document.assemblies.iter_mut().find(|a| a.id == root) {
        for i in &mut Arc::make_mut(a).instances {
            Arc::make_mut(i).transform = turn.then_local(&i.transform);
        }
    }
}

impl crate::App {
    /// The document with mechanisms that its joints and modules show, if it has none
    pub(crate) fn driven(&self, mut document: Document) -> Document {
        if document.mechanisms.is_empty() {
            let library = self.library();
            let (scene, bodies) = self.whole(&document, &Default::default());
            document.mechanisms = drivetrain(&library, &scene, &bodies).into_iter().chain(mechanisms(&document, &library)).map(Arc::new).collect();
        }
        document
    }
}
