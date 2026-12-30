//! The KitBot of FIRST for the season 2026, REBUILT. The places and the sizes are read from the published drawings and the
//! build instructions; every shape is drawn here in a simpler way, and nothing of the CAD files of FIRST is in the program.
//!
//! Distances from the middle (`Y`) are the ones of the drawings. `at` turns their two other directions into the ones of the
//! robot: the intake is the front, and the floor is at 0.

use super::chassis::{line, mesh};
use super::drive::{belt_steps, gear_kind, pulley_steps};
use super::mech::*;
use super::shop::*;
use super::*;
use frc_model::math::{Vec3, scale};
use frc_model::sketch::Segment;
use std::f64::consts::PI;

/// Middle of the frame and height of the frame above the floor
fn at(y: f64, z: f64) -> P {
    [-y - 299.25, z + 51.6]
}

/// Sheet of the frame, 0.09 in
const SHEET: f64 = 2.286;
/// Half of the frame: length and width
const FRAME: P = [334.15, 336.55];
/// From the middle to the inner sides of the two webs beside the wheels
const WEBS: P = [228.6, 317.5];
/// Fuel plates: from the middle to the inner side, and the thickness
const PLATE: P = [226.06, 2.54];
const FACE: f64 = PLATE[0] + PLATE[1];
/// First free place beside a bearing on the fuel plate
const BESIDE: f64 = FACE + FLANGE[1];
const LAUNCHER: P = [-433.5, 376.6];
const FEEDER: P = [-396.0, 259.05];
const UPPER: P = [-549.3, 176.4];
const LOWER: P = [-594.5, 113.5];
const MOTOR: P = [-406.2, 319.2];
/// Tooth size of 20 DP
const M: f64 = 1.27;
const WHEEL: &str = "rev-compliant-2in-hex";
const POLY: &str = "polycarbonate";
const PRINTED: &str = "#2b2e33";
const YELLOW: &str = "#e3b322";
const SPACER: f64 = 20.0;

pub(super) fn defs() -> Vec<Def> {
    vec![Def {
        id: "robot_kitbot", class: "robot", group: "Robots", name: "KitBot 2026", about: "The robot that FIRST published for REBUILT: tank drive, one roller system for the intake and the launcher, a feeder and a hopper.",
        fields: vec![
            words("team", "Team number", "0000", 6, "On the bumpers."),
            choice("color", "Color of the bumpers", &[("blue", "Blue"), ("red", "Red")], "blue", "The simulation uses the color of the alliance."),
        ],
        single: false, build,
        presets: vec![Preset { name: "KitBot 2026", about: "The robot of the kit of parts, complete with electronics, bumpers and wires.", values: json!({ "color": "blue" }) }],
    }]
}

fn build(k: &mut Kit, v: &Values) -> Done {
    let mut shop = Shop::new(k.library);
    let s = &mut shop;
    let webs = frame(s)?;
    electronics(s, webs)?;
    let plates = fuel(s, webs)?;
    hopper(s, plates[0])?;
    bumpers(s, webs[0], v)?;
    s.tell("Ratio of the drive", 50.0 / 14.0 * 48.0 / 16.0, ": 1");
    s.tell("Ratio of the launcher", 1.0, ": 1");
    s.tell("Ratio of the feeder", 8.4, ": 1");
    s.tell("Ratio of the intake", 2.0, ": 1");
    s.note("The shapes are simple, with the sizes of the drawings of FIRST from January 2026. Build the real robot only from the original files.");
    s.note("FIRST gives no mass and no number of pieces in a second. These numbers of the simulation are usual ones.");
    shop.finish(k)
}

fn mirror(s: f64, y: f64, z: f64) -> Vec3 {
    let [x, z] = at(y, z);
    [x, s, z]
}

/// Screw with a nut through sheets that lie on each other; `low` is the side of the nut
fn join(shop: &mut Shop, items: &[Item], low: Vec3, out: Vec3, grip: f64) -> Done {
    for i in items {
        shop.drill(*i, low, out, HOLE)?;
    }
    shop.fasten(low, out, grip)
}

/// Bar with six sides along Y, with a thread in both ends
fn churro(shop: &mut Shop, name: &str, p: P, [a, b]: P) -> Item {
    shop.solid(name, ALU, vec![("Bar", FeatureKind::HexShaft { frame: up(0.0, 0.0, 0.0), across_flats: 12.7, length: b - a, bore: Bore::Round { diameter: THREAD } })], on_y(p, a))
}

/// Sheet along the robot with an edge at the top and at the bottom that looks away from the middle
fn web(shop: &mut Shop, name: &str, s: f64, y: f64, edge: f64) -> Item {
    let ([x0, low], [x1, high]) = (at(31.0, 3.4), at(-629.4, 81.2));
    let steps = vec![
        ("Web", extrude(up(0.0, 0.0, 0.0), sketch(&[lines(&[[x0, low], [x1, low], [x1, high], [x0, high]])]), SHEET, Mode::Add)),
        ("Lower edge", block(up(x0, low, if s > 0.0 { -edge } else { SHEET }), [x1 - x0, SHEET, edge], Mode::Add)),
        ("Upper edge", block(up(x0, high - SHEET, if s > 0.0 { -edge } else { SHEET }), [x1 - x0, SHEET, edge], Mode::Add)),
    ];
    let item = shop.side_slab(name, steps, SHEET, side_of(s, y, SHEET));
    shop.material(item, "aluminium_5052");
    item
}

