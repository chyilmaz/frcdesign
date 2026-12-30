//! Shafts, gears, chains and motors for the templates, and the base that every mechanism stands on.

use super::drive::{Chain, belt_steps, chain, chain_steps, pulley_steps, sprocket_kind};
use super::shop::*;
use super::*;
use frc_model::math::{add, Vec3, scale};
use frc_model::sketch::Segment;

pub const X: Vec3 = [1.0, 0.0, 0.0];
pub const Y: Vec3 = [0.0, 1.0, 0.0];
pub const Z: Vec3 = [0.0, 0.0, 1.0];
/// Plates that carry bearings and motors, 3/16 in
pub const T: f64 = 4.7625;
/// 1/8 in
pub const THIN: f64 = 3.175;
/// Across the flats of the usual shaft
pub const HEX: Bore = Bore::Hex { across_flats: 12.7 };
/// Round hole for a hex shaft that turns
pub const HEX_FREE: f64 = 15.5;
pub const BEARING_WIDTH: f64 = 7.95;
/// Diameter and thickness of its flange
pub const FLANGE: [f64; 2] = [31.2, 1.65];
/// Ring below the flange of a bearing that ends with its plate of [`T`]
pub const SHIM: f64 = BEARING_WIDTH - FLANGE[1] - T;
/// Head of a #10 socket screw
pub const HEAD: f64 = 4.826;
/// Space of screw heads on the inner side of a plate
pub const HEADS: f64 = HEAD + 1.0;
/// From the inner side of a motor plate to the middle of the chain or belt next to it
pub const LAYER: f64 = HEAD + 1.6 + 4.2;

pub fn motor_field(name: &'static str, start: &str) -> Field {
    let options = [("wcp-kraken-x60", "Kraken X60"), ("rev-neo-v1-1", "NEO V1.1"), ("ctre-falcon-500", "Falcon 500")];
    choice("motor", name, &options, start, "Only motors whose mounting holes are documented are in this list.")
}

/// The Z axis of an item to Y
pub fn on_y([x, z]: P, y: f64) -> Transform {
    lay([x, y, z], Y, X)
}

pub fn side_of(s: f64, y: f64, t: f64) -> f64 {
    (s * y).min(s * (y + t))
}

pub fn far([ax, az]: P, [bx, bz]: P) -> f64 {
    (ax - bx).hypot(az - bz)
}

/// Outline around circles, the first loop of a plate
pub fn band(circles: &[(P, f64)]) -> Vec<Vec<Segment>> {
    vec![around(circles)]
}

/// A powered shaft: motor, planetary gearbox, two sprockets and a chain
pub struct Unit<'a> {
    pub name: &'a str,
    pub motor: &'a str,
    pub stages: u32,
    /// The first item has the seat of the gearbox on its outer side
    pub plates: &'a [Item],
    /// 1 for the left side of the robot
    pub side: f64,
    /// Inner and outer side of the plates, as a distance from the middle
    pub y: [f64; 2],
    pub at: P,
    pub shaft: P,
    pub teeth: [u32; 2],
    /// Group that turns with the shaft
    pub turning: Group,
}

impl<'l> Shop<'l> {
    /// Plate across the Y axis, drawn as a person sees it from the right: X and Z. It starts at `y`.
    pub fn side_plate(&mut self, name: &str, loops: &[Vec<Segment>], t: f64, y: f64) -> Item {
        self.plate(name, loops, t, lay([0.0, y + t, 0.0], [0.0, -1.0, 0.0], X))
    }

