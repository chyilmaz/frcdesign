//! FTC robots from channels with holes every 24 mm: drive bases, an arm, and a whole robot with electronics.

use super::arms::LIFT;
use super::chassis::mesh;
use super::drive::gear_kind;
use super::mech::*;
use super::shoot::turned;
use super::shop::*;
use super::*;
use frc_model::math::{Vec3, add, perpendicular, scale};

const GROUP: &str = "FTC";
/// Size of the channels, their wall, and the distance of their large holes
const SIZE: f64 = 48.0;
const WALL: f64 = 2.5;
const PITCH: f64 = 24.0;
const AXLE: f64 = 48.0;
const PLATE: f64 = 3.0;
/// Plates that carry the arm, and their distance: the motor lies between them
const CHEEK: f64 = 4.0;
const HALF: f64 = 60.0;
const NUT: f64 = 4.85;
const M4: f64 = 4.0;
const M4_FREE: f64 = 4.5;
const REX: Bore = Bore::Hex { across_flats: 7.0 };
/// From a plate to the gear on it: the head of a screw and some air
const AIR: f64 = 5.5;
const GEAR: f64 = 10.0;
const TEETH: [u32; 2] = [20, 80];
/// Largest size at the start in FTC
const CUBE: f64 = 457.2;

fn motor_choice(start: &str) -> Field {
    let all = [("gobilda-5203-223", "5203, 223 rpm"), ("gobilda-5203-312", "5203, 312 rpm"), ("gobilda-5203-435", "5203, 435 rpm"), ("gobilda-5203-1150", "5203, 1150 rpm")];
    choice("motor", "Motor", &all, start, "Motor with its gearbox. A lower speed gives more torque.")
}

fn size_fields() -> Vec<Field> {
    vec![
        choice("length", "Length of the frame", &[("14", "360 mm"), ("15", "384 mm"), ("16", "408 mm"), ("17", "432 mm")], "16", "Length of the side channels."),
        choice("width", "Width of the frame", &[("11", "288 mm"), ("12", "312 mm"), ("13", "336 mm")], "11", "Length of the cross channels. The wheels are outside."),
    ]
}

fn arm_fields() -> Vec<Field> {
    vec![
        mm("arm", "Length of the arm", [180.0, 320.0], 260.0, "From the pivot to the last rod."),
        mm("pivot", "Height of the pivot", [250.0, 360.0], 330.0, "Above the floor."),
    ]
}

pub(super) fn defs() -> Vec<Def> {
    let t = |id, name, about, fields, build| Def { id, class: "template", group: GROUP, name, about, fields, single: false, presets: vec![], build };
    vec![
        t("ftc_mecanum", "FTC mecanum drive", "Four motors, each with its own mecanum wheel. The robot drives in all directions.", [size_fields(), vec![motor_choice("gobilda-5203-312")]].concat(), |k, v| alone(k, v, true)),
        t("ftc_tank", "FTC tank drive", "Four motors with rubber wheels at the back and omni wheels at the front.", [size_fields(), vec![motor_choice("gobilda-5203-312")]].concat(), |k, v| alone(k, v, false)),
        t("ftc_arm", "FTC arm", "An arm between two plates, with a pair of gears. It goes over the back down to the floor.", [arm_fields(), vec![motor_choice("gobilda-5203-223")]].concat(), arm_alone),
    ]
}

