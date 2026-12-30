//! Simulation screen: makes the robot of the simulation from the drawing, and answers the `sim_…` requests

use crate::link::{self, Link};
use crate::{Answer, App, Reply, arg, lock, packed, text, write_whole};
use frc_engine::mechanism::Motor;
use frc_engine::sim::field::{self, Alliance, Field, Shape};
use frc_engine::sim::hopper::Hopper;
use frc_engine::sim::motors::{Group, MechanismSpec, Role};
use frc_engine::sim::{Hook, Input, Intake, Opponent, Point, Robot, Setup, Shooter, Side, Sim, tip_limit};
use frc_engine::{Library, Scene, checks, mass, season};
use frc_geometry::Body;
use frc_model::math::Transform;
use frc_model::{Document, Id, Mechanism, MechanismKind};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

const INCH: f64 = 0.0254;
/// A usual bumper: 2.25 in of soft material (R402 of 2026) and 3/4 in of wood
const BUMPER: f64 = 3.0 * INCH;

/// Moves the drawing with the mechanisms. Items that always move together are one group, so a picture needs only one place for
/// each group.
pub struct Moves {
    document: Document,
    values: HashMap<Id, f64>,
    /// Joint of each mechanism in the order of the simulation, and whether it turns without an end
    joints: Vec<Option<(Id, bool)>>,
    /// First item of each group, and where it is in the drawing
    groups: Vec<(usize, Transform)>,
}

impl Moves {
    /// With the group of each item; -1 for one that does not move
    fn new(document: Document, values: HashMap<Id, f64>, mechanisms: &[MechanismSpec]) -> (Moves, Vec<i32>) {
        let joints: Vec<Option<(Id, bool)>> = mechanisms
            .iter()
            .map(|s| {
                let m = document.mechanisms.iter().find(|m| m.id.to_string() == s.id)?;
                Some((m.joint?, matches!(m.kind, MechanismKind::Flywheel { .. })))
            })
            .collect();
        let base = Scene::places(&document, &values);
        let mut other = values.clone();
        for (i, (joint, _)) in joints.iter().flatten().enumerate() {
            other.insert(*joint, values.get(joint).copied().unwrap_or(0.0) + 7.3 + 3.1 * i as f64);
        }
        let (mut groups, mut seen): (Vec<(usize, Transform)>, Vec<Transform>) = (vec![], vec![]);
        let same = |a: &Transform, b: &Transform| a.at.iter().zip(&b.at).all(|(a, b)| (a - b).abs() < 1e-3) && a.rotation.iter().zip(&b.rotation).map(|(a, b)| a * b).sum::<f64>().abs() > 1.0 - 1e-9;
        let of = base.iter().zip(Scene::places(&document, &other)).enumerate().map(|(i, (from, to))| {
            let moved = to.then_local(&from.inverse());
            if same(&moved, &Transform::default()) {
                return -1;
            }
            seen.iter().position(|s| same(s, &moved)).unwrap_or_else(|| {
                groups.push((i, *from));
                seen.push(moved);
                groups.len() - 1
            }) as i32
        });
        let of = of.collect();
        (Moves { document, values, joints, groups }, of)
    }

    /// Place and rotation of each group for a state, relative to the drawing
    fn at(&self, state: &Value) -> Value {
        if self.groups.is_empty() {
            return json!([]);
        }
        let mut values = self.values.clone();
        for (joint, m) in self.joints.iter().zip(state["mechanisms"].as_array().into_iter().flatten()) {
            if let Some((joint, turns)) = joint {
                values.insert(*joint, if *turns { m["at"].as_f64().unwrap_or(0.0).to_degrees() % 360.0 } else { m["shown"].as_f64().unwrap_or(0.0) });
            }
        }
        let now = Scene::places(&self.document, &values);
        let round = |v: f64, by: f64| (v * by).round() / by;
        json!(self.groups.iter().map(|(i, from)| {
            let t = now[*i].then_local(&from.inverse());
            let ([x, y, z], [a, b, c, d]) = (t.at.map(|v| round(v, 1e3)), t.rotation.map(|v| round(v, 1e6)));
            [x, y, z, a, b, c, d]
        }).collect::<Vec<_>>())
    }
}

