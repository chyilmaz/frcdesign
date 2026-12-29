//! Calculators: numbers without a part. They use the same fields and the same results as the makers.

use super::drive::{BELTS, CHAINS, TOOTH, belt, belt_for, chain, chain_for, chain_radius, pairs, tooth};
use super::*;
use crate::mechanism::Motor;
use std::f64::consts::{PI, TAU};

/// Standard gravity
const G: f64 = 9.80665;
/// Pressure of the air around us, in psi
const AIR: f64 = 14.696;
const PSI: f64 = 6894.757;
const POUND: f64 = 0.453_592_37;

pub(super) fn defs(library: &Library) -> Vec<Def> {
    let mut motors: Vec<(&str, &str)> = library.all().filter(|c| c.category == "motor" && Motor::of(c).is_some()).map(|c| (&*c.id, &*c.name)).collect();
    motors.sort_by_key(|m| m.1);
    let tooth_of: Vec<(&str, &str)> = TOOTH.iter().map(|t| (t.0, t.1)).collect();
    let belts_of: Vec<(&str, &str)> = BELTS.iter().map(|t| (t.0, t.1)).collect();
    let chains_of: Vec<(&str, &str)> = CHAINS.iter().map(|t| (t.key, t.name)).collect();
    let motor = || choice("motor", "Motor", &motors, "wcp-kraken-x60", "The data come from the library.");
    let pairs_field = || words("pairs", "Gear pairs", "12:60, 18:48", 60, "Teeth of the driving gear, a colon, teeth of the driven gear. A comma separates the pairs.");
    let plain = |key, name, unit, range, start, help| number(key, name, unit, range, start, help);
    let c = |id, group, name, about, fields, build| Def { id, class: "calc", group, name, about, fields, single: false, presets: vec![], build };
    let (drive, game, power) = ("Gears, belts and chains", "Intake and shooter", "Power and units");
    vec![
        c("calc_ratio", drive, "Gear ratio", "Speed and torque after several gear, belt or chain pairs.", vec![
            pairs_field(), motor(), count("motors", "Number of motors", [1, 8], 1, "On the same gearbox."),
            plain("loss", "Efficiency of each pair", "%", [50.0, 100.0], 95.0, "Your estimate. The rest becomes heat."),
            plain("limit", "Current limit of each motor", "A", [1.0, 400.0], 40.0, "The torque at this current is what the motor can give for a longer time."),
        ], ratio),
        c("calc_belt", drive, "Distance for a belt", "The exact distance of two shafts for belts with a whole number of teeth.", vec![
            choice("belt", "Belt", &belts_of, "htd5", "The profile of the belt and of both pulleys."),
            count("teeth_a", "Teeth of the first pulley", [10, 200], 18, "Usually the pulley on the motor."), count("teeth_b", "Teeth of the second pulley", [10, 200], 36, "More teeth make this shaft slower."),
            mm("distance", "Wanted distance of the shafts", [10.0, 2000.0], 160.0, "The nearest possible distance is used."),
            count("step", "Belts have teeth in steps of", [1, 10], 5, "Shops sell most HTD belts in steps of 5 teeth. 1 allows every length."),
        ], belts),
        c("calc_chain", drive, "Distance for a chain", "The exact distance of two shafts for chains with an even number of links.", vec![
            choice("chain", "Chain", &chains_of, "c25", "The chain for both sprockets."),
            count("teeth_a", "Teeth of the first sprocket", [9, 120], 16, "Usually the sprocket on the motor."), count("teeth_b", "Teeth of the second sprocket", [9, 120], 48, "More teeth make this shaft slower."),
            mm("distance", "Wanted distance of the shafts", [20.0, 2000.0], 250.0, "The nearest possible distance is used."),
        ], chains),
        c("calc_gears", drive, "Distance for two gears", "Distance of the shafts and sizes of two gears.", vec![
            choice("tooth", "Tooth size", &tooth_of, "dp20", "Two gears that touch each other need the same tooth size and the same angle."),
            count("teeth_a", "Teeth of the first gear", [8, 300], 14, "Usually the gear on the motor."), count("teeth_b", "Teeth of the second gear", [8, 300], 50, "More teeth make this shaft slower."),
            mm("extra", "Extra distance of the shafts", [0.0, 0.5], 0.05, "Added to the exact distance, so the gears turn freely."),
        ], gears),
        c("calc_intake", game, "Speed of an intake", "Speed of the outside of a roller, and how it compares with the robot.", vec![
            motor(), plain("ratio", "Ratio", ": 1", [0.1, 200.0], 3.0, "Turns of the motor for one turn of the roller."), mm("d", "Diameter of the roller", [5.0, 300.0], 50.8, "With its soft cover."),
            plain("load", "Speed under load", "%", [10.0, 100.0], 80.0, "Your estimate of the part of the free speed that is left."), plain("robot", "Speed of the robot", "m/s", [0.0, 10.0], 4.0, "The roller must be faster than the robot, or it pushes the game piece away."),
        ], intake),
        c("calc_exit", game, "Speed of a shot", "How fast the game piece leaves the wheels, and how much the wheels lose.", vec![
            mm("d", "Diameter of the wheels", [20.0, 300.0], 101.6, "At the place that touches the game piece."), plain("rpm", "Speed of the wheels", "rpm", [100.0, 20000.0], 4000.0, "Before the shot."),
            choice("kind", "Shooter", &[("hood", "Wheels on one side, a fixed hood on the other"), ("both", "Wheels on both sides")], "hood", "At a fixed hood the game piece rolls, so it gets half of the speed of the wheels."),
            plain("mass", "Mass of the game piece", "kg", [0.001, 3.0], 0.227, "From the game manual."), plain("inertia", "Moment of inertia of the wheels", "kg cm²", [0.1, 1000.0], 30.0, "All wheels, shafts and flywheels together. A maker or the mass list can tell it."),
        ], shot_speed),
        c("calc_path", game, "Path of a shot", "The way of a game piece through the air.", vec![
            plain("speed", "Speed at the start", "m/s", [0.5, 40.0], 9.0, "When it leaves the shooter."), deg("angle", "Angle at the start", [1.0, 89.0], 55.0, "From the horizontal."), mm("from", "Height at the start", [0.0, 3000.0], 500.0, "Above the floor."),
            mm("away", "Distance of the target", [100.0, 20000.0], 3000.0, "Along the floor."), mm("target", "Height of the target", [0.0, 5000.0], 1829.0, "Above the floor."),
        ], path),
        c("calc_current", power, "Current of the robot", "Sum of all current limits, and the voltage that is left.", vec![
            count("drive", "Motors of the drive base", [0, 12], 4, "All of them at their limit."), plain("drive_a", "Limit of each of them", "A", [0.0, 200.0], 40.0, "The supply limit in the software."),
            count("other", "Motors of the mechanisms", [0, 24], 4, "Only those that work at the same time."), plain("other_a", "Limit of each of these", "A", [0.0, 200.0], 20.0, "The supply limit in the software."),
            plain("rest", "Everything else", "A", [0.0, 100.0], 5.0, "Controller, radio, sensors, lights."),
            plain("volt", "Voltage of the battery at rest", "V", [10.0, 14.0], 12.6, "Measure it."), plain("mohm", "Resistance of battery and main wires", "mΩ", [1.0, 100.0], 20.0, "A battery tester shows it. This start value is only an example."),
        ], current),
        c("calc_air", power, "Pneumatics", "Force of a cylinder, and how often it can move with the stored air.", vec![
            mm("bore", "Bore of the cylinder", [4.0, 100.0], 38.1, "Inside diameter."), mm("rod", "Diameter of the rod", [1.0, 50.0], 11.1, "It makes the way back weaker."), mm("stroke", "Stroke", [5.0, 1000.0], 200.0, "How far the rod moves."),
            count("n", "Cylinders that move together", [1, 8], 2, "All with the same size."), plain("work", "Working pressure", "psi", [10.0, 120.0], 60.0, "After the regulator."),
            plain("stored", "Stored pressure", "psi", [20.0, 125.0], 120.0, "In the tanks when they are full."), count("tanks", "Number of tanks", [1, 12], 2, "All with the same volume."), plain("volume", "Volume of each tank", "ml", [10.0, 5000.0], 574.0, "The maker writes it on the tank or on its page."),
        ], air),
        c("calc_motors", power, "Compare two motors", "The data of two motors side by side.", vec![
            motor(), choice("other", "Second motor", &motors, "rev-neo-v1-1", "The data come from the library."), plain("limit", "Current limit of each motor", "A", [1.0, 400.0], 40.0, "For the torque at this current."),
        ], compare),
        c("calc_units", power, "Unit converter", "Between metric and inch units.", vec![
            plain("value", "Value", "", [-1e9, 1e9], 1.0, "The number to convert."),
            choice("unit", "Unit", &[
                ("in", "inch"), ("ft", "foot"), ("mm", "millimetre"), ("m", "metre"), ("lb", "pound"), ("oz", "ounce"), ("kg", "kilogram"), ("n", "newton"), ("lbf", "pound-force"), ("nm", "newton metre"), ("lbfin", "pound-force inch"),
                ("psi", "psi"), ("bar", "bar"), ("rpm", "turns per minute"), ("rads", "radian per second"), ("ms", "metre per second"), ("fts", "foot per second"), ("kmh", "kilometre per hour"), ("w", "watt"), ("hp", "horsepower"),
            ], "in", "Of the value."),
        ], units),
    ]
}