pub(super) fn robots() -> Vec<Def> {
    let fields = [
        vec![choice("base", "Drive base", &[("mecanum", "Mecanum drive"), ("tank", "Tank drive")], "mecanum", "How the robot drives.")],
        size_fields(),
        vec![motor_choice("gobilda-5203-312"), choice("main", "Main mechanism", &[("none", "None"), ("arm", "Arm")], "arm", "The mechanism at the back of the robot.")],
        arm_fields().into_iter().map(|f| f.when("main", &["arm"])).collect(),
        vec![flag("electronics", "Electronics", true, "Battery, Control Hub, an Expansion Hub for the fifth motor, and the wires.")],
    ].concat();
    let example = |name, about, values: Value| Preset { name, about, values };
    vec![Def {
        id: "robot_ftc", class: "robot", group: "Robots", name: "FTC robot", about: "A whole robot inside of the 18 in cube from your answers, with electronics and wires.", fields, single: false, build: robot,
        presets: vec![
            example("Mecanum robot with an arm", "The arm collects at the back and scores at the front.", json!({ "base": "mecanum", "length": "16", "main": "arm" })),
            example("Mecanum drive base", "Only the drive base and the electronics, to learn to drive.", json!({ "base": "mecanum", "length": "15", "main": "none" })),
            example("Tank robot with an arm", "Rubber wheels that push well, and an arm.", json!({ "base": "tank", "length": "17", "width": "12", "main": "arm" })),
        ],
    }]
}

// --- screws ---

/// M4 screw with a nut at `low`. Channels have their own holes, so the caller gives the grip.
fn bolt(shop: &mut Shop, items: &[Item], low: Vec3, out: Vec3, grip: f64) -> Done {
    for i in items {
        shop.drill(*i, low, out, M4_FREE)?;
    }
    let key = length(grip + NUT, 30.0, false)?;
    let x = perpendicular(out);
    shop.bought("Screw", &key, lay(add(low, scale(out, grip)), out, x))?;
    shop.bought("Nut", "gobilda-nylock-m4", lay(low, scale(out, -1.0), x))?;
    Ok(())
}

/// M4 screw whose thread begins at `seat` and is `depth` deep
fn tap(shop: &mut Shop, items: &[Item], seat: Vec3, out: Vec3, grip: f64, depth: f64) -> Done {
    for i in items {
        shop.drill(*i, seat, out, M4_FREE)?;
    }
    let key = length(grip + 3.0, grip + depth - 0.2, true)?;
    shop.bought("Screw", &key, lay(add(seat, scale(out, grip)), out, perpendicular(out)))?;
    Ok(())
}

fn length(low: f64, high: f64, longest: bool) -> Done<String> {
    let fits: Vec<u32> = [8, 10, 12, 16, 20, 30].into_iter().filter(|l| (low..=high).contains(&(*l as f64))).collect();
    let l = if longest { fits.last() } else { fits.first() };
    l.map(|l| format!("gobilda-shcs-m4-{l}")).ok_or_else(|| format!("no M4 screw of the library has a length from {low:.1} to {high:.1} mm"))
}

/// The four holes that hubs and motors have
const SQUARE: [P; 4] = [[8.0, 8.0], [-8.0, 8.0], [-8.0, -8.0], [8.0, -8.0]];

// --- drive base ---

struct Base {
    deck: Item,
    /// Free part of the deck along X, and its upper side
    x: [f64; 2],
    top: f64,
    /// Length and width with the wheels
    size: P,
    motors: Vec<(String, Item)>,
}

