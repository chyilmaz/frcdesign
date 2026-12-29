//! Calculates how a motor group moves a load: a simulation in time with the usual DC motor equations.
//!
//! Model: each motor has a winding resistance and a speed constant from its data sheet; the free current is a friction
//! that grows with the speed. The battery is 12 V with 0.02 Ω, as in WPILib. The supply current of each motor is limited.
//! Not in the model: inertia of the rotors and gears, friction of the mechanism beyond `efficiency`, bending, heating.

use crate::Component;
use frc_model::{Mechanism, MechanismKind};
use serde::{Deserialize, Serialize};
use std::f64::consts::TAU;

const G: f64 = 9.80665;
const STEP: f64 = 0.0005;
const LONGEST: f64 = 15.0;
/// The run of a drivetrain
pub const SPRINT_M: f64 = 5.0;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Motor {
    pub voltage: f64,
    pub free_speed: f64,
    pub stall_torque: f64,
    pub stall_current: f64,
    pub free_current: f64,
}

impl Motor {
    /// rad/s, Nm and A at the nominal voltage, from the library
    pub fn of(c: &Component) -> Option<Motor> {
        let n = |k| c.number(k).filter(|v| *v > 0.0);
        Some(Motor {
            voltage: n("nominalVoltageV").unwrap_or(12.0),
            free_speed: n("freeSpeedRpm")? * TAU / 60.0,
            stall_torque: n("stallTorqueNm")?,
            stall_current: n("stallCurrentA")?,
            free_current: n("freeCurrentA").unwrap_or(0.0),
        })
    }

    pub(crate) fn resistance(&self) -> f64 {
        self.voltage / self.stall_current
    }

    fn torque_constant(&self) -> f64 {
        self.stall_torque / self.stall_current
    }

    /// Volt for each rad/s
    pub(crate) fn speed_constant(&self) -> f64 {
        (self.voltage - self.free_current * self.resistance()) / self.free_speed
    }

    pub(crate) fn torque(&self, current: f64, speed: f64) -> f64 {
        self.torque_constant() * (current - self.free_current * speed / self.free_speed)
    }