fn motor_of(k: &Kit, key: &str) -> Done<Motor> {
    k.library.get(key).and_then(Motor::of).ok_or("the motor has no complete data in the library".into())
}

fn ratio(k: &mut Kit, v: &Values) -> Done {
    let list = pairs(v.text("pairs"))?;
    let ratio: f64 = list.iter().map(|[a, b]| *b as f64 / *a as f64).product();
    let (m, n) = (motor_of(k, v.text("motor"))?, v.mm("motors"));
    let good = (v.mm("loss") / 100.0).powi(list.len() as i32);
    let torque = |amps: f64| m.stall_torque * ((amps.min(m.stall_current) - m.free_current) / (m.stall_current - m.free_current)).max(0.0) * n * ratio * good;
    k.tell("Ratio", ratio, ": 1");
    k.tell("Free speed", m.free_speed / ratio * 60.0 / TAU, "rpm");
    k.tell("Torque at the current limit", torque(v.mm("limit")), "Nm");
    k.tell("Stall torque", torque(m.stall_current), "Nm");
    k.tell("Efficiency of all pairs", good * 100.0, "%");
    Ok(())
}

fn belts(k: &mut Kit, v: &Values) -> Done {
    let ((profile, back), teeth) = (belt(v.text("belt")), [v.count("teeth_a"), v.count("teeth_b")]);
    let step = v.count("step");
    let (n, distance) = belt_for(profile, teeth, v.mm("distance"), step, 2.0 * back + 2.0)?;
    k.tell("Teeth of the belt", n as f64, "");
    k.tell("Length of the belt", n as f64 * profile.groove().pitch, "mm");
    k.tell("Distance of the shafts", distance, "mm");
    // The next sizes of the shop
    let pitch = profile.groove().pitch;
    let r = teeth.map(|z| z as f64 * pitch / TAU);
    for (name, n) in [("Distance with the next shorter belt", n.saturating_sub(step)), ("Distance with the next longer belt", n + step)] {
        if let Some(d) = super::drive::band_distance(n as f64 * pitch, r) {
            k.tell(name, d, "mm");
        }
    }
    k.tell("Ratio", teeth[1] as f64 / teeth[0] as f64, ": 1");
    Ok(())
}

