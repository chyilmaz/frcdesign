//! Simulation of a match or a practice: robots, game pieces and the field as rigid bodies, with the motors, one battery and
//! the rules of the clock and the score. Units are metres, kilograms, seconds and radians. The origin is the blue corner at
//! the scoring table, as in WPILib.
//!
//! Not in the model: bending, heat, wear, delay of the electronics, squeezing of the pieces, the mass of the pieces in the
//! robot, and forces of moving mechanisms on the robot. A mechanism does not collide with the field; the height of
//! the robot follows its lifts.

pub mod field;
pub mod hopper;
pub mod motors;
pub mod record;
pub mod shot;
pub mod wheels;
pub mod wpilog;

use crate::mechanism::{BATTERY, Battery};
use field::{Alliance, Field, Shape};
use hopper::Hopper;
use motors::{Group, Mechanism, MechanismSpec, Order, Role};
use rapier3d_f64::prelude::*;
use record::Recording;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::f64::consts::{PI, TAU};
use wheels::{Step, Train, Wheel, Wish};

const G: f64 = 9.80665;
/// Step of the world
const DT: f64 = 0.005;
/// The controller of a roboRIO 2 and of a Systemcore switches the motors off below the first voltage and on again above the
/// second one: https://docs.wpilib.org/en/stable/docs/software/systemcore-info/systemcore-brownouts.html
const BROWNOUT: [f64; 2] = [6.75, 7.5];

/// Rolling on a carpet stops slowly; the number is assumed
const ROLLING: f64 = 1.2;

const ROBOT: Group32 = Group32::GROUP_1;
const PIECE: Group32 = Group32::GROUP_2;
const FIELD: Group32 = Group32::GROUP_3;
type Group32 = rapier3d_f64::geometry::Group;

