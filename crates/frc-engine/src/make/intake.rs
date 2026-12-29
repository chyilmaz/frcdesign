//! Intakes with rollers, and a claw.

use super::arms::{Tower, hexagon, tower};
use super::chassis::mesh;
use super::drive::gear_kind;
use super::lift::Tool;
use super::mech::*;
use super::shop::*;
use super::*;
use frc_model::math::scale;
use std::f64::consts::PI;

const GROUP: &str = "Intakes";
const WHEEL: &str = "ttb-squish-3in";
const WHEEL_R: f64 = 38.1;

pub(super) fn defs() -> Vec<Def> {
    let t = |id, name, about, fields, build| Def { id, class: "template", group: GROUP, name, about, fields, single: false, presets: vec![], build };
    let wheels = |n| count("wheels", "Wheels on each roller", [2, 10], n, "Soft wheels of 3 in, with equal distances.");
    vec![
        t("intake_pivot", "Intake that turns down", "A roller in front of the bumpers. It turns up behind the edge of the frame.", vec![
            mm("width", "Width between the side plates", [380.0, 700.0], 480.0, "Usually as wide as possible."),
            mm("reach", "Roller in front of the frame", [130.0, 260.0], 150.0, "From the edge of the frame to the middle of the roller. The bumpers need their place."),
            mm("roller", "Height of the roller", [42.0, 200.0], 70.0, "The middle of the roller above the floor."),
            deg("up", "Angle when it is up", [60.0, 140.0], 125.0, "0 is down at the floor."),
            wheels(6),
            motor_field("Motor", "wcp-kraken-x60"),
        ], pivot_alone),
        t("intake_roller", "Intake with two rollers", "Two rollers above each other that turn in opposite directions, with a motor for each.", vec![
            mm("width", "Width inside of the base", [180.0, 400.0], 260.0, "Between the two base tubes. The rollers are a little narrower."),
            mm("piece", "Height of the game piece", [40.0, 260.0], 150.0, "The rollers press it by 10 mm."),
            wheels(4),
            motor_field("Motor", "wcp-kraken-x60"),
        ], roller_alone),
        t("claw", "Claw", "Two jaws with gears between them, so they move together.", vec![
            mm("piece", "Size of the game piece", [20.0, 300.0], 110.0, "The distance between the closed jaws."),
            mm("finger", "Length of the fingers", [140.0, 305.0], 180.0, "From the plate to the tip."),
            motor_field("Motor", "rev-neo-v1-1"),
        ], claw_alone),
        t("end_roller", "Roller at the end of an arm", "A roller with a motor that takes a game piece and holds it on a bar. It fits on an arm or an elevator.", vec![
            mm("piece", "Size of the game piece", [40.0, 260.0], 110.0, "The roller presses it by 10 mm."),
            count("wheels", "Wheels on each roller", [2, 3], 3, "Soft wheels of 3 in, with equal distances."),
            motor_field("Motor", "rev-neo-v1-1"),
        ], end_roller_alone),
    ]
}

pub struct Pivot<'a> {
    pub width: f64,
    pub reach: f64,
    pub roller: f64,
    pub up: f64,
    pub wheels: u32,
    pub motor: &'a str,
}