    /// Flat part of several steps in the same direction as [`Shop::side_plate`]
    pub fn side_slab(&mut self, name: &str, steps: Vec<(&'static str, FeatureKind)>, t: f64, y: f64) -> Item {
        self.slab(name, ALU, steps, t, lay([0.0, y + t, 0.0], [0.0, -1.0, 0.0], X))
    }

    /// Plate across the X axis, drawn in Y and Z
    pub fn front_plate(&mut self, name: &str, loops: &[Vec<Segment>], t: f64, x: f64) -> Item {
        self.plate(name, loops, t, lay([x, 0.0, 0.0], X, Y))
    }

    pub fn flat_plate(&mut self, name: &str, loops: &[Vec<Segment>], t: f64, z: f64) -> Item {
        self.plate(name, loops, t, shift(0.0, 0.0, z))
    }

    /// 1/2 in hex shaft along Y
    pub fn shaft(&mut self, name: &str, at: P, [a, b]: [f64; 2]) -> Done<Item> {
        self.stock(name, "wcp-hex-shaft-1-2", b - a, on_y(at, a))
    }

    /// Bearing for a hex shaft on the side `s`. Its flange lies on the face that has the distance `y` from the middle:
    /// `out` is 1 for the face that looks away from the middle and -1 for the other one.
    pub fn bearing(&mut self, items: &[Item], at: P, s: f64, y: f64, out: f64) -> Done<Item> {
        self.seat(items, [at[0], s * y, at[1]], scale(Y, s * out), 0.0)
    }

    /// Bearing that does not stand out on the other side of a plate with the thickness [`T`]
    pub fn flush_bearing(&mut self, plate: Item, at: P, s: f64, y: f64, out: f64) -> Done<Item> {
        self.seat(&[plate], [at[0], s * y, at[1]], scale(Y, s * out), SHIM)
    }

    /// Bearing whose flange lies on the face at `p` with the normal `out`, or on a ring there
    pub fn seat(&mut self, items: &[Item], p: Vec3, out: Vec3, ring: f64) -> Done<Item> {
        for i in items {
            self.drill(*i, p, out, BEARING)?;
        }
        let x = frc_model::math::perpendicular(out);
        if ring > 0.0 {
            self.solid("Bearing ring", ALU, vec![("Ring", rod(up(0.0, 0.0, 0.0), FLANGE[0], ring, Bore::Round { diameter: BEARING }))], lay(p, out, x));
        }
        self.bought("Bearing", "wcp-bearing-1-2-hex", lay(add(p, scale(out, ring + FLANGE[1] - BEARING_WIDTH)), out, x))
    }

    /// Ring on a hex shaft along Y
    pub fn collar(&mut self, at: P, y: f64, length: f64) -> Item {
        self.solid("Shaft spacer", ALU, vec![("Ring", rod(up(0.0, 0.0, 0.0), 19.05, length, HEX))], on_y(at, y))
    }

    /// Round rod with threads in both ends between two side plates, whose inner sides are `y`
    pub fn rod(&mut self, name: &str, plates: [Item; 2], at: P, [a, b]: [f64; 2]) -> Done<Item> {
        let steps = vec![("Rod", rod(up(0.0, 0.0, 0.0), 12.7, b - a, Bore::Round { diameter: THREAD }))];
        let item = self.solid(name, ALU, steps, on_y(at, a));
        self.screw(&[plates[0]], [at[0], a, at[1]], [0.0, -1.0, 0.0], 19.0)?;
        self.screw(&[plates[1]], [at[0], b, at[1]], Y, 19.0)?;
        Ok(item)
    }

    /// Motor on the side of `items` that `seat` is on, with its body along Z of the seat. Uses holes with equal angles.
    pub fn motor(&mut self, name: &str, key: &str, items: &[Item], seat: Transform) -> Done<Item> {
        let c = self.component(key)?;
        let mount = c.mount().ok_or_else(|| format!("the mounting holes of {:?} are not documented", c.name))?;
        // Holes with equal distances that are free of the other holes of the plate
        let free = |a: f64| {
            let [x, y] = polar(mount.circle_mm / 2.0, a.to_radians());
            mount.angles_deg.iter().any(|b| (a - b).rem_euclid(360.0).abs() < 0.1) && items.iter().all(|i| !self.near_hole(*i, seat.point([x, y, 0.0]), HOLE / 2.0 + HEAD))
        };
        let even = |n: usize| mount.angles_deg.iter().map(|a| (0..n).map(|i| a + 360.0 * i as f64 / n as f64).collect::<Vec<_>>()).find(|l| l.iter().all(|a| free(*a)));
        let angles = even(4).or_else(|| even(3)).unwrap_or_else(|| mount.angles_deg.iter().copied().filter(|a| free(*a)).collect());
        need(angles.len() > 1, "The holes of the motor hit other holes. Choose another motor.")?;
        let z = seat.direction(Z);
        for i in items {
            self.drill(*i, seat.point([0.0; 3]), z, 19.25)?;
        }
        let item = self.powered(name, key, seat)?;
        for a in angles {
            let [x, y] = polar(mount.circle_mm / 2.0, a.to_radians());
            // An unknown depth: the shortest screw
            self.screw(items, seat.point([x, y, 0.0]), scale(z, -1.0), mount.depth_mm.unwrap_or(5.0))?;
        }
        Ok(item)
    }

    fn powered(&mut self, name: &str, key: &str, at: Transform) -> Done<Item> {
        let item = self.bought(name, key, at)?;
        self.motors.push(Powered { item, name: name.into(), key: key.into(), breaker: 40.0 });
        Ok(item)
    }

    /// Planetary gearbox with 5:1 in each stage, and the motor behind it. Gives the ratio.
    pub fn planetary(&mut self, name: &str, motor: &str, stages: u32, items: &[Item], seat: Transform) -> Done<f64> {
        let key = format!("rev-maxplanetary-{stages}-stage");
        let c = self.component(&key)?;
        let mount = c.mount().ok_or("the gearbox has no documented holes")?;
        let long = c.number("lengthMm").ok_or("the gearbox has no documented length")?;
        let z = seat.direction(Z);
        for i in items {
            self.drill(*i, seat.point([0.0; 3]), z, 19.25)?;
        }
        self.bought(&format!("{name} gearbox"), &key, seat)?;
        self.powered(&format!("{name} motor"), motor, seat.then_local(&shift(0.0, 0.0, long)))?;
        for [x, y] in mount.points() {
            self.screw(items, seat.point([x, y, 0.0]), scale(z, -1.0), mount.depth_mm.unwrap_or(9.0))?;
        }
        c.number("ratio").ok_or("the gearbox has no documented ratio".into())
    }

    /// Chain with its two sprockets on shafts along Y; `y` is the middle of the chain
    pub fn chain(&mut self, name: &str, c: Chain, teeth: [u32; 2], [a, b]: [P; 2], y: f64, turning: [Group; 2]) -> Done {
        let distance = far(a, b);
        let along = [(b[0] - a[0]) / distance, 0.0, (b[1] - a[1]) / distance];
        self.solid(&format!("{name} chain"), "steel", chain_steps(c, teeth, distance), lay([a[0], y, a[1]], [0.0, -1.0, 0.0], along));
        for i in 0..2 {
            let steps = vec![("Teeth", sprocket_kind(teeth[i], c, HEX, 0.0))];
            self.within(turning[i], |s| {
                let item = s.solid(&format!("Sprocket {}T", teeth[i]), ALU, steps, on_y([a, b][i], y - c.tooth / 2.0));
                s.color(item, "#4d5661");
            });
        }
        Ok(())
    }

    /// Belt with its two pulleys on shafts along Y; the belt runs from `y - width / 2` on
    pub fn belt(&mut self, name: &str, teeth: [u32; 2], [a, b]: [P; 2], y: f64, width: f64, bores: [Bore; 2], turning: [Group; 2]) -> Done {
        let (profile, back) = super::drive::belt("htd5");
        let distance = far(a, b);
        let along = [(b[0] - a[0]) / distance, 0.0, (b[1] - a[1]) / distance];
        let item = self.solid(&format!("{name} belt"), "rubber", belt_steps(profile, teeth, distance, back, width), lay([a[0], y + width / 2.0, a[1]], [0.0, -1.0, 0.0], along));
        self.color(item, "#20242a");
        for i in 0..2 {
            let (steps, total) = pulley_steps(profile, teeth[i], width, back + 0.4, 0.0, bores[i]);
            self.within(turning[i], |s| { s.solid(&format!("Pulley {}T", teeth[i]), ALU, steps, on_y([a, b][i], y - total / 2.0)); });
        }
        Ok(())
    }

    /// Gives the ratio from the motor to the shaft. The chain is on the inner side of the plate.
    pub fn unit(&mut self, u: &Unit) -> Done<f64> {
        let (s, c) = (u.side, chain("c25"));
        let out = scale(Y, s);
        let ratio = self.planetary(u.name, u.motor, u.stages, u.plates, lay([u.at[0], s * u.y[1], u.at[1]], out, X))?;
        let middle = u.y[0] - LAYER;
        // The shaft stands in the socket of the gearbox
        let ends = [s * (u.y[1] + 10.5), s * (middle - 6.0)];
        self.shaft(&format!("{} output shaft", u.name), u.at, [ends[0].min(ends[1]), ends[0].max(ends[1])])?;
        self.chain(u.name, c, u.teeth, [u.at, u.shaft], s * middle, [self.group, u.turning])?;
        Ok(ratio * u.teeth[1] as f64 / u.teeth[0] as f64)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn power(&mut self, name: &str, motor: &str, motors: u32, ratio: f64, limit: f64, joint: Option<usize>, kind: MechanismKind) {
        self.drives.push(Drive { name: name.into(), motor: motor.into(), motors, ratio, limit, joint, kind, sim: Value::Null });
    }
}

/// Distance of the shafts of a #25 chain near the wanted one
pub fn chain_far(teeth: [u32; 2], wanted: f64) -> Done<f64> {
    super::drive::chain_for(chain("c25").pitch, teeth, wanted).map(|c| c.1)
}

/// Two side plates above the base, on the inner sides of four posts
pub struct Cheeks {
    pub plates: [Item; 2],
    /// From the middle to the inner side of each plate
    pub y: f64,
}

impl Cheeks {
    /// Lowest place for a motor beside the plates
    pub fn lowest(deck: &Deck) -> f64 {
        Cheeks::posts_to(deck) + 35.0
    }

    fn posts_to(deck: &Deck) -> f64 {
        deck.clear.max(deck.top + 80.0)
    }

    pub fn new(shop: &mut Shop, deck: &Deck, name: &str, x: f64, circles: &[(P, f64)]) -> Done<Cheeks> {
        let top = Cheeks::posts_to(deck);
        let mut posts = vec![];
        for dx in [-45.0, 45.0] {
            posts.push((x + dx, deck.posts(shop, &format!("{name} post"), x + dx, top)?));
        }
        let heights = [deck.top + 18.0, top - 12.7];
        let mut all = circles.to_vec();
        all.extend(posts.iter().flat_map(|(x, _)| heights.map(|z| ([*x, z], 10.0))));
        let y = deck.inner() - T;
        let mut plates = [0; 2];
        for (i, s, side) in SIDES {
            plates[i] = shop.side_plate(&format!("{side} {name} side plate"), &band(&all), T, side_of(s, y, T));
            shop.called(plates[i], &format!("{}{} side plate", name[..1].to_uppercase(), &name[1..]));
            for (x, posts) in &posts {
                for z in heights {
                    shop.bolt(&[posts[i], plates[i]], [*x, s * y, z], scale(Y, s))?;
                }
            }
        }
        Ok(Cheeks { plates, y })
    }

    /// Round rods between the plates
    pub fn rods(&self, shop: &mut Shop, name: &str, at: &[P]) -> Done {
        for p in at {
            shop.rod(name, [self.plates[1], self.plates[0]], *p, [-self.y, self.y])?;
        }
        Ok(())
    }
}

/// Wheels on a shaft between two side plates, with a belt from a motor on each driven side
pub struct Row<'a> {
    pub name: &'a str,
    pub at: P,
    /// Direction from the shaft to the motor, and the wanted distance
    pub to_motor: P,
    pub motor: &'a str,
    pub motors: u32,
    /// Of the motor and of the shaft
    pub teeth: [u32; 2],
    pub wheel: &'a str,
    pub wheels: u32,
    /// Free space next to the side plates
    pub inset: f64,
}

/// Width of a pulley for the 9 mm belt with its flanges
const PULLEY_WIDTH: f64 = 13.0;

impl Row<'_> {
    pub fn motor_at(&self) -> Done<P> {
        let l = self.to_motor[0].hypot(self.to_motor[1]);
        let (profile, back) = super::drive::belt("htd5");
        let d = super::drive::belt_for(profile, self.teeth, l, 5, 2.0 * back + 2.0)?.1;
        Ok([self.at[0] + self.to_motor[0] / l * d, self.at[1] + self.to_motor[1] / l * d])
    }

