//! Shooters, a turret and a conveyor for game pieces.

use super::drive::gear_kind;
use super::mech::*;
use super::shop::*;
use super::*;
use frc_model::math::scale;
use frc_model::sketch::Segment;
use std::f64::consts::PI;

const GROUP: &str = "Shooters and conveyors";
const WHEEL: &str = "ttb-squish-4in";
const R: f64 = 50.8;
/// How much the wheels press the game piece
const SQUEEZE: f64 = 10.0;

pub(super) fn defs() -> Vec<Def> {
    let t = |id, name, about, fields, build| Def { id, class: "template", group: GROUP, name, about, fields, single: false, presets: vec![], build };
    let common = |most: f64| vec![
        mm("width", "Width inside of the base", [180.0, 400.0], 260.0, "Between the two base tubes. The space for the game piece is about 10 mm narrower."),
        mm("piece", "Diameter of the game piece", [80.0, most], 150.0, "The FUEL of 2026 has 5.91 in. The wheels press it by 10 mm."),
        count("wheels", "Wheels on each shaft", [2, 5], 3, "Soft wheels of 4 in."),
        motor_field("Motor", "wcp-kraken-x60"),
        count("motor_teeth", "Teeth of the pulley on the motor", [18, 36], 24, "More teeth here make the wheels faster."),
        count("wheel_teeth", "Teeth of the pulley on the wheels", [18, 36], 24, "Fewer teeth here make the wheels faster."),
        number("rpm", "Speed of the wheels", "rpm", [500.0, 6000.0], 3500.0, "For the calculation of the time to speed up."),
    ];
    let with = |mut a: Vec<Field>, b: Vec<Field>| { a.extend(b); a };
    let motors = || count("motors", "Motors on each shaft", [1, 2], 1, "The second one is on the right side.");
    vec![
        t("shooter_hood", "Shooter with one wheel shaft and a hood", "The game piece rolls between the wheels and a fixed hood.", with(common(220.0), vec![
            motors(), deg("angle", "Angle of the shot", [20.0, 70.0], 50.0, "From the horizontal."),
        ]), fixed_alone),
        t("shooter_turning_hood", "Shooter with a hood that turns", "A gear on each side turns the hood, so the angle of the shot can change.", with(common(200.0), vec![
            deg("angle", "Lowest angle of the shot", [15.0, 45.0], 35.0, "From the horizontal."), deg("change", "Change of the angle", [10.0, 35.0], 30.0, "How far the hood turns."),
        ]), turning_alone),
        t("shooter_two", "Shooter with two wheel shafts", "The game piece goes between two rows of wheels. A difference of the speeds gives it a spin.", with(common(260.0), vec![
            deg("angle", "Angle of the shot", [0.0, 60.0], 35.0, "From the horizontal."),
        ]), two_alone),
        t("turret", "Turret", "A plate on a large ring that turns another mechanism.", vec![
            mm("width", "Width inside of the base", [200.0, 400.0], 260.0, "Between the two base tubes."),
            mm("height", "Height of the ring", [250.0, 600.0], 300.0, "Above the floor."),
            deg("turn", "Turn to each side", [30.0, 170.0], 170.0, "More than 170° needs a guide for the cables."),
            motor_field("Motor", "rev-neo-v1-1"),
            number("load", "Mass on the turret", "kg", [0.5, 15.0], 5.0, "The mechanism on it, for the calculation."),
        ], turret_alone),
        t("indexer", "Conveyor", "Belts on two rollers that bring the game pieces to the shooter.", vec![
            mm("width", "Width inside of the base", [180.0, 400.0], 260.0, "Between the two base tubes."),
            mm("length", "Distance of the rollers", [200.0, 600.0], 320.0, "Between the middles of both rollers."),
            deg("slope", "Slope", [0.0, 50.0], 15.0, "The front is higher."),
            count("belts", "Number of belts", [2, 5], 3, "Flat belts of 25 mm."),
            motor_field("Motor", "rev-neo-v1-1"),
        ], indexer_alone),
    ]
}

pub struct Shot<'a> {
    pub piece: f64,
    pub wheels: u32,
    pub motor: &'a str,
    pub motors: u32,
    pub teeth: [u32; 2],
    pub rpm: f64,
    pub angle: f64,
}