pub struct Running {
    pub sim: Mutex<Sim>,
    /// Last input of the person, for the thread that runs with a robot program
    pub input: Mutex<Input>,
    pub link: Link,
    moves: Moves,
}

/// Choices of the person, in `extra.sim` of the drivetrain. What is not given comes from the drawing or is a usual value.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
struct Options {
    tank: bool,
    /// Mass and centre of the drawing instead of the numbers of the drivetrain
    drawn_mass: bool,
    capacity: Option<usize>,
    intake_side: Option<Side>,
    intake_width_mm: Option<f64>,
    intake_reach_mm: Option<f64>,
    intake_rate: Option<f64>,
    exit_mm: Option<[f64; 3]>,
    shot_yaw_deg: Option<f64>,
    shot_angle_deg: Option<f64>,
    shooter_wheel_mm: Option<f64>,
    transfer: Option<f64>,
    shot_rate: Option<f64>,
    /// Lower and upper corner of the box for the pieces
    hopper_mm: Option<[[f64; 3]; 2]>,
    hook_mm: Option<[f64; 2]>,
    hook_width_mm: Option<f64>,
    /// The rollers of the intake turn with the launcher
    shared_rollers: bool,
    /// The robot has nothing else, so nothing is lent to it
    complete: bool,
}

/// The first role whose words are in the name
fn role_of(m: &Mechanism) -> Role {
    if let Some(role) = m.extra.get("sim").and_then(|s| Role::deserialize(&s["role"]).ok()) {
        return role;
    }
    let name = m.name.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| name.contains(w));
    match m.kind {
        MechanismKind::Flywheel { target_rpm, .. } => {
            if has(&["shoot", "fly", "launch", "atıcı", "volan"]) {
                Role::Shooter
            } else if has(&["feed", "index", "hopper", "kicker", "spindex", "convey", "transfer", "tower", "floor", "besle", "zemin"]) {
                Role::Feeder
            } else if has(&["intake", "roller", "pickup", "alım", "alıcı", "topla"]) {
                Role::Intake
            } else if target_rpm >= 1500.0 {
                Role::Shooter
            } else {
                Role::Spin
            }
        }
        MechanismKind::Elevator { .. } if has(&["climb", "hook", "hang", "tırman", "kanca"]) => Role::Climber,
        MechanismKind::Arm { .. } if has(&["hood", "başlık"]) => Role::Hood,
        MechanismKind::Arm { .. } if has(&["turret", "taret"]) => Role::Turret,
        MechanismKind::Elevator { .. } | MechanismKind::Arm { .. } if has(&["intake", "deploy", "pivot", "alım", "alıcı"]) => Role::Deploy,
        _ => Role::Position,
    }
}

fn spec_of(m: &Mechanism, motor: Motor) -> Option<MechanismSpec> {
    let role = role_of(m);
    let group = Group { motor, count: m.motors as f64, ratio: m.ratio, efficiency: m.efficiency, limit_a: m.current_limit_a };
    let start = MechanismSpec { id: m.id.to_string(), name: m.name.clone(), role, group, inertia: 0.0, weight_kg: 0.0, arm: 0.0, from: 0.0, to: 0.0, speed: 0.0 };
    Some(match m.kind {
        MechanismKind::Drivetrain { .. } => return None,
        MechanismKind::Elevator { spool_diameter_mm, load_kg, travel_mm, stages } => {
            let ratio = m.ratio / (spool_diameter_mm / 2000.0) / stages as f64;
            MechanismSpec { group: Group { ratio, ..group }, inertia: load_kg, weight_kg: load_kg, to: travel_mm / 1000.0, ..start }
        }
        MechanismKind::Arm { cg_distance_mm, load_kg, from_deg, to_deg } => {
            let arm = cg_distance_mm / 1000.0;
            // A turret turns about a vertical axis, so nothing lifts its weight
            let weight_kg = if role == Role::Turret { 0.0 } else { load_kg };
            MechanismSpec { inertia: load_kg * arm * arm, weight_kg, arm, from: from_deg.to_radians(), to: to_deg.to_radians(), ..start }
        }
        MechanismKind::Flywheel { inertia_kg_m2, target_rpm } => MechanismSpec { inertia: inertia_kg_m2, speed: target_rpm / 60.0 * std::f64::consts::TAU, ..start },
    })
}