    /// Current that gives a torque
    pub(crate) fn current(&self, torque: f64, speed: f64) -> f64 {
        torque / self.torque_constant() + self.free_current * speed / self.free_speed
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Battery {
    pub voltage: f64,
    pub resistance: f64,
}

pub const BATTERY: Battery = Battery { voltage: 12.0, resistance: 0.02 };

/// Electrical state of one motor of a group
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Drive {
    pub stator: f64,
    pub supply: f64,
    pub battery_voltage: f64,
}

/// `effort` from -1 to 1 is the share of the battery voltage; `speed` in rad/s
pub(crate) fn drive(m: &Motor, count: f64, effort: f64, speed: f64, limit: f64, battery: &Battery) -> Drive {
    let (sign, u) = (if effort < 0.0 { -1.0 } else { 1.0 }, effort.abs().min(1.0));
    let emf = m.speed_constant() * speed * sign;
    let r = m.resistance();
    // The battery voltage falls with the supply current, which is the stator current times the duty cycle
    let stator = (u * battery.voltage - emf) / (r + u * u * count * battery.resistance);
    let supply = u * stator;
    if supply <= limit {
        return Drive { stator: stator * sign, supply, battery_voltage: battery.voltage - battery.resistance * count * supply };
    }
    let bus = battery.voltage - battery.resistance * count * limit;
    let v = (emf + (emf * emf + 4.0 * r * limit * bus).sqrt()) / 2.0;
    Drive { stator: (v - emf) / r * sign, supply: limit, battery_voltage: bus }
}

/// The load in its own coordinate: metres for a drivetrain and an elevator, radians for an arm and a flywheel
struct Load {
    /// kg or kg m²
    inertia: f64,
    /// Motor radians for one metre or radian of the load
    ratio: f64,
    /// Weight along the coordinate, N or Nm
    weight: fn(&Load, f64) -> f64,
    mass: f64,
    arm: f64,
    /// Most force that the wheels can give
    grip: f64,
    from: f64,
    to: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct Sample {
    pub t: f64,
    /// m, degrees or turns
    pub position: f64,
    /// m/s, degrees/s or rpm
    pub speed: f64,
    /// Stator current of one motor
    pub stator_a: f64,
    /// Supply current of the group
    pub supply_a: f64,
    pub battery_v: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct Run {
    pub samples: Vec<Sample>,
    /// The end was reached
    pub reached: bool,
    pub time_s: f64,
    pub max_speed: f64,
    /// Speed without load at 12 V
    pub free_speed: f64,
    pub peak_stator_a: f64,
    pub peak_supply_a: f64,
    pub lowest_battery_v: f64,
    pub energy_j: f64,
    /// Stator current of one motor that holds the load at the worst place
    pub hold_a: f64,
    /// Load that the group can just move at the worst place with this current limit, relative to the real load
    pub margin: Option<f64>,
    /// The wheels can slip at the start
    pub slips: bool,
    pub unit: &'static str,
    pub speed_unit: &'static str,
}

fn load(m: &Mechanism) -> Load {
    let none: fn(&Load, f64) -> f64 = |_, _| 0.0;
    let base = Load { inertia: 1.0, ratio: m.ratio, weight: none, mass: 0.0, arm: 0.0, grip: f64::INFINITY, from: 0.0, to: 0.0 };
    match m.kind {
        MechanismKind::Drivetrain { wheel_diameter_mm, robot_mass_kg, friction, .. } => Load {
            inertia: robot_mass_kg, ratio: m.ratio / (wheel_diameter_mm / 2000.0), grip: friction * robot_mass_kg * G, to: SPRINT_M, ..base
        },
        MechanismKind::Elevator { spool_diameter_mm, load_kg, travel_mm, stages } => Load {
            inertia: load_kg, ratio: m.ratio / (spool_diameter_mm / 2000.0) / stages as f64, mass: load_kg, weight: |l, _| l.mass * G,
            to: travel_mm / 1000.0, ..base
        },
        MechanismKind::Arm { cg_distance_mm, load_kg, from_deg, to_deg } => {
            let arm = cg_distance_mm / 1000.0;
            Load {
                inertia: load_kg * arm * arm, mass: load_kg, arm, weight: |l, q| l.mass * G * l.arm * q.cos(),
                from: from_deg.to_radians(), to: to_deg.to_radians(), ..base
            }
        }
        // `to` is a speed
        MechanismKind::Flywheel { inertia_kg_m2, target_rpm } => Load { inertia: inertia_kg_m2, to: target_rpm * TAU / 60.0, ..base },
    }
}

pub fn run(m: &Mechanism, motor: &Motor) -> Run {
    run_with(m, motor, &BATTERY)
}

pub fn run_with(m: &Mechanism, motor: &Motor, battery: &Battery) -> Run {
    let (l, count) = (load(m), m.motors as f64);
    let gain = count * m.efficiency * l.ratio;
    let electric = |effort: f64, v: f64| drive(motor, count, effort, v * l.ratio, m.current_limit_a, battery);
    let force = |stator: f64, v: f64| gain * motor.torque(stator, v * l.ratio);
    let spin = matches!(m.kind, MechanismKind::Flywheel { .. });
    let (unit, speed_unit, scale, speed_scale) = match m.kind {
        MechanismKind::Arm { .. } => ("°", "°/s", 180.0 / std::f64::consts::PI, 180.0 / std::f64::consts::PI),
        MechanismKind::Flywheel { .. } => ("turns", "rpm", 1.0 / TAU, 60.0 / TAU),
        _ => ("m", "m/s", 1.0, 1.0),
    };

    let strongest = force(electric(1.0, 0.0).stator, 0.0);
    let places = (0..=100).map(|i| l.from + (l.to - l.from) * i as f64 / 100.0);
    let heaviest = if spin { 0.0 } else { places.map(|q| (l.weight)(&l, q).abs()).fold(0.0, f64::max) };
    let way = if l.to < l.from { -1.0 } else { 1.0 };
    // Half of the force stays in reserve for braking
    let brake = 0.5 * strongest.min(l.grip) / l.inertia;

    let (mut q, mut v, mut t, mut energy) = (if spin { 0.0 } else { l.from }, 0.0, 0.0, 0.0);
    let mut out = Run {
        samples: vec![], reached: false, time_s: 0.0, max_speed: 0.0, free_speed: motor.free_speed / l.ratio * speed_scale, peak_stator_a: 0.0,
        peak_supply_a: 0.0, lowest_battery_v: battery.voltage, energy_j: 0.0, hold_a: motor.current(heaviest / gain, 0.0),
        margin: (heaviest > 0.0).then(|| strongest / heaviest), slips: strongest > l.grip, unit, speed_unit,
    };
    let mut braking = false;
    while t < LONGEST {
        let left = if spin { l.to - v } else { (l.to - q) * way };
        if left <= (if spin { 0.0 } else { 1e-4 * (l.to - l.from).abs() }) || (braking && v * way <= 1e-3 * brake.sqrt()) {
            out.reached = true;
            break;
        }
        let weight = (l.weight)(&l, q);
        braking = braking || (!spin && v * way > 0.0 && v * v / (2.0 * left) >= brake);
        let effort = if braking {
            // Force that stops exactly at the end
            let wanted = (l.inertia * (-way * v * v / (2.0 * left)) + weight).clamp(-l.grip, l.grip);
            let current = motor.current(wanted / gain, v * l.ratio);
            (current * motor.resistance() + motor.speed_constant() * v * l.ratio) / battery.voltage
        } else {
            way
        };
        let mut e = electric(effort, v);
        let mut f = force(e.stator, v);
        if f.abs() > l.grip {
            // Traction control: only the current that the floor can take
            let part = l.grip / f.abs();
            (f, e.stator, e.supply) = (f * part, e.stator * part, e.supply * part * part);
        }
        let mut a = (f - weight) / l.inertia;
        if v * way <= 0.0 && a * way < 0.0 {
            a = 0.0; // too weak: it stays on its stop and does not fall back
        }
        if out.samples.last().is_none_or(|s| t - s.t >= 0.01 - 1e-9) {
            let position = q * scale;
            out.samples.push(Sample { t, position, speed: v * speed_scale, stator_a: e.stator, supply_a: e.supply * count, battery_v: e.battery_voltage });
        }
        out.peak_stator_a = out.peak_stator_a.max(e.stator.abs());
        out.peak_supply_a = out.peak_supply_a.max(e.supply * count);
        out.lowest_battery_v = out.lowest_battery_v.min(e.battery_voltage);
        energy += e.supply.max(0.0) * count * e.battery_voltage * STEP;
        v += a * STEP;
        q += v * STEP;
        t += STEP;
        out.max_speed = out.max_speed.max(v.abs() * speed_scale);
        if a == 0.0 && v == 0.0 && t > 0.1 {
            break;
        }
    }
    let position = q * scale;
    out.samples.push(Sample { t, position, speed: v * speed_scale, stator_a: out.hold_a, supply_a: 0.0, battery_v: battery.voltage });
    out.time_s = t;
    out.energy_j = energy;
    out
}

#[derive(Clone, Debug, Serialize)]
pub struct RatioRow {
    pub ratio: f64,
    pub time_s: Option<f64>,
    pub peak_stator_a: f64,
    pub hold_a: f64,
    pub margin: Option<f64>,
}

/// The same mechanism with other ratios, from a quarter to four times the present one
pub fn ratios(m: &Mechanism, motor: &Motor) -> Vec<RatioRow> {
    (0..=24)
        .map(|i| {
            let ratio = m.ratio * 4f64.powf(i as f64 / 12.0 - 1.0);
            let r = run(&Mechanism { ratio, ..m.clone() }, motor);
            RatioRow { ratio, time_s: r.reached.then_some(r.time_s), peak_stator_a: r.peak_stator_a, hold_a: r.hold_a, margin: r.margin }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use frc_model::Id;

    /// Round numbers, so results can be calculated by hand: R = 0.12 Ω, no free current
    const M: Motor = Motor { voltage: 12.0, free_speed: 600.0, stall_torque: 3.0, stall_current: 100.0, free_current: 0.0 };
    const STIFF: Battery = Battery { voltage: 12.0, resistance: 0.0 };

    fn mechanism(ratio: f64, limit: f64, kind: MechanismKind) -> Mechanism {
        Mechanism { id: Id::new(), name: "M".into(), motor: "m".into(), motors: 1, ratio, efficiency: 1.0, current_limit_a: limit, joint: None, kind, extra: Default::default() }
    }

    #[test]
    fn a_flywheel_follows_the_exponential_curve() {
        let j = 0.01;
        let m = mechanism(1.0, 1e9, MechanismKind::Flywheel { inertia_kg_m2: j, target_rpm: 0.9 * 600.0 * 60.0 / TAU });
        let r = run_with(&m, &M, &STIFF);
        // dω/dt = T0 (1 - ω/ω0) / J, so t = J ω0 / T0 · ln 10 at 90 %
        let exact = j * 600.0 / 3.0 * 10f64.ln();
        assert!(r.reached && (r.time_s - exact).abs() < 0.002 * exact, "{} {exact}", r.time_s);
        assert!((r.peak_stator_a - 100.0).abs() < 1e-9);
    }

    #[test]
    fn an_elevator_gets_the_calculated_speed_and_hold_current() {
        // 10 kg on a 40 mm spool: 1.96 Nm at the spool
        let m = mechanism(10.0, 1e9, MechanismKind::Elevator { spool_diameter_mm: 40.0, load_kg: 10.0, travel_mm: 1500.0, stages: 1 });
        let r = run_with(&m, &M, &STIFF);
        let torque = 10.0 * G * 0.02 / 10.0;
        assert!((r.hold_a - torque / 0.03).abs() < 1e-9, "{}", r.hold_a);
        let steady = 600.0 * (1.0 - torque / 3.0) / 10.0 * 0.02;
        assert!(r.reached && r.max_speed <= steady && r.max_speed > 0.98 * steady, "{} {steady}", r.max_speed);
        let end = r.samples.last().unwrap();
        assert!((end.position - 1.5).abs() < 0.01 && end.speed.abs() < 0.15, "{end:?}"); // the last 0.15 mm
        // Two stages: half of the rope speed, twice the rope force
        let two = mechanism(10.0, 1e9, MechanismKind::Elevator { spool_diameter_mm: 40.0, load_kg: 10.0, travel_mm: 1500.0, stages: 2 });
        assert!((run_with(&two, &M, &STIFF).hold_a - 2.0 * r.hold_a).abs() < 1e-9);
    }

    #[test]
    fn a_weak_mechanism_does_not_reach_the_end() {
        let m = mechanism(0.5, 40.0, MechanismKind::Elevator { spool_diameter_mm: 40.0, load_kg: 40.0, travel_mm: 1500.0, stages: 1 });
        let r = run(&m, &M);
        assert!(!r.reached && r.margin.unwrap() < 1.0 && r.max_speed == 0.0);
    }

    #[test]
    fn an_arm_moves_in_both_directions_and_stops() {
        for (from, to) in [(-30.0, 90.0), (90.0, -30.0)] {
            let m = mechanism(60.0, 40.0, MechanismKind::Arm { cg_distance_mm: 500.0, load_kg: 5.0, from_deg: from, to_deg: to });
            let r = run(&m, &M);
            let end = r.samples.last().unwrap();
            assert!(r.reached && (end.position - to).abs() < 1.5, "{from} to {to}: {end:?}");
            // The worst place is the horizontal
            assert!((r.hold_a - 5.0 * G * 0.5 / 60.0 / 0.03).abs() < 1e-3);
        }
    }

    #[test]
    fn grip_limits_the_acceleration_of_a_robot() {
        let kind = |friction| MechanismKind::Drivetrain {
            wheel_diameter_mm: 100.0, robot_mass_kg: 50.0, friction, wheel_base_mm: 600.0, track_width_mm: 600.0, cg_height_mm: 200.0,
        };
        let m = Mechanism { motors: 4, ..mechanism(8.0, 1e9, kind(0.5)) };
        let r = run_with(&m, &M, &STIFF);
        assert!(r.slips);
        let s = &r.samples;
        let a = (s[5].speed - s[0].speed) / (s[5].t - s[0].t);
        assert!((a - 0.5 * G).abs() < 0.01, "{a}");
        assert!(!run_with(&Mechanism { motors: 4, ..mechanism(4.0, 10.0, kind(1.2)) }, &M, &STIFF).slips);
    }

    #[test]
    fn the_supply_limit_and_the_battery_hold() {
        let kind = MechanismKind::Flywheel { inertia_kg_m2: 0.05, target_rpm: 4000.0 };
        let r = run(&Mechanism { motors: 4, ..mechanism(1.0, 40.0, kind.clone()) }, &M);
        assert!(r.peak_supply_a <= 160.0 + 1e-9 && (r.lowest_battery_v - (12.0 - 0.02 * 160.0)).abs() < 1e-9);
        // Electrical power is never less than the mechanical power
        let free = run(&Mechanism { motors: 4, ..mechanism(1.0, 1e9, kind) }, &M);
        let mechanical = 0.5 * 0.05 * (4000.0 * TAU / 60.0f64).powi(2);
        assert!(free.energy_j > mechanical && r.energy_j > mechanical);
        assert!(free.lowest_battery_v > 0.0);
    }

    #[test]
    fn a_higher_ratio_needs_less_hold_current() {
        let m = mechanism(10.0, 40.0, MechanismKind::Elevator { spool_diameter_mm: 40.0, load_kg: 10.0, travel_mm: 1500.0, stages: 1 });
        let rows = ratios(&m, &M);
        assert!(rows.windows(2).all(|w| w[1].hold_a < w[0].hold_a));
        assert!((rows[12].ratio - 10.0).abs() < 1e-9);
    }
}