fn groups(own: Group32, with: Group32) -> InteractionGroups {
    InteractionGroups::new(own, with, InteractionTestMode::And)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    Front,
    Back,
    Left,
    Right,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Intake {
    pub side: Side,
    pub width: f64,
    /// How far it reaches out of the bumpers
    pub reach: f64,
    /// Pieces each second
    pub rate: f64,
    /// The motor of the launcher also turns the rollers, and the feeder decides where a piece goes
    #[serde(default)]
    pub shared: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Shooter {
    /// Where a piece leaves, from the middle of the robot on the floor
    pub exit: [f64; 3],
    /// Direction of the shot relative to the robot; a turret changes it
    pub yaw: f64,
    /// Above the horizontal; a hood changes it
    pub angle: f64,
    pub wheel_radius: f64,
    /// Speed of the piece for the speed at the rim: 0.5 when it rolls between a wheel and a fixed hood, 1 between two wheels
    pub transfer: f64,
    /// Pieces each second
    pub rate: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Hook {
    /// From the middle of the robot, with the climber at its lower end
    pub at: [f64; 2],
    /// Between two hooks
    pub width: f64,
}

/// The robot as numbers
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Robot {
    pub mass_kg: f64,
    /// From the middle of the frame on the floor
    pub center: [f64; 3],
    pub inertia: [f64; 3],
    /// Length along X and width along Y, without bumpers
    pub frame: [f64; 2],
    pub height: f64,
    /// Free height below the frame
    pub clearance: f64,
    /// Thickness of the bumpers, 0 without them, and their lower and upper edge
    pub bumper: f64,
    pub bumper_z: [f64; 2],
    pub wheel_base: f64,
    pub track_width: f64,
    pub wheel_radius: f64,
    pub friction: f64,
    /// Drive motors; `ratio` is motor turns for one turn of the wheel
    pub drive: Group,
    /// Without it the wheels point forward and the robot turns by scrubbing. rad/s of a swerve module.
    pub steer: Option<f64>,
    #[serde(default)]
    pub mechanisms: Vec<MechanismSpec>,
    #[serde(default)]
    pub intake: Option<Intake>,
    #[serde(default)]
    pub shooter: Option<Shooter>,
    #[serde(default)]
    pub hook: Option<Hook>,
    #[serde(default)]
    pub capacity: usize,
    /// Lower and upper corner of the box for the pieces, from the middle of the frame on the floor
    #[serde(default)]
    pub hopper: Option<[[f64; 3]; 2]>,
}

impl Robot {
    /// The space for the pieces: the drawn one, or the inside of the frame above the drivetrain
    pub fn space(&self) -> [[f64; 3]; 2] {
        self.hopper.unwrap_or_else(|| {
            let [x, y] = self.frame.map(|v| (v / 2.0 - 0.05).max(0.05));
            let low = self.clearance.max(0.1) + 0.12;
            [[-x, -y, low], [x, y, self.height.max(low + 0.05)]]
        })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Opponent {
    #[default]
    None,
    /// Stands in the way
    Still,
    /// Drives against the robot
    Push,
}

/// A place of the autonomous drive in field coordinates
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Point {
    pub x: f64,
    pub y: f64,
    /// Direction of the robot there, in degrees
    pub yaw: Option<f64>,
    pub act: Act,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Act {
    /// Drives through
    #[default]
    None,
    Stop,
    /// Takes pieces on the way to this place
    Intake,
    /// Stops and shoots everything at the goal
    Shoot,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Setup {
    pub robot: Robot,
    pub alliance: Alliance,
    #[serde(default)]
    pub start: usize,
    /// With clock and phases
    #[serde(default)]
    pub timed: bool,
    #[serde(default)]
    pub opponent: Opponent,
    #[serde(default)]
    pub preload: usize,
    #[serde(default)]
    pub auto: Vec<Point>,
    /// Also outside of the autonomous period
    #[serde(default)]
    pub drive_path: bool,
}

/// What the person or a program wants now. Speeds are from -1 to 1.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Input {
    pub forward: f64,
    pub left: f64,
    /// Counter-clockwise
    pub turn: f64,
    /// Directions as the driver sees them from the own wall, and not of the robot
    pub field_relative: bool,
    /// 1 takes pieces, -1 gives them back
    pub intake: i32,
    pub shoot: bool,
    /// Turns to the goal and sets the speed and the angle for the distance
    pub aim: bool,
    /// The person at the wall gives pieces
    pub feed: bool,
    /// Orders for single mechanisms by ID
    pub orders: HashMap<String, Order>,
}

/// Motor outputs of a robot program from -1 to 1. They replace the driving and the mechanisms of [`Input`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Program {
    /// Drive and steer output of the wheels: front left, front right, back left, back right
    pub wheels: [[f64; 2]; 4],
    pub mechanisms: HashMap<String, f64>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Place {
    Field,
    Robot,
    /// Behind the wall at this feeder
    Feeder(usize),
    /// Comes out of this goal at a time
    Goal(usize, f64),
}

struct Bot {
    body: RigidBodyHandle,
    /// Upper part, whose height follows the lifts
    top: ColliderHandle,
    wheels: [Wheel; 4],
    before: Vector,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Aim {
    pub distance: f64,
    /// The motors can reach it
    pub possible: bool,
    pub ready: bool,
    pub speed: f64,
    pub angle: f64,
    pub time: f64,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Counts {
    pub shots: u32,
    pub scored: u32,
    pub taken: u32,
    /// Pieces that hit an opening without points
    pub wasted: u32,
}

#[derive(Clone, Debug, Serialize)]
pub struct Event {
    pub t: f64,
    pub name: &'static str,
    pub value: f64,
}

/// A shot, for the window
#[derive(Clone, Debug, Serialize)]
pub struct Flight {
    pub id: u32,
    #[serde(skip)]
    piece: usize,
    pub t: f64,
    pub from: [f64; 2],
    /// m/s and degrees when it leaves the robot, relative to the robot
    pub speed: f64,
    pub angle: f64,
    pub rpm: f64,
    /// Turns of the piece each second
    pub spin: f64,
    /// To the middle of the goal
    pub distance: f64,
    pub time: f64,
    pub peak: f64,
    /// From the middle of the goal at the height of its opening
    pub miss: Option<f64>,
    /// `None` while it flies
    pub hit: Option<bool>,
    /// Speed of the piece, and m/s² of the drag and of the Magnus force
    pub now: [[f64; 3]; 3],
    /// New places since the last answer, each with the speed there
    pub way: Vec<[f64; 4]>,
}

pub struct Sim {
    pub field: Field,
    pub setup: Setup,
    train: Train,
    world: PhysicsWorld,
    steps: Vec<Step>,
    bots: Vec<Bot>,
    pieces: Vec<(RigidBodyHandle, ColliderHandle, Place, f64)>,
    /// The pieces in the robot
    hopper: Option<Hopper>,
    /// Shots that fly, or whose end nobody asked for yet
    shots: Vec<Flight>,
    chutes: Vec<VecDeque<usize>>,
    mechanisms: Vec<Mechanism>,
    air: shot::Air,
    pub t: f64,
    left_over: f64,
    ticks: u64,
    supply: f64,
    battery: f64,
    lowest: f64,
    energy: f64,
    brownout: bool,
    peak_g: f64,
    /// Smooth acceleration of the robot in g
    pushed: Vector,
    acceleration: f64,
    /// Points of blue and red
    pub score: [i64; 2],
    in_auto: [i64; 2],
    climbed: i64,
    first: Option<Alliance>,
    pub counts: Counts,
    aim: Aim,
    /// Direction and shot into the own goal from here
    target: Option<(f64, shot::Shot)>,
    /// Flights from the heights that the shooter had
    flights: Vec<shot::Table>,
    next_shot: f64,
    next_take: f64,
    next_feed: f64,
    hanging: Option<f64>,
    hook_before: f64,
    stuck: f64,
    outside_zone: f64,
    way: usize,
    waited: f64,
    pub program: Option<Program>,
    events: Vec<Event>,
    pub record: Recording,
}

/// Direction from -π to π
fn turned(a: f64) -> f64 {
    a.sin().atan2(a.cos())
}

fn limit(v: f64) -> f64 {
    if v.is_finite() { v.clamp(-1.0, 1.0) } else { 0.0 }
}

fn solid_collider(s: &field::Solid) -> Vec<ColliderBuilder> {
    let place = |at: [f64; 3]| {
        let (c, d) = (s.yaw.cos(), s.yaw.sin());
        Vector::new(s.at[0] + at[0] * c - at[1] * d, s.at[1] + at[0] * d + at[1] * c, s.at[2] + at[2])
    };
    match &s.shape {
        Shape::Box([x, y, z]) => vec![ColliderBuilder::cuboid(x / 2.0, y / 2.0, z / 2.0).translation(place([0.0, 0.0, z / 2.0]))],
        Shape::Profile(p, w) => {
            let points: Vec<Vector> = p.iter().flat_map(|[x, z]| [place([*x, -w / 2.0, *z]), place([*x, w / 2.0, *z])]).collect();
            ColliderBuilder::convex_hull(&points).into_iter().collect()
        }
        Shape::Hex([across, rim]) => {
            let (high, side) = ((rim - s.at[2]) / 2.0, across / 3f64.sqrt());
            let wall = 0.01;
            (0..6)
                .map(|i| {
                    let a = PI / 6.0 + i as f64 * PI / 3.0;
                    let far = across / 2.0 + wall;
                    let turn = Vector::new(0.0, 0.0, a);
                    ColliderBuilder::cuboid(wall, side / 2.0 + wall, high).translation(place([far * a.cos(), far * a.sin(), high])).rotation(turn)
                })
                .collect()
        }
        // The axis of a cylinder is Y already
        Shape::Rung([diameter, length]) => vec![ColliderBuilder::cylinder(length / 2.0, diameter / 2.0).translation(place([0.0; 3]))],
    }
}

impl Sim {
    pub fn new(field: Field, setup: Setup) -> Result<Sim, String> {
        let r = &setup.robot;
        let numbers = [r.mass_kg, r.height, r.wheel_base, r.track_width, r.wheel_radius, r.friction];
        if numbers.iter().chain(&r.inertia).chain(&r.frame).any(|v| !v.is_finite() || *v <= 0.0) || r.center.iter().any(|v| !v.is_finite()) || !r.drive.usable() {
            return Err("the simulation needs a robot with a mass, a size and a drivetrain".into());
        }
        if let Some(m) = r.mechanisms.iter().find(|m| !m.group.usable() || ![m.from, m.to, m.inertia, m.arm, m.weight_kg, m.speed].iter().all(|v| v.is_finite())) {
            return Err(format!("{:?} has numbers that the simulation cannot use", m.name));
        }
        let mut world = PhysicsWorld::new();
        world.gravity = Vector::new(0.0, 0.0, -G);
        world.integration_parameters.dt = DT;
        let [l, w] = field.size;
        let all = groups(FIELD, ROBOT | PIECE);
        let fixed = |world: &mut PhysicsWorld, c: ColliderBuilder| {
            world.insert_collider(c.collision_groups(all), None);
        };
        fixed(&mut world, ColliderBuilder::cuboid(l, w, 0.5).translation(Vector::new(l / 2.0, w / 2.0, -0.5)).friction(0.6).restitution(0.0));
        let [side, end, _] = field.rails;
        for (x, y, hx, hy, h) in [(-0.1, w / 2.0, 0.1, w, end), (l + 0.1, w / 2.0, 0.1, w, end), (l / 2.0, -0.1, l, 0.1, side), (l / 2.0, w + 0.1, l, 0.1, side)] {
            fixed(&mut world, ColliderBuilder::cuboid(hx, hy, h / 2.0).translation(Vector::new(x, y, h / 2.0)).friction(0.3));
        }
        for s in &field.solids {
            let soft = s.look.as_deref() == Some("net");
            for c in solid_collider(s) {
                fixed(&mut world, c.friction(0.3).restitution(0.0).restitution_combine_rule(if soft { CoefficientCombineRule::Min } else { CoefficientCombineRule::Average }));
            }
        }

        let drive = Group { count: r.drive.count / 4.0, ratio: r.drive.ratio / r.wheel_radius, ..r.drive };
        let (bx, by) = (r.wheel_base / 2.0, r.track_width / 2.0);
        let train = Train { corners: [[bx, by], [bx, -by], [-bx, by], [-bx, -by]], radius: r.wheel_radius, friction: r.friction, mass: r.mass_kg, group: drive, steer: r.steer };
        let mechanisms = r.mechanisms.iter().cloned().map(Mechanism::new).collect();
        let steps = Step::all(&field);
        let mut sim = Sim {
            train, steps, mechanisms, air: Default::default(), world, bots: vec![], pieces: vec![], hopper: None, shots: vec![], chutes: field.feeders.iter().map(|_| VecDeque::new()).collect(),
            t: 0.0, left_over: 0.0, ticks: 0, supply: 0.0, battery: BATTERY.voltage, lowest: BATTERY.voltage, energy: 0.0, brownout: false, peak_g: 0.0, pushed: Vector::new(0.0, 0.0, 0.0), acceleration: 0.0,
            score: [0; 2], in_auto: [0; 2], climbed: 0, first: None, counts: Counts::default(), aim: Aim::default(), target: None, flights: vec![], next_shot: 0.0, next_take: 0.0, next_feed: 0.0,
            hanging: None, hook_before: 0.0, stuck: 0.0, outside_zone: -10.0, way: 0, waited: 0.0, program: None, events: vec![], record: Recording::default(), field, setup,
        };
        let own = sim.field.start(sim.setup.alliance, sim.setup.start);
        sim.add_robot(own.at, own.yaw);
        if sim.setup.opponent != Opponent::None {
            // Between the robot and the middle of the field
            let toward = if sim.setup.alliance == Alliance::Blue { 1.0 } else { -1.0 };
            let at = if sim.field.goals.is_empty() { [own.at[0] + toward * 3.0, own.at[1]] } else { [l / 2.0 + toward * 1.6, w / 2.0 + if own.at[1] < w / 2.0 { -2.6 } else { 2.6 }] };
            sim.add_robot(at, own.yaw + PI);
        }
        sim.add_pieces();
        // The robots settle on their wheels
        for _ in 0..125 {
            let still = [Wish::Speed(0.0, 0.0); 4];
            sim.move_robots(&[still, still], &BATTERY);
            sim.world.step();
            if let Some(h) = &mut sim.hopper {
                h.step(Vector::new(0.0, 0.0, -G), 0.0, false);
            }
        }
        (sim.supply, sim.peak_g) = (0.0, 0.0);
        sim.target = sim.look_for_goal();
        sim.sample();
        Ok(sim)
    }

    fn add_robot(&mut self, at: [f64; 2], yaw: f64) {
        let r = &self.setup.robot;
        let properties = MassProperties::new(Vector::from(r.center), r.mass_kg, Vector::from(r.inertia));
        let body = RigidBodyBuilder::dynamic().translation(Vector::new(at[0], at[1], 0.001)).rotation(Vector::new(0.0, 0.0, yaw));
        let body = body.additional_mass_properties(properties).can_sleep(false).ccd_enabled(true);
        let [fx, fy] = r.frame.map(|v| v / 2.0);
        let clear = r.clearance.clamp(0.005, r.height * 0.5);
        let half = (r.height - clear) / 2.0;
        let with = groups(ROBOT, ROBOT | PIECE | FIELD);
        let part = |c: ColliderBuilder| c.density(0.0).friction(0.2).restitution(0.1).collision_groups(with);
        let (body, top) = self.world.insert(body, part(ColliderBuilder::cuboid(fx, fy, half).translation(Vector::new(0.0, 0.0, clear + half))));
        if r.bumper > 0.0 && r.bumper_z[1] > r.bumper_z[0] {
            let (low, high) = (r.bumper_z[0], r.bumper_z[1]);
            let c = ColliderBuilder::cuboid(fx + r.bumper, fy + r.bumper, (high - low) / 2.0).translation(Vector::new(0.0, 0.0, (high + low) / 2.0));
            self.world.insert_collider(part(c).friction(0.5), Some(body));
        }
        let before = Vector::new(0.0, 0.0, 0.0);
        self.bots.push(Bot { body, top, wheels: Default::default(), before });
    }

    fn add_pieces(&mut self) {
        let Some(p) = self.field.piece.clone() else { return };
        let r = &self.setup.robot;
        self.air = shot::Air::new(p.drag, p.radius, p.mass_kg, r.shooter.as_ref().map_or(1.0, |s| s.transfer));
        let [fx, fy] = r.frame;
        let inlet = match r.intake.as_ref().map_or(Side::Front, |i| i.side) {
            Side::Front => [fx, 0.0],
            Side::Back => [-fx, 0.0],
            Side::Left => [0.0, fy],
            Side::Right => [0.0, -fy],
        };
        let outlet = r.shooter.as_ref().map_or([0.0; 2], |s| [s.exit[0], s.exit[1]]);
        self.hopper = Some(Hopper::new(r.space(), [p.radius, p.mass_kg, p.bounce], inlet, outlet));
        let floor: Vec<[f64; 2]> = self.field.pieces.clone();
        let chutes: Vec<usize> = self.field.feeders.iter().map(|f| f.start).collect();
        let held = self.setup.preload.min(self.setup.robot.capacity).min(self.field.preload);
        let count = floor.len() + chutes.iter().sum::<usize>() + held;
        for i in 0..count {
            let at = floor.get(i).copied();
            let [x, y] = at.unwrap_or([-5.0, -5.0]);
            let near = at.is_some() && self.bots.iter().any(|b| (self.world.bodies[b.body].translation() - Vector::new(x, y, 0.0)).length() < 0.75);
            let mut body = RigidBodyBuilder::dynamic().translation(Vector::new(x, y, p.radius)).angular_damping(ROLLING).sleeping(!near).ccd_enabled(false).build();
            body.activation_mut().time_until_sleep = 0.4;
            let shape = ColliderBuilder::ball(p.radius).mass(p.mass_kg).friction(0.6).restitution(p.bounce).collision_groups(groups(PIECE, ROBOT | PIECE | FIELD));
            let (body, shape) = self.world.insert(body, shape);
            self.pieces.push((body, shape, Place::Field, 0.0));
            if at.is_none() {
                let mut n = i - floor.len();
                let to = chutes.iter().position(|c| if n < *c { true } else { n -= c; false });
                match to {
                    Some(f) => self.put(i, Place::Feeder(f)),
                    None => self.put(i, Place::Robot),
                }
            }
        }
    }

    /// Takes a piece from the field to another place
    fn put(&mut self, i: usize, place: Place) {
        let p = &mut self.pieces[i];
        p.2 = place;
        self.world.bodies[p.0].set_enabled(false);
        match place {
            Place::Robot => {
                let at = self.world.bodies[p.0].translation();
                let (own, rotation, _) = self.pose(0);
                // Pieces at the start are in the robot already
                let from = (self.t > 0.0).then(|| rotation.inverse() * (at - own));
                if let Some(h) = &mut self.hopper {
                    h.add(i, from, self.t);
                }
            }
            Place::Feeder(f) => self.chutes[f].push_back(i),
            _ => {}
        }
    }

    /// Puts a piece back on the field. Until `free` it goes through robots, so it does not hit the one that it comes from.
    fn free(&mut self, i: usize, at: Vector, speed: Vector, free: f64) {
        let p = &mut self.pieces[i];
        (p.2, p.3) = (Place::Field, free);
        if free > self.t {
            self.world.colliders[p.1].set_collision_groups(groups(PIECE, PIECE | FIELD));
        }
        let b = &mut self.world.bodies[p.0];
        b.set_enabled(true);
        b.set_translation(at, true);
        b.set_linvel(speed, true);
        b.set_angvel(Vector::new(0.0, 0.0, 0.0), true);
        b.set_angular_damping(ROLLING);
    }

    /// Pieces in the robot
    pub fn held(&self) -> usize {
        self.hopper.as_ref().map_or(0, Hopper::len)
    }

    fn event(&mut self, name: &'static str, value: f64) {
        self.events.push(Event { t: self.t, name, value });
    }

    // ---- clock and score ---------------------------------------------------------------------------------------------

    /// Number of the phase and the rest of its time
    fn phase(&self) -> Option<(usize, f64)> {
        if !self.setup.timed {
            return None;
        }
        let mut t = self.t;
        for (i, p) in self.field.phases.iter().enumerate() {
            if t < p.seconds {
                return Some((i, p.seconds - t));
            }
            t -= p.seconds;
        }
        None
    }

    pub fn over(&self) -> bool {
        self.setup.timed && !self.field.phases.is_empty() && self.phase().is_none()
    }

    /// The robots may move
    pub fn enabled(&self) -> bool {
        !self.over() && self.phase().is_none_or(|(i, _)| !self.field.phases[i].disabled)
    }

    pub fn autonomous(&self) -> bool {
        self.phase().is_some_and(|(i, _)| self.field.phases[i].auto)
    }

    /// Time that a driver station shows: of the autonomous period, or until the end
    pub fn clock(&self) -> f64 {
        let Some((i, left)) = self.phase() else { return if self.over() { 0.0 } else { -1.0 } };
        let p = &self.field.phases;
        left + if p[i].auto || p[i].disabled { 0.0 } else { p[i + 1..].iter().map(|p| p.seconds).sum::<f64>() }
    }

    /// Points for a piece in the goal of an alliance now
    fn active(&self, alliance: Alliance) -> bool {
        let first = self.first.unwrap_or(Alliance::Blue);
        let on = |i: usize| match self.field.phases[i].off.as_deref() {
            Some("first") => alliance != first,
            Some("second") => alliance == first,
            _ => true,
        };
        match self.phase() {
            None => !self.over() || self.t <= self.field.phases.iter().map(|p| p.seconds).sum::<f64>() + self.field.grace_s,
            // Just after a change the goal of the last phase still counts
            Some((i, left)) => on(i) || (i > 0 && on(i - 1) && self.field.phases[i].seconds - left <= self.field.grace_s),
        }
    }

    /// The first goal that is off in autonomous is the one of the alliance with more points; with equal points the one that
    /// a random choice would give is taken from the number of steps
    fn after_auto(&mut self) {
        if self.first.is_none() && !self.autonomous() && self.setup.timed && self.t > 0.0 {
            self.in_auto = self.score;
            self.first = Some(match self.score[0].cmp(&self.score[1]) {
                std::cmp::Ordering::Greater => Alliance::Blue,
                std::cmp::Ordering::Less => Alliance::Red,
                std::cmp::Ordering::Equal => self.setup.alliance,
            });
            self.climb_points(true);
        }
    }

    /// Highest level of the own tower that the robot has now
    pub fn level(&self) -> Option<usize> {
        let c = self.field.climbs.iter().find(|c| c.alliance == self.setup.alliance)?;
        let bot = &self.bots[0];
        if self.hanging.is_none() || bot.wheels.iter().any(|w| w.load > 0.0) {
            return None;
        }
        let body = &self.world.bodies[bot.body];
        let r = &self.setup.robot;
        let [fx, fy] = r.frame.map(|v| v / 2.0 + r.bumper);
        let lowest = [[fx, fy], [fx, -fy], [-fx, fy], [-fx, -fy]].map(|[x, y]| (body.translation() + *body.rotation() * Vector::new(x, y, r.bumper_z[0])).z).into_iter().fold(f64::MAX, f64::min);
        c.levels.iter().rposition(|l| l.above.is_none_or(|z| lowest > z))
    }

    fn climb_points(&mut self, auto: bool) {
        let Some(level) = self.level() else { return };
        let Some(l) = self.field.climbs.iter().find(|c| c.alliance == self.setup.alliance).map(|c| c.levels[level].clone()) else { return };
        let points = if auto { l.auto } else { l.teleop };
        self.climbed += points;
        self.score[self.setup.alliance.index()] += points;
        self.event("climb", points as f64);
    }

    // ---- robot ---------------------------------------------------------------------------------------------------------

    fn pose(&self, bot: usize) -> (Vector, Rotation, f64) {
        let b = &self.world.bodies[self.bots[bot].body];
        let x = *b.rotation() * Vector::new(1.0, 0.0, 0.0);
        (b.translation(), *b.rotation(), x.y.atan2(x.x))
    }

    fn mechanism(&self, role: Role) -> Option<usize> {
        self.mechanisms.iter().position(|m| m.spec.role == role)
    }

    /// Direction of the shot relative to the robot, and its angle
    fn barrel(&self) -> Option<(f64, f64)> {
        let s = self.setup.robot.shooter.as_ref()?;
        let turret = self.mechanism(Role::Turret).map_or(0.0, |i| self.mechanisms[i].at);
        Some((s.yaw + turret, self.mechanism(Role::Hood).map_or(s.angle, |i| self.mechanisms[i].at)))
    }

    /// Fastest piece that the flywheel can give
    fn fastest(&self) -> f64 {
        let Some((s, m)) = self.setup.robot.shooter.as_ref().zip(self.mechanism(Role::Shooter)) else { return 0.0 };
        // It never gets quite to the free speed
        0.95 * self.mechanisms[m].spec.group.free() * s.wheel_radius * s.transfer
    }

    /// Calculates the shot into the own goal from here
    fn look_for_goal(&mut self) -> Option<(f64, shot::Shot)> {
        self.aim = Aim::default();
        let goal = self.field.goals.iter().find(|g| g.alliance == self.setup.alliance)?.clone();
        let s = self.setup.robot.shooter.clone()?;
        let radius = self.field.piece.as_ref()?.radius;
        let (at, rotation, _) = self.pose(0);
        let from = at + rotation * Vector::from(s.exit);
        let v = self.world.bodies[self.bots[0].body].linvel();
        let angles = match self.mechanism(Role::Hood) {
            Some(i) => [self.mechanisms[i].spec.from, self.mechanisms[i].spec.to],
            None => [s.angle; 2],
        };
        let most = self.fastest();
        let flights = shot::Table::of(&mut self.flights, &self.air, goal.rim - from.z, angles, most, goal.across / 2.0, radius);
        // The piece keeps the speed of the robot, so it is aimed at the place where the goal seems to be after the flight
        let (mut time, mut found) = (0.0, None);
        for _ in 0..3 {
            let (dx, dy) = (goal.at[0] - v.x * time - from.x, goal.at[1] - v.y * time - from.y);
            let distance = dx.hypot(dy);
            self.aim.distance = distance;
            let shot = flights.best(distance)?;
            time = shot.time;
            found = Some((dy.atan2(dx), shot));
            if v.length() < 0.05 {
                break;
            }
        }
        let (_, shot) = found?;
        self.aim = Aim { possible: true, speed: shot.speed, angle: shot.angle, time: shot.time, ..self.aim.clone() };
        found
    }

    /// Smallest and largest distance from which the shooter reaches the goal
    pub fn range(&self) -> Option<[f64; 2]> {
        let good = self.map();
        Some([good.first()?[0], good.last()?[0]])
    }

    /// For each distance with a shot: metres, m/s, degrees, seconds, and % that the speed can be wrong
    pub fn map(&self) -> Vec<[f64; 5]> {
        self.shots_of().unwrap_or_default()
    }

    fn shots_of(&self) -> Option<Vec<[f64; 5]>> {
        let goal = self.field.goals.first()?;
        let (s, radius) = (self.setup.robot.shooter.as_ref()?, self.field.piece.as_ref()?.radius);
        let angles = match self.mechanism(Role::Hood) {
            Some(i) => [self.mechanisms[i].spec.from, self.mechanisms[i].spec.to],
            None => [s.angle; 2],
        };
        let flights = shot::Table::new(&self.air, goal.rim - s.exit[2], angles, self.fastest(), goal.across / 2.0, radius);
        let one = |d: f64| flights.best(d).map(|s| [d, s.speed, s.angle.to_degrees(), s.time, flights.spare(d, &s)]);
        Some((5..=160).filter_map(|i| one(i as f64 * 0.1)).collect())
    }

    /// Place, velocity and spin of a piece that leaves the shooter now
    fn leaves(&self, speed: f64) -> Option<(Vector, Vector, Vector)> {
        let s = self.setup.robot.shooter.as_ref()?;
        let (turn, angle) = self.barrel()?;
        let (at, rotation, _) = self.pose(0);
        let from = at + rotation * Vector::from(s.exit);
        let way = rotation * Vector::new(angle.cos() * turn.cos(), angle.cos() * turn.sin(), angle.sin());
        let v = self.world.bodies[self.bots[0].body].velocity_at_point(from) + way * speed;
        Some((from, v, Vector::from(self.air.backspin([way.x, way.y, way.z], speed))))
    }

    /// The way of a shot from here with the speed that the shooter should have
    pub fn preview(&self, aim: bool) -> Vec<[f64; 3]> {
        let Some((s, m)) = self.setup.robot.shooter.as_ref().zip(self.mechanism(Role::Shooter)) else { return vec![] };
        let wheel = self.mechanisms[m].spec.speed * s.wheel_radius * s.transfer;
        let speed = self.target.filter(|_| aim).map_or(wheel, |(_, s)| s.speed);
        let Some((at, v, spin)) = self.leaves(speed) else { return vec![] };
        let floor = self.field.piece.as_ref().map_or(0.0, |p| p.radius);
        let floor = if aim && self.target.is_some() { self.field.goals.first().map_or(floor, |g| g.rim) } else { floor };
        self.air.way([at.x, at.y, at.z], [v.x, v.y, v.z], [spin.x, spin.y, spin.z], floor, 0.04)
    }

    /// The shots with what is new since the last call
    pub fn shots(&mut self) -> Vec<Flight> {
        let out = self.shots.clone();
        self.shots.retain(|s| s.hit.is_none());
        self.shots.iter_mut().for_each(|s| s.way.clear());
        out
    }

    fn ends(&mut self, piece: usize, hit: bool) {
        for s in self.shots.iter_mut().filter(|s| s.piece == piece && s.hit.is_none()) {
            (s.hit, s.time) = (Some(hit), self.t - s.t);
        }
    }

    /// Notes where a shot is
    fn watch(&mut self, piece: usize, c: Vector, v: Vector, forces: [[f64; 3]; 2]) {
        let Some(n) = self.shots.iter().position(|s| s.piece == piece && s.hit.is_none()) else { return };
        let goal = self.field.goals.iter().find(|g| g.alliance == self.setup.alliance);
        let (s, now) = (&mut self.shots[n], self.t);
        (s.time, s.peak, s.now) = (now - s.t, s.peak.max(c.z), [[v.x, v.y, v.z], forces[0], forces[1]]);
        if self.ticks.is_multiple_of(4) && s.way.len() < 2000 {
            s.way.push([c.x, c.y, c.z, v.length()]);
        }
        if let Some(g) = goal && s.miss.is_none() && v.z < 0.0 && c.z < g.rim && c.z - v.z * DT >= g.rim {
            s.miss = Some((c.x - g.at[0]).hypot(c.y - g.at[1]));
        }
        let radius = self.field.piece.as_ref().map_or(0.0, |p| p.radius);
        if c.z < radius * 1.3 || s.time > 6.0 {
            self.ends(piece, false);
        }
    }

    fn move_robots(&mut self, wishes: &[[Wish; 4]; 2], bus: &Battery) {
        let mut supply = 0.0;
        for (i, bot) in self.bots.iter_mut().enumerate() {
            // The battery of the opponent is its own one. The four wheels take about the same current, so each one alone sees
            // a battery with four times the resistance.
            let bus = if i == 0 { bus } else { &BATTERY };
            let bus = &Battery { resistance: 4.0 * bus.resistance, ..*bus };
            let (forces, a) = self.train.step(&mut bot.wheels, &wishes[i], &self.world.bodies[bot.body], &self.steps, self.field.size, bus, DT);
            if i == 0 {
                supply = a;
            }
            let body = &mut self.world.bodies[bot.body];
            body.reset_forces(true);
            body.reset_torques(true);
            for (force, at) in forces {
                body.add_force_at_point(force, at, true);
            }
        }
        self.supply = supply;
    }

    /// The hook holds the robot on a rung while the climber pulls. Returns the load of the climber.
    fn climb(&mut self) -> f64 {
        let (Some(hook), Some(m)) = (self.setup.robot.hook.clone(), self.mechanism(Role::Climber)) else { return 0.0 };
        let (at, rotation, _) = self.pose(0);
        let point = |y: f64, q: f64| at + rotation * Vector::new(hook.at[0], y, hook.at[1] + q);
        let q = self.mechanisms[m].at;
        let here = point(0.0, q);
        let before = std::mem::replace(&mut self.hook_before, here.z);
        let rung = self.field.climbs.iter().filter(|c| (here.x - c.at[0]).abs() < 0.12 && (here.y - c.at[1]).abs() < (c.width - hook.width) / 2.0 + 0.05).flat_map(|c| c.rungs.iter().map(|r| (c.at[0], r.z)));
        let Some((x, z)) = (match self.hanging {
            // It goes free when the climber moves out above the rung
            Some(z) => rung.map(|(x, _)| (x, z)).next().filter(|_| here.z < z + 0.05),
            None => rung.clone().find(|(_, z)| before >= *z && here.z < *z && self.mechanisms[m].speed < 0.01),
        }) else {
            self.hanging = None;
            return 0.0;
        };
        if self.hanging.is_none() {
            self.event("hook", z);
        }
        self.hanging = Some(z);
        // A stiff spring for each of the two hooks: 5 mm under the weight of the robot
        let mass = self.setup.robot.mass_kg;
        let spring = mass * G / 0.005 / 2.0;
        let damping = 1.4 * (spring * mass / 2.0).sqrt();
        let mut load = 0.0;
        for y in [-hook.width / 2.0, hook.width / 2.0] {
            let p = point(y, q);
            let body = &mut self.world.bodies[self.bots[0].body];
            let v = body.velocity_at_point(p);
            let up = (spring * (z - p.z) - damping * v.z).max(0.0);
            let along = if up > 0.0 { (spring * 0.2 * (x - p.x) - damping * 0.5 * v.x).clamp(-up, up) } else { 0.0 };
            let across = (-damping * 0.5 * v.y).clamp(-0.3 * up, 0.3 * up);
            body.add_force_at_point(Vector::new(along, across, up), p, true);
            load += up;
        }
        load
    }

    /// Orders of all mechanisms from the buttons
    fn orders(&self, input: &Input, on: bool) -> Vec<Order> {
        let shot = self.target.filter(|_| input.aim).map(|(_, s)| s);
        let (alliance_goal, yaw) = (self.field.goals.iter().find(|g| g.alliance == self.setup.alliance).map(|g| g.at), self.pose(0).2);
        let at = self.pose(0).0;
        let shared = input.intake != 0 && !input.shoot && self.setup.robot.intake.as_ref().is_some_and(|k| k.shared);
        self.mechanisms
            .iter()
            .map(|m| {
                let s = &m.spec;
                if !on {
                    return if m.spins() { Order { speed: Some(0.0), ..Default::default() } } else { Order::default() };
                }
                if let Some(p) = &self.program {
                    return Order { duty: Some(p.mechanisms.get(&s.id).copied().unwrap_or(0.0)), ..Default::default() };
                }
                if let Some(o) = input.orders.get(&s.id) {
                    return *o;
                }
                let speed = |v: f64| Order { speed: Some(v), ..Default::default() };
                let goto = |v: f64| Order { goto: Some(v), ..Default::default() };
                match s.role {
                    Role::Intake if input.intake != 0 => speed(s.speed * input.intake as f64),
                    Role::Deploy => goto(if input.intake != 0 { s.to } else { s.from }),
                    Role::Shooter if shared => speed(s.speed * input.intake as f64),
                    Role::Feeder if shared => speed(-s.speed * input.intake as f64),
                    Role::Feeder if input.shoot => speed(s.speed),
                    Role::Feeder if input.intake != 0 && self.held() < self.setup.robot.capacity => speed(0.3 * s.speed * input.intake as f64),
                    Role::Shooter if input.aim || input.shoot => {
                        let w = &self.setup.robot.shooter;
                        speed(match (shot, w) {
                            (Some(shot), Some(w)) => shot.speed / w.transfer / w.wheel_radius,
                            _ => s.speed,
                        })
                    }
                    Role::Hood => shot.map_or(Order::default(), |s| goto(s.angle)),
                    Role::Turret if input.aim => match (alliance_goal, &self.setup.robot.shooter) {
                        (Some(g), Some(w)) => goto(turned((g[1] - at.y).atan2(g[0] - at.x) - yaw - w.yaw)),
                        _ => Order::default(),
                    },
                    _ if m.spins() => speed(0.0),
                    _ => Order::default(),
                }
            })
            .collect()
    }

    /// Turn input that points the shot at the goal
    fn turn_to_goal(&mut self) -> Option<f64> {
        let (yaw, _) = self.barrel()?;
        let (at, _, own) = self.pose(0);
        let v = self.world.bodies[self.bots[0].body].linvel();
        let goal = self.field.goals.iter().find(|g| g.alliance == self.setup.alliance)?.at;
        let (dx, dy) = (goal[0] - at.x, goal[1] - at.y);
        // Speed of the turn that keeps the goal ahead while the robot drives past
        let [cx, cy] = self.train.corners[0];
        let past = (dy * v.x - dx * v.y) / (dx * dx + dy * dy).max(0.25) * cx.hypot(cy) / self.train.free();
        let spinning = self.world.bodies[self.bots[0].body].angvel().z;
        let Some((to, shot)) = self.target else {
            // Too far or too near for a shot, but it already turns there
            return Some(limit(2.2 * turned(dy.atan2(dx) - own - yaw) - 0.12 * spinning + past));
        };
        let error = turned(to - own - yaw);
        let near = (self.field.goals[0].across * 0.25 / self.aim.distance).atan();
        let spin = self.mechanism(Role::Shooter).map(|i| &self.mechanisms[i]);
        let s = self.setup.robot.shooter.as_ref()?;
        let wanted = shot.speed / s.transfer / s.wheel_radius;
        let hood = self.mechanism(Role::Hood).is_none_or(|i| (self.mechanisms[i].at - shot.angle).abs() < 0.015);
        self.aim.ready = error.abs() < near && hood && spin.is_some_and(|m| (m.speed - wanted).abs() < 0.02 * wanted);
        if let Some(t) = self.mechanism(Role::Turret) {
            let s = &self.mechanisms[t].spec;
            let goal = turned(to - self.pose(0).2 - self.setup.robot.shooter.as_ref()?.yaw);
            // The robot turns only when the turret cannot
            if goal >= s.from.min(s.to) - 0.01 && goal <= s.from.max(s.to) + 0.01 {
                return Some(0.0);
            }
        }
        Some(limit(2.2 * error - 0.12 * spinning + past))
    }

    fn driving(&mut self, input: &Input, on: bool) -> [Wish; 4] {
        if !on {
            // Disabled controllers brake
            return [Wish::Duty(0.0, 0.0); 4];
        }
        if let Some(p) = &self.program {
            return p.wheels.map(|[d, s]| Wish::Duty(d, s));
        }
        let (mut ahead, mut left, mut turn) = (limit(input.forward), limit(input.left), limit(input.turn));
        if input.field_relative && self.train.steer.is_some() {
            let yaw = self.pose(0).2 - if self.setup.alliance == Alliance::Red { PI } else { 0.0 };
            (ahead, left) = (ahead * yaw.cos() + left * yaw.sin(), left * yaw.cos() - ahead * yaw.sin());
        }
        if input.aim {
            turn = self.turn_to_goal().unwrap_or(turn);
        }
        self.train.wishes(ahead, left, turn)
    }

    /// Input that follows the points
    fn follow(&mut self) -> Input {
        let mut out = Input::default();
        let Some(p) = self.setup.auto.get(self.way).copied() else { return out };
        let (at, _, yaw) = self.pose(0);
        let v = self.world.bodies[self.bots[0].body].linvel();
        let (dx, dy) = (p.x - at.x, p.y - at.y);
        let left = dx.hypot(dy);
        let last = self.way + 1 == self.setup.auto.len();
        let stops = last || matches!(p.act, Act::Stop | Act::Shoot);
        out.intake = (p.act == Act::Intake) as i32;
        let there = if stops { left < 0.04 && v.length() < 0.1 } else { left < 0.25 };
        if p.act == Act::Shoot && (left < 0.12 || self.waited > 0.0) {
            // Shoots everything, or gives up after some seconds
            self.waited += DT;
            (out.aim, out.shoot) = (true, true);
            if self.held() == 0 || self.waited > 8.0 {
                (self.way, self.waited) = (self.way + 1, 0.0);
            }
            return out;
        }
        if there {
            self.way += 1;
            return out;
        }
        let top = self.train.free();
        // Half of the grip, so it can still steer
        let slow = (2.0 * 0.5 * self.setup.robot.friction.min(1.0) * G * left).sqrt();
        let speed = if stops { (slow * 0.7).min(top * 0.85).min(4.0 * left) } else { top * 0.75 } / top;
        let (ux, uy) = (dx / left.max(1e-6), dy / left.max(1e-6));
        if self.train.steer.is_some() {
            out.forward = speed * (ux * yaw.cos() + uy * yaw.sin());
            out.left = speed * (uy * yaw.cos() - ux * yaw.sin());
            if let Some(to) = p.yaw {
                out.turn = limit(1.2 * turned(to.to_radians() - yaw)).clamp(-0.6, 0.6);
            }
        } else {
            // A tank drive turns to the point first, and goes backwards when that is nearer
            let mut error = turned(uy.atan2(ux) - yaw);
            let way = if error.abs() > PI / 2.0 { -1.0 } else { 1.0 };
            error = if way < 0.0 { turned(error + PI) } else { error };
            out.turn = limit(1.5 * error).clamp(-0.4, 0.4);
            out.forward = way * speed * error.cos().max(0.0).powi(4);
        }
        out
    }

    fn opponent(&self) -> [Wish; 4] {
        if self.setup.opponent != Opponent::Push || self.bots.len() < 2 || !self.enabled() || self.autonomous() {
            return [Wish::Speed(0.0, 0.0); 4];
        }
        let ((own, _, _), (at, _, yaw)) = (self.pose(0), self.pose(1));
        let (dx, dy) = (own.x - at.x, own.y - at.y);
        let far = dx.hypot(dy);
        let error = turned(dy.atan2(dx) - yaw);
        let speed = (0.35 + far * 0.1).min(0.7) * error.cos().max(0.0);
        self.train.wishes(speed, 0.0, limit(1.2 * error).clamp(-0.5, 0.5))
    }

    // ---- pieces --------------------------------------------------------------------------------------------------------

    /// The roller turns fast enough, and the intake is out
    fn intake_runs(&self) -> f64 {
        if self.setup.robot.intake.as_ref().is_some_and(|k| k.shared) {
            let share = |role| self.mechanism(role).map_or(0.0, |i| self.mechanisms[i].speed / self.mechanisms[i].spec.speed.max(1.0));
            let (rollers, feeder) = (share(Role::Shooter), share(Role::Feeder));
            // Forward it takes a piece only while the feeder keeps it away from the launcher
            return if rollers < -0.3 || (rollers > 0.3 && feeder < -0.3) { rollers } else { 0.0 };
        }
        let Some(m) = self.mechanism(Role::Intake).map(|i| &self.mechanisms[i]) else { return 0.0 };
        let share = m.speed / m.spec.speed.max(1.0);
        let out = self.mechanism(Role::Deploy).is_none_or(|i| {
            let d = &self.mechanisms[i];
            (d.at - d.spec.from) / (d.spec.to - d.spec.from) > 0.8
        });
        if out && share.abs() > 0.3 { share } else { 0.0 }
    }

    fn pieces(&mut self, input: &Input, on: bool) {
        let Some(p) = self.field.piece.clone() else { return };
        let r = self.setup.robot.clone();
        let (at, rotation, _) = self.pose(0);
        let back = rotation.inverse();
        let running = if on { self.intake_runs() } else { 0.0 };
        let [l, w] = self.field.size;
        for i in 0..self.pieces.len() {
            let (body, shape, place, free) = self.pieces[i];
            match place {
                Place::Goal(g, time) if self.t >= time => {
                    let g = self.field.goals[g].clone();
                    // Which exit a piece takes is not known before; the number of the step decides
                    let n = (self.ticks.wrapping_mul(2_654_435_761) >> 7) % g.exits as u64;
                    let part = (n as f64 + 0.5) / g.exits as f64 - 0.5;
                    let way = g.out + part * 0.8;
                    let y = part * g.spread;
                    let from = Vector::new(g.exit[0] - y * g.out.sin(), g.exit[1] + y * g.out.cos(), g.exit[2]);
                    let taken = self.pieces.iter().any(|q| q.2 == Place::Field && (self.world.bodies[q.0].translation() - from).length() < 2.0 * p.radius);
                    if !taken {
                        self.free(i, from, Vector::new(way.cos(), way.sin(), 0.0) * g.exit_speed, 0.0);
                    }
                    continue;
                }
                Place::Field => {}
                _ => continue,
            }
            let b = &self.world.bodies[body];
            if b.is_sleeping() {
                // A sleeping piece can only be taken
                let d = b.translation() - at;
                if running <= 0.0 || d.x.abs() > 1.2 || d.y.abs() > 1.2 {
                    continue;
                }
            }
            let (c, v) = (b.translation(), b.linvel());
            if free > 0.0 && self.t >= free {
                self.pieces[i].3 = 0.0;
                self.world.colliders[shape].set_collision_groups(groups(PIECE, ROBOT | PIECE | FIELD));
            }
            // Taken from the floor
            if let Some(k) = r.intake.as_ref().filter(|_| running > 0.0 && self.t >= self.next_take && self.held() < r.capacity && c.z < 0.35) {
                let d = back * (c - at);
                let (out, across, half) = match k.side {
                    Side::Front => (d.x, d.y, r.frame[0] / 2.0),
                    Side::Back => (-d.x, d.y, r.frame[0] / 2.0),
                    Side::Left => (d.y, d.x, r.frame[1] / 2.0),
                    Side::Right => (-d.y, d.x, r.frame[1] / 2.0),
                };
                let edge = half + r.bumper;
                if out > half && out < edge + k.reach + p.radius && across.abs() < k.width / 2.0 && d.z > -0.1 {
                    self.put(i, Place::Robot);
                    self.next_take = self.t + 1.0 / k.rate;
                    self.counts.taken += 1;
                    self.event("take", self.held() as f64);
                    continue;
                }
            }
            // Through an opening from above
            let before = c.z - v.z * DT;
            if let Some(g) = self.field.goals.iter().position(|g| v.z < 0.0 && c.z < g.rim && before >= g.rim - 0.02 && inside(g, c)) {
                self.watch(i, c, v, [[0.0; 3]; 2]);
                self.ends(i, self.field.goals[g].alliance == self.setup.alliance);
                let (goal, on) = (self.field.goals[g].clone(), self.active(self.field.goals[g].alliance));
                self.put(i, Place::Goal(g, self.t + goal.delay_s));
                let points = goal.points[if on { 0 } else { 1 }];
                self.score[goal.alliance.index()] += points;
                if points > 0 {
                    self.counts.scored += 1;
                } else {
                    self.counts.wasted += 1;
                }
                self.event("score", points as f64);
                continue;
            }
            // Back to the person at the wall, or over the wall
            let gone = c.x < -0.3 || c.y < -0.3 || c.x > l + 0.3 || c.y > w + 0.3 || c.z < -1.0;
            let taker = self.field.feeders.iter().position(|f| {
                let (width, [low, high]) = f.takes.unwrap_or((0.0, [0.0; 2]));
                let near = if f.yaw == 0.0 { c.x < p.radius * 1.15 && v.x < -0.1 } else { c.x > l - p.radius * 1.15 && v.x > 0.1 };
                near && (c.y - f.at[1]).abs() < width / 2.0 - p.radius && c.z > low * 0.5 && c.z < high
            });
            let to = taker.or(if gone { self.field.feeders.iter().position(|f| (f.at[0] > l / 2.0) == (c.x > l / 2.0)) } else { None });
            if to.is_some() || gone {
                self.ends(i, false);
            }
            match to {
                Some(f) => self.put(i, Place::Feeder(f)),
                None if gone => {
                    let at = Vector::new(c.x.clamp(0.3, l - 0.3), c.y.clamp(0.3, w - 0.3), p.radius);
                    self.free(i, at, Vector::new(0.0, 0.0, 0.0), 0.0);
                }
                None => {
                    let spin = self.world.bodies[body].angvel();
                    let [drag, lift] = self.air.forces([v.x, v.y, v.z], [spin.x, spin.y, spin.z]);
                    let flies = c.z > p.radius * 1.2;
                    let b = &mut self.world.bodies[body];
                    b.reset_forces(false);
                    b.set_angular_damping(if flies { 0.0 } else { ROLLING });
                    if flies {
                        b.add_force((Vector::from(drag) + Vector::from(lift)) * p.mass_kg, false);
                    }
                    if !self.shots.is_empty() {
                        self.watch(i, c, v, [drag, lift]);
                    }
                }
            }
        }

        // Given back at the intake
        if running < 0.0 && self.t >= self.next_take && let (Some(k), false) = (&r.intake, self.held() == 0) {
            let i = self.hopper.as_mut().and_then(Hopper::back).unwrap_or_default();
            let (out, half) = match k.side {
                Side::Front => (0.0, r.frame[0] / 2.0),
                Side::Back => (PI, r.frame[0] / 2.0),
                Side::Left => (PI / 2.0, r.frame[1] / 2.0),
                Side::Right => (-PI / 2.0, r.frame[1] / 2.0),
            };
            let far = half + r.bumper + p.radius * 1.2;
            let from = at + rotation * Vector::new(far * f64::cos(out), far * f64::sin(out), p.radius * 1.3);
            let v = self.world.bodies[self.bots[0].body].velocity_at_point(from) + rotation * Vector::new(f64::cos(out), f64::sin(out), 0.0) * 1.5;
            self.free(i, from, v, 0.0);
            self.next_take = self.t + 1.0 / k.rate;
        }

        // A shot
        if let (Some(s), Some(m)) = (&r.shooter, self.mechanism(Role::Shooter)) {
            let wheel = self.mechanisms[m].speed;
            let feeder = self.mechanism(Role::Feeder).map(|i| self.mechanisms[i].speed / self.mechanisms[i].spec.speed.max(1.0));
            let ready = match &self.program {
                // A program decides itself; without a feeder a fast flywheel shoots
                Some(_) => feeder.map_or(wheel > 0.9 * self.mechanisms[m].spec.speed, |f| f > 0.3),
                None => input.shoot && feeder.is_none_or(|f| f > 0.3) && if input.aim { self.aim.ready } else { wheel > 0.93 * self.mechanisms[m].spec.speed },
            };
            if on && ready && self.t >= self.next_shot && self.held() > 0 && let Some((_, angle)) = self.barrel() {
                let speed = wheel * s.wheel_radius * s.transfer;
                let Some(((from, v, turns), i)) = self.leaves(speed).zip(self.hopper.as_mut().and_then(Hopper::shoot)) else { return };
                self.free(i, from, v, self.t + 0.4);
                self.world.bodies[self.pieces[i].0].set_angvel(turns, true);
                self.ends(i, false);
                self.next_shot = self.t + 1.0 / s.rate;
                self.counts.shots += 1;
                let distance = self.field.goals.iter().find(|g| g.alliance == self.setup.alliance).map_or(0.0, |g| (g.at[0] - from.x).hypot(g.at[1] - from.y));
                self.shots.push(Flight {
                    id: self.counts.shots, piece: i, t: self.t, from: [from.x, from.y], speed, angle: angle.to_degrees(), rpm: rpm(wheel), spin: turns.length() / TAU, distance, time: 0.0,
                    peak: from.z, miss: None, hit: None, now: [[v.x, v.y, v.z], [0.0; 3], [0.0; 3]], way: vec![[from.x, from.y, from.z, v.length()]],
                });
                if self.shots.len() > 200 {
                    self.shots.remove(0);
                }
                // Energy of the piece comes from the flywheel, also the one of its spin
                let spin = 1.0 + 0.4 * (self.air.spin * p.radius).powi(2);
                let m = &mut self.mechanisms[m];
                m.speed = (m.speed * m.speed - spin * p.mass_kg * speed * speed / m.spec.inertia).max(0.0).sqrt();
                let outside = self.field.zone.is_some_and(|z| if self.setup.alliance == Alliance::Blue { at.x - self.half() > z } else { at.x + self.half() < l - z });
                if outside && input.aim {
                    self.outside_zone = self.t;
                }
                self.event("shot", speed);
            }
        }

        // From the person at the wall
        if input.feed && on && self.t >= self.next_feed && let Some(f) = self.field.feeders.iter().position(|f| f.alliance == self.setup.alliance) {
            let g = self.field.feeders[f].clone();
            let lanes = ((g.width / (2.0 * p.radius)).floor() as usize).max(1);
            for lane in 0..lanes {
                let Some(i) = self.chutes[f].pop_front() else { break };
                let y = (lane as f64 - (lanes - 1) as f64 / 2.0) * 2.05 * p.radius;
                let from = Vector::new(g.at[0] + p.radius * 1.1 * g.yaw.cos(), g.at[1] + y, g.at[2]);
                self.free(i, from, Vector::new(g.yaw.cos() * g.slope.cos(), 0.0, -g.slope.sin()) * g.speed, 0.0);
            }
            self.next_feed = self.t + 0.25;
        }
    }

    fn half(&self) -> f64 {
        self.setup.robot.frame[0] / 2.0 + self.setup.robot.bumper
    }

    // ---- time ----------------------------------------------------------------------------------------------------------

    /// Continues for `seconds`
    pub fn step(&mut self, input: &Input, seconds: f64) {
        self.left_over += if seconds.is_finite() { seconds.clamp(0.0, 0.25) } else { 0.0 };
        while self.left_over >= DT {
            self.left_over -= DT;
            self.tick(input);
        }
    }

    fn tick(&mut self, input: &Input) {
        self.after_auto();
        let on = self.enabled() && !self.brownout;
        let follows = self.program.is_none() && !self.setup.auto.is_empty() && self.way < self.setup.auto.len() && (self.autonomous() || self.setup.drive_path);
        let own;
        let input = if follows && on {
            own = self.follow();
            &own
        } else if self.autonomous() && self.program.is_none() {
            // Nobody drives in the autonomous period
            own = Input::default();
            &own
        } else {
            input
        };
        if input.aim || self.ticks.is_multiple_of(5) {
            self.target = self.look_for_goal();
        }
        // Each group sees the voltage that the others leave; the numbers of the last step are near enough
        let drivers = self.supply;
        let others: f64 = self.mechanisms.iter().map(|m| m.push.supply).sum();
        let bus = |rest: f64| Battery { voltage: (BATTERY.voltage - BATTERY.resistance * rest).max(4.0), resistance: BATTERY.resistance };
        let wishes = [self.driving(input, on), self.opponent()];
        let orders = self.orders(input, on);
        self.move_robots(&wishes, &bus(others));
        let load = self.climb();
        for (m, o) in self.mechanisms.iter_mut().zip(&orders) {
            let rest = drivers + others - m.push.supply;
            m.step(o, if m.spec.role == Role::Climber { load } else { 0.0 }, &bus(rest), DT);
        }
        self.follow_lift();
        self.pieces(input, on);
        self.world.step();
        self.t += DT;
        self.ticks += 1;

        let supply = self.supply + self.mechanisms.iter().map(|m| m.push.supply).sum::<f64>();
        self.battery = BATTERY.voltage - BATTERY.resistance * supply;
        self.lowest = self.lowest.min(self.battery);
        self.energy += self.battery * supply * DT;
        let low = self.battery < BROWNOUT[0];
        if low && !self.brownout {
            self.event("brownout", self.battery);
        }
        self.brownout = low || (self.brownout && self.battery < BROWNOUT[1]);

        let v = self.world.bodies[self.bots[0].body].linvel();
        let change = (v - self.bots[0].before) / DT / G;
        self.pushed += (change - self.pushed) * 0.3;
        if self.ticks.is_multiple_of(2) && self.held() > 0 {
            let b = &self.world.bodies[self.bots[0].body];
            let felt = b.rotation().inverse() * ((Vector::new(0.0, 0.0, -1.0) - self.pushed.clamp_length_max(3.0)) * G);
            let (spin, feeds) = (b.angvel().z.clamp(-12.0, 12.0), self.mechanism(Role::Feeder).map_or(input.shoot, |i| self.mechanisms[i].speed.abs() > 0.2 * self.mechanisms[i].spec.speed.max(1.0)));
            if let Some(h) = &mut self.hopper {
                h.step(felt, spin, feeds && input.intake >= 0);
            }
        }
        self.bots[0].before = v;
        let flat = change.x.hypot(change.y);
        self.acceleration += (flat - self.acceleration) * 0.1;
        // Contact with a wall is a shock and not a driving acceleration
        if flat < 5.0 && self.ticks > 1 {
            self.peak_g = self.peak_g.max(flat);
        }
        let wants = input.forward.abs().max(input.left.abs()) > 0.5;
        self.stuck = if wants && v.length() < 0.08 { self.stuck + DT } else { 0.0 };
        if self.over() && self.climbed == 0 && self.first.is_some() {
            self.climb_points(false);
            self.climbed = self.climbed.max(1);
        }
        if self.ticks.is_multiple_of(5) {
            self.sample();
        }
    }

    /// The robot gets higher with its lifts
    fn follow_lift(&mut self) {
        let up: f64 = self.mechanisms.iter().filter(|m| m.spec.arm == 0.0 && !m.spins() && m.spec.role != Role::Deploy).map(|m| m.at).fold(0.0, f64::max);
        let r = &self.setup.robot;
        let clear = r.clearance.clamp(0.005, r.height * 0.5);
        let half = (r.height - clear + if self.hanging.is_some() { 0.0 } else { up }) / 2.0;
        let c = &mut self.world.colliders[self.bots[0].top];
        if c.shape().as_cuboid().is_some_and(|b| (b.half_extents.z - half).abs() > 0.002) {
            c.set_shape(SharedShape::cuboid(r.frame[0] / 2.0, r.frame[1] / 2.0, half));
            c.set_translation_wrt_parent(Vector::new(0.0, 0.0, clear + half));
        }
    }

    fn sample(&mut self) {
        let now = self.state();
        let pieces = self.places();
        self.record.add(now, &pieces);
    }

    /// Middle of each piece; the others are behind the walls or goals
    pub fn places(&self) -> Vec<[f32; 3]> {
        let radius = self.field.piece.as_ref().map_or(0.05, |p| p.radius);
        let (at, rotation, _) = self.pose(0);
        let fit = |v: f64| ((v / (2.05 * radius)).floor() as usize).max(1);
        let inside: HashMap<usize, Vector> = self.hopper.iter().flat_map(|h| h.places(self.t)).collect();
        let mut slot = vec![0; self.pieces.len()];
        for c in &self.chutes {
            c.iter().enumerate().for_each(|(n, i)| slot[*i] = n);
        }
        self.pieces
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let n = slot[i];
                let v = match p.2 {
                    Place::Field => self.world.bodies[p.0].translation(),
                    Place::Robot => at + rotation * inside.get(&i).copied().unwrap_or_default(),
                    Place::Feeder(f) => {
                        let f = &self.field.feeders[f];
                        let lanes = fit(f.width);
                        let (row, lane) = ((n / lanes) as f64, (n % lanes) as f64);
                        let back = (row + 0.8) * 2.0 * radius;
                        Vector::new(f.at[0] - back * f.yaw.cos(), f.at[1] + (lane - (lanes - 1) as f64 / 2.0) * 2.05 * radius, f.at[2] + back * f.slope.sin())
                    }
                    Place::Goal(..) => Vector::new(0.0, 0.0, -1.0),
                };
                [v.x as f32, v.y as f32, v.z as f32]
            })
            .collect()
    }

    fn warnings(&self) -> Vec<&'static str> {
        let bot = &self.bots[0];
        let up = (*self.world.bodies[bot.body].rotation() * Vector::new(0.0, 0.0, 1.0)).z;
        let mut out = vec![];
        let mut say = |on: bool, text| if on { out.push(text) };
        say(up < 0.5, "tipped");
        let light = bot.wheels.iter().filter(|w| w.load < 0.05 * self.setup.robot.mass_kg * G / 4.0).count();
        say((0.5..0.95).contains(&up) && self.hanging.is_none() && light >= 2, "tipping");
        say(self.brownout, "brownout");
        say(!self.brownout && self.battery < 8.0, "low_battery");
        say(bot.wheels.iter().filter(|w| w.slips).count() >= 2, "slipping");
        say(self.stuck > 0.6, "stuck");
        say(self.t - self.outside_zone < 2.0, "outside_zone");
        out
    }

    /// Everything that the window shows, without the pieces
    pub fn state(&self) -> Value {
        let round = |v: f64, by: f64| (v * by).round() / by;
        let robots: Vec<Value> = self
            .bots
            .iter()
            .map(|b| {
                let body = &self.world.bodies[b.body];
                let (p, q) = (body.translation(), body.rotation());
                json!({ "at": ([p.x, p.y, p.z].map(|v| round(v, 1e5))), "rotation": ([q.x, q.y, q.z, q.w].map(|v| round(v, 1e6))),
                    "wheels": b.wheels.map(|w| [w.angle, w.way / self.train.radius].map(|v| round(v, 1e3))) })
            })
            .collect();
        let bot = &self.bots[0];
        let body = &self.world.bodies[bot.body];
        let v = body.linvel();
        let up = (*body.rotation() * Vector::new(0.0, 0.0, 1.0)).z.clamp(-1.0, 1.0);
        let supply = self.supply + self.mechanisms.iter().map(|m| m.push.supply).sum::<f64>();
        let phase = self.phase().map(|(i, left)| json!({ "name": self.field.phases[i].name, "left": round(left, 1e2) }));
        json!({
            "t": round(self.t, 1e4), "rest": round(self.left_over, 1e5), "robots": robots, "speed": round(v.x.hypot(v.y), 1e4), "velocity": ([v.x, v.y].map(|v| round(v, 1e4))), "spin": round(body.angvel().z, 1e4),
            "wheels": bot.wheels.map(|w| json!({ "speed": round(w.speed, 1e4), "load": round(w.load, 10.0), "slips": w.slips, "amps": round(w.stator, 100.0) })),
            "battery_v": round(self.battery, 1e3), "supply_a": round(supply, 100.0), "drive_a": round(self.supply, 100.0), "lowest_v": round(self.lowest, 1e3), "energy_wh": round(self.energy / 3600.0, 1e3),
            "tilt": round(up.acos().to_degrees(), 100.0), "g": round(self.acceleration, 1e3), "peak_g": round(self.peak_g, 1e3),
            "mechanisms": self.mechanisms.iter().map(|m| json!({ "id": m.spec.id, "name": m.spec.name, "at": round(m.at, 1e5), "shown": round(m.shown(), 100.0), "speed": round(m.speed, 1e3), "amps": round(m.push.stator, 100.0), "supply": round(m.push.supply, 100.0) })).collect::<Vec<_>>(),
            "held": self.held(), "chute": self.field.feeders.iter().zip(&self.chutes).map(|(_, c)| c.len()).collect::<Vec<_>>(),
            "score": self.score, "counts": self.counts, "aim": self.aim, "level": self.level(), "hanging": self.hanging.is_some(),
            "phase": phase, "clock": round(self.clock(), 1e2), "enabled": self.enabled(), "auto": self.autonomous(), "over": self.over(),
            "active": [self.active(Alliance::Blue), self.active(Alliance::Red)], "first": self.first, "way": self.way, "warnings": self.warnings(),
        })
    }

    /// Events since the last call
    pub fn events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }

    /// Values for the sensors of a robot program: turned radians and speed of the drive and steer motors of each wheel, and
    /// yaw, pitch and roll of the robot
    pub fn wheels(&self) -> [Wheel; 4] {
        self.bots[0].wheels
    }

    pub fn mechanisms(&self) -> &[Mechanism] {
        &self.mechanisms
    }

    /// Roll, pitch and yaw in radians, and rad/s about the axes of the robot
    pub fn gyro(&self) -> ([f64; 3], [f64; 3]) {
        let b = &self.world.bodies[self.bots[0].body];
        let q = *b.rotation();
        let (x, y, z) = (q * Vector::new(1.0, 0.0, 0.0), q * Vector::new(0.0, 1.0, 0.0), q * Vector::new(0.0, 0.0, 1.0));
        let rate = q.inverse() * b.angvel();
        ([y.z.atan2(z.z), -x.z.clamp(-1.0, 1.0).asin(), x.y.atan2(x.x)], [rate.x, rate.y, rate.z])
    }

    pub fn battery(&self) -> f64 {
        self.battery
    }
}

fn inside(g: &field::Goal, c: Vector) -> bool {
    (0..6).all(|i| {
        let a = PI / 6.0 + i as f64 * PI / 3.0;
        (c.x - g.at[0]) * a.cos() + (c.y - g.at[1]) * a.sin() < g.across / 2.0
    })
}

/// Acceleration that lifts the wheels on one side, in g: half of the wheel distance divided by the height of the centre of
/// mass. Along X and along Y.
pub fn tip_limit(r: &Robot) -> [f64; 2] {
    let [x, y, z] = r.center;
    [(r.wheel_base / 2.0 - x.abs()) / z, (r.track_width / 2.0 - y.abs()) / z].map(|v| v.max(0.0))
}

/// Turns each second at the output
pub fn rpm(speed: f64) -> f64 {
    speed * 60.0 / TAU
}

#[cfg(test)]
mod tests;