impl Pivot<'_> {
    /// Shaft that the intake turns about, the motor of the roller, and the roller when the intake is down
    fn points(&self, deck: &Deck) -> Done<[P; 3]> {
        let at = [deck.x[1] - 51.0, deck.clear + 44.0];
        let roller = [deck.frame[1] + self.reach, self.roller];
        // The motor of the roller is above it, where the plates bend
        let (profile, back) = super::drive::belt("htd5");
        let (_, d) = super::drive::belt_for(profile, TURN, (at[1] - roller[1]).max(90.0), 5, 2.0 * back + 2.0)?;
        Ok([at, [roller[0], roller[1] + d], roller])
    }

    /// Everything that it goes through between down and up, in X and Z
    pub fn space(&self, deck: &Deck) -> Done<Vec<Vec<P>>> {
        let [at, motor, roller] = self.points(deck)?;
        let leg = |a: P, b: P, half: f64| -> Vec<P> {
            let d = far(a, b);
            let [x, z] = [(b[0] - a[0]) / d * half, (b[1] - a[1]) / d * half];
            [[a[0] - x - z, a[1] - z + x], [a[0] - x + z, a[1] - z - x], [b[0] + x + z, b[1] + z - x], [b[0] + x - z, b[1] + z + x]].map(|p| [p[0] - at[0], p[1] - at[1]]).to_vec()
        };
        let shapes = [leg(at, motor, 38.0), leg(motor, roller, 42.0)];
        let steps = (self.up / 6.0).ceil();
        Ok((0..=steps as u32).flat_map(|i| shapes.iter().map(move |s| (i, s))).map(|(i, s)| placed(s, at, self.up * i as f64 / steps)).collect())
    }
}

/// Pulleys from the motor to the roller of a pivoting intake
const TURN: [u32; 2] = [18, 24];

/// Roller on two side plates that turn about a shaft at the front of the base
pub fn pivot(shop: &mut Shop, deck: &Deck, i: &Pivot) -> Done {
    let base = shop.group;
    let [at, motor, roller] = i.points(deck)?;
    let half = i.width / 2.0;
    need(half > deck.outer() + 8.0, "Width between the side plates: it must be wider than the base")?;
    const PLATE: f64 = 6.35;
    let axle = tower(shop, deck, &Tower { name: "intake", at, top: at[1] + 32.0, motor: i.motor, motors: 1, stages: 2, teeth: [16, 48], half: half + PLATE })?;
    shop.group = axle.group;
    let teeth = TURN;
    let mut plates = [0; 2];
    for (n, s, side) in SIDES {
        let leg = |a: P, b: P| extrude(up(0.0, 0.0, 0.0), sketch(&[slot(a, b, 44.0)]), PLATE, Mode::Add);
        let mut steps = vec![("Upper leg", leg(at, motor)), ("Lower leg", leg(motor, roller))];
        if n == 0 {
            steps.push(("Motor seat", rod(up(motor[0], motor[1], 0.0), 72.0, PLATE, Bore::None)));
        }
        steps.push(("Shaft hole", extrude(up(0.0, 0.0, 0.0), sketch(&[hexagon(at, 12.7)]), PLATE, Mode::Cut)));
        plates[n] = shop.side_slab(&format!("{side} intake plate"), steps, PLATE, side_of(s, half, PLATE));
        shop.called(plates[n], if n == 0 { "Intake plate with motor" } else { "Intake plate" });
    }
    let on = |t: f64| [at[0] + (motor[0] - at[0]) * t, at[1] + (motor[1] - at[1]) * t];
    for p in [on(0.35), on(0.7)] {
        shop.rod("Intake cross rod", [plates[1], plates[0]], p, [-half, half])?;
    }
    shop.motor("Intake roller motor", i.motor, &[plates[0]], lay([motor[0], half, motor[1]], [0.0, -1.0, 0.0], X))?;
    for (n, s, _) in SIDES {
        shop.bearing(&[plates[n]], roller, s, half + PLATE, 1.0)?;
    }
    let turning = shop.body(axle.group);
    shop.shaft("Roller shaft", roller, [-half - BEARING_WIDTH, half + PLATE + 20.0])?;
    let wheel = shop.component(WHEEL)?;
    let (width, mass) = (IN, wheel.mass_kg.unwrap_or(0.05));
    let room = half - 6.0;
    let gap = (2.0 * room - i.wheels as f64 * width) / (i.wheels - 1) as f64;
    for n in 0..i.wheels {
        let y = -room + n as f64 * (width + gap);
        shop.bought("Roller wheel", WHEEL, on_y(roller, y))?;
        if n + 1 < i.wheels {
            shop.collar(roller, y + width, gap);
        }
    }
    shop.group = axle.group;
    shop.belt("Roller", teeth, [motor, roller], half + PLATE + 3.0 + 6.5, 9.0, [Bore::Round { diameter: 8.0 }, HEX], [axle.group, turning])?;
    let range = [0.0, i.up];
    let joint = shop.joint("Intake", JointKind::Revolute, base, axle.group, [at[0], 0.0, at[1]], super::arms::LIFT, Some(range));
    shop.moves[joint].value = i.up;
    let spin = shop.joint("Intake roller", JointKind::Revolute, axle.group, turning, [roller[0], 0.0, roller[1]], Y, None);
    shop.power("Intake pivot", i.motor, 1, axle.ratio, 40.0, Some(joint), MechanismKind::Arm { cg_distance_mm: 0.8 * far(at, motor), load_kg: 3.0, from_deg: 0.0, to_deg: i.up });
    let inertia = i.wheels as f64 * mass * (WHEEL_R / 1000.0).powi(2) / 2.0;
    let ratio = teeth[1] as f64 / teeth[0] as f64;
    shop.power("Intake roller", i.motor, 1, ratio, 40.0, Some(spin), MechanismKind::Flywheel { inertia_kg_m2: inertia, target_rpm: 3000.0 });
    shop.tell("Ratio of the pivot", axle.ratio, ": 1");
    shop.tell("Ratio of the roller", ratio, ": 1");
    shop.group = base;
    Ok(())
}

