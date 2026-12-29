//! The pieces in the robot as a pile: a small world in the coordinates of the robot, with the forces that a person who sits
//! in it would feel. The walls are straight and as high as needed; how many pieces fit is the capacity of the robot.

use rapier3d_f64::prelude::*;

/// A step for each two of the field
pub const STEP: f64 = 0.01;
/// Time from the floor or to the shooter that the window shows
const WAY: f64 = 0.18;
/// Share of the volume that loose balls fill
pub const PACKING: f64 = 0.6;

struct Ball {
    piece: usize,
    body: RigidBodyHandle,
    /// When it came in, and from where
    since: f64,
    from: Option<Vector>,
}

pub struct Hopper {
    world: PhysicsWorld,
    balls: Vec<Ball>,
    low: Vector,
    high: Vector,
    radius: f64,
    mass: f64,
    bounce: f64,
    /// Where pieces come in and where they go to the shooter
    inlet: Vector,
    outlet: Vector,
}

impl Hopper {
    pub fn new([low, high]: [[f64; 3]; 2], [radius, mass, bounce]: [f64; 3], inlet: [f64; 2], outlet: [f64; 2]) -> Hopper {
        let mut world = PhysicsWorld::new();
        world.integration_parameters.dt = STEP;
        // At least one ball has space
        let (mut a, mut b) = (Vector::from(low), Vector::from(high));
        for (l, h) in [(&mut a.x, &mut b.x), (&mut a.y, &mut b.y)] {
            let less = (2.2 * radius - (*h - *l)).max(0.0) / 2.0;
            (*l, *h) = (*l - less, *h + less);
        }
        let (middle, half) = ((a + b) / 2.0, (b - a) / 2.0);
        const T: f64 = 0.2;
        const TALL: f64 = 1.5;
        let mut wall = |at: Vector, size: Vector| {
            world.insert_collider(ColliderBuilder::cuboid(size.x, size.y, size.z).translation(at).friction(0.25).restitution(0.0), None);
        };
        wall(Vector::new(middle.x, middle.y, a.z - T), Vector::new(half.x + 2.0 * T, half.y + 2.0 * T, T));
        for s in [-1.0, 1.0] {
            wall(Vector::new(middle.x + s * (half.x + T), middle.y, a.z + TALL), Vector::new(T, half.y + 2.0 * T, TALL));
            wall(Vector::new(middle.x, middle.y + s * (half.y + T), a.z + TALL), Vector::new(half.x + 2.0 * T, T, TALL));
        }
        let inside = |[x, y]: [f64; 2]| Vector::new(x.clamp(a.x + radius * 1.05, b.x - radius * 1.05), y.clamp(a.y + radius * 1.05, b.y - radius * 1.05), a.z + radius * 1.05);
        Hopper { world, balls: vec![], low: a, high: b, radius, mass, bounce, inlet: inside(inlet), outlet: inside(outlet) }
    }

    /// Pieces that have space
    pub fn room([low, high]: [[f64; 3]; 2], radius: f64) -> usize {
        let volume: f64 = (0..3).map(|i| (high[i] - low[i]).max(0.0)).product();
        (volume * PACKING / (4.0 / 3.0 * std::f64::consts::PI * radius.powi(3))) as usize
    }

    pub fn len(&self) -> usize {
        self.balls.len()
    }

    pub fn is_empty(&self) -> bool {
        self.balls.is_empty()
    }

    fn at(&self, b: &Ball) -> Vector {
        self.world.bodies[b.body].translation()
    }

    /// A piece comes in at the intake, above what is there already. Without `from` it is somewhere in the box.
    pub fn add(&mut self, piece: usize, from: Option<Vector>, now: f64) {
        let r = self.radius;
        let mut at = self.inlet;
        if from.is_none() {
            // Rows from the floor up
            let n = self.balls.len();
            let fit = |l: f64, h: f64| (((h - l) / (2.1 * r)) as usize).max(1);
            let (nx, ny) = (fit(self.low.x, self.high.x), fit(self.low.y, self.high.y));
            let layer = n / (nx * ny);
            // Not exactly one above the other
            let shift = (layer % 2) as f64 * 0.1 * r;
            at = self.low + Vector::new(1.05 + 2.1 * (n / ny % nx) as f64, 1.05 + 2.1 * (n % ny) as f64, 1.05 + 2.1 * layer as f64) * r + Vector::new(shift, shift, 0.0);
        } else {
            // Along the opening, so they do not make a tower
            let across = (self.high - self.low) / 2.0 - Vector::new(r, r, 0.0) * 1.1;
            let share = [0.0, 0.6, -0.6, 0.3, -0.3][piece % 5];
            if (at.x - self.low.x).min(self.high.x - at.x) < (at.y - self.low.y).min(self.high.y - at.y) { at.y += share * across.y.max(0.0) } else { at.x += share * across.x.max(0.0) }
        }
        for _ in 0..40 {
            if self.balls.iter().all(|b| (self.at(b) - at).length() > 1.95 * r) {
                break;
            }
            at.z += 0.5 * r;
        }
        let into = (self.low + self.high) / 2.0 - at;
        let speed = if from.is_some() { Vector::new(into.x, into.y, 0.0).normalize_or_zero() * 1.2 } else { Vector::new(0.0, 0.0, 0.0) };
        let body = RigidBodyBuilder::dynamic().translation(at).linvel(speed).angular_damping(1.0).can_sleep(false);
        let shape = ColliderBuilder::ball(r).mass(self.mass).friction(0.35).restitution(self.bounce * 0.4);
        let (body, _) = self.world.insert(body, shape);
        self.balls.push(Ball { piece, body, since: now, from });
    }