/// Gives the inner webs, left and right
fn frame(shop: &mut Shop) -> Done<[Item; 2]> {
    let mut inner = [0; 2];
    let mut outer = [0; 2];
    for (i, s, side) in SIDES {
        inner[i] = web(shop, &format!("{side} inside plate"), s, WEBS[0], 7.0);
        outer[i] = web(shop, &format!("{side} outside plate"), s, WEBS[1], FRAME[1] - WEBS[1] - SHEET);
        shop.called(inner[i], &format!("{side} inside plate"));
    }
    // Channels at the ends, open to the middle of the robot
    let end = |shop: &mut Shop, name: &str, x: f64, way: f64, deep: f64, [y0, y1]: P| {
        let from = |a: f64| (x * way).min(x * way + a * way);
        let (z, high) = (51.6, 84.6);
        let slab = |x0: f64, z0: f64, size: Vec3| block(up(x0, y0, z0), size, Mode::Add);
        shop.solid(name, "aluminium_5052", vec![
            ("Web", slab(from(SHEET), z, [SHEET, y1 - y0, high])),
            ("Lower edge", slab(from(deep), z, [deep, y1 - y0, SHEET])),
            ("Upper edge", slab(from(deep), z + high - SHEET, [deep, y1 - y0, SHEET])),
        ], Transform::default())
    };
    let back = end(shop, "Back end plate", -FRAME[0], 1.0, 33.0, [-FRAME[1], FRAME[1]]);
    for (i, s, side) in SIDES {
        let front = end(shop, &format!("{side} front end plate"), -FRAME[0], -1.0, 33.0, [side_of(s, 209.6, 126.95), side_of(s, 209.6, 126.95) + 126.95]);
        for (item, x) in [(back, -FRAME[0] + 12.0), (back, -FRAME[0] + 25.0), (front, FRAME[0] - 20.0)] {
            for z in [at(0.0, 0.0)[1], at(0.0, 84.6)[1] - SHEET - 1.114] {
                // The edges of the plates lie on the ones of the ends, with a small space
                let low = if z < 100.0 { z } else { z - SHEET };
                join(shop, &[item, outer[i]], [x, s * 328.0, low], Z, 2.0 * SHEET + 1.114)?;
            }
        }
        for y in [-388.1, -210.3] {
            for z in [17.6, 68.4] {
                let p = at(y, z);
                let (long, from) = (WEBS[1] - WEBS[0] - SHEET, WEBS[0] + SHEET);
                churro(shop, "Side bar", p, [side_of(s, from, long), side_of(s, from, long) + long]);
                shop.screw(&[inner[i]], [p[0], s * WEBS[0], p[1]], scale(Y, -s), 16.0)?;
                shop.screw(&[outer[i]], [p[0], s * (WEBS[1] + SHEET), p[1]], scale(Y, s), 16.0)?;
            }
        }
        wheels(shop, s, side, inner[i], outer[i])?;
    }
    for y in [-388.1, -210.3] {
        let p = at(y, 43.0);
        churro(shop, "Cross bar", p, [-WEBS[0], WEBS[0]]);
        for (i, s, _) in SIDES {
            shop.screw(&[inner[i]], [p[0], s * (WEBS[0] + SHEET), p[1]], scale(Y, s), 16.0)?;
        }
    }
    let kind = MechanismKind::Drivetrain { wheel_diameter_mm: 152.4, robot_mass_kg: 50.0, friction: 1.1, wheel_base_mm: 445.0, track_width_mm: 550.0, cg_height_mm: 190.0 };
    shop.power("Drivetrain", "cim", 4, 50.0 / 14.0 * 48.0 / 16.0, 60.0, None, kind);
    let last = shop.drives.last_mut().ok_or("no drive")?;
    last.sim = json!({
        "tank": true, "complete": true, "shared_rollers": true, "capacity": 15, "intake_side": "front", "intake_width_mm": 419.0, "intake_reach_mm": 30.0, "intake_rate": 5.0,
        "exit_mm": [237.0, 0.0, 470.0], "shot_yaw_deg": 180.0, "shot_angle_deg": 68.0, "shooter_wheel_mm": 101.6, "transfer": 0.5, "shot_rate": 4.0,
        "hopper_mm": [[-310.0, -223.0, 200.0], [71.0, 223.0, 491.0]],
    });
    Ok(inner)
}

