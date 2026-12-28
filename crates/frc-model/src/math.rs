//! Placement in space: vectors, rotations and rigid transforms. Lengths are millimetres, angles are radians.

use crate::{Error, Result};
use serde::{Deserialize, Serialize};

pub type Vec3 = [f64; 3];

pub fn add(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

pub fn sub(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub fn scale(a: Vec3, k: f64) -> Vec3 {
    a.map(|v| v * k)
}

pub fn dot(a: Vec3, b: Vec3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub fn cross(a: Vec3, b: Vec3) -> Vec3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

pub fn length(a: Vec3) -> f64 {
    dot(a, a).sqrt()
}

/// Unit vector, or `None` for a vector without a direction
pub fn unit(a: Vec3) -> Option<Vec3> {
    let l = length(a);
    (l.is_finite() && l > 1e-12).then(|| scale(a, 1.0 / l))
}

/// Any unit vector perpendicular to the unit vector `n`. Prefers the X axis, so results are repeatable.
pub fn perpendicular(n: Vec3) -> Vec3 {
    let seed = if n[0].abs() < 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] };
    unit(sub(seed, scale(n, dot(seed, n)))).expect("the seed is not parallel to n")
}

/// Rigid transform: first the rotation (unit quaternion x, y, z, w), then the translation
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Transform {
    #[serde(default)]
    pub at: Vec3,
    #[serde(default = "no_rotation")]
    pub rotation: [f64; 4],
}

fn no_rotation() -> [f64; 4] {
    [0.0, 0.0, 0.0, 1.0]
}

impl Default for Transform {
    fn default() -> Self {
        Transform { at: [0.0; 3], rotation: no_rotation() }
    }
}

fn multiply(a: [f64; 4], b: [f64; 4]) -> [f64; 4] {
    let [ax, ay, az, aw] = a;
    let [bx, by, bz, bw] = b;
    [
        aw * bx + ax * bw + ay * bz - az * by,
        aw * by - ax * bz + ay * bw + az * bx,
        aw * bz + ax * by - ay * bx + az * bw,
        aw * bw - ax * bx - ay * by - az * bz,
    ]
}

impl Transform {
    pub fn translation(at: Vec3) -> Self {
        Transform { at, ..Default::default() }
    }

    /// Rotation about an axis through the origin
    pub fn turn(axis: Vec3, angle: f64) -> Self {
        let axis = unit(axis).unwrap_or([0.0, 0.0, 1.0]);
        let (s, c) = (angle / 2.0).sin_cos();
        Transform { at: [0.0; 3], rotation: [axis[0] * s, axis[1] * s, axis[2] * s, c] }
    }

    /// Rotation about an axis through `point`
    pub fn turn_about(point: Vec3, axis: Vec3, angle: f64) -> Self {
        Transform::translation(point).then_local(&Transform::turn(axis, angle)).then_local(&Transform::translation(scale(point, -1.0)))
    }

    /// `self` after `inner`: the result maps a point first by `inner` and then by `self`
    pub fn then_local(&self, inner: &Transform) -> Transform {
        Transform { at: self.point(inner.at), rotation: normalised(multiply(self.rotation, inner.rotation)) }
    }

    pub fn inverse(&self) -> Transform {
        let [x, y, z, w] = self.rotation;
        let back = Transform { at: [0.0; 3], rotation: [-x, -y, -z, w] };
        Transform { at: back.direction(scale(self.at, -1.0)), rotation: back.rotation }
    }

    pub fn direction(&self, v: Vec3) -> Vec3 {
        let [x, y, z, w] = self.rotation;
        let q = [x, y, z];
        let t = scale(cross(q, v), 2.0);
        add(add(v, scale(t, w)), cross(q, t))
    }

    pub fn point(&self, p: Vec3) -> Vec3 {
        add(self.direction(p), self.at)
    }

    /// Transform whose local X, Y and Z axes are the given frame
    pub fn from_frame(frame: &Frame) -> Transform {
        let (x, z) = (frame.x, frame.z);
        let y = cross(z, x);
        // Rotation matrix with the columns x, y, z
        let trace = x[0] + y[1] + z[2];
        let q = if trace > 0.0 {
            let s = (trace + 1.0).sqrt() * 2.0;
            [(y[2] - z[1]) / s, (z[0] - x[2]) / s, (x[1] - y[0]) / s, s / 4.0]
        } else if x[0] > y[1] && x[0] > z[2] {
            let s = (1.0 + x[0] - y[1] - z[2]).sqrt() * 2.0;
            [s / 4.0, (y[0] + x[1]) / s, (z[0] + x[2]) / s, (y[2] - z[1]) / s]
        } else if y[1] > z[2] {
            let s = (1.0 + y[1] - x[0] - z[2]).sqrt() * 2.0;
            [(y[0] + x[1]) / s, s / 4.0, (z[1] + y[2]) / s, (z[0] - x[2]) / s]
        } else {
            let s = (1.0 + z[2] - x[0] - y[1]).sqrt() * 2.0;
            [(z[0] + x[2]) / s, (z[1] + y[2]) / s, s / 4.0, (x[1] - y[0]) / s]
        };
        Transform { at: frame.origin, rotation: normalised(q) }
    }

    /// Finite numbers and a usable rotation. A rotation that is slightly off is made exact.
    pub fn checked(self) -> Result<Transform> {
        if self.at.iter().chain(&self.rotation).any(|v| !v.is_finite()) || self.at.iter().any(|v| v.abs() > 1e6) {
            return Err(Error::Validation("a position must be a finite number below 1,000,000 mm".into()));
        }
        let l = self.rotation.iter().map(|v| v * v).sum::<f64>().sqrt();
        if (l - 1.0).abs() > 0.01 {
            return Err(Error::Validation("a rotation must be a unit quaternion".into()));
        }
        // An exact quaternion keeps its bits, so a file does not change when it is opened and saved
        Ok(if (l - 1.0).abs() < 1e-12 { self } else { Transform { at: self.at, rotation: normalised(self.rotation) } })
    }
}

fn normalised(q: [f64; 4]) -> [f64; 4] {
    let l = q.iter().map(|v| v * v).sum::<f64>().sqrt();
    if l > 0.0 { q.map(|v| v / l) } else { no_rotation() }
}

/// Plane with a direction: origin, normal `z` and the direction `x` in the plane. Sketches and holes lie in a frame.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Frame {
    #[serde(default)]
    pub origin: Vec3,
    #[serde(default = "up")]
    pub z: Vec3,
    #[serde(default = "right")]
    pub x: Vec3,
}

