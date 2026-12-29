//! Flight of a piece: gravity and the drag of a sphere, without spin.

const G: f64 = 9.80665;
/// Dry air at 15 °C and sea level
const AIR: f64 = 1.225;
const STEP: f64 = 0.004;
/// Metres between a piece and the near edge of the opening: a wheel that is a little slow must not make it touch the edge,
/// where it stops the pieces behind it
const SPARE: f64 = 0.03;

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
            return Some(Fall { distance: x + (nx - x) * part, time: t + STEP * part, slope: -mx / mz, ahead: mx });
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
#[cfg(test)]
fn aim(k: f64, distance: f64, height: f64, angle: f64, most: f64, half: f64, radius: f64) -> Option<Shot> {
    let far = |speed| fall(k, speed, angle, height).map_or(0.0, |f| f.distance);
    if far(most) < distance {
        return None;
    }
    let (mut low, mut high) = (0.0, most);
    for _ in 0..30 {
        let middle = (low + high) / 2.0;
        if far(middle) < distance { low = middle } else { high = middle }
    }
    let f = fall(k, high, angle, height)?;
    // Distance between the near edge and the way of the middle of the piece
    clears(f.slope, f.ahead, half, radius).then_some(Shot { speed: high, angle, time: f.time })
}

/// The slowest shot of all angles that the robot has
#[cfg(test)]
fn best(k: f64, distance: f64, height: f64, angles: [f64; 2], most: f64, half: f64, radius: f64) -> Option<Shot> {
    let steps = (((angles[1] - angles[0]).abs().to_degrees() / 2.0).ceil() as usize).max(1);
    (0..=steps)
        .filter_map(|i| aim(k, distance, height, angles[0] + (angles[1] - angles[0]) * i as f64 / steps as f64, most, half, radius))
        .min_by(|a, b| a.speed.total_cmp(&b.speed))
}

/// Step of the speeds in `Table`, in m/s
const FINE: f64 = 0.25;

/// The flights at all angles and speeds of a robot, calculated once. A search in it needs no flight, so a robot can aim in
/// every step while it drives.
pub struct Table {
    /// What the flights belong to: drag, height, both angles, the highest speed, half of the opening, radius
    key: [f64; 7],
    /// For each angle: speed and flight, with the distance going up
    flights: Vec<(f64, Vec<(f64, Fall)>)>,
}

impl Table {
    pub fn new(k: f64, height: f64, angles: [f64; 2], most: f64, half: f64, radius: f64) -> Table {
        let steps = (((angles[1] - angles[0]).abs().to_degrees() / 2.0).ceil() as usize).max(1);
        let count = (most / FINE).ceil().max(1.0) as usize;
        let flights = (0..=steps)
            .map(|i| {
                let angle = angles[0] + (angles[1] - angles[0]) * i as f64 / steps as f64;
                // The slowest piece that gets up to the opening
                let (mut low, mut high) = (0.0, most);
                for _ in 0..12 {
                    let middle = (low + high) / 2.0;
                    if fall(k, middle, angle, height).is_none() { low = middle } else { high = middle }
                }
                let mut all: Vec<(f64, Fall)> = vec![];
                for n in 0..=count {
                    let speed = high + (most - high) * n as f64 / count as f64;
                    if let Some(f) = fall(k, speed, angle, height).filter(|f| all.last().is_none_or(|(_, l)| l.distance < f.distance)) {
                        all.push((speed, f));
                    }
                }
                (angle, all)
            })
            .collect();
        Table { key: [k, height, angles[0], angles[1], most, half, radius], flights }
    }

    /// The table for these numbers from `all`, or a new one. A robot that tilts while it drives goes through a few heights
    /// again and again; a step of 1 cm moves a shot less than the radius of a piece.
    pub fn of(all: &mut Vec<Table>, k: f64, height: f64, angles: [f64; 2], most: f64, half: f64, radius: f64) -> &Table {
        let height = (height * 100.0).round() / 100.0;
        let key = [k, height, angles[0], angles[1], most, half, radius];
        let i = all.iter().position(|t| t.key == key).unwrap_or_else(|| {
            if all.len() > 63 {
                all.remove(0);
            }
            all.push(Table::new(k, height, angles, most, half, radius));
            all.len() - 1
        });
        &all[i]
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

    #[test]
    fn the_table_gives_the_shots_of_the_search() {
        let k = drag(0.5, 0.075, 0.215);
        for angles in [[50f64.to_radians(), 80f64.to_radians()], [65f64.to_radians(); 2]] {
            let table = Table::new(k, 1.3, angles, 16.0, 0.45, 0.075);
            let mut all = vec![];
            for (height, count) in [(1.3, 1), (1.304, 1), (1.32, 2), (1.301, 2)] {
                Table::of(&mut all, k, height, angles, 16.0, 0.45, 0.075);
                assert_eq!(all.len(), count);
            }
            let mut both = 0;
            for i in 5..120 {
                let distance = i as f64 * 0.1;
                let (a, b) = (best(k, distance, 1.3, angles, 16.0, 0.45, 0.075), table.best(distance));
                // At the ends of the range one of them can have a shot more
                if let (Some(a), Some(b)) = (a, b) {
                    both += 1;
                    // Very near, a steeper angle can win: there the flights change fast from one speed to the next
                    assert!((a.speed - b.speed).abs() < if distance > 1.5 { 0.03 } else { 0.3 }, "{distance}: {a:?} {b:?}");
                    let lands = fall(k, b.speed, b.angle, 1.3).unwrap().distance;
                    assert!((lands - distance).abs() < 0.04, "{distance}: {lands}");
                }
            }
            assert!(both > 30, "{both}");
        }
    }
}