/// Three wheels, two belts and the gearbox of one side
fn wheels(shop: &mut Shop, s: f64, side: &str, inner: Item, outer: Item) -> Done {
    let (middle, back, front) = (at(-299.2, 24.6), at(-76.7, 26.4), at(-521.8, 26.4));
    const WIDE: f64 = 25.4;
    let turning = [HEX, Bore::Round { diameter: BEARING }];
    for (n, p) in [middle, back, front].into_iter().enumerate() {
        let bore = turning[n.min(1)];
        let y = side_of(s, 262.3, WIDE);
        let ring = |d: f64, long: f64, bore: Bore| rod(up(0.0, 0.0, (WIDE - long) / 2.0), d, long, bore);
        let rim = shop.solid("Wheel", "nylon", vec![
            ("Rim", ring(138.0, WIDE, Bore::Round { diameter: 124.0 })), ("Disc", ring(126.0, 6.0, bore)), ("Hub", ring(52.0, WIDE, bore)),
            ("Openings", holes(up(0.0, 0.0, WIDE), super::ring(6, 88.0, 0.0), 28.0)),
        ], on_y(p, y));
        shop.color(rim, "#24272b");
        let tread = shop.solid("Wheel tread", "rubber", vec![("Tread", rod(up(0.0, 0.0, 0.0), 152.4, WIDE, Bore::Round { diameter: 138.0 }))], on_y(p, y));
        shop.color(tread, "#74797f");
    }
    // Belts of 655 mm: the back one is outside of the wheels, the front one is inside
    let base = shop.group;
    shop.belt(&format!("{side} back drive"), [42, 42], [back, middle], s * 299.7, 15.0, [turning[1], HEX], [base; 2])?;
    shop.belt(&format!("{side} front drive"), [42, 42], [middle, front], s * 250.2, 15.0, [HEX, turning[1]], [base; 2])?;
    for p in [back, front] {
        for i in [inner, outer] {
            shop.drill(i, [p[0], 0.0, p[1]], Y, 9.6)?;
        }
        let long = WEBS[1] + SHEET - WEBS[0];
        shop.solid("Wheel axle", "steel", vec![
            ("Axle", rod(up(0.0, 0.0, -4.0), 9.525, long + 8.0, Bore::None)), ("Head", rod(up(0.0, 0.0, -5.0), 15.0, 5.0, Bore::None)), ("Nut", rod(up(0.0, 0.0, long), 15.0, 5.0, Bore::None)),
        ], on_y(p, side_of(s, WEBS[0], long)));
        for y in [262.3, 279.7, if p == back { 300.0 } else { 242.0 }] {
            shop.solid("Wheel bearing", "steel", vec![("Bearing", rod(up(0.0, 0.0, 0.0), BEARING, 8.0, Bore::Round { diameter: 9.525 }))], on_y(p, side_of(s, y, 8.0)));
        }
        let gaps = if p == back { [(231.0, 31.2), (309.3, 8.1)] } else { [(231.0, 10.9), (288.0, 29.4)] };
        for (y, long) in gaps {
            shop.solid("Axle spacer", ALU, vec![("Ring", rod(up(0.0, 0.0, 0.0), 15.0, long, Bore::Round { diameter: 9.6 }))], on_y(p, side_of(s, y, long)));
        }
    }
    // Gearbox with two motors: 14 to 50 and 16 to 48 teeth
    let cluster = at(-299.2, 65.3);
    let motors = [at(-260.5, 52.8), at(-337.9, 52.8)];
    let around_ = |less: f64| vec![(motors[0], 34.0 - less), (motors[1], 34.0 - less), (cluster, 40.0 - less), (middle, 36.0 - less)];
    let plate = shop.side_plate(&format!("{side} gearbox plate"), &band(&around_(0.0)), 3.0, side_of(s, 187.0, 3.0));
    let wall = shop.side_plate(&format!("{side} gearbox housing"), &[around(&around_(0.0)), around(&around_(3.0))], 38.6, side_of(s, 190.0, 38.6));
    for i in [plate, wall] {
        shop.material(i, "nylon");
        shop.color(i, "#1f2225");
    }
    shop.shaft(&format!("{side} gearbox shaft"), middle, { let a = side_of(s, 190.0, 133.9); [a, a + 133.9] })?;
    shop.bearing(&[inner], middle, s, WEBS[0], -1.0)?;
    shop.bearing(&[outer], middle, s, WEBS[1] + SHEET, 1.0)?;
    let shaft = Bore::Round { diameter: 9.525 };
    shop.solid("Cluster shaft", "steel", vec![("Shaft", rod(up(0.0, 0.0, 0.0), 9.525, 38.6, Bore::None))], on_y(cluster, side_of(s, 190.0, 38.6)));
    let gear = |shop: &mut Shop, teeth: u32, bore: Bore, p: P, y: f64, turn: f64| toothed(shop, teeth, 11.0, bore, p, side_of(s, y, 11.0), turn);
    gear(shop, 48, HEX, middle, 211.5, 0.0);
    gear(shop, 16, shaft, cluster, 211.5, mesh(48, 16, 0.0, line(middle, cluster), false));
    gear(shop, 50, shaft, cluster, 197.0, 0.0);
    for (n, p) in motors.into_iter().enumerate() {
        gear(shop, 14, Bore::Round { diameter: 8.0 }, p, 197.0, mesh(50, 14, 0.0, line(cluster, p), false));
        shop.motor(&format!("{side} drive motor {}", n + 1), "cim", &[plate], lay([p[0], s * 187.0, p[1]], scale(Y, -s), X))?;
    }
    for (y, long) in [(234.95, 5.7), (259.75, 2.5), (287.75, 2.4), (309.25, 4.2)] {
        shop.collar(middle, side_of(s, y, long), long);
    }
    Ok(())
}