fn chains(k: &mut Kit, v: &Values) -> Done {
    let (c, teeth) = (chain(v.text("chain")), [v.count("teeth_a"), v.count("teeth_b")]);
    let (n, distance) = chain_for(c.pitch, teeth, v.mm("distance"))?;
    k.tell("Links of the chain", n as f64, "");
    k.tell("Length of the chain", n as f64 * c.pitch, "mm");
    k.tell("Distance of the shafts", distance, "mm");
    k.tell("Pitch diameter of the first", 2.0 * chain_radius(c, teeth[0]), "mm");
    k.tell("Pitch diameter of the second", 2.0 * chain_radius(c, teeth[1]), "mm");
    k.tell("Ratio", teeth[1] as f64 / teeth[0] as f64, ": 1");
    k.notes.push("A chain becomes longer with time. Plan a way to pull it tight.");
    Ok(())
}

fn gears(k: &mut Kit, v: &Values) -> Done {
    let (m, a, b) = (tooth(v.text("tooth")).0, v.mm("teeth_a"), v.mm("teeth_b"));
    k.tell("Distance of the shafts", m * (a + b) / 2.0 + v.mm("extra"), "mm");
    k.tell("Ratio", b / a, ": 1");
    k.tell("Outside diameter of the first", m * (a + 2.0), "mm");
    k.tell("Outside diameter of the second", m * (b + 2.0), "mm");
    Ok(())
}