/// Box around the leaves whose names have one of the words, in mm
fn around(scene: &Scene, bodies: &[Option<Arc<Body>>], words: &[&str]) -> Option<[[f64; 3]; 2]> {
    let mut out: Option<[[f64; 3]; 2]> = None;
    for leaf in scene.leaves.iter().filter(|l| words.iter().any(|w| l.name.to_lowercase().contains(w))) {
        let Some(b) = &bodies[leaf.shape] else { continue };
        for corner in 0..8 {
            let p = [0, 1, 2].map(|i| if corner >> i & 1 == 0 { b.solid.low[i] } else { b.solid.high[i] });
            let p = leaf.transform.point(p);
            let [low, high] = out.get_or_insert([p, p]);
            for i in 0..3 {
                (low[i], high[i]) = (low[i].min(p[i]), high[i].max(p[i]));
            }
        }
    }
    out
}

struct Made {
    robot: Robot,
    /// Moves the drawing so that the middle of the frame on the floor is the origin
    origin_mm: [f64; 3],
    /// Mechanism of the drivetrain; without one the robot is only an example
    drive: Option<String>,
    /// The bumpers are in the drawing
    bumpers: bool,
    /// Roles that come from the example robot
    lent: Vec<Role>,
    mass: [f64; 2],
}

/// Mechanisms of an example robot. The sizes are ordinary ones and not those of a real product.
fn example(motor: Motor) -> Vec<MechanismSpec> {
    let make = |name: &str, role, ratio, inertia| {
        let group = Group { motor, count: 1.0, ratio, efficiency: 0.9, limit_a: 40.0 };
        MechanismSpec { id: format!("example-{}", name.to_lowercase()), name: name.into(), role, group, inertia, weight_kg: 0.0, arm: 0.0, from: 0.0, to: 0.0, speed: 0.0 }
    };
    let shooter = make("Shooter", Role::Shooter, 1.0, 0.006);
    let climber = make("Climber", Role::Climber, 25.0 / 0.015, 2.0);
    vec![
        MechanismSpec { speed: 200.0, ..make("Intake", Role::Intake, 2.5, 0.002) },
        MechanismSpec { speed: 200.0, ..make("Feeder", Role::Feeder, 2.5, 0.002) },
        MechanismSpec { speed: 420.0, group: Group { count: 2.0, ..shooter.group }, ..shooter },
        MechanismSpec { inertia: 0.02, weight_kg: 1.0, arm: 0.12, from: 50f64.to_radians(), to: 80f64.to_radians(), ..make("Hood", Role::Hood, 100.0, 0.02) },
        MechanismSpec { weight_kg: 2.0, to: 0.45, group: Group { count: 2.0, limit_a: 60.0, ..climber.group }, ..climber },
    ]
}

/// The field that the person chose, or the one of the season. Without a season it is the newest game, because an empty field has no goal.
fn chosen(args: &Value, season: Option<u16>) -> Field {
    field::all().into_iter().find(|f| args["field"] == f.id.as_str()).unwrap_or_else(|| field::of_season(season.or(Some(field::NEWEST))))
}