fn drive(shop: &mut Shop, v: &Values, mecanum: bool) -> Done<Base> {
    let holes = |key: &str| v.text(key).parse::<f64>().map_err(|_| "the size is not a number of holes".to_owned());
    let [n, m] = [holes("length")?, holes("width")?];
    let (half, y) = ((n + 1.0) * PITCH / 2.0, (m + 1.0) * PITCH / 2.0);
    let motor = v.text("motor");
    let wide = if mecanum { 38.0 } else { 32.0 };
    // Outside of the channel: the heads of the screws, then the hub with its tip in the wheel
    let wheel_at = y + 4.5 + 20.0;
    let size = [2.0 * half.max(half - 48.0 + AXLE), 2.0 * (wheel_at + wide)];
    need(size[1] <= CUBE, "Width of the frame: the robot is wider than 18 in with these wheels")?;
    let mut sides = [0; 2];
    let mut motors = vec![];
    for (i, s, name) in SIDES {
        let out = scale(Y, s);
        let into = scale(Y, -s);
        sides[i] = shop.bought(&format!("{name} channel"), &format!("gobilda-1120-{n}-hole"), lay([-half, s * (y - SIZE / 2.0), AXLE], X, scale(Z, s)))?;
        for (x, end) in [(half - 48.0, "front"), (48.0 - half, "back")] {
            let seat = [x, s * (y - WALL), AXLE];
            let item = shop.bought(&format!("{name} {end} motor"), motor, lay(seat, into, X))?;
            motors.push((format!("{name} {end} motor"), item));
            for [a, b] in SQUARE {
                tap(shop, &[], add(seat, [a, 0.0, b]), out, WALL, 10.0)?;
            }
            let base = shop.group;
            let group = shop.body(base);
            shop.bought("Hub", "gobilda-hyper-hub-8mm-rex", lay([x, s * (wheel_at + 2.0), AXLE], into, X))?;
            let key = if mecanum { "gobilda-mecanum-96" } else if end == "front" { "gobilda-omni-96" } else { "gobilda-rhino-96" };
            shop.bought(&format!("{name} {end} wheel"), key, lay([x, s * wheel_at, AXLE], out, X))?;
            shop.group = base;
            shop.joint(&format!("{name} {end} wheel"), JointKind::Revolute, base, group, [x, s * wheel_at, AXLE], LIFT, None);
        }
    }
    // The cross channels lie on the side channels and are open at the top
    let floor = AXLE + SIZE / 2.0;
    for (x, name) in [(half - PITCH, "Front cross channel"), (PITCH - half, "Back cross channel")] {
        shop.bought(name, &format!("gobilda-1120-{m}-hole"), lay([x, -y, floor + SIZE / 2.0], Y, scale(X, -1.0)))?;
        for (_, s, _) in SIDES {
            for [a, b] in SQUARE {
                bolt(shop, &[], [x + a, s * (y - PITCH) + b, floor - WALL], Z, 2.0 * WALL)?;
            }
        }
    }
    let x = [SIZE + 0.5 - half, half - SIZE - 0.5];
    let deck = shop.flat_plate("Deck", &[round_box(x[0], -y, x[1] - x[0], 2.0 * y, 3.0)], PLATE, floor);
    for k in [3.0, ((n + 1.0) / 2.0).floor(), n - 2.0] {
        for (_, s, _) in SIDES {
            bolt(shop, &[deck], [k * PITCH + if k == 3.0 { 8.0 } else { -8.0 } - half, s * (y - 16.0), floor - WALL], Z, WALL + PLATE)?;
        }
    }
    let speed = shop.component(motor)?.number("freeSpeedRpm").ok_or("the motor has no documented speed")? / 60.0 * std::f64::consts::PI * 0.096;
    let kind = MechanismKind::Drivetrain { wheel_diameter_mm: 2.0 * AXLE, robot_mass_kg: 12.0, friction: 0.9, wheel_base_mm: 2.0 * half - 96.0, track_width_mm: 2.0 * wheel_at + wide, cg_height_mm: 100.0 };
    shop.power("Drivetrain", motor, 4, 1.0, 9.2, None, kind);
    shop.tell("Length with wheels", size[0], "mm");
    shop.tell("Width with wheels", size[1], "mm");
    shop.tell("Free speed", speed, "m/s");
    shop.note("The screws from the wheels to the hubs are not drawn, because the depth of the holes in the wheel is not documented.");
    Ok(Base { deck, x, top: floor + PLATE, size, motors })
}

fn alone(k: &mut Kit, v: &Values, mecanum: bool) -> Done {
    let mut shop = Shop::new(k.library);
    drive(&mut shop, v, mecanum)?;
    shop.finish(k)
}

// --- arm ---

struct Place {
    /// The plate that carries it, and its upper side
    deck: Item,
    x: f64,
    z: f64,
    /// Nothing is higher than this in front of the pivot, nor behind it as far as the second distance
    front: f64,
    back: P,
}