    /// Group that turns, and the moment of inertia of the wheels in kg m²
    pub fn build(&self, shop: &mut Shop, c: &Cheeks) -> Done<(Group, f64)> {
        let base = shop.group;
        let motor_at = self.motor_at()?;
        let group = shop.body(base);
        shop.shaft(&format!("{} shaft", self.name), self.at, [-c.y - BEARING_WIDTH, c.y + BEARING_WIDTH])?;
        shop.group = base;
        for (i, s, side) in SIDES {
            shop.bearing(&[c.plates[i]], self.at, s, c.y + T, 1.0)?;
            if i < self.motors as usize {
                let name = if self.motors > 1 { format!("{side} {} motor", self.name.to_lowercase()) } else { format!("{} motor", self.name) };
                shop.motor(&name, self.motor, &[c.plates[i]], lay([motor_at[0], s * (c.y + T), motor_at[1]], scale(Y, s), X))?;
                let y = s * (c.y - self.inset - PULLEY_WIDTH / 2.0);
                shop.belt(self.name, self.teeth, [motor_at, self.at], y, 9.0, [Bore::Round { diameter: 8.0 }, HEX], [base, group])?;
            }
        }
        let wheel = shop.component(self.wheel)?;
        let (Some(crate::library::Shape::Wheel { diameter, width, .. }), Some(mass)) = (wheel.shape.clone(), wheel.mass_kg) else { return Err("the wheel has no documented size".into()) };
        let half = c.y - self.inset - PULLEY_WIDTH - 1.0;
        let n = self.wheels as f64;
        need(n * width <= 2.0 * half, "Number of wheels: they do not fit on the shaft")?;
        shop.group = group;
        let gap = if self.wheels > 1 { (2.0 * half - n * width) / (n - 1.0) } else { 0.0 };
        for i in 0..self.wheels {
            let y = if self.wheels > 1 { -half + i as f64 * (width + gap) } else { -width / 2.0 };
            shop.bought(&format!("{} wheel", self.name), self.wheel, on_y(self.at, y))?;
            if i + 1 < self.wheels && gap > 1.0 {
                shop.collar(self.at, y + width, gap);
            }
        }
        shop.group = base;
        Ok((group, n * mass * (diameter / 2000.0).powi(2) / 2.0))
    }

