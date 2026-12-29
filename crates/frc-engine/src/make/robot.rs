//! Whole FRC robots: a drive base, the mechanisms that fit on it, and the electronics with their wires.

use super::arms::{self, Arm};
use super::chassis::{self, Chassis};
use super::intake::{self, Pivot};
use super::lift::{self, Elevator, Lift, Tool};
use super::mech::*;
use super::shoot::{self, Shot};
use super::shop::*;
use super::*;
use frc_model::math::Vec3;

/// The first one that gives a place for all is used; the thick wires need 25 mm to turn
const PAN_GAPS: [f64; 3] = [25.0, 12.0, 3.0];

pub(super) fn defs(library: &Library) -> Vec<Def> {
    let modules: Vec<(&str, &str)> = library.all().filter(|c| matches!(c.shape, Some(crate::library::Shape::Swerve { .. }))).map(|c| (&*c.id, &*c.name)).collect();
    let lifts = ["elevator_one", "elevator_cascade", "elevator_continuous"];
    let arms = ["arm_single", "arm_double", "arm_four_bar", "arm_telescope"];
    let shots = ["shooter_hood", "shooter_turning_hood", "shooter_two"];
    let fields = vec![
        mm("length", "Length of the frame", [640.0, 800.0], 698.5, "Along the driving direction, without bumpers."),
        mm("width", "Width of the frame", [640.0, 800.0], 685.8, "Without bumpers."),
        choice("base", "Drive base", &[("swerve", "Swerve drive"), ("west_coast", "West Coast tank drive"), ("kit_tank", "Tank drive with covered wheels")], "swerve", "How the robot drives."),
        choice("module", "Swerve module", &modules, "sds-mk4i", "The size of the module comes from its drawing.").when("base", &["swerve"]),
        choice("wheel", "Wheel", &[("wcp-colson-5in", "Colson, 5 in"), ("wcp-colson-6in", "Colson, 6 in")], "wcp-colson-5in", "The middle wheels are 3.2 mm lower, so the robot turns more easily.").when("base", &["west_coast", "kit_tank"]),
        motor_field("Drive motor", "wcp-kraken-x60").named("drive"),
        choice("main", "Main mechanism", &[
            ("none", "None"), ("elevator_one", "Elevator, one stage"), ("elevator_cascade", "Elevator, cascade"), ("elevator_continuous", "Elevator, continuous"), ("arm_single", "Arm"),
            ("arm_double", "Arm with an elbow"), ("arm_four_bar", "Four bar arm"), ("arm_telescope", "Telescopic arm"), ("shooter_hood", "Shooter with one wheel shaft and a hood"),
            ("shooter_turning_hood", "Shooter with a hood that turns"), ("shooter_two", "Shooter with two wheel shafts"),
        ], "elevator_cascade", "The mechanism in the middle of the robot."),
        mm("height", "Height of the elevator", [610.0, 1524.0], 900.0, "Above the floor, when it is down.").when("main", &lifts),
        mm("arm", "Length of the arm", [420.0, 800.0], 480.0, "From the pivot to the plate for the tool.").when("main", &arms),
        mm("pivot", "Height of the pivot", [300.0, 1016.0], 450.0, "Above the floor.").when("main", &arms),
        deg("angle", "Angle of the shot", [15.0, 45.0], 40.0, "From the horizontal.").when("main", &shots),
        choice("tool", "Tool", &[("none", "None"), ("claw", "Claw"), ("roller", "End roller")], "claw", "On the elevator or on the arm.").when("main", &[lifts.as_slice(), arms.as_slice()].concat()),
        choice("intake", "Intake", &[("none", "None"), ("pivot", "Intake that turns down"), ("rollers", "Intake with two rollers")], "none", "At the front. An arm above it has a smaller range, so that they do not hit each other."),
        mm("piece", "Size of the game piece", [80.0, 200.0], 150.0, "For the rollers, the shooter and the claw."),
        flag("climber", "Climber", false, "Two telescopic hooks: at the front, or behind the other mechanisms if they need the front."),
        motor_field("Motor of the mechanisms", "wcp-kraken-x60"),
        choice("control", "Electronics", &[("ni-roborio-2", "roboRIO 2"), ("limelight-systemcore", "Systemcore (from 2027)"), ("none", "None")], "ni-roborio-2", "Battery, main breaker, power distribution, controller, radio, light and all power wires."),
    ];
    let example = |name, about, values: Value| Preset { name, about, values };
    vec![Def {
        id: "robot_frc", class: "robot", group: "Robots", name: "FRC robot", about: "A whole robot from your answers, with electronics and wires.", fields, single: false, build,
        presets: vec![
            example("2026 REBUILT", "Swerve drive, an intake that turns down, and a shooter with a hood that turns. It is lower than 30 in.", json!({
                "length": 698.5, "width": 685.8, "main": "shooter_turning_hood", "angle": 40, "intake": "pivot", "piece": 150,
            })),
            example("Elevator with a claw", "Swerve drive with a cascade elevator, inside of the 2025 size at the start.", json!({ "main": "elevator_cascade", "height": 900, "tool": "claw", "piece": 110 })),
            example("Arm, intake and climber", "Swerve drive with an arm that has a roller, an intake that turns down, and hooks behind the arm.", json!({
                "main": "arm_single", "arm": 480, "pivot": 600, "tool": "roller", "intake": "pivot", "climber": true, "piece": 110,
            })),
            example("Tank with an arm", "West Coast drive with one arm and a claw.", json!({ "base": "west_coast", "length": 762, "width": 685.8, "main": "arm_single", "arm": 420, "pivot": 450, "tool": "claw", "piece": 110 })),
        ],
    }]
}