/// Gives the motor
fn arm(shop: &mut Shop, v: &Values, motor: &str, at: &Place) -> Done<Item> {
    let (long, pivot) = (v.mm("arm"), [at.x, v.mm("pivot")]);
    let outer = HALF + CHEEK;
    let far = (TEETH[0] + TEETH[1]) as f64 / 2.0;
    let motor_at = [at.x, pivot[1] - far];
    need(motor_at[1] - 19.0 >= at.z + 27.0, "Height of the pivot: the motor hits the base")?;
    // Plates and their feet
    let feet = [[at.x - 38.0, at.z + 16.0], [at.x + 38.0, at.z + 16.0]];
    let rods = [[at.x - 38.0, at.z + 46.0], [at.x + 38.0, at.z + 46.0]];
    let outline = band(&[(pivot, 16.0), ([motor_at[0] - 14.0, motor_at[1]], 14.0), ([motor_at[0] + 14.0, motor_at[1]], 14.0), (feet[0], 12.0), (feet[1], 12.0)]);
    let base = shop.group;
    let mut plates = [0; 2];
    for (i, s, name) in SIDES {
        plates[i] = shop.side_plate(&format!("{name} arm plate"), &outline, CHEEK, side_of(s, HALF, CHEEK));
        shop.drill(plates[i], [pivot[0], 0.0, pivot[1]], Y, 14.0)?;
        shop.bought("Bearing", "gobilda-bearing-8mm-rex", on_y(pivot, side_of(s, outer - 5.0, 5.0)))?;
        let l = lines(&[[s * HALF, 0.0], [s * (HALF - 26.0), 0.0], [s * (HALF - 26.0), PLATE], [s * (HALF - PLATE), PLATE], [s * (HALF - PLATE), 26.0], [s * HALF, 26.0]]);
        let foot = shop.solid("Angle 26x26x3", ALU, vec![("Angle", extrude(up(0.0, 0.0, 0.0), sketch(&[l]), 92.0, Mode::Add))], lay([at.x - 46.0, 0.0, at.z], X, Y));
        for p in feet {
            bolt(shop, &[foot, plates[i]], [p[0], s * (HALF - PLATE), p[1]], scale(Y, s), PLATE + CHEEK)?;
        }
        for x in [-24.0, 24.0] {
            bolt(shop, &[foot, at.deck], [at.x + x, s * (HALF - 16.0), at.z - PLATE], Z, 2.0 * PLATE)?;
        }
    }
    for p in rods {
        rod_between(shop, "Cross rod", plates, p, HALF, CHEEK)?;
    }
    // Motor between the plates, its gear outside
    let seat = [motor_at[0], HALF, motor_at[1]];
    shop.drill(plates[0], seat, Y, 14.0)?;
    let item = shop.bought("Arm motor", motor, lay(seat, scale(Y, -1.0), X))?;
    for [a, b] in SQUARE {
        tap(shop, &[plates[0]], add(seat, [a, 0.0, b]), Y, CHEEK, 10.0)?;
    }
    // Everything on the shaft
    let bar = outer + AIR + GEAR;
    let line = super::chassis::line(motor_at, pivot);
    let tooth = |teeth, bore| gear_kind(teeth, (1.0, 20.0), GEAR, 0.15, bore, 0.0);
    let pinion = shop.body(base);
    let steps = vec![("Teeth", tooth(TEETH[0], REX))];
    shop.solid(&format!("Gear {}T module 1", TEETH[0]), "steel", steps, on_y(motor_at, outer + AIR));
    let turning = shop.body(base);
    let end = bar + CHEEK + 20.0;
    shop.solid("Arm shaft", "steel", vec![("Shaft", FeatureKind::HexShaft { frame: Frame::default(), across_flats: 7.0, length: 2.0 * end, bore: Bore::None })], on_y(pivot, -end));
    let steps = vec![("Teeth", turned(tooth(TEETH[1], Bore::Round { diameter: 8.2 }), mesh(TEETH[0], TEETH[1], 0.0, line, false)))];
    let gear = shop.slab(&format!("Gear {}T module 1", TEETH[1]), ALU, steps, GEAR, on_y(pivot, outer + AIR));
    let tip = |back: f64| [pivot[0] + long - back, pivot[1]];
    let mut bars = [0; 2];
    for (i, s, name) in SIDES {
        let ring = if s > 0.0 { AIR } else { AIR + GEAR };
        shop.solid("Shaft spacer", ALU, vec![("Ring", rod(up(0.0, 0.0, 0.0), 12.0, ring, REX))], on_y(pivot, side_of(s, outer, ring)));
        bars[i] = shop.side_plate(&format!("{name} arm bar"), &band(&[(pivot, 18.0), (tip(0.0), 11.0)]), CHEEK, side_of(s, bar, CHEEK));
        shop.called(bars[i], "Arm bar");
        shop.drill(bars[i], [pivot[0], 0.0, pivot[1]], Y, 14.0)?;
        shop.bought("Hub", "gobilda-hyper-hub-8mm-rex", lay([pivot[0], s * (bar + CHEEK - 2.0), pivot[1]], scale(Y, s), X))?;
        for [a, b] in SQUARE {
            let p = [pivot[0] + a, s * (bar + CHEEK), pivot[1] + b];
            let (items, grip) = if s > 0.0 { (vec![gear, bars[i]], GEAR + CHEEK) } else { (vec![bars[i]], CHEEK) };
            tap(shop, &items, p, scale(Y, -s), grip, 8.0)?;
        }
    }
    for back in [0.0, 32.0, long / 2.0] {
        rod_between(shop, "Arm rod", bars, tip(back), bar, CHEEK)?;
    }
    shop.group = base;
    // The lowest angles that go over the robot, and behind it to the floor
    let edge = |a: f64| pivot[1] - long * a.to_radians().sin() - 11.0;
    let low = (0..=40).rev().map(f64::from).find(|a| edge(*a) >= at.front + 4.0).ok_or("Height of the pivot: the arm hits the base")?;
    let over = |a: f64| pivot[1] - at.back[0] * a.to_radians().tan() - 18.0 / a.to_radians().cos() >= at.back[1] + 4.0;
    let high = (0..=60).rev().map(f64::from).find(|a| over(*a) && edge(*a) >= 12.0).ok_or("Height of the pivot: the arm hits the base")?;
    let range = [-low, 180.0 + high];
    let joint = shop.joint("Arm", JointKind::Revolute, base, turning, [pivot[0], 0.0, pivot[1]], LIFT, Some(range));
    let small = shop.joint("Gear of the arm motor", JointKind::Revolute, base, pinion, [motor_at[0], 0.0, motor_at[1]], LIFT, None);
    let ratio = TEETH[1] as f64 / TEETH[0] as f64;
    shop.follow(small, joint, -ratio);
    shop.power("Arm", motor, 1, ratio, 9.2, Some(joint), MechanismKind::Arm { cg_distance_mm: 0.7 * long, load_kg: 0.8, from_deg: range[0], to_deg: range[1] });
    shop.tell("Ratio of the arm", ratio, ": 1");
    shop.tell("Lowest angle", range[0], "°");
    shop.tell("Highest angle", range[1], "°");
    shop.note("The gears hold with their set screws, which are not drawn. The rods at the end carry your tool.");
    Ok(item)
}