    pub fn ratio(&self) -> f64 {
        self.teeth[1] as f64 / self.teeth[0] as f64
    }
}

/// Two tubes along the robot that carry the mechanisms
#[derive(Clone, Debug)]
pub struct Deck {
    /// From the middle of the robot to the middle of each tube
    pub b: f64,
    /// Heights of the tubes
    pub low: f64,
    pub top: f64,
    /// Highest thing that lies between them
    pub middle: f64,
    /// From this height on the space beside the tubes is free
    pub clear: f64,
    pub x: [f64; 2],
    /// Left and right
    pub rails: [Item; 2],
    /// Outer ends of the frame along X, and the highest point there
    pub frame: [f64; 2],
}

pub const SIDES: [(usize, f64, &str); 2] = [(0, 1.0, "Left"), (1, -1.0, "Right")];

impl Deck {
    /// Own base with a cross tube at each end
    pub fn alone(shop: &mut Shop, b: f64, x: [f64; 2]) -> Done<Deck> {
        let low = 44.45;
        let wide = 2.0 * b + IN;
        let (z, mut rails) = (low + IN, [0; 2]);
        for (i, s, name) in SIDES {
            rails[i] = shop.beam(&format!("{name} base tube"), [2.0 * IN, IN], IN / 8.0, [x[0], s * b, z], X, Z, x[1] - x[0]);
            shop.called(rails[i], "Base tube 2x1");
        }
        for (end, at, name) in [(0, x[0] - 12.7, "Back cross tube"), (1, x[1] + 12.7, "Front cross tube")] {
            let cross = shop.beam(name, [2.0 * IN, IN], IN / 8.0, [at, -wide / 2.0, z], Y, Z, wide);
            shop.called(cross, "Cross tube 2x1");
            for r in rails {
                shop.butt(r, end, &[cross])?;
            }
        }
        Ok(Deck { b, low, top: low + 2.0 * IN, middle: low + 2.0 * IN, clear: low + 2.0 * IN + 80.0, x, rails, frame: [x[0] - IN, x[1] + IN] })
    }