/// Two rollers above each other in the space of the base; `x` is the middle of the posts
pub fn rollers(shop: &mut Shop, deck: &Deck, x: f64, piece: f64, wheels: u32, motor: &str) -> Done {
    let base = shop.group;
    let apart = piece - 10.0 + 2.0 * WHEEL_R;
    let lower = [x + 105.0, deck.middle + WHEEL_R + 12.0];
    let lift = (Cheeks::lowest(deck) - lower[1]).max(60.0);
    let row = |name, at, to_motor| Row { name, at, to_motor, motor, motors: 1, teeth: [18, 30], wheel: WHEEL, wheels, inset: HEADS };
    let low = row("Lower roller", lower, [-lift.max(75.0), lift]);
    let high = row("Upper roller", [lower[0], lower[1] + apart], [-60.0, 80.0]);
    let (a, b) = (low.motor_at()?, high.motor_at()?);
    // The upper motor goes up until it is free of the lower one
    let high = if far(a, b) < 72.0 { Row { to_motor: [-30.0, 110.0], ..high } } else { high };
    let b = high.motor_at()?;
    need(far(a, b) >= 68.0, "Height of the game piece: the motors do not fit")?;
    let rods = [[x - 45.0, a[1].max(lower[1] + 60.0) + 8.0], [x - 20.0, high.at[1] + 20.0]];
    let circles = [(low.at, 24.0), (high.at, 24.0), (a, 38.0), (b, 38.0), (rods[0], 12.0), (rods[1], 12.0)];
    let c = Cheeks::new(shop, deck, "roller", x, &circles)?;
    c.rods(shop, "Roller cross rod", &rods)?;
    for (row, turn) in [(&low, -1.0), (&high, 1.0)] {
        let (group, inertia) = row.build(shop, &c)?;
        let j = shop.joint(row.name, JointKind::Revolute, base, group, [row.at[0], 0.0, row.at[1]], scale(Y, turn), None);
        shop.power(row.name, motor, 1, row.ratio(), 40.0, Some(j), MechanismKind::Flywheel { inertia_kg_m2: inertia, target_rpm: 2500.0 });
    }
    shop.tell("Ratio", low.ratio(), ": 1");
    Ok(())
}

/// Space of the two rollers and their motors, in X and Z
pub fn rollers_space(deck: &Deck, x: f64, piece: f64) -> Vec<P> {
    rect([x - 75.0, x + 105.0 + 45.0], [0.0, deck.middle + 2.0 * WHEEL_R + 12.0 + piece - 10.0 + WHEEL_R + 160.0])
}