fn build(k: &mut Kit, v: &Values) -> Done {
    // The mechanisms know only the space between the base tubes
    assemble(k, v).map_err(|e| if e.starts_with("Width inside of the base") { "Width of the frame: it is too small for this mechanism with these modules".into() } else { e })
}

fn assemble(k: &mut Kit, v: &Values) -> Done {
    let mut shop = Shop::new(k.library);
    let shop = &mut shop;
    let (main, intake) = (v.text("main"), v.text("intake"));
    let group = main.split('_').next().unwrap_or("none");
    let tool = if ["elevator", "arm"].contains(&group) { v.text("tool") } else { "none" };
    let climb = v.on("climber");
    // The climber gets the front only if nothing else needs it
    let behind = climb && (tool != "none" || ["arm", "shooter"].contains(&group) || intake != "none");
    need(!(group == "elevator" && tool != "none" && intake != "none"), "A tool on an elevator goes down to the floor at the front, where the intake is. Choose an arm, or no intake.")?;

    let size = [v.mm("length"), v.mm("width")];
    let mut c = match v.text("base") {
        "swerve" => chassis::swerve(shop, size, v.text("module"), v.text("drive"))?,
        base => chassis::tank(shop, size, v.text("wheel"), v.text("drive"), 2, base == "kit_tank")?,
    };
    let swerve = v.text("base") == "swerve";
    // The motors of a tank drive are items; the ones of a swerve drive are a part of the modules
    for m in &mut shop.motors {
        m.breaker = 40.0;
    }
    let deck = c.deck.clone();
    let (motor, piece) = (v.text("motor"), v.mm("piece"));
    let half = size[0] / 2.0;
    let section = |shop: &mut Shop, name: &str| { shop.section(name, deck.rails[0]); };
    let mut end: Option<Tool> = None;
    let folding = Pivot { width: size[1] - 60.0, reach: 150.0, roller: 70.0, up: 125.0, wheels: 6, motor };
    let rolling = half - 146.0;
    match group {
        "elevator" => {
            section(shop, "Elevator");
            let kind = match main { "elevator_one" => Lift::One, "elevator_cascade" => Lift::Cascade, _ => Lift::Continuous };
            // The climber stands in front of it or behind it
            end = Some(lift::elevator(shop, &deck, if behind { 60.0 } else if climb { -90.0 } else { 0.0 }, &Elevator { kind, height: v.mm("height"), travel: 0.0, motor, motors: 2, stages: 1, load: 5.0 })?);
        }
        "arm" => {
            section(shop, "Arm");
            let space = match tool { "claw" => intake::claw_space(FINGER), "roller" => intake::end_roller_space(piece), _ => [0.0; 3] };
            let avoid = match intake { "pivot" => folding.space(&deck)?, "rollers" => vec![intake::rollers_space(&deck, rolling, piece)], _ => vec![] };
            let x = if climb { 60.0 } else { -40.0 };
            let long = if main == "arm_double" { v.mm("arm").max(394.0) } else { v.mm("arm") };
            let a = Arm { length: long, pivot: v.mm("pivot"), range: [-60.0, 110.0], motor, motors: 1, stages: 2, load: 3.0, tool: space, start: 90.0, avoid };
            end = Some(match main {
                "arm_single" => arms::arm(shop, &deck, x, &a),
                "arm_double" => arms::double_arm(shop, &deck, x, &a, 300.0),
                "arm_four_bar" => arms::four_bar(shop, &deck, x, &a),
                _ => arms::telescope(shop, &deck, x, &a),
            }?);
        }
        "shooter" => {
            section(shop, "Shooter");
            let s = Shot { piece, wheels: 3, motor, motors: 1, teeth: [24, 24], rpm: 3500.0, angle: v.mm("angle") };
            let x = 300.0 - half.min(330.0) - if intake == "rollers" { 80.0 } else { 0.0 };
            match main {
                "shooter_hood" => shoot::fixed(shop, &deck, x, &s),
                "shooter_turning_hood" => shoot::turning(shop, &deck, x, &s, 25.0),
                _ => shoot::two(shop, &deck, x, &s),
            }?;
        }
        _ => {}
    }
    match (tool, &end) {
        ("claw", Some(t)) => intake::claw(shop, t, piece, FINGER, motor)?,
        ("roller", Some(t)) => intake::end_roller(shop, t, piece, 3, motor)?,
        _ => {}
    }
    match intake {
        "pivot" => {
            section(shop, "Intake");
            intake::pivot(shop, &deck, &folding)?;
        }
        "rollers" => {
            section(shop, "Intake");
            intake::rollers(shop, &deck, rolling, piece, 4, motor)?;
        }
        _ => {}
    }
    if climb {
        section(shop, "Climber");
        // Between the front and the back modules
        let front = (c.bays.iter().map(|b| b[1]).fold(f64::MIN, f64::max) - 45.0).min(half - 170.0);
        let back = (c.bays.iter().map(|b| b[0]).fold(f64::MAX, f64::min) + 45.0).max(170.0 - half);
        lift::climber(shop, &deck, if behind { back } else { front }, 600.0, motor, 2, 60.0)?;
    }
    c.braces(shop)?;
    let pan = c.finish(shop)?;
    // Limits whose sum stays below the 240 A that a main breaker carries for a longer time
    for d in &mut shop.drives {
        d.limit = if matches!(d.kind, MechanismKind::Drivetrain { .. }) { 140.0 / d.motors as f64 } else { d.limit.min(20.0) };
    }
    if v.text("control") != "none" {
        let mut last = Ok(());
        for gap in PAN_GAPS {
            let mut next = shop.clone();
            last = electronics(&mut next, &c, pan, v.text("control"), swerve, gap);
            if last.is_ok() {
                *shop = next;
                break;
            }
        }
        last?;
    }
    shop.info.retain(|(name, _, _)| *name != "Ratio");
    shop.tell("Ratio of the drive", c.drive.ratio, ": 1");
    shop.note("Bumpers are not a part of this robot. Make them with the Bumper maker.");
    shop.usual_poses();
    std::mem::replace(shop, Shop::new(k.library)).finish(k)
}