    /// Inner side of the posts
    pub fn inner(&self) -> f64 {
        self.b + 12.7
    }

    pub fn outer(&self) -> f64 {
        self.b + 12.7 + IN
    }

    /// Tubes that stand on the outside of the base, from its lower side to `top`
    pub fn posts(&self, shop: &mut Shop, name: &str, x: f64, top: f64) -> Done<[Item; 2]> {
        if x - IN < self.x[0] + 20.0 || x + IN > self.x[1] - 20.0 {
            return Err("a mechanism does not fit on the base. Use a longer robot or a smaller mechanism.".into());
        }
        let mut out = [0; 2];
        for (i, s, side) in SIDES {
            let y = s * (self.b + IN);
            out[i] = shop.beam(&format!("{side} {name}"), [2.0 * IN, IN], IN / 8.0, [x, y, self.low], Z, X, top - self.low);
            shop.called(out[i], &format!("{}{} 2x1", name[..1].to_uppercase(), &name[1..]));
            for (dx, dz) in [(-12.7, 12.7), (12.7, 12.7), (-12.7, 38.1), (12.7, 38.1)] {
                shop.bolt(&[out[i], self.rails[i]], [x + dx, y, self.low + dz], scale(Y, s))?;
            }
        }
        Ok(out)
    }

