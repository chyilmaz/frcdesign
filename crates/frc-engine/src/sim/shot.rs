//! Flight of a piece: gravity, the drag of a sphere, and the Magnus force of its spin. The spin stays the same on the way.
//!
//! The lift of a spinning sphere is C = S / (2 S + 1) with S = ω r / v, a usual fit for balls in sports between S = 0.1 and 1.
//! Nobody published one for the pieces of FRC, so the numbers of a shot are near and not exact.

use frc_model::math::{Vec3, cross, length, scale};

const G: f64 = 9.80665;
/// Dry air at 15 °C and sea level
const AIR: f64 = 1.225;
const STEP: f64 = 0.004;
/// Metres between a piece and the near edge of the opening: a wheel that is a little slow must not make it touch the edge,
/// where it stops the pieces behind it
const SPARE: f64 = 0.03;

/// What the air does with a piece, for each (m/s)²
#[derive(Clone, Copy, Debug, Default)]
pub struct Air {
    drag: f64,
    lift: f64,
    radius: f64,
    /// rad/s of backspin for each m/s of the shot
    pub spin: f64,
}

impl Air {
    /// `transfer` is the speed of the piece for the speed at the rim of the wheel: a piece that rolls between a wheel and a
    /// fixed hood spins as much as it can, and two equal wheels give no spin
    pub fn new(coefficient: f64, radius: f64, mass: f64, transfer: f64) -> Air {
        let lift = 0.5 * AIR * std::f64::consts::PI * radius * radius / mass;
        Air { drag: coefficient * lift, lift, radius, spin: (1.0 / transfer.max(0.1) - 1.0) / radius }
    }

    /// m/s² of drag and of the Magnus force
    pub fn forces(&self, v: Vec3, spin: Vec3) -> [Vec3; 2] {
        let speed = length(v);
        let turn = length(spin);
        let s = turn * self.radius / speed.max(1e-6);
        let lift = if turn > 1e-6 { self.lift * s / (2.0 * s + 1.0) * speed / turn } else { 0.0 };
        [scale(v, -self.drag * speed), scale(cross(spin, v), lift)]
    }

    /// Backspin of a shot
    pub fn backspin(&self, way: Vec3, speed: f64) -> Vec3 {
        let flat = way[0].hypot(way[1]).max(1e-9);
        [way[1] / flat * self.spin * speed, -way[0] / flat * self.spin * speed, 0.0]
    }

    /// In the plane of the flight, with `w` rad/s of backspin
    fn flat(&self, [x, z]: [f64; 2], w: f64) -> [f64; 2] {
        let speed = x.hypot(z);
        let s = w * self.radius / speed.max(1e-6);
        let lift = self.lift * s / (2.0 * s + 1.0) * speed;
        [-self.drag * speed * x - lift * z, -G - self.drag * speed * z + lift * x]
    }