const FINGER: f64 = 180.0;

/// Rectangle on the belly pan [x0, x1, y0, y1] and the height above it that nothing uses later
struct Space {
    area: [f64; 4],
    high: f64,
}

/// Middle of a free place for a box and if it is turned. It is as near as possible to the side rail or to the back.
fn place(shop: &Shop, spaces: &[&Space], z: f64, size: Vec3, gap: f64) -> Option<(P, bool)> {
    const STEP: f64 = 2.0;
    for s in spaces.iter().filter(|s| s.high >= size[2]) {
        let taken = shop.between([z + 0.1, z + size[2] + 3.0]);
        let [x0, x1, y0, y1] = s.area;
        for turned in [false, true] {
            let [a, b] = if turned { [size[1], size[0]] } else { [size[0], size[1]] };
            let steps = |v: f64| if v < 0.0 { 0 } else { (v / STEP) as usize + 1 };
            for i in 0..steps(x1 - x0 - a) {
                for j in 0..steps(y1 - y0 - b) {
                    let x = x0 + i as f64 * STEP;
                    // From the outside to the middle of the robot
                    let y = if y0 + y1 > 0.0 { y1 - b - j as f64 * STEP } else { y0 + j as f64 * STEP };
                    if taken.iter().all(|t| x >= t[1] + gap || x + a <= t[0] - gap || y >= t[3] + gap || y + b <= t[2] - gap) {
                        return Some(([x + a / 2.0, y + b / 2.0], turned));
                    }
                }
            }
        }
    }
    None
}