fn toothed(shop: &mut Shop, teeth: u32, width: f64, bore: Bore, p: P, y: f64, turn: f64) -> Item {
    let steel = teeth < 30;
    let item = shop.solid(&format!("Gear {teeth}T"), if steel { "steel" } else { "nylon" }, vec![("Teeth", gear_kind(teeth, (M, 14.5), width, 0.15, bore, 0.0))], on_y(p, y).then_local(&Transform::turn(Z, turn)));
    shop.color(item, if steel { "#8a9098" } else { PRINTED });
    item
}

/// Ring on a hex shaft in the colours of the kit
fn spacer(shop: &mut Shop, name: &str, p: P, y: f64, long: f64, color: &'static str) {
    let i = shop.solid(name, PRINT, vec![("Ring", rod(up(0.0, 0.0, 0.0), SPACER, long, HEX))], on_y(p, y));
    shop.color(i, color);
}

/// Rollers, launcher and the plates that carry them. Gives the plates.
fn fuel(shop: &mut Shop, webs: [Item; 2]) -> Done<[Item; 2]> {
    shop.section("Fuel mechanism", webs[0]);
    let base = shop.group;
    let p = |q: P| at(q[0], q[1]);
    let (launcher, feeder, upper, lower, motor) = (p(LAUNCHER), p(FEEDER), p(UPPER), p(LOWER), p(MOTOR));
    let outline: Vec<(P, f64)> = [
        ([-572.0, 66.0], 3.0), ([-585.0, 94.0], 6.0), ([-616.0, 113.0], 14.0), ([-612.0, 146.0], 14.0), ([-593.0, 169.0], 12.0), ([-579.0, 210.0], 30.0), ([-594.0, 262.0], 30.0), ([-629.0, 352.0], 20.0),
        ([-624.0, 440.0], 10.0), ([-370.0, 440.0], 10.0), ([-370.0, 104.0], 8.0), ([-430.0, 88.0], 8.0), ([-455.0, 62.0], 8.0),
    ].map(|(q, r)| (p(q), r)).to_vec();
    let window = vec![Segment::Circle { center: at(-432.0, 138.0), radius: 27.0 }];
    let mut plates = [0; 2];
    for (i, s, side) in SIDES {
        plates[i] = shop.side_plate(&format!("{side} fuel plate"), &[rounded(&outline), window.clone()], PLATE[1], side_of(s, PLATE[0], PLATE[1]));
        shop.called(plates[i], "Fuel side plate");
        for y in [-560.0, -530.0, -500.0, -470.0] {
            let [x, z] = at(y, 72.0);
            shop.bolt(&[plates[i], webs[i]], [x, s * FACE, z], scale(Y, s))?;
        }
        for q in [launcher, feeder, upper, lower] {
            shop.bearing(&[plates[i]], q, s, FACE, 1.0)?;
        }
    }
    let braces = [[-377.0, 352.0], [-610.0, 424.0], [-615.0, 355.2], [-594.3, 290.0]].map(p);
    for (n, q) in braces.into_iter().enumerate() {
        churro(shop, "Brace", q, [-PLATE[0], PLATE[0]]);
        for (i, s, _) in SIDES {
            shop.screw(&[plates[i]], [q[0], s * FACE, q[1]], scale(Y, s), 16.0)?;
        }
        if n > 0 {
            spacer(shop, "Hood spacer", q, -25.4, 50.8, YELLOW);
        }
    }
    hood(shop, launcher, &braces[1..])?;

    // What turns: launcher, feeder, and the two rollers of the intake
    let round = Bore::Round { diameter: 8.0 };
    let long = 279.4;
    let turns = [0; 4].map(|_| shop.body(base));
    let [first, second, third, fourth] = turns;
    shop.group = first;
    shop.shaft("Launcher shaft", launcher, [-long, long])?;
    let flywheel = shop.solid("Launcher flywheel", "steel", vec![("Disc", rod(up(0.0, 0.0, 0.0), 86.36, 6.35, HEX))], on_y(launcher, -3.175));
    shop.color(flywheel, "#8d939b");
    for (_, s, _) in SIDES {
        let y = side_of(s, 3.175, 25.4);
        let wheel = shop.solid("Launcher wheel", "rubber", vec![("Tread", rod(up(0.0, 0.0, 0.0), 101.6, 25.4, Bore::Round { diameter: 62.0 })), ("Disc", rod(up(0.0, 0.0, 7.7), 64.0, 10.0, HEX)), ("Hub", rod(up(0.0, 0.0, 0.0), 26.0, 25.4, HEX))], on_y(launcher, y));
        shop.color(wheel, "#c14a2b");
        shop.collar(launcher, side_of(s, 28.575, 12.7), 12.7);
    }
    // The part with gear and pulley is there twice: on the motor and on the launcher
    let turn = mesh(50, 50, 0.0, line(launcher, motor), false);
    geared_pulley(shop, launcher, HEX, 0.0)?;
    shop.collar(launcher, 260.2, 12.7);
    shop.group = base;
    geared_pulley(shop, motor, round, turn)?;

    shop.group = second;
    shop.shaft("Feeder shaft", feeder, [-long, long])?;
    toothed(shop, 84, 9.5, HEX, feeder, -(235.0 + 9.5), 0.0);
    shop.collar(feeder, 230.3, 12.7);
    shop.group = base;
    toothed(shop, 10, 12.7, round, motor, -(234.0 + 12.7), mesh(84, 10, 0.0, line(feeder, motor), false));

    shop.group = third;
    shop.shaft("Upper intake shaft", upper, [-long, long])?;
    let (steps, total) = pulley_steps(BeltProfile::Htd5m, 32, 15.0, 2.0, 0.0, HEX);
    let transition = shop.solid("Pulley 32T", PRINT, steps, on_y(upper, BESIDE + 0.1));
    shop.color(transition, PRINTED);
    shop.collar(upper, BESIDE + 0.1 + total, 12.7);
    shop.group = fourth;
    shop.shaft("Lower intake shaft", lower, [-long, long])?;
    shop.collar(lower, 230.3, 12.7);

    shop.group = base;
    let away = far(motor, upper);
    let along = [(upper[0] - motor[0]) / away, 0.0, (upper[1] - motor[1]) / away];
    let y = BESIDE + 0.1 + super::drive::FLANGE + 0.5;
    let belt = shop.solid("Intake belt 105T", "rubber", belt_steps(BeltProfile::Htd5m, [16, 32], away, 1.73, 15.0), lay([motor[0], y + 15.0, motor[1]], [0.0, -1.0, 0.0], along));
    shop.color(belt, "#20242a");
    shop.belt("Lower intake", [24, 24], [upper, lower], -(BESIDE + 0.1 + total / 2.0), 15.0, [HEX, HEX], [third, fourth])?;
    for q in [upper, lower] {
        shop.within(if q == upper { third } else { fourth }, |s| s.collar(q, -(BESIDE + 0.1 + total + 12.7), 12.7));
    }

    // Wheels, flaps and spacers of the three rollers
    for (group, q, flaps) in [(second, feeder, Some(43.0)), (third, upper, Some(35.0)), (fourth, lower, None)] {
        shop.group = group;
        for (_, s, _) in SIDES {
            for y in [38.1, 127.0] {
                shop.bought("Roller wheel", WHEEL, on_y(q, side_of(s, y, 12.7)))?;
            }
            for (y, long) in [(50.8, 76.2), (139.7, 76.2)] {
                spacer(shop, "Roller spacer", q, side_of(s, y, long), long, YELLOW);
            }
            spacer(shop, "Roller end spacer", q, side_of(s, 215.9, 6.2), 6.2, PRINTED);
            if flaps.is_some() {
                spacer(shop, "Flap spacer", q, side_of(s, 25.4, 12.7), 12.7, YELLOW);
            }
        }
        match flaps {
            None => spacer(shop, "Roller spacer", q, -38.1, 76.2, YELLOW),
            Some(r) => {
                for n in 0..4 {
                    let blade = |x: f64| centred(x, 0.0, 0.5, [r - 9.0, 5.0, 11.7], Mode::Add);
                    let steps = vec![("Core", rod(up(0.0, 0.0, 0.0), 25.0, 12.7, HEX)), ("Flap", blade((r + 9.0) / 2.0)), ("Other flap", blade(-(r + 9.0) / 2.0))];
                    let i = shop.solid(if r > 40.0 { "Feeder flap" } else { "Intake flap" }, "rubber", steps, on_y(q, -25.4 + 12.7 * n as f64).then_local(&Transform::turn(Z, n as f64 * PI / 3.0)));
                    shop.color(i, "#3a3e44");
                }
            }
        }
    }

    shop.group = base;
    let slope = std::f64::consts::FRAC_1_SQRT_2;
    for (i, s, name) in [(0, 1.0, "Launcher motor"), (1, -1.0, "Feeder motor")] {
        shop.motor(name, "cim", &[plates[i]], lay([motor[0], s * PLATE[0], motor[1]], scale(Y, -s), [slope, 0.0, slope]))?;
        // The plate hides the shaft of the motor
        shop.solid("Motor shaft", "steel", vec![("Shaft", rod(up(0.0, 0.0, 0.0), 8.0, 36.0, Bore::None))], on_y(motor, side_of(s, PLATE[0], 36.0)));
    }

    let turn = |shop: &mut Shop, name: &str, group: Group, q: P, way: f64| shop.joint(name, JointKind::Revolute, base, group, [q[0], 0.0, q[1]], scale(Y, way), None);
    // Forward is the direction that shoots
    let launch = turn(shop, "Launcher", first, launcher, -1.0);
    let feed = turn(shop, "Feeder", second, feeder, -1.0);
    for (name, group, q) in [("Upper intake", third, upper), ("Lower intake", fourth, lower)] {
        let j = turn(shop, name, group, q, 1.0);
        shop.follow(j, launch, 0.5);
    }
    // Steel disc of 0.29 kg, wheels and gears
    shop.power("Launcher and intake", "cim", 1, 1.0, 60.0, Some(launch), MechanismKind::Flywheel { inertia_kg_m2: 0.0011, target_rpm: 2700.0 });
    shop.drives.last_mut().ok_or("no launcher")?.sim = json!({ "role": "shooter" });
    shop.power("Feeder", "cim", 1, 8.4, 60.0, Some(feed), MechanismKind::Flywheel { inertia_kg_m2: 0.0006, target_rpm: 420.0 });
    shop.drives.last_mut().ok_or("no feeder")?.sim = json!({ "role": "feeder" });
    Ok(plates)
}