/// Space of the claw in front of its plate: depth, above and below its middle
pub fn claw_space(finger: f64) -> [f64; 3] {
    [finger + 10.0, 172.0, 34.0]
}

pub fn claw(shop: &mut Shop, tool: &Tool, piece: f64, finger: f64, motor: &str) -> Done {
    const HIGH: f64 = 40.0;
    const TEETH: u32 = 39;
    let m = 1.27;
    let [x, _, z] = tool.at;
    let base = tool.group;
    shop.group = base;
    let (low, top) = (z - HIGH / 2.0, z + HIGH / 2.0);
    let far = m * TEETH as f64 + 0.05;
    let axes = [[x + 62.0, far / 2.0], [x + 62.0, -far / 2.0]];
    // Block with threads to the back, up and down
    let bar = shop.slab("Claw block", ALU, vec![("Block", block(up(x, -44.0, 0.0), [16.0, 88.0, HIGH], Mode::Add))], HIGH, shift(0.0, 0.0, low));
    shop.clear_screws(bar, 0)?;
    for y in [-tool.spot, tool.spot] {
        for dz in [-12.7, 12.7] {
            let p = [x, y, z + dz];
            shop.drill(bar, p, X, THREAD)?;
            shop.screw(&tool.items, p, [-1.0, 0.0, 0.0], 15.5)?;
        }
    }
    let circles = [([x + 8.0, 36.0], 8.0), ([x + 8.0, -36.0], 8.0), (axes[0], 36.0), (axes[1], 36.0)];
    let plates = [(low - T, "Lower claw plate", -1.0), (top, "Upper claw plate", 1.0)].map(|(at, name, up)| (shop.flat_plate(name, &band(&circles), T, at), up, at));
    for (plate, up, at) in &plates {
        for y in [-36.0, 36.0] {
            let p = [x + 8.0, y, *at];
            shop.drill(bar, p, Z, THREAD)?;
            shop.screw(&[*plate], p, scale(Z, *up), 16.0)?;
        }
    }
    let ratio = shop.planetary("Claw", motor, 2, &[plates[1].0], shift(axes[0][0], axes[0][1], top + T))?;
    let mut jaws = [0; 2];
    let turn = mesh(TEETH, TEETH, 0.0, -PI / 2.0, true);
    for (i, s, side) in SIDES {
        let a = axes[i];
        shop.group = base;
        // Where the gearbox is on the plate, the bearing stands on a ring on the other side
        let seats = [(plates[0].0, low - T, -1.0, 0.0), if i == 0 { (plates[1].0, top, -1.0, SHIM) } else { (plates[1].0, top + T, 1.0, 0.0) }];
        for (plate, at, out, ring) in seats {
            shop.seat(&[plate], [a[0], a[1], at], scale(Z, out), ring)?;
        }
        jaws[i] = shop.body(base);
        let above = if i == 0 { T + 10.5 } else { BEARING_WIDTH };
        shop.stock(&format!("{side} jaw shaft"), "wcp-hex-shaft-1-2", HIGH + BEARING_WIDTH + above, shift(a[0], a[1], low - BEARING_WIDTH))?;
        let gear = shop.solid("Jaw gear", ALU, vec![("Teeth", gear_kind(TEETH, (m, 14.5), 12.7, 0.1, HEX, 0.0))], shift(a[0], a[1], low + 2.0).then_local(&Transform::turn(Z, if i == 0 { 0.0 } else { turn })));
        shop.color(gear, "#9aa4af");
        // The jaw is drawn around its shaft
        let tip = [finger - 62.0, s * (piece / 2.0 + 8.0) - a[1]];
        let bend = [tip[0] - (finger - 62.0) * 0.55, tip[1]];
        let leg = |p: P, q: P, w: f64| extrude(up(0.0, 0.0, 0.0), sketch(&[slot(p, q, w)]), HUB, Mode::Add);
        let pad = [piece / 2.0 * s - a[1], (piece / 2.0 + 5.0) * s - a[1]];
        let from = bend[0].max(46.0);
        let steps = vec![
            ("Hub", rod(up(0.0, 0.0, 0.0), 32.0, HUB, Bore::None)), ("First leg", leg([0.0, 0.0], bend, 16.0)), ("Second leg", leg(bend, tip, 16.0)),
            ("Pad", block(up(from, pad[0].min(pad[1]), -27.0), [tip[0] - from, 5.0, 60.0], Mode::Add)),
            ("Shaft hole", extrude(up(0.0, 0.0, 0.0), sketch(&[hexagon([0.0, 0.0], 12.7)]), HUB, Mode::Cut)),
        ];
        shop.solid(&format!("{side} jaw"), ALU, steps, shift(a[0], a[1], low + 16.5));
    }
    let open = Some([0.0, 45.0]);
    let j = shop.joint("Claw", JointKind::Revolute, base, jaws[0], [axes[0][0], axes[0][1], low], Z, open);
    let other = shop.joint("Right jaw", JointKind::Revolute, base, jaws[1], [axes[1][0], axes[1][1], low], Z, None);
    shop.follow(other, j, -1.0);
    shop.power("Claw", motor, 1, ratio, 20.0, Some(j), MechanismKind::Arm { cg_distance_mm: 0.5 * finger, load_kg: 0.5, from_deg: 0.0, to_deg: 45.0 });
    shop.tell("Ratio of the claw", ratio, ": 1");
    Ok(())
}

