//! Motor groups and the mechanisms that they move, one time step after the other. The motor model is the one of
//! [`crate::mechanism`]; here all groups share one battery.

use crate::mechanism::{Battery, Motor, drive};
use serde::{Deserialize, Serialize};
use std::f64::consts::TAU;

const G: f64 = 9.80665;

/// Equal motors on one gearbox
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Group {
    pub motor: Motor,
    pub count: f64,
    /// Motor radians for one radian (or one metre) of the output
    pub ratio: f64,
    pub efficiency: f64,
    /// Supply limit of each motor
    pub limit_a: f64,
}

/// What a group gives now: Nm (or N) at the output, and A of the whole group from the battery and in one motor
#[derive(Clone, Copy, Debug, Default)]
pub struct Push {
    pub force: f64,
    pub supply: f64,
    pub stator: f64,
}

impl Group {
    pub fn usable(&self) -> bool {
        [self.count, self.ratio, self.efficiency, self.limit_a, self.motor.free_speed, self.motor.stall_torque, self.motor.stall_current].iter().all(|v| v.is_finite() && *v > 0.0)
    }

    fn gain(&self) -> f64 {
        self.count * self.ratio * self.efficiency
    }

    /// Speed of the output without a load at the nominal voltage
    pub fn free(&self) -> f64 {
        self.motor.free_speed / self.ratio
    }

    /// N of braking for each m/s: how fast the motor reacts to its own speed
    pub fn damping(&self) -> f64 {
        self.gain() * self.ratio * self.motor.stall_torque / self.motor.stall_current * self.motor.speed_constant() / self.motor.resistance()
    }

    /// `effort` from -1 to 1 is the share of the battery voltage. Zero is a short circuit, which brakes.
    pub fn effort(&self, effort: f64, speed: f64, bus: &Battery) -> Push {
        let turn = speed * self.ratio;
        let d = drive(&self.motor, self.count, effort.clamp(-1.0, 1.0), turn, self.limit_a, bus);
        Push { force: self.gain() * self.motor.torque(d.stator, turn), supply: d.supply.max(0.0) * self.count, stator: d.stator }
    }

    /// The force that a controller wants, as far as the motors can give it
    pub fn force(&self, wanted: f64, speed: f64, bus: &Battery) -> Push {
        let (low, high) = (self.effort(-1.0, speed, bus), self.effort(1.0, speed, bus));
        if wanted >= high.force {
            return high;
        }
        if wanted <= low.force {
            return low;
        }
        let turn = speed * self.ratio;
        let stator = self.motor.current(wanted / self.gain(), turn);
        let volts = stator * self.motor.resistance() + self.motor.speed_constant() * turn;
        Push { force: wanted, supply: (stator * volts / bus.voltage).max(0.0) * self.count, stator }
    }
}

/// What a mechanism does on the robot
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    /// Roller that takes pieces from the floor
    Intake,
    /// Moves the intake out
    Deploy,
    /// Brings pieces to the shooter
    Feeder,
    Shooter,
    /// Angle of the shot
    Hood,
    Turret,
    Climber,
    /// Moves to positions, without a special meaning
    Position,
    /// Only turns
    Spin,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MechanismSpec {
    pub id: String,
    pub name: String,
    pub role: Role,
    pub group: Group,
    /// kg for a slider, kg m² for something that turns
    pub inertia: f64,
    /// Mass that the motors lift, and its distance from the axis; 0 for a slider
    pub weight_kg: f64,
    pub arm: f64,
    /// m or radians; equal numbers mean that it turns without an end
    pub from: f64,
    pub to: f64,
    /// rad/s when it runs
    #[serde(default)]
    pub speed: f64,
}

/// Exactly one is given. Without any of them the mechanism holds its place, and a wheel stops.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Order {
    /// m or radians
    pub goto: Option<f64>,
    /// rad/s
    pub speed: Option<f64>,
    /// -1 to 1
    pub duty: Option<f64>,
}

#[derive(Clone, Debug)]
pub struct Mechanism {
    pub spec: MechanismSpec,
    pub at: f64,
    pub speed: f64,
    pub hold: f64,
    pub push: Push,
}

impl Mechanism {
    pub fn new(spec: MechanismSpec) -> Self {
        let at = if spec.from <= spec.to { spec.from } else { spec.to };
        // An arm starts where its range starts, also when that is the upper end
        let at = if spec.arm > 0.0 { spec.from } else { at };
        Mechanism { spec, at, speed: 0.0, hold: at, push: Push::default() }
    }

    pub fn spins(&self) -> bool {
        self.spec.from == self.spec.to
    }

    fn weight(&self) -> f64 {
        let s = &self.spec;
        if s.arm > 0.0 { s.weight_kg * G * s.arm * self.at.cos() } else { s.weight_kg * G }
    }

