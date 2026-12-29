//! Flight of a piece: gravity and the drag of a sphere, without spin.

const G: f64 = 9.80665;
/// Dry air at 15 °C and sea level
const AIR: f64 = 1.225;
const STEP: f64 = 0.01;

/// m/s² of drag for each (m/s)²
pub fn drag(coefficient: f64, radius: f64, mass: f64) -> f64 {
    0.5 * AIR * coefficient * std::f64::consts::PI * radius * radius / mass
}

pub fn acceleration(k: f64, v: [f64; 3]) -> [f64; 3] {
    let speed = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    [-k * speed * v[0], -k * speed * v[1], -G - k * speed * v[2]]
}

#[derive(Clone, Copy, Debug)]
pub struct Fall {
    pub distance: f64,
    pub time: f64,
    /// Horizontal metres for one metre down
    pub slope: f64,
}

/// Where a piece comes down through a height above its start
pub fn fall(k: f64, speed: f64, angle: f64, height: f64) -> Option<Fall> {
    let (mut x, mut z, mut vx, mut vz, mut t) = (0.0, 0.0, speed * angle.cos(), speed * angle.sin(), 0.0);
    while t < 6.0 {
        // The middle of the step gives the second order
        let half = acceleration(k, [vx, 0.0, vz]);
        let (mx, mz) = (vx + half[0] * STEP / 2.0, vz + half[2] * STEP / 2.0);
        let a = acceleration(k, [mx, 0.0, mz]);
        let (nx, nz) = (x + mx * STEP, z + mz * STEP);
        if z >= height && nz < height {
            let part = (z - height) / (z - nz);
            return Some(Fall { distance: x + (nx - x) * part, time: t + STEP * part, slope: -mx / mz });
        }
        if nz < height && mz < 0.0 {
            return None;
        }
        (x, z, vx, vz, t) = (nx, nz, vx + a[0] * STEP, vz + a[2] * STEP, t + STEP);
    }
    None
}

#[derive(Clone, Copy, Debug)]
pub struct Shot {
    pub speed: f64,
    pub angle: f64,
    pub time: f64,
}

/// The speed that brings a piece at this angle into the middle of an opening. `half` is half of the opening. A flat way on
/// which the piece touches the near edge is no result.
pub fn aim(k: f64, distance: f64, height: f64, angle: f64, most: f64, half: f64, radius: f64) -> Option<Shot> {
    let far = |speed| fall(k, speed, angle, height).map_or(0.0, |f| f.distance);
    if far(most) < distance {
        return None;
    }
    let ((mut low, mut a), (mut high, mut b)) = ((0.0, 0.0), (most, far(most)));
    // Halves first, because a slow piece does not get there at all; then along the line between both ends
    for i in 0..13 {
        let line = i > 7 && a > 0.0 && b > a;
        let middle = if line { low + (high - low) * ((distance - a) / (b - a)).clamp(0.02, 0.98) } else { (low + high) / 2.0 };
        let way = far(middle);
        if way < distance { (low, a) = (middle, way) } else { (high, b) = (middle, way) }
        if high - low < 1e-3 || (way - distance).abs() < 1e-3 {
            break;
        }
    }
    let high = if (a - distance).abs() < (b - distance).abs() { low } else { high };
    let f = fall(k, high, angle, height)?;
    // Distance between the near edge and the way of the middle of the piece
    (half / f.slope.hypot(1.0) > radius).then_some(Shot { speed: high, angle, time: f.time })
}

/// The slowest shot of all angles that the robot has
pub fn best(k: f64, distance: f64, height: f64, angles: [f64; 2], most: f64, half: f64, radius: f64) -> Option<Shot> {
    let steps = (((angles[1] - angles[0]).abs().to_degrees() / 2.0).ceil() as usize).max(1);
    (0..=steps)
        .filter_map(|i| aim(k, distance, height, angles[0] + (angles[1] - angles[0]) * i as f64 / steps as f64, most, half, radius))
        .min_by(|a, b| a.speed.total_cmp(&b.speed))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn without_air_the_flight_is_the_parabola() {
        let (v, a) = (8.0, 60f64.to_radians());
        let f = fall(0.0, v, a, 1.0).unwrap();
        let (vx, vz) = (v * a.cos(), v * a.sin());
        let t = (vz + (vz * vz - 2.0 * G).sqrt()) / G;
        assert!((f.time - t).abs() < 1e-4 && (f.distance - vx * t).abs() < 1e-4, "{f:?} {t}");
        assert!((f.slope - vx / (G * t - vz)).abs() < 0.01);
        assert!(fall(0.0, 4.0, a, 1.0).is_none(), "too slow to reach the height");
    }

    #[test]
    fn drag_makes_the_flight_shorter_as_calculated() {
        let k = drag(0.5, 0.075, 0.215);
        // Straight up: height = ln(1 + k v² / g) / 2k
        let exact = (1.0 + k * 100.0 / G).ln() / (2.0 * k);
        let (mut low, mut high) = (0.0, 10.0);
        for _ in 0..40 {
            let middle = (low + high) / 2.0;
            if fall(k, 10.0, std::f64::consts::FRAC_PI_2, middle).is_some() { low = middle } else { high = middle }
        }
        assert!((low - exact).abs() < 2e-3, "{low} {exact}");
        assert!(exact < 100.0 / (2.0 * G) * 0.97);
    }

    #[test]
    fn the_found_speed_hits_the_middle() {
        let k = drag(0.5, 0.075, 0.215);
        for distance in [1.5, 3.0, 5.0] {
            let s = best(k, distance, 1.3, [50f64.to_radians(), 75f64.to_radians()], 20.0, 0.45, 0.075).unwrap();
            assert!((fall(k, s.speed, s.angle, 1.3).unwrap().distance - distance).abs() < 0.01);
        }
        assert!(best(k, 5.0, 1.3, [1.0, 1.0], 6.0, 0.45, 0.075).is_none(), "too slow");
    }
}