fn intake(k: &mut Kit, v: &Values) -> Done {
    let m = motor_of(k, v.text("motor"))?;
    let turns = m.free_speed / v.mm("ratio") * v.mm("load") / 100.0;
    let speed = turns * v.mm("d") / 2000.0;
    k.tell("Speed of the roller", turns * 60.0 / TAU, "rpm");
    k.tell("Speed of its outside", speed, "m/s");
    if v.mm("robot") > 0.0 {
        k.tell("Compared with the robot", speed / v.mm("robot"), "times");
    }
    Ok(())
}

fn shot_speed(k: &mut Kit, v: &Values) -> Done {
    let r = v.mm("d") / 2000.0;
    let turns = v.mm("rpm") * TAU / 60.0;
    let (surface, m, i) = (turns * r, v.mm("mass"), v.mm("inertia") * 1e-4);
    // The impulse on the piece brakes the wheels. Between two sides that run equally the piece gets the speed u of the surface.
    // At a fixed hood it rolls: speed u/2 and spin u/2 at its outside, so with 2/5 m r² of a solid ball the wheels give 0.35 m u.
    let (share, kick) = if v.text("kind") == "both" { (1.0, m) } else { (0.5, 0.35 * m / 0.5) };
    let after = turns / (1.0 + kick * share * r * r / i);
    k.tell("Speed of the wheel surface", surface, "m/s");
    k.tell("Speed of the game piece", after * r * share, "m/s");
    k.tell("Wheels lose", (1.0 - after / turns) * 100.0, "%");
    k.tell("Energy for one shot", i * (turns * turns - after * after) / 2.0, "J");
    k.notes.push("The game piece does not slip and is a solid ball here. A real shot is slower, so test it.");
    Ok(())
}

fn path(k: &mut Kit, v: &Values) -> Done {
    let (speed, a) = (v.mm("speed"), v.mm("angle").to_radians());
    let (from, away, target) = (v.mm("from") / 1000.0, v.mm("away") / 1000.0, v.mm("target") / 1000.0);
    let (vx, vz) = (speed * a.cos(), speed * a.sin());
    let time = away / vx;
    let height = from + vz * time - G * time * time / 2.0;
    k.tell("Height at the target", height * 1000.0, "mm");
    k.tell("Above the target", (height - target) * 1000.0, "mm");
    k.tell("Time to the target", time, "s");
    k.tell("Angle at the target", (vz - G * time).atan2(vx).to_degrees(), "°");
    k.tell("Highest point", (from + vz * vz / (2.0 * G)) * 1000.0, "mm");
    // Speed that hits the target with the same angle
    let under = away * a.tan() - (target - from);
    if under > 0.0 {
        k.tell("Speed that hits the target", (G * away * away / (2.0 * a.cos().powi(2) * under)).sqrt(), "m/s");
    } else {
        k.notes.push("No speed hits the target with this angle. Use a larger angle.");
    }
    k.notes.push("Without the resistance of the air and without spin.");
    Ok(())
}

fn current(k: &mut Kit, v: &Values) -> Done {
    let sum = v.mm("drive") * v.mm("drive_a") + v.mm("other") * v.mm("other_a") + v.mm("rest");
    let left = v.mm("volt") - sum * v.mm("mohm") / 1000.0;
    k.tell("Current of all", sum, "A");
    k.tell("Compared with the main breaker of 120 A", sum / 120.0, "times");
    k.tell("Voltage that is left", left.max(0.0), "V");
    if left < 6.75 {
        // Start value of https://docs.wpilib.org/en/stable/docs/software/systemcore-info/systemcore-brownouts.html
        k.notes.push("Below 6.75 V the robot controller switches the motors off (brownout). Use lower limits.");
    }
    Ok(())
}