/// Round rod between two plates whose inner sides are `y` from the middle
fn rod_between(shop: &mut Shop, name: &str, plates: [Item; 2], at: P, y: f64, thick: f64) -> Done {
    shop.solid(name, ALU, vec![("Rod", rod(up(0.0, 0.0, 0.0), 10.0, 2.0 * y, Bore::Round { diameter: M4 }))], on_y(at, -y));
    for (i, s, _) in SIDES {
        tap(shop, &[plates[i]], [at[0], s * y, at[1]], scale(Y, s), thick, 12.0)?;
    }
    Ok(())
}

fn arm_alone(k: &mut Kit, v: &Values) -> Done {
    let mut shop = Shop::new(k.library);
    // As high as it is on a drive base
    let z = AXLE + SIZE / 2.0;
    let deck = shop.flat_plate("Base plate", &[round_box(-55.0, -100.0, 110.0, 200.0, 6.0)], PLATE, z);
    arm(&mut shop, v, v.text("motor"), &Place { deck, x: 0.0, z: z + PLATE, front: z + PLATE, back: [55.0, z + PLATE] })?;
    shop.finish(k)
}

// --- robot ---

fn robot(k: &mut Kit, v: &Values) -> Done {
    let mut shop = Shop::new(k.library);
    let shop = &mut shop;
    let base = drive(shop, v, v.text("base") == "mecanum")?;
    let (with_arm, power) = (v.text("main") == "arm", v.on("electronics"));
    let mut motors = base.motors.clone();
    if with_arm {
        shop.section("Arm", base.deck);
        let x = base.x[0] + 52.0;
        need(x + v.mm("arm") + 11.0 <= CUBE - base.size[0] / 2.0, "Length of the arm: the robot is longer than 18 in at the start")?;
        // The hubs are the highest things in front
        let front = if power { base.top + PLATE + 33.0 + 29.5 } else { base.top + SIZE - PLATE };
        let item = arm(shop, v, "gobilda-5203-223", &Place { deck: base.deck, x, z: base.top, front, back: [52.0 + SIZE + 1.0, base.top - PLATE + SIZE] })?;
        motors.push(("Arm motor".into(), item));
    }
    if power {
        electronics(shop, &base, &motors)?;
    }
    shop.note("The rules of FTC allow 8 motors and an 18 in cube at the start. Read the manual of your season.");
    shop.usual_poses();
    std::mem::replace(shop, Shop::new(k.library)).finish(k)
}

