//! Four driven wheels under a robot. Each wheel is a stiff spring; the floor, ramps and low bars push it along their
//! normal. The floor can take at most friction × load in all directions together, so wheels slip, robots push each other
//! and tip.

use super::field::{Field, Shape};
use super::motors::Group;
use crate::mechanism::Battery;
use rapier3d_f64::prelude::*;

const G: f64 = 9.80665;
/// The wheels go this far into the carpet under the weight of the robot
const SINK: f64 = 0.002;
/// Wheel, gears and rotor act like this share of the mass of the robot at the rim. It is assumed, because makers do not
/// publish it; it only decides how fast a wheel spins up when it slips.
const SPIN: f64 = 0.05;
/// Time in which a wheel stops its movement to the side and a controller reaches its speed
const SOON: f64 = 0.02;

/// Something low that wheels can go on: a convex outline in X and Z with a width along Y
pub struct Step {
    at: Vector,
    cos: f64,
    sin: f64,
    outline: Vec<[f64; 2]>,
    half: f64,
    reach: f64,
}

impl Step {
    pub fn all(field: &Field) -> Vec<Step> {
        let make = |s: &super::field::Solid| {
            let (outline, width) = match &s.shape {
                Shape::Box([x, y, z]) => (vec![[-x / 2.0, 0.0], [-x / 2.0, *z], [x / 2.0, *z], [x / 2.0, 0.0]], *y),
                Shape::Profile(p, w) => (p.clone(), *w),
                _ => return None,
            };
            let reach = outline.iter().map(|p| p[0].abs()).fold(0.0, f64::max);
            Some(Step { at: Vector::from(s.at), cos: s.yaw.cos(), sin: s.yaw.sin(), outline, half: width / 2.0, reach })
        };
        field.solids.iter().filter(|s| s.climb).filter_map(make).collect()
    }