fn air(k: &mut Kit, v: &Values) -> Done {
    let (bore, rod) = (v.mm("bore") / 1000.0, v.mm("rod") / 1000.0);
    need(rod < bore, "Diameter of the rod: it must be thinner than the bore")?;
    let (work, stored) = (v.mm("work"), v.mm("stored"));
    need(stored > work, "Stored pressure: it must be higher than the working pressure")?;
    let (out, back) = (PI * bore * bore / 4.0, PI * (bore * bore - rod * rod) / 4.0);
    let n = v.mm("n");
    // Litres of air as it is around us, for one way out and one back
    let one = (out + back) * v.mm("stroke") / 1000.0 * n * 1000.0 * (work + AIR) / AIR;
    let free = v.mm("tanks") * v.mm("volume") / 1000.0 * (stored - work) / AIR;
    k.tell("Force out, each", out * work * PSI, "N");
    k.tell("Force back, each", back * work * PSI, "N");
    k.tell("Air for one way out and back", one, "l");
    k.tell("Air above the working pressure", free, "l");
    k.tell("Times without the compressor", (free / one).floor(), "");
    k.notes.push("Tubes also need air, and friction takes a part of the force.");
    Ok(())
}

fn compare(k: &mut Kit, v: &Values) -> Done {
    const NAMES: [[&str; 6]; 2] = [
        ["First: free speed", "First: stall torque", "First: stall current", "First: largest power", "First: torque at the limit", "First: mass"],
        ["Second: free speed", "Second: stall torque", "Second: stall current", "Second: largest power", "Second: torque at the limit", "Second: mass"],
    ];
    for (key, names) in ["motor", "other"].into_iter().zip(NAMES) {
        let m = motor_of(k, v.text(key))?;
        k.tell(names[0], m.free_speed * 60.0 / TAU, "rpm");
        k.tell(names[1], m.stall_torque, "Nm");
        k.tell(names[2], m.stall_current, "A");
        k.tell(names[3], m.stall_torque * m.free_speed / 4.0, "W");
        k.tell(names[4], m.stall_torque * ((v.mm("limit").min(m.stall_current) - m.free_current) / (m.stall_current - m.free_current)).max(0.0), "Nm");
        if let Some(mass) = k.library.get(v.text(key)).and_then(|c| c.mass_kg) {
            k.tell(names[5], mass, "kg");
        }
    }
    Ok(())
}

fn units(k: &mut Kit, v: &Values) -> Done {
    /// Units of the same kind with their size in the first one
    const KINDS: [&[(&str, &str, f64)]; 8] = [
        &[("mm", "mm", 1.0), ("m", "m", 1000.0), ("in", "in", 25.4), ("ft", "ft", 304.8)],
        &[("kg", "kg", 1.0), ("lb", "lb", POUND), ("oz", "oz", POUND / 16.0)],
        &[("n", "N", 1.0), ("lbf", "lbf", POUND * G)],
        &[("nm", "Nm", 1.0), ("lbfin", "lbf in", POUND * G * 0.0254)],
        &[("psi", "psi", PSI), ("bar", "bar", 1e5)],
        &[("rpm", "rpm", TAU / 60.0), ("rads", "rad/s", 1.0)],
        &[("ms", "m/s", 1.0), ("fts", "ft/s", 0.3048), ("kmh", "km/h", 1.0 / 3.6)],
        &[("w", "W", 1.0), ("hp", "hp", 550.0 * 0.3048 * POUND * G)],
    ];
    let key = v.text("unit");
    let kind = KINDS.iter().find(|k| k.iter().any(|u| u.0 == key)).ok_or("this unit is not known")?;
    let size = kind.iter().find(|u| u.0 == key).map_or(1.0, |u| u.2);
    for (_, sign, s) in kind.iter().filter(|u| u.0 != key) {
        k.tell("Result", v.mm("value") * size / s, sign);
    }
    Ok(())
}