impl<'a> Shot<'a> {
    fn row(&self, name: &'a str, at: P, to_motor: P, inset: f64) -> Row<'a> {
        Row { name, at, to_motor, motor: self.motor, motors: self.motors, teeth: self.teeth, wheel: WHEEL, wheels: self.wheels, inset }
    }

    fn check(&self) -> Done {
        need(self.teeth[1] as f64 / self.teeth[0] as f64 <= 2.0, "Teeth of the pulley on the wheels: use at most two times the teeth of the motor")
    }

    fn power(&self, shop: &mut Shop, row: &Row, (group, inertia): (Group, f64), base: Group, turn: f64) {
        let j = shop.joint(row.name, JointKind::Revolute, base, group, [row.at[0], 0.0, row.at[1]], scale(Y, turn), None);
        shop.power(row.name, self.motor, self.motors, row.ratio(), 60.0, Some(j), MechanismKind::Flywheel { inertia_kg_m2: inertia, target_rpm: self.rpm });
    }

    fn tell(&self, shop: &mut Shop) {
        let speed = self.rpm / 60.0 * PI * 2.0 * R / 1000.0;
        shop.tell("Speed of the surface", speed, "m/s");
        shop.tell("Ratio", self.teeth[1] as f64 / self.teeth[0] as f64, ": 1");
    }
}

fn on([x, z]: P, r: f64, deg: f64) -> P {
    let [a, b] = polar(r, deg.to_radians());
    [x + a, z + b]
}

/// A gear whose first tooth is at the angle `a`
pub(super) fn turned(mut gear: FeatureKind, a: f64) -> FeatureKind {
    if let FeatureKind::Gear { frame, .. } = &mut gear {
        frame.x = [a.cos(), a.sin(), 0.0];
    }
    gear
}

/// Bent sheet from the angle `a` to `b` around a shaft
fn sheet(at: P, r: f64, t: f64, a: f64, b: f64) -> Vec<Segment> {
    let m = (a + b) / 2.0;
    vec![
        Segment::Arc { from: on(at, r + t, a), mid: on(at, r + t, m), to: on(at, r + t, b) }, Segment::Line { from: on(at, r + t, b), to: on(at, r, b) },
        Segment::Arc { from: on(at, r, b), mid: on(at, r, m), to: on(at, r, a) }, Segment::Line { from: on(at, r, a), to: on(at, r + t, a) },
    ]
}

const SHEET: f64 = 3.175;
const ROD: f64 = 6.35;

/// `x` is the middle of the posts and of the wheels
pub fn fixed(shop: &mut Shop, deck: &Deck, x: f64, s: &Shot) -> Done {
    s.check()?;
    let base = shop.group;
    let r = R + s.piece - SQUEEZE;
    const FEED: f64 = 212.0;
    let low = (r + SHEET + 2.0 * ROD) * -FEED.to_radians().sin();
    let at = [x, (Cheeks::lowest(deck) + 1.0).max(deck.middle + low + 6.0)];
    let row = s.row("Shooter", at, [120.0, 0.0], HEADS);
    let (from, to) = (90.0 + s.angle, FEED);
    let rods: Vec<P> = [from + 5.0, (from + to) / 2.0, to - 5.0].map(|a| on(at, r + SHEET + ROD + 0.05, a)).to_vec();
    let mut circles = vec![(at, 24.0), (row.motor_at()?, 38.0)];
    circles.extend(rods.iter().map(|p| (*p, 11.0)));
    let c = Cheeks::new(shop, deck, "shooter", x, &circles)?;
    let hood = shop.solid("Hood", "polycarbonate", vec![("Sheet", extrude(up(0.0, 0.0, 0.0), sketch(&[sheet(at, r, SHEET, from, to)]), 2.0 * c.y, Mode::Add))], lay([0.0, c.y, 0.0], [0.0, -1.0, 0.0], X));
    shop.color(hood, "#a9c8de");
    c.rods(shop, "Hood rod", &rods)?;
    let turning = row.build(shop, &c)?;
    s.power(shop, &row, turning, base, 1.0);
    shop.note("The hood is fixed to its rods with rivets, which are not drawn.");
    s.tell(shop);
    Ok(())
}

/// The hood turns by `change` degrees from the lowest angle
pub fn turning(shop: &mut Shop, deck: &Deck, x: f64, s: &Shot, change: f64) -> Done {
    s.check()?;
    let base = shop.group;
    const M: f64 = 2.0;
    const PINION: u32 = 20;
    /// Direction of the small gear from the wheels
    const AT: f64 = 172.0;
    let r = R + s.piece - SQUEEZE;
    let teeth = ((r + SHEET + 2.0 * ROD + 12.0) / (M / 2.0)).ceil() as u32;
    let big = M * teeth as f64 / 2.0;
    let (from, to) = (90.0 + s.angle, 200.0);
    let deep = (big + M) * -(to + 6.0 + change).to_radians().sin() + 4.0;
    // The gear goes over the nuts of the posts too
    let at = [x, (Cheeks::lowest(deck) + 30.0).max(deck.middle + deep + 6.0)];
    // Beside the plates the heads, then the gear, then the bearing
    let gear_y = HEADS + 0.4;
    const GEAR: f64 = 6.35;
    let row = s.row("Shooter", at, [120.0, 0.0], gear_y + BEARING_WIDTH + 1.0);
    let small = on(at, big + M * PINION as f64 / 2.0 + 0.1, AT);
    let rods = [on(at, big + 16.0, 145.0), on(at, big + 16.0, 205.0), [x + 70.0, at[1] + 60.0]];
    let mut circles = vec![(at, 24.0), (row.motor_at()?, 38.0), (small, 38.0)];
    circles.extend(rods.iter().map(|p| (*p, 11.0)));
    let c = Cheeks::new(shop, deck, "shooter", x, &circles)?;
    c.rods(shop, "Cross rod", &rods[..2])?;
    let wheel_group = row.build(shop, &c)?;

    // Directions in the plate coordinates: X to the front and Z up. The large gear is drawn so that it fits to the small one.
    let phase = super::chassis::mesh(PINION, teeth, 0.0, (AT - 180.0).to_radians(), false);
    let hood = shop.body(base);
    let y = c.y - gear_y - GEAR;
    let mut sides = [0; 2];
    // Everything of the gear that is not beside the hood goes
    let (a, b) = (from - 6.0, to + 6.0);
    let rest = sheet([0.0, 0.0], 26.0, big + 20.0, b, a + 360.0);
    for (i, s, side) in SIDES {
        let steps = vec![("Teeth", turned(gear_kind(teeth, (M, 20.0), GEAR, 0.15, Bore::Round { diameter: BEARING }, 0.0), phase)), ("Free side", extrude(up(0.0, 0.0, -1.0), sketch(std::slice::from_ref(&rest)), GEAR + 2.0, Mode::Cut))];
        sides[i] = shop.side_slab(&format!("{side} hood gear"), steps, GEAR, side_of(s, y, GEAR));
        shop.called(sides[i], "Hood gear");
        shop.material(sides[i], "acetal");
    }
    // The gears are drawn around the shaft
    for i in sides {
        shop.shift_by(i, [at[0], 0.0, at[1]]);
    }
    for (_, s, _) in SIDES {
        shop.bought("Bearing", "wcp-bearing-1-2-hex", on_y(at, side_of(s, c.y - gear_y - BEARING_WIDTH, BEARING_WIDTH)))?;
    }
    let sheet_item = shop.solid("Hood", "polycarbonate", vec![("Sheet", extrude(up(0.0, 0.0, 0.0), sketch(&[sheet(at, r, SHEET, from, to)]), 2.0 * y, Mode::Add))], lay([0.0, y, 0.0], [0.0, -1.0, 0.0], X));
    shop.color(sheet_item, "#a9c8de");
    for a in [from + 4.0, (from + to) / 2.0, to - 4.0] {
        shop.rod("Hood rod", [sides[1], sides[0]], on(at, r + SHEET + ROD + 0.05, a), [-y, y])?;
    }

    // Small gears on a shaft with its own gearbox
    shop.group = base;
    let ratio = shop.planetary("Hood", s.motor, 2, &[c.plates[0]], lay([small[0], c.y + T, small[1]], Y, X))?;
    shop.bearing(&[c.plates[1]], small, -c.y - BEARING_WIDTH)?;
    let turn = shop.body(base);
    shop.shaft("Hood shaft", small, [-c.y - BEARING_WIDTH, c.y + T + 10.5])?;
    for (_, s, _) in SIDES {
        let g = shop.side_slab("Hood drive gear", vec![("Teeth", gear_kind(PINION, (M, 20.0), GEAR, 0.15, HEX, 0.0))], GEAR, side_of(s, y, GEAR));
        shop.shift_by(g, [small[0], 0.0, small[1]]);
    }
    let total = ratio * teeth as f64 / PINION as f64;
    let j = shop.joint("Hood", JointKind::Revolute, base, hood, [at[0], 0.0, at[1]], super::arms::LIFT, Some([0.0, change]));
    let d = shop.joint("Hood drive", JointKind::Revolute, base, turn, [small[0], 0.0, small[1]], super::arms::LIFT, None);
    shop.follow(d, j, -(teeth as f64) / PINION as f64);
    shop.power("Hood", s.motor, 1, total, 20.0, Some(j), MechanismKind::Arm { cg_distance_mm: r, load_kg: 1.5, from_deg: from, to_deg: from + change });
    s.power(shop, &row, wheel_group, base, 1.0);
    shop.note("The hood is fixed to its rods with rivets, which are not drawn.");
    s.tell(shop);
    shop.tell("Ratio of the hood", total, ": 1");
    Ok(())
}

pub fn two(shop: &mut Shop, deck: &Deck, x: f64, s: &Shot) -> Done {
    s.check()?;
    let base = shop.group;
    let half = (s.piece - SQUEEZE) / 2.0 + R;
    let (sin, cos) = s.angle.to_radians().sin_cos();
    let ahead = [120.0 * cos, 120.0 * sin];
    let mut z = Cheeks::lowest(deck) + 1.0 + half * cos;
    // The wheels need their place above the base
    z = z.max(deck.middle + R + 6.0 + half * cos);
    let rows = [("Lower shooter shaft", [x + half * sin, z - half * cos], -1.0), ("Upper shooter shaft", [x - half * sin, z + half * cos], 1.0)].map(|(n, at, turn)| (s.row(n, at, ahead, HEADS), turn));
    let back = |d: f64, h: f64| [x - d * cos - h * sin, z - d * sin + h * cos];
    let rods = [back(-60.0, half), back(70.0, half)];
    let mut circles: Vec<(P, f64)> = rods.iter().map(|p| (*p, 11.0)).collect();
    for (r, _) in &rows {
        circles.extend([(r.at, 24.0), (r.motor_at()?, 38.0)]);
    }
    let c = Cheeks::new(shop, deck, "shooter", x, &circles)?;
    c.rods(shop, "Shooter cross rod", &rods[1..])?;
    for (row, turn) in &rows {
        let group = row.build(shop, &c)?;
        s.power(shop, row, group, base, *turn);
    }
    s.tell(shop);
    Ok(())
}

/// Ring on a plate; `z` is the upper side of the plate. Gives the plate that turns, its group and its height.
pub fn turret(shop: &mut Shop, deck: &Deck, x: f64, z: f64, turn: f64, motor: &str, load: f64) -> Done<(Item, Group, f64)> {
    const M: f64 = 1.27;
    const TEETH: [u32; 2] = [20, 160];
    let base = shop.group;
    let big = M * TEETH[1] as f64 / 2.0;
    let small = [x - big - M * TEETH[0] as f64 / 2.0 - 0.05, 0.0];
    // Under the plate the gearbox and the motor need their place
    need(z - T - 130.0 > deck.low, "Height of the ring: it is too low for the motor")?;
    let wide = deck.outer();
    // The screws of the posts stay outside of the ring
    let far = (big + 10.0).powi(2) - (deck.b + IN).powi(2);
    let far = (far.max(0.0).sqrt() + 12.7).max(40.0);
    let post_x = [x - far, x + far];
    let plate = shop.flat_plate("Turret base plate", &[round_box(x - 160.0, -wide, 260.0 + (far - 65.0).max(0.0), 2.0 * wide, 10.0)], T, z - T);
    shop.drill(plate, [x, 0.0, 0.0], Z, 140.0)?;
    for px in post_x {
        for post in deck.posts(shop, "turret post", px, z - T)? {
            shop.butt(post, 1, &[plate])?;
        }
    }
    // The screw heads stay beside the ring
    let a = 112.5f64.to_radians();
    let ratio = shop.planetary("Turret", motor, 1, &[plate], lay([small[0], small[1], z - T], [0.0, 0.0, -1.0], [a.cos(), a.sin(), 0.0]))?;
    // Bearings on screws hold the ring in the middle
    let (inside, roll) = (168.0, 22.22 / 2.0);
    let width = 7.14;
    for [bx, by] in ring(8, inside - 2.0 * roll - 0.3, 22.5) {
        let at = [x + bx, by];
        shop.drill(plate, [at[0], at[1], 0.0], Z, HOLE)?;
        shop.solid("Bearing spacer", ALU, vec![("Spacer", rod(up(0.0, 0.0, 0.0), 9.525, 2.2, Bore::Round { diameter: HOLE }))], shift(at[0], at[1], z));
        shop.bought("Ring bearing", "rev-bearing-10-clearance", shift(at[0], at[1], z + 2.2))?;
        shop.fasten([at[0], at[1], z - T], Z, T + 2.2 + width)?;
    }
    shop.solid("Slide ring", "acetal", vec![("Ring", rod(up(0.0, 0.0, 0.0), 196.0, 2.0, Bore::Round { diameter: 180.0 }))], shift(x, 0.0, z));
    let pinion = shop.body(base);
    shop.stock("Turret drive shaft", "wcp-hex-shaft-1-2", 10.5 + T + HEAD + 14.5, shift(small[0], small[1], z - T - 10.5))?;
    let phase = super::chassis::mesh(TEETH[0], TEETH[1], 0.0, 0.0, false);
    let low = z + HEAD + 1.0;
    let gear = shop.solid("Turret drive gear", "steel", vec![("Teeth", gear_kind(TEETH[0], (M, 14.5), 12.7, 0.15, HEX, 0.0))], shift(small[0], small[1], low));
    shop.color(gear, "#5b6470");
    let group = shop.body(base);
    let holes = |d: f64| ring(8, d, 0.0);
    let steps = vec![
        ("Teeth", turned(gear_kind(TEETH[1], (M, 14.5), 12.7, 0.15, Bore::Round { diameter: inside }, low - z - 2.0), phase)),
        ("Foot", rod(up(0.0, 0.0, 0.0), 196.0, low - z - 2.0, Bore::Round { diameter: inside })),
        ("Threads", super::draw::holes(up(0.0, 0.0, low - z + 10.7), holes(182.0), THREAD)),
    ];
    let ring_top = low + 12.7;
    shop.solid("Turret ring", ALU, steps, shift(x, 0.0, z + 2.0));
    let top = shop.flat_plate("Turret plate", &[vec![Segment::Circle { center: [x, 0.0], radius: 100.0 }], vec![Segment::Circle { center: [x, 0.0], radius: 60.0 }]], T, ring_top);
    for [hx, hy] in holes(182.0) {
        shop.screw(&[top], [x + hx, hy, ring_top], Z, 14.0)?;
    }
    shop.group = base;
    let j = shop.joint("Turret", JointKind::Revolute, base, group, [x, 0.0, z], Z, Some([-turn, turn]));
    let d = shop.joint("Turret drive", JointKind::Revolute, base, pinion, [small[0], small[1], z], Z, None);
    let last = TEETH[1] as f64 / TEETH[0] as f64;
    shop.follow(d, j, -last);
    // A solid cylinder with this mass; a turret has no weight to lift
    let inertia = load * 0.12f64.powi(2) / 2.0 + 0.01;
    shop.power("Turret", motor, 1, ratio * last, 40.0, Some(j), MechanismKind::Flywheel { inertia_kg_m2: inertia, target_rpm: 60.0 });
    shop.tell("Ratio", ratio * last, ": 1");
    Ok((top, group, ring_top + T))
}

/// Belts from a low roller at the back to a higher one at the front; `x` is the middle
pub fn conveyor(shop: &mut Shop, deck: &Deck, x: f64, length: f64, slope: f64, belts: u32, motor: &str) -> Done {
    let base = shop.group;
    const TUBE: f64 = 50.8;
    const BACK: f64 = 2.0;
    let (sin, cos) = slope.to_radians().sin_cos();
    let low_z = deck.middle + TUBE / 2.0 + BACK + 8.0;
    let a = [x - length / 2.0 * cos, low_z.max(Cheeks::lowest(deck) - length * sin)];
    let b = [x + length / 2.0 * cos, a[1] + length * sin];
    let under = |t: f64| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
    let rod_at = under(0.5);
    let c = Cheeks::new(shop, deck, "conveyor", x, &[(a, 24.0), (b, 38.0), (rod_at, 11.0)])?;
    c.rods(shop, "Conveyor cross rod", &[rod_at])?;
    let ratio = shop.planetary("Conveyor", motor, 1, &[c.plates[0]], lay([b[0], c.y + T, b[1]], Y, X))?;
    let half = c.y - 11.0;
    let mut groups = vec![];
    for (at, driven) in [(b, true), (a, false)] {
        shop.group = base;
        shop.bearing(&[c.plates[1]], at, -c.y - BEARING_WIDTH)?;
        if !driven {
            shop.bearing(&[c.plates[0]], at, c.y)?;
        }
        groups.push(shop.body(base));
        shop.shaft("Conveyor shaft", at, [-c.y - BEARING_WIDTH, c.y + if driven { T + 10.5 } else { BEARING_WIDTH }])?;
        shop.solid("Conveyor roller", ALU, vec![("Tube", rod(up(0.0, 0.0, 0.0), TUBE, 2.0 * half, Bore::Round { diameter: TUBE - 3.175 }))], on_y(at, -half));
        for y in [-half, half - 15.0] {
            shop.solid("Roller hub", "acetal", vec![("Hub", rod(up(0.0, 0.0, 0.0), TUBE - 3.275, 15.0, HEX))], on_y(at, y));
        }
    }
    shop.group = base;
    let line = |more: f64| around(&[(a, TUBE / 2.0 + more), (b, TUBE / 2.0 + more)]);
    let gap = (2.0 * half - 6.0 - 25.0 * belts as f64) / (belts - 1) as f64;
    need(gap > 1.0, "Number of belts: they do not fit on the rollers")?;
    for i in 0..belts {
        let y = -half + 3.0 + i as f64 * (25.0 + gap);
        let belt = shop.side_slab("Conveyor belt", vec![("Belt", extrude(up(0.0, 0.0, 0.0), sketch(&[line(BACK), line(0.0)]), 25.0, Mode::Add))], 25.0, y);
        shop.material(belt, "rubber");
    }
    let j = shop.joint("Conveyor", JointKind::Revolute, base, groups[0], [b[0], 0.0, b[1]], Y, None);
    let other = shop.joint("Conveyor, second roller", JointKind::Revolute, base, groups[1], [a[0], 0.0, a[1]], Y, None);
    shop.follow(other, j, 1.0);
    shop.power("Conveyor", motor, 1, ratio, 40.0, Some(j), MechanismKind::Flywheel { inertia_kg_m2: 0.0008, target_rpm: 800.0 });
    shop.tell("Ratio", ratio, ": 1");
    shop.tell("Speed of the belts at 800 rpm", 800.0 / 60.0 * PI * (TUBE + 2.0 * BACK) / 1000.0, "m/s");
    Ok(())
}

fn alone(k: &mut Kit, v: &Values, x: [f64; 2], build: impl FnOnce(&mut Shop, &Deck) -> Done) -> Done {
    let mut shop = Shop::new(k.library);
    let deck = Deck::alone(&mut shop, v.mm("width") / 2.0 + 12.7, x)?;
    build(&mut shop, &deck)?;
    shop.finish(k)
}

fn shot<'v>(v: &'v Values, motors: u32) -> Shot<'v> {
    Shot { piece: v.mm("piece"), wheels: v.count("wheels"), motor: v.text("motor"), motors, teeth: [v.count("motor_teeth"), v.count("wheel_teeth")], rpm: v.mm("rpm"), angle: v.mm("angle") }
}

const LONG: [f64; 2] = [-160.0, 160.0];

fn fixed_alone(k: &mut Kit, v: &Values) -> Done {
    alone(k, v, LONG, |s, d| fixed(s, d, 0.0, &shot(v, v.count("motors"))))
}

fn turning_alone(k: &mut Kit, v: &Values) -> Done {
    alone(k, v, LONG, |s, d| turning(s, d, 0.0, &shot(v, 1), v.mm("change")))
}

fn two_alone(k: &mut Kit, v: &Values) -> Done {
    alone(k, v, LONG, |s, d| two(s, d, 0.0, &shot(v, 1)))
}

fn turret_alone(k: &mut Kit, v: &Values) -> Done {
    alone(k, v, [-170.0, 170.0], |s, d| turret(s, d, 0.0, v.mm("height"), v.mm("turn"), v.text("motor"), v.mm("load")).map(|_| ()))
}

fn indexer_alone(k: &mut Kit, v: &Values) -> Done {
    alone(k, v, LONG, |s, d| conveyor(s, d, 0.0, v.mm("length"), v.mm("slope"), v.count("belts"), v.text("motor")))
}