impl App {
    fn robot_of(&self, document: &Document, borrow: bool) -> Result<Made, String> {
        let library = self.library();
        let drive = document.mechanisms.iter().find(|m| matches!(m.kind, MechanismKind::Drivetrain { .. }));
        let o: Options = drive.and_then(|m| Options::deserialize(m.extra.get("sim")?).ok()).unwrap_or_default();
        let own = library.get("wcp-kraken-x60").and_then(Motor::of).ok_or("the library has no motor for the example robot")?;
        let (group, [wheel, mass_kg, friction, base, track, cg]) = match drive.map(|m| (m, &m.kind)) {
            Some((m, MechanismKind::Drivetrain { wheel_diameter_mm, robot_mass_kg, friction, wheel_base_mm, track_width_mm, cg_height_mm })) => (
                Group { motor: self.motor_of(m)?, count: m.motors as f64, ratio: m.ratio, efficiency: m.efficiency, limit_a: m.current_limit_a },
                [*wheel_diameter_mm, *robot_mass_kg, *friction, *wheel_base_mm, *track_width_mm, *cg_height_mm],
            ),
            _ => (Group { motor: own, count: 4.0, ratio: 6.75, efficiency: 0.9, limit_a: 60.0 }, [101.6, 55.0, 1.1, 580.0, 580.0, 180.0]),
        };
        let (scene, bodies) = self.whole(document, &HashMap::new());
        let zone = document.season.and_then(season::season).and_then(|s| s.bumper_zone_in).unwrap_or([2.5, 5.75]);
        let extent = checks::extent(&scene, &bodies, Some(zone.map(|v| v * 25.4)));
        let drawn = mass::report(document, &library, &scene, &bodies);

        let mut size = [0, 1, 2].map(|i| (extent.high[i] - extent.low[i]) / 1000.0);
        let empty = scene.leaves.is_empty() || size.iter().any(|v| *v < 0.05);
        if empty {
            size = [(base + 150.0) / 1000.0, (track + 150.0) / 1000.0, (2.5 * cg / 1000.0).max(0.3)];
        }
        // The size on the floor is the frame; an arm that reaches out does not touch the walls first in this model
        let span = |i: usize| extent.frame.iter().fold([f64::MAX, f64::MIN], |[a, b], p| [a.min(p[i]), b.max(p[i])]);
        let sides = if extent.frame.len() > 2 { [span(0), span(1)] } else { [0, 1].map(|i| [extent.low[i], extent.high[i]]) };
        if extent.frame.len() > 2 {
            (size[0], size[1]) = ((sides[0][1] - sides[0][0]) / 1000.0, (sides[1][1] - sides[1][0]) / 1000.0);
        }
        // A frame smaller than its wheels is a drawing that is not finished
        (size[0], size[1]) = (size[0].max(base / 1000.0 + 0.04), size[1].max(track / 1000.0 + 0.04));
        let middle = sides.map(|[a, b]| (a + b) / 2.0);
        let origin_mm = if empty { [0.0; 3] } else { [middle[0], middle[1], extent.low[2]] };
        let local = |p: [f64; 3]| [0, 1, 2].map(|i| (p[i] - origin_mm[i]) / 1000.0);

        let (mass_kg, center, inertia) = if o.drawn_mass && drawn.mass_kg > 1.0 {
            (drawn.mass_kg, local(drawn.center), drawn.inertia)
        } else {
            let [x, y, z] = size.map(|v| mass_kg / 12.0 * v * v);
            (mass_kg, [0.0, 0.0, cg / 1000.0], [y + z, x + z, x + y])
        };
        let on_wheels = ["wheel", "module", "swerve", "tire", "tread", "teker", "bumper", "tampon"];
        let mut low = f64::MAX;
        for leaf in scene.leaves.iter().filter(|l| !on_wheels.iter().any(|w| l.name.to_lowercase().contains(w))) {
            if let Some([a, _]) = around(&Scene { shapes: vec![], leaves: vec![leaf.clone()], ..Default::default() }, &bodies, &[""]) {
                // Without a known drivetrain, what touches the floor is a wheel with another name
                if drive.is_some() || local(a)[2] > 0.012 {
                    low = low.min(local(a)[2]);
                }
            }
        }
        let clearance = if low.is_finite() && low < 0.3 { low.max(0.005) } else { zone[0] * INCH };
        // "Bumper mount" is not a bumper
        let bumpers = scene.leaves.iter().map(|l| l.name.to_lowercase()).any(|n| (n.contains("bumper") || n.contains("tampon")) && !["mount", "bracket", "clip", "latch", "bağlantı"].iter().any(|w| n.contains(w)));

        // The steering motor is taken as one like the drive motor, at half of its free speed
        let turns = |l: &Library| scene.shapes.iter().find_map(|s| if let frc_engine::scene::Origin::Component(k) = &s.origin { l.get(k)?.number("steerRatio") } else { None });
        let steer = (!o.tank).then(|| 0.5 * group.motor.free_speed / turns(&library).unwrap_or(25.0));

        let mut mechanisms = vec![];
        for m in &document.mechanisms {
            if !matches!(m.kind, MechanismKind::Drivetrain { .. }) {
                mechanisms.extend(spec_of(m, self.motor_of(m)?));
            }
        }
        let mut lent = vec![];
        if borrow && !o.complete {
            for m in example(own) {
                let have = |r| mechanisms.iter().any(|x: &MechanismSpec| x.role == r);
                // A shooter of the drawing keeps its own angle
                if !have(m.role) && !(m.role == Role::Hood && have(Role::Shooter) && !lent.contains(&Role::Shooter)) {
                    lent.push(m.role);
                    mechanisms.push(m);
                }
            }
        }
        // What is lent needs space on the robot
        if !lent.is_empty() {
            size[2] = size[2].max(0.5);
        }
        let have = |r| mechanisms.iter().any(|m: &MechanismSpec| m.role == r);
        let [fx, fy] = [size[0] / 2.0, size[1] / 2.0];
        // Drawn bumpers that are not a part of the frame
        let drawn_pad = scene.leaves.iter().filter(|l| l.aside == Some(frc_engine::scene::Aside::Bumper)).filter_map(|l| around(&Scene { shapes: vec![], leaves: vec![l.clone()], ..Default::default() }, &bodies, &[""]));
        let pad = drawn_pad.map(|b| b.map(local)).fold(0.0f64, |far, [a, b]| far.max(b[0] - fx).max(-a[0] - fx).max(b[1] - fy).max(-a[1] - fy));
        let bumper = if bumpers { pad.clamp(0.0, 0.15) } else { BUMPER };
        let intake = (have(Role::Intake) || o.shared_rollers).then(|| {
            let seen = around(&scene, &bodies, &["intake", "alım", "alıcı", "toplama"]).map(|b| b.map(local));
            let side = seen.map_or(Side::Front, |[a, b]| {
                let out = [(Side::Front, b[0] - fx), (Side::Back, -a[0] - fx), (Side::Left, b[1] - fy), (Side::Right, -a[1] - fy)];
                let far = |s: &(Side, f64)| (s.1 * 1e6) as i64;
                out.into_iter().max_by_key(far).map_or(Side::Front, |s| s.0)
            });
            let side = o.intake_side.unwrap_or(side);
            let along = matches!(side, Side::Front | Side::Back);
            let whole = if along { size[1] } else { size[0] };
            let width = seen.map_or(0.8 * whole, |[a, b]| if along { b[1] - a[1] } else { b[0] - a[0] }).clamp(0.15, whole);
            Intake { side, width: o.intake_width_mm.map_or(width, |v| v / 1000.0), reach: o.intake_reach_mm.unwrap_or(150.0) / 1000.0, rate: o.intake_rate.unwrap_or(15.0), shared: o.shared_rollers }
        });
        let shooter = have(Role::Shooter).then(|| {
            let seen = around(&scene, &bodies, &["shoot", "flywheel", "launch", "hood", "atıcı", "volan"]).map(|b| b.map(local));
            let exit = seen.map_or([0.0, 0.0, size[2]], |[a, b]| [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0, b[2]]);
            Shooter {
                exit: o.exit_mm.map_or(exit, |v| v.map(|v| v / 1000.0)), yaw: o.shot_yaw_deg.unwrap_or(0.0).to_radians(), angle: o.shot_angle_deg.unwrap_or(65.0).to_radians(),
                wheel_radius: o.shooter_wheel_mm.unwrap_or(101.6) / 2000.0, transfer: o.transfer.unwrap_or(0.5), rate: o.shot_rate.unwrap_or(8.0),
            }
        });
        let hook = have(Role::Climber).then(|| {
            let [x, z] = o.hook_mm.map_or([fx + bumper + 0.045, size[2]], |v| v.map(|v| v / 1000.0));
            Hook { at: [x, z], width: o.hook_width_mm.map_or(0.4, |v| v / 1000.0) }
        });
        // A drawn hopper, when it is large enough for a piece in each direction
        let hopper = o.hopper_mm.map(|b| b.map(|p| p.map(|v| v / 1000.0))).or_else(|| {
            let b = around(&scene, &bodies, &["hopper", "magazine", "ball box", "hazne"])?.map(local);
            (0..3).all(|i| b[1][i] - b[0][i] > 0.16).then_some(b)
        });
        let carries = intake.is_some() || have(Role::Shooter);
        let mut robot = Robot {
            mass_kg, center, inertia, frame: [size[0], size[1]], height: size[2], clearance, bumper, bumper_z: zone.map(|v| v * INCH), wheel_base: base / 1000.0,
            track_width: track / 1000.0, wheel_radius: wheel / 2000.0, friction, drive: group, steer, mechanisms, intake, shooter, hook, capacity: 0, hopper,
        };
        if carries {
            // Balls of 2026
            robot.capacity = o.capacity.unwrap_or_else(|| Hopper::room(robot.space(), 0.075)).clamp(1, 150);
        }
        Ok(Made { robot, origin_mm, drive: drive.map(|m| m.id.to_string()), bumpers, lent, mass: [mass_kg, drawn.mass_kg] })
    }