/// Pulley with 16 teeth and gear with 50 teeth in one piece
fn geared_pulley(shop: &mut Shop, p: P, bore: Bore, turn: f64) -> Done {
    let (mut steps, total) = pulley_steps(BeltProfile::Htd5m, 16, 15.0, 2.0, 0.0, bore);
    steps.push(("Gear", gear_kind(50, (M, 14.5), 10.8, 0.15, bore, total)));
    let i = shop.solid("Gear 50T with pulley 16T", PRINT, steps, on_y(p, BESIDE + 0.1).then_local(&Transform::turn(Z, turn)));
    shop.color(i, PRINTED);
    Ok(())
}

/// Two curved plates that lead the piece around the launcher wheels
fn hood(shop: &mut Shop, center: P, braces: &[P]) -> Done {
    let on = |r: f64, deg: f64| { let a = deg.to_radians(); [center[0] + r * a.cos(), center[1] + r * a.sin()] };
    let (r, half) = (184.15, 12.7);
    let (top, low) = (24.0, -28.4);
    let a = f64::to_radians(low);
    let down = |p: P| [p[0] + 63.5 * a.sin(), p[1] - 63.5 * a.cos()];
    let (o, i) = (on(r + half, low), on(r - half, low));
    let (o2, i2) = (down(o), down(i));
    let end = { let m = down(on(r, low)); [m[0] + half * a.sin(), m[1] - half * a.cos()] };
    let cap = { let (m, t) = (on(r, top), f64::to_radians(top)); [m[0] - half * t.sin(), m[1] + half * t.cos()] };
    let outline = vec![
        Segment::Arc { from: on(r + half, top), mid: on(r + half, (top + low) / 2.0), to: o }, Segment::Line { from: o, to: o2 }, Segment::Arc { from: o2, mid: end, to: i2 },
        Segment::Line { from: i2, to: i }, Segment::Arc { from: i, mid: on(r - half, (top + low) / 2.0), to: on(r - half, top) }, Segment::Arc { from: on(r - half, top), mid: cap, to: on(r + half, top) },
    ];
    for (_, s, side) in SIDES {
        let plate = shop.side_plate(&format!("{side} hood"), &[outline.clone()], 6.35, side_of(s, 25.4, 6.35));
        shop.called(plate, "Hood");
        shop.material(plate, "nylon");
        shop.color(plate, "#b9bec5");
        for p in braces {
            shop.drill(plate, [p[0], 0.0, p[1]], Y, 14.8)?;
            shop.solid("Brace collar", ALU, vec![("Ring", rod(up(0.0, 0.0, 0.0), 24.0, 12.7, Bore::Hex { across_flats: 12.7 }))], on_y(*p, side_of(s, 31.75, 12.7)));
        }
    }
    Ok(())
}