    fn remove(&mut self, near: Vector) -> Option<usize> {
        let far = |b: &Ball| (self.at(b) - near).length();
        let i = (0..self.balls.len()).min_by(|a, b| far(&self.balls[*a]).total_cmp(&far(&self.balls[*b])))?;
        let b = self.balls.remove(i);
        self.world.remove_body(b.body);
        Some(b.piece)
    }

    /// The next piece for the shooter
    pub fn shoot(&mut self) -> Option<usize> {
        self.remove(self.outlet)
    }

    /// The next piece that goes out at the intake
    pub fn back(&mut self) -> Option<usize> {
        self.remove(self.inlet)
    }

    /// `down` is what the pieces feel in the robot, in m/s²; `spin` is the turn of the robot in rad/s
    pub fn step(&mut self, down: Vector, spin: f64, feeds: bool) {
        if self.balls.is_empty() {
            return;
        }
        self.world.gravity = down;
        for b in &self.balls {
            let body = &mut self.world.bodies[b.body];
            let at = body.translation();
            let mut pull = Vector::new(at.x, at.y, 0.0) * spin * spin;
            if feeds {
                // The belts and the rollers on the floor bring them to the shooter
                pull += Vector::new(self.outlet.x - at.x, self.outlet.y - at.y, 0.0).clamp_length_max(0.1) * 60.0;
            }
            body.reset_forces(false);
            body.add_force(pull * self.mass, true);
        }
        self.world.step();
        // A hard hit can push a piece into a wall
        for b in &self.balls {
            let body = &mut self.world.bodies[b.body];
            let at = body.translation();
            let r = self.radius * 0.5;
            let inside = Vector::new(at.x.clamp(self.low.x + r, self.high.x - r), at.y.clamp(self.low.y + r, self.high.y - r), at.z.clamp(self.low.z + r, self.low.z + 2.0));
            if (inside - at).length() > 1e-9 {
                body.set_translation(inside, true);
                body.set_linvel(Vector::new(0.0, 0.0, 0.0), true);
            }
        }
    }

    /// Places of the pieces in the coordinates of the robot
    pub fn places(&self, now: f64) -> impl Iterator<Item = (usize, Vector)> {
        self.balls.iter().map(move |b| {
            let at = self.at(b);
            let part = ((now - b.since) / WAY).clamp(0.0, 1.0);
            (b.piece, b.from.map_or(at, |from| from.lerp(at, part * part * (3.0 - 2.0 * part))))
        })
    }

    #[cfg(test)]
    pub fn high(&self) -> f64 {
        self.balls.iter().map(|b| self.at(b).z).fold(0.0, f64::max)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOWN: Vector = Vector::new(0.0, 0.0, -9.81);

    fn hopper(count: usize) -> Hopper {
        let mut h = Hopper::new([[-0.3, -0.3, 0.2], [0.3, 0.3, 0.5]], [0.075, 0.215, 0.5], [0.3, 0.0], [-0.2, 0.0]);
        for i in 0..count {
            h.add(i, Some(Vector::new(0.5, 0.0, 0.1)), 0.0);
            (0..8).for_each(|_| h.step(DOWN, 0.0, false));
        }
        (0..200).for_each(|_| h.step(DOWN, 0.0, false));
        h
    }

    #[test]
    fn pieces_lie_on_the_floor_and_then_on_each_other() {
        let few = hopper(6);
        assert!((few.high() - 0.275).abs() < 0.01, "one layer: {}", few.high());
        let many = hopper(30);
        assert!(many.high() > 0.37 && many.high() < 0.6, "{}", many.high());
        let all: Vec<Vector> = many.places(9.0).map(|(_, p)| p).collect();
        for (i, a) in all.iter().enumerate() {
            assert!(a.x.abs() < 0.24 && a.y.abs() < 0.24 && a.z > 0.26, "{a:?}");
            assert!(all[..i].iter().all(|b| (*a - *b).length() > 0.135), "they do not go through each other");
        }
    }

    #[test]
    fn they_go_to_the_back_when_the_robot_starts_and_to_the_shooter_when_it_feeds() {
        let middle = |h: &Hopper| h.places(9.0).map(|(_, p)| p.x).sum::<f64>() / h.len() as f64;
        let mut h = hopper(8);
        (0..60).for_each(|_| h.step(DOWN + Vector::new(-6.0, 0.0, 0.0), 0.0, false));
        assert!(middle(&h) < -0.05, "{}", middle(&h));
        (0..60).for_each(|_| h.step(DOWN + Vector::new(6.0, 0.0, 0.0), 0.0, false));
        assert!(middle(&h) > 0.05, "{}", middle(&h));
        (0..150).for_each(|_| h.step(DOWN, 0.0, true));
        assert!(middle(&h) < -0.05, "{}", middle(&h));
        assert!((0..8).all(|_| h.shoot().is_some()) && h.shoot().is_none(), "no piece stays behind");
    }

    #[test]
    fn the_room_comes_from_the_volume() {
        // 0.108 m³ at 60 % and 1.77 l for each ball
        assert_eq!(Hopper::room([[-0.3, -0.3, 0.2], [0.3, 0.3, 0.5]], 0.075), 36);
    }
}