    /// What the panel shows about the robot before the start
    fn sim_robot(&self, args: &Value) -> Answer {
        let made = self.robot_of(&self.driven(self.document()), args["borrow"].as_bool().unwrap_or(false))?;
        let field = chosen(args, self.document().season);
        let r = &made.robot;
        let sim = Sim::new(field.clone(), Setup { robot: r.clone(), alliance: Alliance::Blue, start: 0, timed: false, opponent: Opponent::None, preload: 0, auto: vec![], drive_path: false })?;
        let role = |role: Role| r.mechanisms.iter().find(|m| m.role == role);
        // The opening below an arm over the field
        let passage = field.solids.iter().filter(|s| s.at[2] > 0.4 && matches!(s.shape, Shape::Box(_))).map(|s| s.at[2]).fold(f64::MAX, f64::min);
        let reach = r.hook.as_ref().zip(role(Role::Climber)).map(|(h, m)| h.at[1] + m.to);
        let rungs: Vec<&str> = field.climbs.first().into_iter().flat_map(|c| &c.rungs).filter(|g| reach.is_some_and(|z| z > g.z + 0.02)).map(|g| g.name.as_str()).collect();
        Ok(Reply::Json(json!({
            "robot": r, "space": r.space(), "drive": made.drive, "bumpers": made.bumpers, "lent": made.lent, "drawn_mass_kg": made.mass[1], "range": sim.range(), "tip_limit_g": tip_limit(r),
            "top_speed": r.drive.free() * r.wheel_radius, "passage": (passage < f64::MAX).then_some(passage), "rungs": rungs, "has_goal": !field.goals.is_empty(), "has_climb": !field.climbs.is_empty(),
        })))
    }