/// Clear walls, the floor below them and the guides for the pieces
fn hopper(shop: &mut Shop, plate: Item) -> Done {
    shop.section("Hopper", plate);
    const T3: f64 = 3.0;
    const WIDE: f64 = 223.8;
    let sheet = |shop: &mut Shop, name: &str, points: &[P], half: f64, material: &str| -> Item {
        let points: Vec<P> = points.iter().map(|q| at(q[0], q[1])).collect();
        let i = shop.side_plate(name, &[lines(&points)], 2.0 * half, -half);
        shop.material(i, material);
        i
    };
    sheet(shop, "Intake base plate", &[[-498.0, -15.0], [-424.0, 86.0], [-327.0, 113.0], [-327.0, 110.4], [-422.6, 83.8], [-495.8, -16.4]], 225.0, "aluminium_5052");
    let floor = |y: f64| 88.4 + (y + 424.0) * 0.2918;
    let door = |y: f64| 171.6 + (y + 142.0) * 0.3158;
    sheet(shop, "Hopper floor", &[[-424.0, floor(-424.0) + T3], [-143.5, floor(-143.5) + T3], [-143.5, floor(-143.5)], [-424.0, floor(-424.0)]], WIDE, POLY);
    sheet(shop, "Battery door", &[[-142.0, door(-142.0) + T3], [9.6, door(9.6) + T3], [9.6, door(9.6)], [-142.0, door(-142.0)]], WIDE, POLY);
    let side: Vec<P> = [[-369.0, 440.0], [11.0, 440.0], [11.0, 219.0], [-369.0, 108.0]].map(|q| at(q[0], q[1])).to_vec();
    for (_, s, name) in SIDES {
        let i = shop.side_plate(&format!("{name} hopper wall"), &[lines(&side)], T3, side_of(s, WIDE + 0.1, T3));
        shop.called(i, "Hopper wall, side");
        shop.material(i, POLY);
    }
    let ([x, low], [_, high]) = (at(14.1, 224.0), at(14.1, 440.0));
    let back = shop.front_plate("Hopper wall, back", &[lines(&[[-WIDE, low], [WIDE, low], [WIDE, high], [-WIDE, high]])], T3, x);
    shop.material(back, POLY);
    // The guides stand on the floor and push the pieces to the middle
    let front: Vec<P> = vec![[0.0, 8.0], [96.0, 8.0], [116.0, 7.0], [181.0, 78.5], [181.0, 100.0], [150.0, 124.0], [36.0, 124.0], [0.0, 80.0]];
    let rear: Vec<P> = vec![[0.0, 112.0], [60.0, 95.5], [165.0, 115.5], [165.0, 160.0], [125.0, 212.0], [45.0, 212.0], [0.0, 180.0]];
    for (_, s, _) in SIDES {
        for (name, points, from, to) in [("Front guide", &front, [-577.0, 191.0], [-431.8, 82.0]), ("Rear guide", &rear, [-462.0, 205.0], [-356.0, 79.0])] {
            let (a, b) = (mirror(s * from[1], from[0], -51.6), mirror(s * to[1], to[0], -51.6));
            let long = (b[0] - a[0]).hypot(b[1] - a[1]);
            let u = [(b[0] - a[0]) / long, (b[1] - a[1]) / long, 0.0];
            let points: Vec<P> = points.iter().map(|[x, z]| [*x, z + 51.6]).collect();
            let i = shop.plate(name, &[lines(&points)], 2.0, lay(a, [u[1], -u[0], 0.0], u));
            shop.material(i, POLY);
            shop.color(i, "#6d7278");
        }
    }
    Ok(())
}

