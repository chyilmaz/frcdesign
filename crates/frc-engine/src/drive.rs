//! Driving simulation: the robot as one rigid body on a carpet, with four driven wheels, walls and loose blocks. The
//! rigid body solver is Rapier. Units are metres, kilograms and seconds; X is forward, Z is up.
//!
//! Mass, centre of mass and inertia come from the drawing. Each wheel is a stiff spring under the frame. Its load comes
//! from the spring, so weight moves between the wheels and the robot can tip. The floor can take at most friction × load
//! from a wheel, in all directions together. The motors give the force of the DC motor model with the current limit and
//! the battery.
//!
//! Not in the model: time to turn a swerve module, bending of the frame, wear, and mechanisms that move while driving.

use crate::mechanism::{BATTERY, Motor, drive};
use rapier3d_f64::prelude::*;
use serde::{Deserialize, Serialize};

const STEP: f64 = 0.002;
/// The wheels go this far into the carpet under the weight of the robot
const SINK: f64 = 0.002;
const G: f64 = 9.80665;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Setup {
    pub mass_kg: f64,
    /// From the middle of the frame on the floor
    pub center: [f64; 3],
    pub inertia: [f64; 3],
    /// Length along X, width along Y
    pub frame: [f64; 2],
    pub height: f64,
    /// Distance between the axles and between the wheel tracks
    pub wheel_base: f64,
    pub track_width: f64,
    pub wheel_radius: f64,
    pub friction: f64,
    /// All wheels can point in any direction. Without it the wheels point forward and the robot turns by scrubbing.
    pub swerve: bool,
    pub motors: u32,
    pub ratio: f64,
    pub efficiency: f64,
    pub current_limit_a: f64,
    /// Length and width of the field
    pub field: [f64; 2],
    /// Loose blocks: centre on the floor, edge length, mass
    #[serde(default)]
    pub blocks: Vec<([f64; 2], f64, f64)>,
}