    /// Direction out of the solid and depth of a ball in it
    fn touch(&self, hub: Vector, radius: f64) -> Option<(Vector, f64)> {
        let d = hub - self.at;
        let (x, y, z) = (d.x * self.cos + d.y * self.sin, d.y * self.cos - d.x * self.sin, d.z);
        if x.abs() > self.reach + radius || y.abs() > self.half + radius {
            return None;
        }
        // Nearest point of the outline; the outline goes clockwise, so its outside is on the left
        let (mut best, mut inside) = ((f64::MAX, [0.0; 2]), true);
        for i in 0..self.outline.len() {
            let ([ax, az], [bx, bz]) = (self.outline[i], self.outline[(i + 1) % self.outline.len()]);
            let (ex, ez) = (bx - ax, bz - az);
            inside &= ex * (z - az) - ez * (x - ax) <= 0.0;
            // The lower side lies on the floor
            if az == 0.0 && bz == 0.0 {
                continue;
            }
            let k = (((x - ax) * ex + (z - az) * ez) / (ex * ex + ez * ez)).clamp(0.0, 1.0);
            let p = [ax + k * ex, az + k * ez];
            let far = (x - p[0]).hypot(z - p[1]);
            if far < best.0 {
                best = (far, p);
            }
        }
        let side = (y.abs() - self.half).max(0.0) * y.signum();
        let (nx, nz, sign) = match (inside, side == 0.0) {
            (true, true) => (best.1[0] - x, best.1[1] - z, -1.0),
            (true, false) => (0.0, 0.0, 1.0),
            _ => (x - best.1[0], z - best.1[1], 1.0),
        };
        let long = (nx * nx + nz * nz + side * side).sqrt();
        let depth = radius - sign * long;
        if depth <= 0.0 || long < 1e-9 {
            return None;
        }
        let n = [nx / long, side / long, nz / long];
        Some((Vector::new(n[0] * self.cos - n[1] * self.sin, n[0] * self.sin + n[1] * self.cos, n[2]), depth))
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Wheel {
    /// Direction relative to the robot, in radians
    pub angle: f64,
    /// rad/s of the steering
    pub turning: f64,
    /// Turned way at the rim in m, and its speed
    pub way: f64,
    pub speed: f64,
    pub load: f64,
    pub slips: bool,
    pub stator: f64,
}

/// What one wheel must do
#[derive(Clone, Copy, Debug)]
pub enum Wish {
    /// Speed at the rim in m/s and direction
    Speed(f64, f64),
    /// Share of the battery voltage for driving and for steering
    Duty(f64, f64),
}

pub struct Train {
    /// Places from the middle of the robot: front left, front right, back left, back right
    pub corners: [[f64; 2]; 4],
    pub radius: f64,
    pub friction: f64,
    pub mass: f64,
    /// Motor radians for one metre at the rim; a quarter of all motors on each wheel
    pub group: Group,
    /// Fastest turn of a swerve module in rad/s; `None` is a tank drive
    pub steer: Option<f64>,
}

impl Train {
    pub fn free(&self) -> f64 {
        self.group.free()
    }

    /// Wishes for a movement of the robot; each input is from -1 to 1
    pub fn wishes(&self, ahead: f64, left: f64, turn: f64) -> [Wish; 4] {
        let top = self.free();
        // Full turn gives the free speed at the wheels
        let spin = turn * top / self.corners[0][0].hypot(self.corners[0][1]);
        let mut wanted = self.corners.map(|[x, y]| if self.steer.is_some() { [ahead * top - spin * y, left * top + spin * x] } else { [ahead * top - turn * top * y.signum(), 0.0] });
        let fastest = wanted.iter().map(|v| v[0].hypot(v[1])).fold(top, f64::max);
        wanted.iter_mut().flatten().for_each(|v| *v *= top / fastest);
        wanted.map(|[x, y]| if self.steer.is_some() { Wish::Speed(x.hypot(y), y.atan2(x)) } else { Wish::Speed(x, 0.0) })
    }

    #[allow(clippy::too_many_arguments)]
    /// Forces of the floor on the body, and the current from the battery
    pub fn step(&self, wheels: &mut [Wheel; 4], wishes: &[Wish; 4], body: &RigidBody, steps: &[Step], size: [f64; 2], bus: &Battery, dt: f64) -> (Vec<(Vector, Vector)>, f64) {
        let (rotation, position) = (*body.rotation(), body.translation());
        let (x, up) = (rotation * Vector::new(1.0, 0.0, 0.0), rotation * Vector::new(0.0, 0.0, 1.0));
        let each = self.mass / 4.0;
        let spinning = self.mass * SPIN / 4.0;
        let spring = each * G / SINK;
        let (mut forces, mut supply) = (vec![], 0.0);
        for (i, w) in wheels.iter_mut().enumerate() {
            let [cx, cy] = self.corners[i];
            let hub = position + rotation * Vector::new(cx, cy, self.radius);
            let before = w.angle;
            // Steering first: the shorter way, with the wheel in the other direction if that is nearer
            let mut wanted = 0.0;
            match (wishes[i], self.steer) {
                (Wish::Speed(v, _), _) if v.abs() < 1e-6 => {}
                (Wish::Speed(v, a), Some(rate)) => {
                    let turn = |a: f64| a.sin().atan2(a.cos());
                    let mut error = turn(a - w.angle);
                    wanted = v;
                    if error.abs() > std::f64::consts::FRAC_PI_2 {
                        (error, wanted) = (turn(error + std::f64::consts::PI), -v);
                    }
                    wanted *= error.cos().max(0.0);
                    w.angle += (error / SOON).clamp(-rate, rate) * dt;
                }
                (Wish::Speed(v, _), None) => wanted = v,
                (Wish::Duty(_, s), Some(rate)) => w.angle += s.clamp(-1.0, 1.0) * rate * dt,
                (Wish::Duty(..), None) => {}
            }
            w.turning = (w.angle - before) / dt;
            // A controller with a torque limit just below the slip, as teams set it; a part of the torque turns the wheel itself
            let most = 0.98 * self.friction * w.load.max(0.2 * each * G) * (each + spinning) / each;
            let push = |speed: f64| match wishes[i] {
                Wish::Speed(..) => self.group.force(((each + spinning) * (wanted - speed) / SOON).clamp(-most, most), speed, bus),
                Wish::Duty(d, _) => self.group.effort(d, speed, bus),
            };
            let mut touching: [Option<(Vector, f64)>; 3] = [None; 3];
            if up.z > 0.3 && hub.x > -1.0 && hub.y > -1.0 && hub.x < size[0] + 1.0 && hub.y < size[1] + 1.0 {
                let depth = self.radius - hub.z;
                touching[0] = (depth > 0.0).then_some((Vector::new(0.0, 0.0, 1.0), depth));
                for (slot, t) in touching[1..].iter_mut().zip(steps.iter().filter_map(|s| s.touch(hub, self.radius))) {
                    *slot = Some(t);
                }
            }
            (w.load, w.slips) = (0.0, false);
            let damping = 1.4 * (spring * each).sqrt();
            let ground: Vec<(Vector, Vector, f64)> = touching
                .into_iter()
                .flatten()
                .map(|(n, depth)| {
                    let foot = hub - n * (self.radius - depth);
                    let v = body.velocity_at_point(foot);
                    (n, foot, (spring * depth.min(0.02) - damping * v.dot(n)).max(0.0))
                })
                .collect();
            let whole: f64 = ground.iter().map(|g| g.2).sum();
            if whole <= 0.0 {
                // In the air it only turns its own mass
                let p = push(w.speed);
                w.speed += p.force * dt / (spinning + self.group.damping() * dt);
                w.way += w.speed * dt;
                w.stator = p.stator;
                supply += p.supply;
                continue;
            }
            let mut rim = 0.0;
            for (n, foot, load) in ground {
                let share = load / whole;
                let v = body.velocity_at_point(foot);
                let ahead = (x - n * x.dot(n)).normalize();
                let side = n.cross(ahead);
                let along = ahead * w.angle.cos() + side * w.angle.sin();
                let across = n.cross(along);
                let speed = v.dot(along);
                // Without slip the motor moves the wheel and the robot together
                let p = push(speed);
                let pull = (p.force * each / (each + spinning) + spinning * (w.speed - speed) / dt) * share;
                let hold = -each * v.dot(across) / SOON * share;
                let (grip, size) = (self.friction * load, pull.hypot(hold));
                let part = if size > grip { grip / size } else { 1.0 };
                if size > grip * 1.0001 && size > 1.0 {
                    w.slips = true;
                }
                w.load += load;
                rim += speed * share;
                forces.push((along * (pull * part) + across * (hold * part) + n * load, foot));
                if w.slips {
                    let q = push(w.speed);
                    w.speed += (q.force * share - pull * part) * dt / (spinning + self.group.damping() * dt);
                    supply += q.supply * share;
                    w.stator = q.stator;
                } else {
                    supply += p.supply * share;
                    w.stator = p.stator;
                }
            }
            if !w.slips {
                w.speed = rim;
            }
            w.way += w.speed * dt;
        }
        (forces, supply)
    }
}