    fn sim_start(&self, args: &Value) -> Answer {
        let document = self.driven(self.document());
        let made = self.robot_of(&document, args["borrow"].as_bool().unwrap_or(false))?;
        let field = chosen(args, document.season);
        let or = |key: &str, v: Value| if args[key].is_null() { v } else { args[key].clone() };
        let setup = Setup {
            alliance: Alliance::deserialize(or("alliance", json!("blue"))).map_err(text)?, start: args["start"].as_u64().unwrap_or(0) as usize, timed: args["timed"].as_bool().unwrap_or(false),
            opponent: Opponent::deserialize(or("opponent", json!("none"))).map_err(text)?, preload: args["preload"].as_u64().unwrap_or(field.preload as u64) as usize,
            auto: Vec::<Point>::deserialize(or("auto", json!([]))).map_err(text)?, drive_path: args["drive_path"].as_bool().unwrap_or(false), robot: made.robot,
        };
        let sim = Sim::new(field, setup)?;
        let (moves, groups) = Moves::new(document, Self::values(args)?, &sim.setup.robot.mechanisms);
        let answer = json!({ "field": sim.field, "robot": sim.setup.robot, "state": sim.state(), "origin_mm": made.origin_mm, "range": sim.range(), "bumpers": made.bumpers, "drawn": made.drive.is_some(), "lent": made.lent, "space": sim.setup.robot.space(), "groups": groups });
        // The connection to a robot program stays when the person starts again
        let old = lock(&self.sim).take();
        let address = old.as_ref().and_then(|r| r.link.address());
        let map = old.and_then(|r| lock(&r.link.map).clone());
        let running = Arc::new(Running { sim: Mutex::new(sim), input: Default::default(), link: Link::new(map), moves });
        if let Some(a) = address {
            link::start(&running, &a);
        }
        *lock(&self.sim) = Some(running);
        Ok(Reply::Json(answer))
    }