    /// `load` is a force against the movement upwards, for example of a robot that hangs on it
    pub fn step(&mut self, order: &Order, load: f64, bus: &Battery, seconds: f64) {
        let s = &self.spec;
        let inertia = s.inertia.max(1e-6);
        // Light things on a high ratio react faster than the step of the world
        let parts = (s.group.damping() / inertia * seconds / 0.3).ceil().clamp(1.0, 60.0);
        let dt = seconds / parts;
        let (low, high) = (s.from.min(s.to), s.from.max(s.to));
        let mut supply = 0.0;
        for _ in 0..parts as usize {
            let weight = self.weight() + load;
            let g = &self.spec.group;
            self.push = if self.spins() {
                match (order.duty, order.speed) {
                    (Some(d), _) => g.effort(d, self.speed, bus),
                    // A wheel is not braked, it runs out
                    (None, Some(w)) if w != 0.0 => {
                        let p = g.force(inertia * (w - self.speed) / 0.02, self.speed, bus);
                        if p.force * w < 0.0 { Push::default() } else { p }
                    }
                    _ => Push { force: -self.speed * g.gain() * g.motor.stall_torque / g.motor.stall_current * g.motor.free_current / g.free(), ..Default::default() },
                }
            } else if let Some(d) = order.duty {
                self.hold = self.at;
                g.effort(d, self.speed, bus)
            } else {
                if let Some(to) = order.goto {
                    self.hold = to.clamp(low, high);
                }
                let strongest = g.effort(1.0, 0.0, bus).force;
                let brake = 0.5 * strongest / inertia;
                let left = self.hold - self.at;
                // Speed from which it can still stop at the end, and a soft arrival
                let wanted = left.signum() * (2.0 * brake * left.abs()).sqrt().min(12.0 * left.abs());
                g.force(inertia * (wanted - self.speed) / 0.02 + weight, self.speed, bus)
            };
            supply += self.push.supply / parts;
            let weight = if self.spins() { 0.0 } else { weight };
            self.speed += (self.push.force - weight) / inertia * dt;
            self.at += self.speed * dt;
            if !self.spins() && (self.at < low || self.at > high) {
                (self.at, self.speed) = (self.at.clamp(low, high), 0.0);
            }
        }
        self.push.supply = supply;
    }

    /// mm, degrees or rpm for the window
    pub fn shown(&self) -> f64 {
        if self.spins() { self.speed * 60.0 / TAU } else if self.spec.arm > 0.0 { self.at.to_degrees() } else { self.at * 1000.0 }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::mechanism::BATTERY;

    pub const MOTOR: Motor = Motor { voltage: 12.0, free_speed: 600.0, stall_torque: 7.0, stall_current: 360.0, free_current: 2.0 };
    const DT: f64 = 0.004;

    pub fn spec(role: Role, ratio: f64) -> MechanismSpec {
        let group = Group { motor: MOTOR, count: 1.0, ratio, efficiency: 0.9, limit_a: 40.0 };
        MechanismSpec { id: format!("{role:?}"), name: format!("{role:?}"), role, group, inertia: 0.004, weight_kg: 0.0, arm: 0.0, from: 0.0, to: 0.0, speed: 400.0 }
    }

    fn run(m: &mut Mechanism, order: Order, seconds: f64) {
        for _ in 0..(seconds / DT) as usize {
            m.step(&order, 0.0, &BATTERY, DT);
        }
    }

    #[test]
    fn an_elevator_goes_to_its_place_and_stays_there() {
        let mut m = Mechanism::new(MechanismSpec { inertia: 8.0, weight_kg: 8.0, to: 0.6, ..spec(Role::Position, 10.0 / 0.02) });
        run(&mut m, Order { goto: Some(0.4), ..Default::default() }, 1.5);
        assert!((m.at - 0.4).abs() < 1e-3 && m.speed.abs() < 1e-3, "{m:?}");
        // The current that holds 8 kg on a spool of 40 mm with a ratio of 10
        let hold = 8.0 * G * 0.02 / 10.0 / 0.9 / (7.0 / 360.0);
        assert!((m.push.stator - hold).abs() < 0.05, "{} {hold}", m.push.stator);
        run(&mut m, Order { goto: Some(2.0), ..Default::default() }, 1.5);
        assert!((m.at - 0.6).abs() < 1e-9 || (m.at - 0.6).abs() < 1e-3, "not beyond its end: {}", m.at);
    }

    #[test]
    fn a_group_never_takes_more_than_its_limit_and_a_flywheel_gets_its_speed() {
        let mut m = Mechanism::new(spec(Role::Shooter, 1.0));
        let mut most: f64 = 0.0;
        for _ in 0..500 {
            m.step(&Order { speed: Some(400.0), ..Default::default() }, 0.0, &BATTERY, DT);
            most = most.max(m.push.supply);
        }
        assert!((m.speed - 400.0).abs() < 1.0, "{}", m.speed);
        assert!(most <= 40.0 + 1e-6 && most > 30.0, "{most}");
        run(&mut m, Order::default(), 1.0);
        assert!(m.speed > 300.0 && m.speed < 400.0, "it runs out and is not braked: {}", m.speed);
    }

    #[test]
    fn an_arm_falls_when_nothing_holds_it() {
        let arm = MechanismSpec { inertia: 5.0 * 0.35 * 0.35, weight_kg: 5.0, arm: 0.35, from: 1.0, to: -0.5, ..spec(Role::Deploy, 5.0) };
        let mut m = Mechanism::new(arm);
        assert_eq!(m.at, 1.0);
        run(&mut m, Order { duty: Some(0.0), ..Default::default() }, 5.0);
        assert!(m.at < 0.5, "{}", m.at);
    }
}