    /// Tube between two posts at the height `z`
    pub fn tie(&self, shop: &mut Shop, posts: [Item; 2], x: f64, z: f64) -> Done<Item> {
        let tie = shop.beam("Cross tie", [2.0 * IN, IN], IN / 8.0, [x, -self.inner(), z], Y, X, 2.0 * self.inner());
        shop.butt(tie, 0, &[posts[1]])?;
        shop.butt(tie, 1, &[posts[0]])?;
        Ok(tie)
    }
}

/// Convex outline of a moving part in X and Z, turned by `angle` about the origin and moved to `at`
pub fn placed(outline: &[P], at: P, angle: f64) -> Vec<P> {
    let (s, c) = angle.to_radians().sin_cos();
    outline.iter().map(|[x, z]| [at[0] + x * c - z * s, at[1] + x * s + z * c]).collect()
}

/// Two convex outlines share a point
pub fn hits(a: &[P], b: &[P]) -> bool {
    let apart = |a: &[P], b: &[P]| {
        (0..a.len()).any(|i| {
            let (p, q) = (a[i], a[(i + 1) % a.len()]);
            let n = [q[1] - p[1], p[0] - q[0]];
            let on = |l: &[P]| l.iter().map(|r| r[0] * n[0] + r[1] * n[1]).fold([f64::MAX, f64::MIN], |[l, h], v| [l.min(v), h.max(v)]);
            let (a, b) = (on(a), on(b));
            a[1] < b[0] || b[1] < a[0]
        })
    };
    !apart(a, b) && !apart(b, a)
}

pub fn rect([x0, x1]: [f64; 2], [z0, z1]: [f64; 2]) -> Vec<P> {
    vec![[x0, z0], [x1, z0], [x1, z1], [x0, z1]]
}

/// The largest range of whole degrees inside of `wanted` that has 0 and where `free` is true
pub fn range_of(wanted: [f64; 2], free: impl Fn(f64) -> bool) -> [f64; 2] {
    let (mut low, mut high) = (0.0, 0.0);
    while low - 1.0 >= wanted[0] && free(low - 1.0) {
        low -= 1.0;
    }
    while high + 1.0 <= wanted[1] && free(high + 1.0) {
        high += 1.0;
    }
    [low, high]
}