    fn running(&self) -> Result<Arc<Running>, String> {
        lock(&self.sim).clone().ok_or_else(|| "the simulation is not running".into())
    }

    /// Head with the state, and the places of the pieces as f32
    fn picture(state: Value, pieces: &[[f32; 3]]) -> Answer {
        let data: Vec<u8> = pieces.iter().flatten().flat_map(|v| v.to_le_bytes()).collect();
        Ok(Reply::Bytes(packed(state, &data)))
    }

    pub(crate) fn sim_answer(self: &Arc<Self>, name: &str, args: &Value) -> Answer {
        let ok = |v: Value| Ok(Reply::Json(v));
        match name {
            "sim_fields" => ok(json!(field::all().iter().map(|f| json!({ "id": f.id, "name": f.name, "season": f.season, "starts": f.starts, "size": f.size, "timed": !f.phases.is_empty() })).collect::<Vec<_>>())),
            "sim_robot" => self.sim_robot(args),
            "sim_start" => self.sim_start(args),
            "sim_step" => {
                let (input, seconds): (Input, f64) = (arg(args, "input")?, arg(args, "seconds")?);
                let r = self.running()?;
                if r.link.connected() {
                    // The thread of the link runs the time
                    link::person(&r, &args["pad"]);
                    *lock(&r.input) = input;
                } else {
                    lock(&r.sim).step(&input, seconds);
                }
                let mut sim = lock(&r.sim);
                let mut state = sim.state();
                state["moved"] = r.moves.at(&state);
                state["shots"] = json!(sim.shots());
                if !args["way"].is_null() {
                    state["way_ahead"] = json!(sim.preview(args["way"] == "aim"));
                }
                state["events"] = json!(sim.events());
                state["linked"] = json!(r.link.connected());
                let pieces = sim.places();
                drop(sim);
                Self::picture(state, &pieces)
            }
            "sim_stop" => {
                if let Some(r) = lock(&self.sim).take() {
                    r.link.stop();
                }
                ok(Value::Null)
            }
            "sim_replay" => {
                let r = self.running()?;
                let sim = lock(&r.sim);
                let (mut state, pieces) = sim.record.at(args["t"].as_f64().unwrap_or(0.0)).ok_or("nothing is recorded")?;
                state["moved"] = r.moves.at(&state);
                Self::picture(state, &pieces)
            }
            // For each distance with a shot: metres, m/s, degrees, seconds, and % that the speed can be wrong
            "sim_map" => ok(json!(lock(&self.running()?.sim).map())),
            "sim_series" => {
                let r = self.running()?;
                let sim = lock(&r.sim);
                ok(json!({ "span": sim.record.span(), "series": sim.record.series(args["points"].as_u64().unwrap_or(600) as usize) }))
            }
            "sim_export" => {
                let (path, format): (PathBuf, String) = (arg(args, "path")?, arg(args, "format")?);
                let r = self.running()?;
                let data = match &*format {
                    "csv" => lock(&r.sim).record.csv().into_bytes(),
                    "wpilog" => lock(&r.sim).record.wpilog(),
                    _ => return Err(format!("unknown format {format:?}")),
                };
                write_whole(&path, &data).map_err(|e| format!("{}: {e}", path.display()))?;
                ok(json!({ "path": path, "bytes": data.len() }))
            }
            "sim_connect" => {
                let r = self.running()?;
                link::start(&r, args["address"].as_str().unwrap_or(link::ADDRESS));
                ok(r.link.state(&lock(&r.sim)))
            }
            "sim_disconnect" => {
                let r = self.running()?;
                r.link.stop();
                ok(r.link.state(&lock(&r.sim)))
            }
            "sim_link" => {
                let r = self.running()?;
                if !args["map"].is_null() {
                    *lock(&r.link.map) = if args["map"] == "auto" { None } else { Some(arg(args, "map")?) };
                }
                ok(r.link.state(&lock(&r.sim)))
            }
            _ => Err(format!("unknown request {name:?}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mechanism(name: &str, kind: Value) -> Mechanism {
        let mut m = json!({ "name": name, "motor": "wcp-kraken-x60", "motors": 2, "ratio": 10.0 });
        m.as_object_mut().unwrap().extend(kind.as_object().unwrap().clone());
        serde_json::from_value(m).unwrap()
    }

    #[test]
    fn the_roles_come_from_the_names_and_the_kinds() {
        let wheel = |rpm: f64| json!({ "type": "flywheel", "inertia_kg_m2": 0.01, "target_rpm": rpm });
        let arm = json!({ "type": "arm", "cg_distance_mm": 300.0, "load_kg": 4.0, "from_deg": 0.0, "to_deg": 90.0 });
        let lift = json!({ "type": "elevator", "spool_diameter_mm": 40.0, "load_kg": 8.0, "travel_mm": 600.0, "stages": 2 });
        for (name, kind, role) in [
            ("Intake roller", wheel(1000.0), Role::Intake),
            ("Main shooter", wheel(4000.0), Role::Shooter),
            ("Indexer", wheel(1000.0), Role::Feeder),
            ("Wheel", wheel(4000.0), Role::Shooter),
            ("Fan", wheel(500.0), Role::Spin),
            ("Hood", arm.clone(), Role::Hood),
            ("Turret", arm.clone(), Role::Turret),
            ("Intake pivot", arm.clone(), Role::Deploy),
            ("Arm", arm.clone(), Role::Position),
            ("Climber", lift.clone(), Role::Climber),
            ("Elevator", lift.clone(), Role::Position),
        ] {
            assert_eq!(role_of(&mechanism(name, kind)), role, "{name}");
        }
        let mut own = mechanism("Arm", arm);
        own.extra.insert("sim".into(), json!({ "role": "hood" }));
        assert_eq!(role_of(&own), Role::Hood);
        // Two stages: the load moves twice as far as the rope on a drum of 20 mm radius
        let s = spec_of(&mechanism("Elevator", lift), Motor { voltage: 12.0, free_speed: 600.0, stall_torque: 7.0, stall_current: 360.0, free_current: 2.0 }).unwrap();
        assert!((s.group.ratio - 10.0 / 0.02 / 2.0).abs() < 1e-9 && s.to == 0.6);
    }
}