/// `pan` carries everything
fn electronics(shop: &mut Shop, c: &Chassis, pan: Item, control: &str, swerve: bool, gap: f64) -> Done {
    let deck = &c.deck;
    let z = deck.low;
    let ends = [c.bays.iter().map(|b| b[0]).fold(f64::MAX, f64::min), c.bays.iter().map(|b| b[1]).fold(f64::MIN, f64::max)];
    let inside = Space { area: [deck.x[0] + 2.0, deck.x[1] - 2.0, 13.7 - deck.b, deck.b - 13.7], high: deck.middle - deck.low - 1.0 };
    let left = Space { area: [ends[0], ends[1], c.bay[0] + 1.0, c.bay[1] - 1.0], high: 80.0 };
    let right = Space { area: [ends[0], ends[1], 1.0 - c.bay[1], -c.bay[0] - 1.0], high: 80.0 };
    shop.section("Electronics", pan);
    let on = |p: P, turned: bool| shift(p[0], p[1], z).then_local(&Transform::turn(Z, if turned { std::f64::consts::FRAC_PI_2 } else { 0.0 }));

    // The battery lies on its side
    let full = |name: &str| format!("There is no space for the electronics ({name}). Use a larger frame, or choose no electronics.");
    let (p, turned) = place(shop, &[&left, &right, &inside], z, [181.0, 167.0, 76.0], gap).ok_or_else(|| full("battery"))?;
    let flat = on(p, turned).then_local(&lay([0.0, 83.5, 38.0], [0.0, -1.0, 0.0], X));
    shop.bought("Battery", "mk-es17-12", flat)?;
    let put = |shop: &mut Shop, name: &str, key: &str, mid: bool| -> Done<Item> {
        let c = shop.component(key)?;
        let size = c.envelope_mm.ok_or_else(|| format!("the size of {:?} is not documented", c.name))?;
        let spaces = if mid { [&inside, &right, &left] } else { [&right, &left, &inside] };
        let (p, turned) = place(shop, &spaces, z, size, gap).ok_or_else(|| full(&c.name))?;
        shop.bought(name, key, on(p, turned))
    };
    let pdh = put(shop, "Power distribution", "rev-pdh", true)?;
    let brain = put(shop, "Robot controller", control, true)?;
    let motors = shop.motors.clone();
    // Controllers with what they drive
    let mut drivers: Vec<(Item, Item)> = vec![];
    for m in motors.iter().filter(|m| needs_controller(&m.key)) {
        drivers.push((put(shop, &format!("{} controller", m.name), "rev-spark-max", true)?, m.item));
    }
    if swerve && needs_controller(&c.drive.motor) {
        for corner in ["Front left", "Back left", "Back right", "Front right"] {
            for what in ["drive", "steer"] {
                let module = shop.find(&format!("{corner} module")).ok_or("a module is missing")?;
                drivers.push((put(shop, &format!("{corner} {what} controller"), "rev-spark-max", true)?, module));
            }
        }
    }
    put(shop, "Main breaker", "bussmann-cb285-120", false)?;
    put(shop, "Radio", "vivid-vh-109", false)?;
    put(shop, "Robot signal light", "allen-bradley-rsl-855pb", false)?;
    let gyro = put(shop, "Gyroscope", "ctre-pigeon-2", true)?;

    // The wires come from the automatic wiring, see `Made::wired`
    let number = |id: u8| Electrical { can_id: Some(id), ..Default::default() };
    shop.electrical(pdh, number(1));
    shop.electrical(brain, number(0));
    shop.electrical(gyro, Electrical { can_id: Some(2), breaker_a: Some(10.0), ..Default::default() });
    let mut loads: Vec<Item> = drivers.iter().map(|d| d.0).collect();
    loads.extend(motors.iter().filter(|m| !needs_controller(&m.key)).map(|m| m.item));
    let modules = if swerve && !needs_controller(&c.drive.motor) { 8 } else { 0 };
    need(loads.len() + modules <= 20, "The power distribution has 20 channels for motors. Use fewer motors.")?;
    for (n, item) in loads.into_iter().enumerate() {
        shop.electrical(item, Electrical { can_id: Some(10 + n as u8), breaker_a: Some(40.0), wire_awg: Some(12), ..Default::default() });
    }
    shop.note("The electronics stand on the belly pan. Tape and ties are not drawn.");
    Ok(())
}

/// The motor has no controller inside
fn needs_controller(key: &str) -> bool {
    key.starts_with("rev-neo")
}