/// From -1 to 1
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct Input {
    pub forward: f64,
    pub left: f64,
    /// Counter-clockwise
    pub turn: f64,
    /// Directions of the field and not of the robot
    #[serde(default)]
    pub field_relative: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct Pose3 {
    pub at: [f64; 3],
    /// x, y, z, w
    pub rotation: [f64; 4],
}

#[derive(Clone, Debug, Serialize)]
pub struct State {
    pub t: f64,
    pub robot: Pose3,
    pub blocks: Vec<Pose3>,
    pub speed: f64,
    /// Load of each wheel in N: front left, front right, back left, back right
    pub loads: [f64; 4],
    pub slipping: [bool; 4],
    pub supply_a: f64,
    pub battery_v: f64,
    /// The robot lies on its side
    pub tipped: bool,
    /// Largest acceleration since the start, in g
    pub peak_g: f64,
}

pub struct Drive {
    setup: Setup,
    motor: Motor,
    world: PhysicsWorld,
    robot: RigidBodyHandle,
    blocks: Vec<RigidBodyHandle>,
    t: f64,
    left_over: f64,
    loads: [f64; 4],
    slipping: [bool; 4],
    supply_a: f64,
    battery_v: f64,
    peak_g: f64,
}

fn usable(v: &[f64]) -> bool {
    v.iter().all(|v| v.is_finite() && *v > 0.0)
}

impl Drive {
    pub fn new(setup: Setup, motor: Motor) -> Result<Drive, String> {
        let s = &setup;
        let numbers = [s.mass_kg, s.height, s.wheel_base, s.track_width, s.wheel_radius, s.friction, s.ratio, s.efficiency, s.current_limit_a];
        if !usable(&numbers) || !usable(&s.inertia) || !usable(&s.frame) || !usable(&s.field) || s.motors == 0 || s.center.iter().any(|v| !v.is_finite()) {
            return Err("the simulation needs a robot with a mass, a size and a drivetrain".into());
        }
        let mut world = PhysicsWorld::new();
        world.gravity = Vector::new(0.0, 0.0, -G);
        world.integration_parameters.dt = STEP;
        let [fx, fy] = s.field;
        world.insert_collider(ColliderBuilder::cuboid(fx, fy, 0.5).translation(Vector::new(0.0, 0.0, -0.5)).friction(0.6), None);
        for (x, y, hx, hy) in [(fx / 2.0 + 0.1, 0.0, 0.1, fy), (-fx / 2.0 - 0.1, 0.0, 0.1, fy), (0.0, fy / 2.0 + 0.1, fx, 0.1), (0.0, -fy / 2.0 - 0.1, fx, 0.1)] {
            world.insert_collider(ColliderBuilder::cuboid(hx, hy, 0.5).translation(Vector::new(x, y, 0.5)).friction(0.3), None);
        }
        let properties = MassProperties::new(Vector::from(s.center), s.mass_kg, Vector::from(s.inertia));
        let body = RigidBodyBuilder::dynamic().translation(Vector::new(0.0, 0.0, 0.002)).additional_mass_properties(properties).can_sleep(false).ccd_enabled(true);
        // The frame does not touch the floor while the robot stands on its wheels
        let gap = (s.wheel_radius * 0.5).min(s.height * 0.4);
        let half = (s.height - gap) / 2.0;
        let shape = ColliderBuilder::cuboid(s.frame[0] / 2.0, s.frame[1] / 2.0, half).translation(Vector::new(0.0, 0.0, gap + half)).density(0.0).friction(0.3);
        let (robot, _) = world.insert(body, shape);
        let mut blocks = vec![];
        for ([x, y], size, mass) in &s.blocks {
            if !usable(&[*size, *mass]) {
                return Err("a block needs a size and a mass".into());
            }
            let h = size / 2.0;
            let body = RigidBodyBuilder::dynamic().translation(Vector::new(*x, *y, h));
            blocks.push(world.insert(body, ColliderBuilder::cuboid(h, h, h).mass(*mass).friction(0.5)).0);
        }
        let mut out = Drive {
            setup, motor, world, robot, blocks, t: 0.0, left_over: 0.0, loads: [0.0; 4], slipping: [false; 4], supply_a: 0.0,
            battery_v: BATTERY.voltage, peak_g: 0.0,
        };
        // Settles on its wheels
        for _ in 0..250 {
            out.substep(&Input::default());
        }
        (out.t, out.peak_g) = (0.0, 0.0);
        Ok(out)
    }

    /// Continues for `seconds` and returns the new state
    pub fn step(&mut self, input: &Input, seconds: f64) -> State {
        self.left_over += seconds.clamp(0.0, 0.25);
        while self.left_over >= STEP {
            self.left_over -= STEP;
            self.substep(input);
        }
        self.state()
    }

    fn free_speed(&self) -> f64 {
        self.motor.free_speed / self.setup.ratio * self.setup.wheel_radius
    }

    fn substep(&mut self, input: &Input) {
        let s = &self.setup;
        let limit = |v: f64| if v.is_finite() { v.clamp(-1.0, 1.0) } else { 0.0 };
        let (mut ahead, mut left, turn) = (limit(input.forward), limit(input.left), limit(input.turn));
        let body = &self.world.bodies[self.robot];
        let (rotation, position) = (*body.rotation(), body.translation());
        let to_world = |v: [f64; 3]| rotation * Vector::from(v);
        let (x, y, up) = (to_world([1.0, 0.0, 0.0]), to_world([0.0, 1.0, 0.0]), to_world([0.0, 0.0, 1.0]));
        if input.field_relative && s.swerve {
            let yaw = x.y.atan2(x.x);
            (ahead, left) = (ahead * yaw.cos() + left * yaw.sin(), left * yaw.cos() - ahead * yaw.sin());
        }
        if !s.swerve {
            left = 0.0;
        }
        let top = self.free_speed();
        let (bx, by) = (s.wheel_base / 2.0, s.track_width / 2.0);
        // Full turn input gives the free speed at the wheels
        let spin = turn * top / bx.hypot(by);
        let corners = [[bx, by], [bx, -by], [-bx, by], [-bx, -by]];
        let mut wanted = corners.map(|[cx, cy]| {
            if s.swerve { [ahead * top - spin * cy, left * top + spin * cx] } else { [ahead * top - turn * top * cy.signum(), 0.0] }
        });
        let fastest = wanted.iter().map(|v| v[0].hypot(v[1])).fold(top, f64::max);
        wanted.iter_mut().flatten().for_each(|v| *v *= top / fastest);

        let each = s.mass_kg / 4.0;
        let spring = each * G / SINK;
        let damping = 2.0 * 0.7 * (spring * each).sqrt();
        let count = s.motors as f64;
        let (mut forces, mut supply) = (vec![], 0.0);
        for (i, [cx, cy]) in corners.into_iter().enumerate() {
            let hub = position + to_world([cx, cy, s.wheel_radius]);
            let depth = s.wheel_radius - hub.z / up.z.max(0.1);
            let on_floor = up.z > 0.3 && depth > 0.0 && hub.x.abs() < s.field[0] && hub.y.abs() < s.field[1];
            if !on_floor {
                (self.loads[i], self.slipping[i]) = (0.0, false);
                continue;
            }
            let foot = Vector::new(hub.x, hub.y, 0.0);
            let v = body.velocity_at_point(foot);
            let load = (spring * depth - damping * v.z).max(0.0);
            // Directions of the robot on the floor
            let forward = Vector::new(x.x, x.y, 0.0).normalize();
            let side = Vector::new(y.x, y.y, 0.0).normalize();
            let (vx, vy) = (v.dot(forward), v.dot(side));
            let [wx, wy] = wanted[i];
            let speed = wx.hypot(wy);
            // A module without a wish keeps the direction of its movement and brakes
            let (dx, dy) = if !s.swerve { (1.0, 0.0) } else if speed > 1e-6 { (wx / speed, wy / speed) } else if vx.hypot(vy) > 0.05 { (vx / vx.hypot(vy), vy / vx.hypot(vy)) } else { (1.0, 0.0) };
            let (along, across) = (vx * dx + vy * dy, vy * dx - vx * dy);
            let target = wx * dx + wy * dy;
            // Force that reaches the wanted speed within a few steps, limited by the motors
            let need = each * (target - along) / 0.02;
            let motor_speed = along / s.wheel_radius * s.ratio;
            let full = drive(&self.motor, count, if need < 0.0 { -1.0 } else { 1.0 }, motor_speed, s.current_limit_a, &BATTERY);
            let gain = count / 4.0 * s.ratio * s.efficiency / s.wheel_radius;
            let most = (gain * self.motor.torque(full.stator, motor_speed)).abs();
            let pull = need.clamp(-most, most);
            let hold = -each * across / 0.02;
            let grip = s.friction * load;
            let size = pull.hypot(hold);
            let part = if size > grip { grip / size } else { 1.0 };
            self.slipping[i] = size > grip * 1.0001 && load > 0.0 && size > 1.0;
            self.loads[i] = load;
            // Braking gives current back to the battery only in part; it is not counted
            if most > 0.0 && pull * along >= 0.0 {
                supply += full.supply.max(0.0) * count / 4.0 * (pull * part / most).abs();
            }
            let (px, py) = (pull * part, hold * part);
            forces.push((forward * (px * dx - py * dy) + side * (px * dy + py * dx) + Vector::new(0.0, 0.0, load), foot));
        }
        let battery = BATTERY.voltage - BATTERY.resistance * supply;
        (self.supply_a, self.battery_v) = (supply, battery);
        let before = body.linvel();
        let body = &mut self.world.bodies[self.robot];
        body.reset_forces(true);
        body.reset_torques(true);
        for (force, at) in forces {
            body.add_force_at_point(force, at, true);
        }
        self.world.step();
        self.t += STEP;
        let change = (self.world.bodies[self.robot].linvel() - before) / STEP / G;
        // Contact with a wall is a shock and not a driving acceleration
        let flat = change.x.hypot(change.y);
        if flat < 5.0 {
            self.peak_g = self.peak_g.max(flat);
        }
    }

    pub fn state(&self) -> State {
        let pose = |h: RigidBodyHandle| {
            let b = &self.world.bodies[h];
            let (p, r) = (b.translation(), b.rotation());
            Pose3 { at: [p.x, p.y, p.z], rotation: [r.x, r.y, r.z, r.w] }
        };
        let body = &self.world.bodies[self.robot];
        let up = *body.rotation() * Vector::new(0.0, 0.0, 1.0);
        State {
            t: self.t,
            robot: pose(self.robot),
            blocks: self.blocks.iter().map(|b| pose(*b)).collect(),
            speed: body.linvel().x.hypot(body.linvel().y),
            loads: self.loads,
            slipping: self.slipping,
            supply_a: self.supply_a,
            battery_v: self.battery_v,
            tipped: up.z < 0.5,
            peak_g: self.peak_g,
        }
    }
}

/// Acceleration that lifts the wheels on one side, in g: half of the wheel distance divided by the height of the centre of
/// mass. Along X and along Y.
pub fn tip_limit(setup: &Setup) -> [f64; 2] {
    let [x, y, z] = setup.center;
    [(setup.wheel_base / 2.0 - x.abs()) / z, (setup.track_width / 2.0 - y.abs()) / z].map(|v| v.max(0.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    const M: Motor = Motor { voltage: 12.0, free_speed: 600.0, stall_torque: 7.0, stall_current: 360.0, free_current: 2.0 };

    fn setup(height: f64, friction: f64) -> Setup {
        Setup {
            mass_kg: 50.0, center: [0.0, 0.0, height], inertia: [4.0, 4.0, 5.0], frame: [0.7, 0.7], height: 0.7, wheel_base: 0.55,
            track_width: 0.55, wheel_radius: 0.05, friction, swerve: true, motors: 4, ratio: 6.75, efficiency: 0.9, current_limit_a: 60.0,
            field: [100.0, 40.0], blocks: vec![],
        }
    }

    fn go(d: &mut Drive, input: Input, seconds: f64) -> State {
        (0..(seconds * 60.0) as usize).map(|_| d.step(&input, 1.0 / 60.0)).last().unwrap()
    }

    const AHEAD: Input = Input { forward: 1.0, left: 0.0, turn: 0.0, field_relative: false };

    #[test]
    fn it_stands_still_and_its_wheels_carry_the_weight() {
        let mut d = Drive::new(Setup { center: [0.05, 0.0, 0.2], ..setup(0.2, 1.1) }, M).unwrap();
        let s = go(&mut d, Input::default(), 2.0);
        assert!(s.speed < 1e-3 && s.robot.at[0].abs() < 1e-3, "{s:?}");
        assert!((s.loads.iter().sum::<f64>() - 50.0 * G).abs() < 1.0, "{:?}", s.loads);
        // The centre of mass is in front of the middle
        let front = (s.loads[0] + s.loads[1]) / (50.0 * G);
        assert!((front - (0.5 + 0.05 / 0.55)).abs() < 0.01, "{front}");
    }

    #[test]
    fn it_reaches_the_free_speed_and_not_more() {
        let mut d = Drive::new(setup(0.15, 1.1), M).unwrap();
        let s = go(&mut d, AHEAD, 4.0);
        let free = 600.0 / 6.75 * 0.05;
        assert!(s.speed > 0.93 * free && s.speed <= free * 1.001, "{} of {free}", s.speed);
        assert!(s.robot.at[1].abs() < 0.01, "it drives straight");
        // From full speed to a stop
        let s = go(&mut d, Input::default(), 1.5);
        assert!(s.speed < 0.01, "{}", s.speed);
    }

    #[test]
    fn acceleration_is_not_more_than_the_grip() {
        for friction in [0.4, 0.8] {
            let mut d = Drive::new(setup(0.1, friction), M).unwrap();
            let s = go(&mut d, AHEAD, 0.4);
            assert!(s.peak_g <= friction * 1.02 && s.peak_g > friction * 0.9, "{friction}: {}", s.peak_g);
        }
    }

    #[test]
    fn a_high_centre_of_mass_tips_and_a_low_one_does_not() {
        // The limit is 0.275 / height
        let run = |height| {
            let mut d = Drive::new(setup(height, 1.1), M).unwrap();
            go(&mut d, AHEAD, 1.5);
            go(&mut d, Input { forward: -1.0, ..AHEAD }, 1.5)
        };
        assert!(!run(0.12).tipped);
        assert!(run(0.65).tipped);
        assert!((tip_limit(&setup(0.55, 1.0))[0] - 0.5).abs() < 1e-9);
    }

    #[test]
    fn swerve_moves_sideways_and_turns_in_place() {
        let mut d = Drive::new(setup(0.15, 1.1), M).unwrap();
        let s = go(&mut d, Input { left: 0.5, ..Default::default() }, 1.0);
        assert!(s.robot.at[1] > 1.0 && s.robot.at[0].abs() < 0.02, "{:?}", s.robot.at);
        let mut d = Drive::new(setup(0.15, 1.1), M).unwrap();
        let s = go(&mut d, Input { turn: 0.3, ..Default::default() }, 0.4);
        assert!(s.robot.at[0].hypot(s.robot.at[1]) < 0.02);
        assert!(s.robot.rotation[2] > 0.1, "counter-clockwise: {:?}", s.robot.rotation);
    }

    #[test]
    fn a_tank_drive_cannot_move_sideways_but_turns() {
        let mut d = Drive::new(Setup { swerve: false, ..setup(0.15, 1.0) }, M).unwrap();
        let s = go(&mut d, Input { left: 1.0, ..Default::default() }, 1.0);
        assert!(s.robot.at[1].abs() < 0.01);
        let s = go(&mut d, Input { turn: 0.5, ..Default::default() }, 0.5);
        assert!(s.robot.rotation[2] > 0.1, "{:?}", s.robot.rotation);
    }

    #[test]
    fn walls_stop_the_robot_and_blocks_move() {
        let small = Setup { field: [8.0, 6.0], blocks: vec![([1.5, 0.0], 0.3, 2.0)], ..setup(0.15, 1.1) };
        let mut d = Drive::new(small, M).unwrap();
        let s = go(&mut d, Input { forward: 0.7, ..Default::default() }, 3.0);
        assert!(s.robot.at[0] < 4.0 - 0.3 && s.robot.at[0] > 2.5, "{:?}", s.robot.at);
        assert!(s.blocks[0].at[0] > 3.0 && s.blocks[0].at[0] < 4.0, "{:?}", s.blocks[0]);
    }

    #[test]
    fn two_equal_runs_are_equal() {
        let run = || {
            let mut d = Drive::new(setup(0.3, 0.9), M).unwrap();
            go(&mut d, Input { forward: 0.8, left: 0.3, turn: 0.2, field_relative: true }, 2.0).robot.at
        };
        assert_eq!(run(), run());
    }

    #[test]
    fn a_robot_without_mass_is_refused() {
        assert!(Drive::new(Setup { mass_kg: 0.0, ..setup(0.2, 1.0) }, M).is_err());
    }
}