/// Panel with the parts of the control system
fn electronics(shop: &mut Shop, webs: [Item; 2]) -> Done {
    shop.section("Electronics", webs[0]);
    let flat = |y: f64, x: f64| [at(y, 0.0)[0], x];
    // Narrow between the wheels and the gearboxes, wide where the space between two wheels is free
    let (n, w) = (185.0, FRAME[1]);
    let outline = [[3.0, -n], [3.0, n], [-157.0, n], [-157.0, w], [-219.0, w], [-219.0, n], [-293.0, n], [-293.0, -n], [-219.0, -n], [-219.0, -w], [-157.0, -w], [-157.0, -n]].map(|[y, x]| flat(y, x));
    let low = at(0.0, 84.9)[1];
    let top = low + 11.6;
    let battery = [[-19.0, -4.0], [-19.0, 180.5], [-101.0, 180.5], [-101.0, -4.0]].map(|[y, x]| flat(y, x));
    let panel = shop.flat_plate("Electronics panel", &[lines(&outline), lines(&battery)], 11.6, low);
    shop.material(panel, "plywood");
    shop.color(panel, "#cda671");
    // The battery stands in the panel on its own plate
    let [x, z] = at(-60.0, 5.2);
    shop.bought("Battery", "mk-es17-12", lay([x, 88.0, z], Z, Y))?;
    let tray = [[30.0, 14.0], [30.0, 175.0], [-121.0, 175.0], [-121.0, 14.0]].map(|[y, x]| flat(y, x));
    shop.flat_plate("Battery plate", &[lines(&tray)], SHEET, at(0.0, 2.4)[1]);
    for y in [40.0, 150.0] {
        let [x, z] = at(-110.0, 2.4 + SHEET);
        shop.solid("Battery post", ALU, vec![("Bar", FeatureKind::HexShaft { frame: up(0.0, 0.0, 0.0), across_flats: 12.7, length: low - z, bore: Bore::Round { diameter: THREAD } })], shift(x, y, z));
    }
    let [x0, z0] = at(-99.9, 172.6);
    let strap = shop.solid("Battery strap", "nylon", vec![
        ("Top", block(up(x0 - 79.8, 80.0, z0), [79.8, 32.0, 1.6], Mode::Add)), ("Back leg", block(up(x0 - 1.6, 80.0, top), [1.6, 32.0, z0 - top + 1.6], Mode::Add)),
        ("Other leg", block(up(x0 - 79.8, 80.0, top), [1.6, 32.0, z0 - top + 1.6], Mode::Add)),
    ], Transform::default());
    shop.color(strap, "#1d2024");
    let mut put = |name: &str, key: &str, y: f64, x: f64, turn: f64| {
        let [px, py] = flat(y, x);
        shop.bought(name, key, shift(px, py, top).then_local(&Transform::turn(Z, turn * PI / 2.0)))
    };
    // Quarter turns: the sockets of each device look to a free place
    let pdh = put("Power distribution", "rev-pdh", -199.5, -58.0, -1.0)?;
    let brain = put("Robot controller", "ni-roborio-2", -71.0, -110.0, -1.0)?;
    let mut drivers = vec![];
    for (n, (y, x, turn)) in [(-166.0, 133.0, 1.0), (-201.8, 133.0, 1.0), (-237.6, 133.0, 1.0), (-273.4, 133.0, 1.0), (-222.0, 75.5, 0.0), (-196.0, -196.0, 0.0)].into_iter().enumerate() {
        drivers.push(put(&format!("Motor controller {}", n + 1), "rev-spark-max", y, x, turn)?);
    }
    put("Main breaker", "bussmann-cb285-120", -194.0, -284.0, 1.0)?;
    let [x, z] = at(-526.0, 311.0);
    shop.bought("Radio", "vivid-vh-109", lay([x, -FACE, z], [0.0, -1.0, 0.0], Z))?;
    let [x, z] = at(-526.0, 412.0);
    shop.bought("Robot signal light", "allen-bradley-rsl-855pb", lay([x, -FACE, z], [0.0, -1.0, 0.0], X))?;
    // The program of FIRST has the power distribution at 1 and the controllers after it
    let number = |id: u8| Electrical { can_id: Some(id), ..Default::default() };
    shop.electrical(pdh, number(1));
    shop.electrical(brain, number(0));
    for (n, item) in drivers.into_iter().enumerate() {
        shop.electrical(item, Electrical { can_id: Some(2 + n as u8), breaker_a: Some(40.0), wire_awg: Some(12), ..Default::default() });
    }
    Ok(())
}