fn up() -> Vec3 {
    [0.0, 0.0, 1.0]
}

fn right() -> Vec3 {
    [1.0, 0.0, 0.0]
}

impl Default for Frame {
    fn default() -> Self {
        Frame { origin: [0.0; 3], z: up(), x: right() }
    }
}

impl Frame {
    /// Frame on a plane; the direction in the plane is chosen
    pub fn on(origin: Vec3, normal: Vec3) -> Frame {
        let z = unit(normal).unwrap_or(up());
        Frame { origin, z, x: perpendicular(z) }
    }

    pub fn y(&self) -> Vec3 {
        cross(self.z, self.x)
    }

    pub fn point(&self, [x, y]: [f64; 2]) -> Vec3 {
        add(self.origin, add(scale(self.x, x), scale(self.y(), y)))
    }

    pub fn validate(&self) -> Result<()> {
        let numbers = self.origin.iter().chain(&self.z).chain(&self.x).all(|v| v.is_finite());
        let right_angle = dot(self.x, self.z).abs() < 1e-6;
        let units = (length(self.x) - 1.0).abs() < 1e-6 && (length(self.z) - 1.0).abs() < 1e-6;
        if numbers && right_angle && units {
            return Ok(());
        }
        Err(Error::Validation("a plane needs a finite origin and two perpendicular unit directions".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: Vec3, b: Vec3) -> bool {
        length(sub(a, b)) < 1e-9
    }

    #[test]
    fn transforms_compose_and_invert() {
        let a = Transform { at: [10.0, 20.0, 30.0], ..Transform::turn([1.0, 2.0, 3.0], 0.7) };
        let b = Transform { at: [-4.0, 0.5, 9.0], ..Transform::turn([0.0, 1.0, 0.2], -2.1) };
        let p = [3.0, -7.0, 11.0];
        assert!(near(a.then_local(&b).point(p), a.point(b.point(p))));
        assert!(near(a.inverse().point(a.point(p)), p));
        assert!(near(Transform::turn([0.0, 0.0, 1.0], std::f64::consts::FRAC_PI_2).point([1.0, 0.0, 0.0]), [0.0, 1.0, 0.0]));
        assert!(near(Transform::turn_about([5.0, 0.0, 0.0], [0.0, 0.0, 1.0], std::f64::consts::PI).point([6.0, 0.0, 0.0]), [4.0, 0.0, 0.0]));
    }

    #[test]
    fn a_frame_gives_its_axes_as_a_transform() {
        for z in [[0.0, 0.0, 1.0], [0.0, 0.0, -1.0], [1.0, 0.0, 0.0], [0.0, -1.0, 0.0], [0.3, -0.5, 0.8]] {
            let f = Frame::on([1.0, 2.0, 3.0], z);
            f.validate().unwrap();
            let t = Transform::from_frame(&f);
            assert!(near(t.direction([1.0, 0.0, 0.0]), f.x) && near(t.direction([0.0, 1.0, 0.0]), f.y()));
            assert!(near(t.direction([0.0, 0.0, 1.0]), f.z) && near(t.point([4.0, 5.0, 0.0]), f.point([4.0, 5.0])));
        }
    }
}