/// Space of the end roller in front of its plate: depth, above and below its middle
pub fn end_roller_space(piece: f64) -> [f64; 3] {
    [END + piece / 2.0 + WHEEL_R + 4.0, piece / 2.0 + WHEEL_R + 130.0, piece / 2.0 + 16.0]
}

/// From the plate to the game piece
const END: f64 = 24.0;

/// A roller above the game piece and a bar below it, between two plates in front of the tool plate
pub fn end_roller(shop: &mut Shop, tool: &Tool, piece: f64, wheels: u32, motor: &str) -> Done {
    const HIGH: f64 = 40.0;
    const HALF: f64 = 50.0;
    let [x, _, z] = tool.at;
    let base = tool.group;
    shop.group = base;
    let bar = shop.slab("Roller block", ALU, vec![("Block", block(up(x, -HALF, 0.0), [16.0, 2.0 * HALF, HIGH], Mode::Add))], HIGH, shift(0.0, 0.0, z - HIGH / 2.0));
    shop.clear_screws(bar, 0)?;
    for y in [-tool.spot, tool.spot] {
        for dz in [-12.7, 12.7] {
            let p = [x, y, z + dz];
            shop.drill(bar, p, X, THREAD)?;
            shop.screw(&tool.items, p, [-1.0, 0.0, 0.0], 15.5)?;
        }
    }
    let ahead = x + END + piece / 2.0;
    let (roller, rest) = ([ahead, z + piece / 2.0 + WHEEL_R - 10.0], [ahead, z - piece / 2.0 - 6.35]);
    let (profile, back) = super::drive::belt("htd5");
    let (_, d) = super::drive::belt_for(profile, TURN, 80.0, 5, 2.0 * back + 2.0)?;
    let drive = [roller[0], roller[1] + d];
    let mut plates = [0; 2];
    for (n, s, side) in SIDES {
        let screws = [-12.7, 12.7].map(|dz| ([x + 8.0, z + dz], 8.0));
        let mut circles = vec![screws[0], screws[1], (roller, 21.0), (rest, 9.0)];
        if n == 0 {
            circles.push((drive, 36.0));
        }
        plates[n] = shop.side_plate(&format!("{side} roller plate"), &band(&circles), T, side_of(s, HALF, T));
        shop.called(plates[n], if n == 0 { "Roller plate with motor" } else { "Roller plate" });
        for (p, _) in screws {
            let p = [p[0], s * HALF, p[1]];
            shop.drill(bar, p, Y, THREAD)?;
            shop.screw(&[plates[n]], p, scale(Y, s), 14.0)?;
        }
        shop.bearing(&[plates[n]], roller, s, HALF + T, 1.0)?;
    }
    shop.rod("Roller rest", [plates[1], plates[0]], rest, [-HALF, HALF])?;
    shop.motor("End roller motor", motor, &[plates[0]], lay([drive[0], HALF, drive[1]], [0.0, -1.0, 0.0], X))?;
    let turning = shop.body(base);
    shop.shaft("End roller shaft", roller, [-HALF - BEARING_WIDTH, HALF + T + 20.0])?;
    let mass = shop.component(WHEEL)?.mass_kg.unwrap_or(0.05);
    let room = HALF - 5.0;
    let gap = (2.0 * room - wheels as f64 * IN) / (wheels - 1) as f64;
    need(gap > 1.0, "Wheels on each roller: they have no room")?;
    for n in 0..wheels {
        let y = -room + n as f64 * (IN + gap);
        shop.bought("End roller wheel", WHEEL, on_y(roller, y))?;
        if n + 1 < wheels {
            shop.collar(roller, y + IN, gap);
        }
    }
    shop.group = base;
    shop.belt("End roller", TURN, [drive, roller], HALF + T + 3.0 + 6.5, 9.0, [Bore::Round { diameter: 8.0 }, HEX], [base, turning])?;
    let spin = shop.joint("End roller", JointKind::Revolute, base, turning, [roller[0], 0.0, roller[1]], Y, None);
    let ratio = TURN[1] as f64 / TURN[0] as f64;
    shop.power("End roller", motor, 1, ratio, 20.0, Some(spin), MechanismKind::Flywheel { inertia_kg_m2: wheels as f64 * mass * (WHEEL_R / 1000.0).powi(2) / 2.0, target_rpm: 2000.0 });
    shop.tell("Ratio of the roller", ratio, ": 1");
    Ok(())
}