/// Padding and wood around the frame; the front is open for the pieces
fn bumpers(shop: &mut Shop, web: Item, v: &Values) -> Done {
    shop.section("Bumpers", web);
    const WOOD: f64 = 19.05;
    const PAD: f64 = 63.5;
    const HIGH: f64 = 127.0;
    const GAP: f64 = 0.3;
    let low = at(0.0, -8.0)[1];
    let color = if v.text("color") == "red" { "#b3262e" } else { "#2456a6" };
    let team = v.text("team").trim().to_owned();
    let (fx, fy) = (FRAME[0] + GAP, FRAME[1] + GAP);
    let bent = |s: f64, a: f64, b: f64, end: f64| -> Vec<P> {
        // From the back along the side and around the front corner
        [[-fx, fy + a], [-fx, fy + b], [fx + b, fy + b], [fx + b, end], [fx + a, end], [fx + a, fy + a]].map(|[x, y]| [x, s * y]).to_vec()
    };
    let mut put = |name: &str, points: &[P], at: f64, material: &str, color: &'static str| {
        let i = shop.flat_plate(name, &[lines(points)], HIGH, at);
        shop.material(i, material);
        shop.color(i, color);
        i
    };
    for (_, s, side) in SIDES {
        put(&format!("{side} bumper, wood"), &bent(s, 0.0, WOOD, 210.0), low, "plywood", "#cda671");
        put(&format!("{side} bumper, padding"), &bent(s, WOOD + 0.05, WOOD + PAD, 210.0), low, "", color);
    }
    let across = |a: f64, b: f64| -> Vec<P> { let y = fy + WOOD + PAD; vec![[-fx - a, -y], [-fx - a, y], [-fx - b, y], [-fx - b, -y]] };
    put("Back bumper, wood", &across(0.05, WOOD), low, "plywood", "#cda671");
    put("Back bumper, padding", &across(WOOD + 0.05, WOOD + PAD), low, "", color);
    if !team.is_empty() {
        let high = 100.0f64.min(90.0 * 2.0 * (fx - 40.0) / frc_model::text::width(&team, 90.0));
        let text = |s: &mut Shop, name: &str, high: f64, at: Vec3, out: Vec3, x: Vec3| {
            let i = s.solid(name, "", vec![("Number", FeatureKind::Text { frame: up(0.0, 0.0, 0.0), text: team.clone(), height: high, depth: 0.5, mode: Mode::Add })], lay(at, out, x));
            s.color(i, "#ffffff");
        };
        let z = low + HIGH / 2.0;
        let (x, y) = (fx + WOOD + PAD, fy + WOOD + PAD);
        text(shop, "Left bumper number", high, [0.0, y, z], Y, scale(X, -1.0));
        text(shop, "Right bumper number", high, [0.0, -y, z], scale(Y, -1.0), X);
        text(shop, "Back bumper number", high, [-x, 0.0, z], scale(X, -1.0), scale(Y, -1.0));
    }
    shop.note("The mass of the padding and of the fabric is not known. Weigh your bumpers.");
    Ok(())
}