fn electronics(shop: &mut Shop, base: &Base, motors: &[(String, Item)]) -> Done {
    shop.section("Electronics", base.deck);
    let z = base.top;
    let x = base.x[1] - 60.5;
    let quarter = |x: f64, y: f64, z: f64| lay([x, y, z], Z, Y);
    let hub = shop.bought("Control Hub", "rev-control-hub", quarter(x, -46.5, z))?;
    let battery = shop.bought("Battery", "rev-slim-battery", shift(x, 73.5, z))?;
    let wire = |shop: &mut Shop, name: String, kind: WireKind, from: (Item, &'static str), to: (Item, &'static str)| shop.cables.push(Cable { name, from, to, kind });
    wire(shop, "Control Hub power".into(), WireKind::Power, (battery, "XT30"), (hub, "Battery XT30"));
    let mut hubs = vec![hub];
    if motors.len() > 4 {
        // On a shelf above the first one
        let high = 33.0;
        let shelf = shop.flat_plate("Shelf", &[round_box(x - 60.0, -118.0, 120.0, 143.0, 4.0)], PLATE, z + high);
        for (a, b) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            let p = [x + a * 55.5, -46.5 + b * 44.0, z];
            shop.solid("Standoff", ALU, vec![("Rod", rod(up(0.0, 0.0, 0.0), 7.0, high, Bore::Round { diameter: M4 }))], shift(p[0], p[1], z));
            tap(shop, &[base.deck], p, scale(Z, -1.0), PLATE, 12.0)?;
            tap(shop, &[shelf], [p[0], p[1], z + high], Z, PLATE, 12.0)?;
        }
        let second = shop.bought("Expansion Hub", "rev-expansion-hub", quarter(x, -46.5, z + high + PLATE))?;
        wire(shop, "Expansion Hub power".into(), WireKind::Power, (hub, "Battery XT30"), (second, "Battery XT30"));
        wire(shop, "Expansion Hub data".into(), WireKind::Signal, (hub, "RS485"), (second, "RS485"));
        hubs.push(second);
    }
    for (i, (name, item)) in motors.iter().enumerate() {
        wire(shop, format!("{name} power"), WireKind::Power, (hubs[i / 4], "Motor JST-VH"), (*item, "Motor (3.5 mm bullet)"));
        wire(shop, format!("{name} encoder"), WireKind::Signal, (hubs[i / 4], "Encoder JST-PH 4-pin"), (*item, "Encoder JST-XH 4-pin"));
    }
    shop.note("Hubs and battery are held with straps or tape, which are not drawn. The main power switch is not in the library.");
    Ok(())
}