    /// Places of a free flight each `every` seconds, until it is below `floor`
    pub fn way(&self, mut at: Vec3, mut v: Vec3, spin: Vec3, floor: f64, every: f64) -> Vec<Vec3> {
        let mut out = vec![at];
        let steps = (every / STEP).round().max(1.0) as usize;
        for i in 1..1500 {
            let [d, m] = self.forces(v, spin);
            let a = [d[0] + m[0], d[1] + m[1], d[2] + m[2] - G];
            at = std::array::from_fn(|i| at[i] + (v[i] + a[i] * STEP / 2.0) * STEP);
            v = std::array::from_fn(|i| v[i] + a[i] * STEP);
            let low = at[2] < floor && v[2] < 0.0;
            if i % steps == 0 || low {
                out.push(at);
            }
            if low {
                break;
            }
        }
        out
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Fall {
    pub distance: f64,
    pub time: f64,
    /// Horizontal metres for one metre down
    pub slope: f64,
    /// Horizontal speed at that moment
    pub ahead: f64,
}

/// The piece passes above the near edge of an opening when it comes down in its middle. The way is a curve: near its top it
/// is much lower at the edge than a straight line would be.
fn clears(slope: f64, ahead: f64, half: f64, radius: f64) -> bool {
    // The corners of a hexagon are further out than its sides
    let out = half * 1.15;
    let bend = G / (ahead * ahead);
    let above = out / slope - bend * out * out / 2.0;
    above > (radius + SPARE) * (1.0 / slope - bend * out).hypot(1.0)
}

/// Where a piece comes down through a height above its start
pub fn fall(air: &Air, speed: f64, angle: f64, height: f64) -> Option<Fall> {
    let (mut x, mut z, mut vx, mut vz, mut t) = (0.0, 0.0, speed * angle.cos(), speed * angle.sin(), 0.0);
    let w = air.spin * speed;
    while t < 6.0 {
        // The middle of the step gives the second order
        let half = air.flat([vx, vz], w);
        let (mx, mz) = (vx + half[0] * STEP / 2.0, vz + half[1] * STEP / 2.0);
        let a = air.flat([mx, mz], w);
        let (nx, nz) = (x + mx * STEP, z + mz * STEP);
        if z >= height && nz < height {
            let part = (z - height) / (z - nz);
            return Some(Fall { distance: x + (nx - x) * part, time: t + STEP * part, slope: -mx / mz, ahead: mx });
        }
        if nz < height && mz < 0.0 {
            return None;
        }
        (x, z, vx, vz, t) = (nx, nz, vx + a[0] * STEP, vz + a[1] * STEP, t + STEP);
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
#[cfg(test)]
fn aim(air: &Air, distance: f64, height: f64, angle: f64, most: f64, half: f64, radius: f64) -> Option<Shot> {
    let far = |speed| fall(air, speed, angle, height).map_or(0.0, |f| f.distance);
    if far(most) < distance {
        return None;
    }
    let (mut low, mut high) = (0.0, most);
    for _ in 0..30 {
        let middle = (low + high) / 2.0;
        if far(middle) < distance { low = middle } else { high = middle }
    }
    let f = fall(air, high, angle, height)?;
    // Distance between the near edge and the way of the middle of the piece
    clears(f.slope, f.ahead, half, radius).then_some(Shot { speed: high, angle, time: f.time })
}

/// The slowest shot of all angles that the robot has
#[cfg(test)]
fn best(air: &Air, distance: f64, height: f64, angles: [f64; 2], most: f64, half: f64, radius: f64) -> Option<Shot> {
    let steps = (((angles[1] - angles[0]).abs().to_degrees() / 2.0).ceil() as usize).max(1);
    (0..=steps)
        .filter_map(|i| aim(air, distance, height, angles[0] + (angles[1] - angles[0]) * i as f64 / steps as f64, most, half, radius))
        .min_by(|a, b| a.speed.total_cmp(&b.speed))
}

/// Step of the speeds in `Table`, in m/s
const FINE: f64 = 0.25;

/// The flights at all angles and speeds of a robot, calculated once. A search in it needs no flight, so a robot can aim in
/// every step while it drives.
pub struct Table {
    /// What the flights belong to: height, both angles, the highest speed, half of the opening, radius
    key: [f64; 6],
    /// For each angle: speed and flight, with the distance going up
    flights: Vec<(f64, Vec<(f64, Fall)>)>,
}

impl Table {
    pub fn new(air: &Air, height: f64, angles: [f64; 2], most: f64, half: f64, radius: f64) -> Table {
        let steps = (((angles[1] - angles[0]).abs().to_degrees() / 2.0).ceil() as usize).max(1);
        let count = (most / FINE).ceil().max(1.0) as usize;
        let flights = (0..=steps)
            .map(|i| {
                let angle = angles[0] + (angles[1] - angles[0]) * i as f64 / steps as f64;
                // The slowest piece that gets up to the opening
                let (mut low, mut high) = (0.0, most);
                for _ in 0..12 {
                    let middle = (low + high) / 2.0;
                    if fall(air, middle, angle, height).is_none() { low = middle } else { high = middle }
                }
                let mut all: Vec<(f64, Fall)> = vec![];
                for n in 0..=count {
                    let speed = high + (most - high) * n as f64 / count as f64;
                    if let Some(f) = fall(air, speed, angle, height).filter(|f| all.last().is_none_or(|(_, l)| l.distance < f.distance)) {
                        all.push((speed, f));
                    }
                }
                (angle, all)
            })
            .collect();
        Table { key: [height, angles[0], angles[1], most, half, radius], flights }
    }

    /// The table for these numbers from `all`, or a new one. A robot that tilts while it drives goes through a few heights
    /// again and again; a step of 1 cm moves a shot less than the radius of a piece.
    pub fn of<'a>(all: &'a mut Vec<Table>, air: &Air, height: f64, angles: [f64; 2], most: f64, half: f64, radius: f64) -> &'a Table {
        let height = (height * 100.0).round() / 100.0;
        let key = [height, angles[0], angles[1], most, half, radius];
        let i = all.iter().position(|t| t.key == key).unwrap_or_else(|| {
            if all.len() > 63 {
                all.remove(0);
            }
            all.push(Table::new(air, height, angles, most, half, radius));
            all.len() - 1
        });
        &all[i]
    }

    /// % that the speed of a shot can be wrong before the piece misses the opening
    pub fn spare(&self, distance: f64, shot: &Shot) -> f64 {
        let [.., half, radius] = self.key;
        let Some((_, all)) = self.flights.iter().find(|(a, _)| *a == shot.angle) else { return 0.0 };
        let i = all.partition_point(|(_, f)| f.distance < distance).clamp(1, all.len().max(2) - 1);
        let ((v0, a), (v1, b)) = (all[i - 1], all[i]);
        (half - radius).max(0.0) * (v1 - v0) / (b.distance - a.distance).max(1e-9) / shot.speed * 100.0
    }

    /// The slowest shot of all angles that the robot has
    pub fn best(&self, distance: f64) -> Option<Shot> {
        let [.., half, radius] = self.key;
        let one = |(angle, all): &(f64, Vec<(f64, Fall)>)| {
            let i = all.partition_point(|(_, f)| f.distance < distance);
            let (speed, b) = all.get(i)?;
            // Nearer than the slowest flight that gets up to the opening
            let (before, a) = all.get(i.checked_sub(1)?)?;
            let part = (distance - a.distance) / (b.distance - a.distance);
            let mix = |a: f64, b: f64| a + (b - a) * part;
            clears(mix(a.slope, b.slope), mix(a.ahead, b.ahead), half, radius).then_some(Shot { speed: mix(*before, *speed), angle: *angle, time: mix(a.time, b.time) })
        };
        self.flights.iter().filter_map(one).min_by(|a, b| a.speed.total_cmp(&b.speed))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn without_air_the_flight_is_the_parabola() {
        let (v, a) = (8.0, 60f64.to_radians());
        let f = fall(&Air::default(), v, a, 1.0).unwrap();
        let (vx, vz) = (v * a.cos(), v * a.sin());
        let t = (vz + (vz * vz - 2.0 * G).sqrt()) / G;
        assert!((f.time - t).abs() < 1e-4 && (f.distance - vx * t).abs() < 1e-4, "{f:?} {t}");
        assert!((f.slope - vx / (G * t - vz)).abs() < 0.01);
        assert!(fall(&Air::default(), 4.0, a, 1.0).is_none(), "too slow to reach the height");
    }

    #[test]
    fn drag_makes_the_flight_shorter_as_calculated() {
        let air = &Air::new(0.5, 0.075, 0.215, 1.0);
        // Straight up: height = ln(1 + k v² / g) / 2k
        let exact = (1.0 + air.drag * 100.0 / G).ln() / (2.0 * air.drag);
        let (mut low, mut high) = (0.0, 10.0);
        for _ in 0..40 {
            let middle = (low + high) / 2.0;
            if fall(air, 10.0, std::f64::consts::FRAC_PI_2, middle).is_some() { low = middle } else { high = middle }
        }
        assert!((low - exact).abs() < 2e-3, "{low} {exact}");
        assert!(exact < 100.0 / (2.0 * G) * 0.97);
    }

    #[test]
    fn backspin_lifts_the_piece() {
        let (plain, spun) = (Air::new(0.5, 0.075, 0.215, 1.0), Air::new(0.5, 0.075, 0.215, 0.5));
        assert_eq!(plain.spin, 0.0);
        // It rolls on the hood: the rim has twice the speed of the piece
        assert!((spun.spin * 0.075 - 1.0).abs() < 1e-9);
        let (v, w) = ([8.0, 0.0, 0.0], spun.backspin([1.0, 0.0, 0.0], 8.0));
        let [drag, lift] = spun.forces(v, w);
        // C = 1/3 at S = 1, against 0.5 of the drag
        assert!(lift[2] > 0.0 && (lift[2] / -drag[0] - 2.0 / 3.0).abs() < 1e-9 && lift[0].abs() < 1e-9, "{drag:?} {lift:?}");
        let far = |a: &Air| fall(a, 9.0, 0.9, 1.0).unwrap();
        assert!(far(&spun).time > far(&plain).time * 1.05);
        let way = spun.way([0.0; 3], [9.0 * 0.9f64.cos(), 0.0, 9.0 * 0.9f64.sin()], spun.backspin([1.0, 0.0, 1.0], 9.0), 1.0, 0.02);
        assert!((way.last().unwrap()[0] - far(&spun).distance).abs() < 0.06, "{:?} {:?}", way.last(), far(&spun));
    }

    #[test]
    fn the_found_speed_hits_the_middle() {
        let air = &Air::new(0.5, 0.075, 0.215, 1.0);
        for distance in [1.5, 3.0, 5.0] {
            let s = best(air, distance, 1.3, [50f64.to_radians(), 75f64.to_radians()], 20.0, 0.45, 0.075).unwrap();
            assert!((fall(air, s.speed, s.angle, 1.3).unwrap().distance - distance).abs() < 0.01);
        }
        assert!(best(air, 5.0, 1.3, [1.0, 1.0], 6.0, 0.45, 0.075).is_none(), "too slow");
    }

    #[test]
    fn the_table_gives_the_shots_of_the_search() {
        let air = &Air::new(0.5, 0.075, 0.215, 1.0);
        for angles in [[50f64.to_radians(), 80f64.to_radians()], [65f64.to_radians(); 2]] {
            let table = Table::new(air, 1.3, angles, 16.0, 0.45, 0.075);
            let mut all = vec![];
            for (height, count) in [(1.3, 1), (1.304, 1), (1.32, 2), (1.301, 2)] {
                Table::of(&mut all, air, height, angles, 16.0, 0.45, 0.075);
                assert_eq!(all.len(), count);
            }
            let mut both = 0;
            for i in 5..120 {
                let distance = i as f64 * 0.1;
                let (a, b) = (best(air, distance, 1.3, angles, 16.0, 0.45, 0.075), table.best(distance));
                // At the ends of the range one of them can have a shot more
                if let (Some(a), Some(b)) = (a, b) {
                    both += 1;
                    // Very near, a steeper angle can win: there the flights change fast from one speed to the next
                    assert!((a.speed - b.speed).abs() < if distance > 1.5 { 0.03 } else { 0.3 }, "{distance}: {a:?} {b:?}");
                    let lands = fall(air, b.speed, b.angle, 1.3).unwrap().distance;
                    assert!((lands - distance).abs() < 0.04, "{distance}: {lands}");
                }
            }
            assert!(both > 30, "{both}");
        }
    }
}