const HUB: f64 = 6.35;

fn pivot_alone(k: &mut Kit, v: &Values) -> Done {
    let mut shop = Shop::new(k.library);
    let half = v.mm("width") / 2.0;
    let deck = Deck::alone(&mut shop, (half - 52.0).min(160.0), [-120.0, 170.0])?;
    pivot(&mut shop, &deck, &Pivot { width: v.mm("width"), reach: v.mm("reach"), roller: v.mm("roller"), up: v.mm("up"), wheels: v.count("wheels"), motor: v.text("motor") })?;
    shop.finish(k)
}

fn roller_alone(k: &mut Kit, v: &Values) -> Done {
    let mut shop = Shop::new(k.library);
    let deck = Deck::alone(&mut shop, v.mm("width") / 2.0 + 12.7, [-120.0, 170.0])?;
    rollers(&mut shop, &deck, 0.0, v.mm("piece"), v.count("wheels"), v.text("motor"))?;
    shop.finish(k)
}

fn claw_alone(k: &mut Kit, v: &Values) -> Done {
    let mut shop = Shop::new(k.library);
    let plate = shop.front_plate("Tool plate", &[round_box(-50.0, -38.0, 100.0, 76.0, 6.0)], T, -T);
    let tool = Tool { items: vec![plate], spot: 25.0, group: 0, at: [0.0; 3] };
    claw(&mut shop, &tool, v.mm("piece"), v.mm("finger"), v.text("motor"))?;
    shop.finish(k)
}

fn end_roller_alone(k: &mut Kit, v: &Values) -> Done {
    let mut shop = Shop::new(k.library);
    let plate = shop.front_plate("Tool plate", &[round_box(-50.0, -38.0, 100.0, 76.0, 6.0)], T, -T);
    let tool = Tool { items: vec![plate], spot: 25.0, group: 0, at: [0.0; 3] };
    end_roller(&mut shop, &tool, v.mm("piece"), v.count("wheels"), v.text("motor"))?;
    shop.finish(k)
}
