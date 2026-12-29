//! Gears, pulleys, sprockets, belts, chains and what turns with them.

use super::*;
use std::f64::consts::PI;

/// Module and pressure angle of the usual gears
pub(super) const TOOTH: &[(&str, &str, f64, f64)] = &[
    ("dp20", "20 DP, 14.5° (FRC)", 1.27, 14.5), ("dp20_20", "20 DP, 20°", 1.27, 20.0), ("dp32", "32 DP, 20°", 0.79375, 20.0), ("m08", "Module 0.8, 20°", 0.8, 20.0),
    ("m1", "Module 1, 20°", 1.0, 20.0), ("m15", "Module 1.5, 20°", 1.5, 20.0), ("m2", "Module 2, 20°", 2.0, 20.0),
];

pub(super) fn tooth(key: &str) -> (f64, f64) {
    TOOTH.iter().find(|t| t.0 == key).map_or((1.27, 20.0), |t| (t.2, t.3))
}

/// Belt with the thickness of its back, without the teeth: SDP/SI, table 4
pub(super) const BELTS: &[(&str, &str, BeltProfile, f64)] = &[
    ("htd5", "HTD 5 mm", BeltProfile::Htd5m, 1.73), ("gt3", "GT2, 3 mm", BeltProfile::Gt2_3m, 1.27), ("htd3", "HTD 3 mm", BeltProfile::Htd3m, 1.19),
    ("gt2", "GT2, 2 mm", BeltProfile::Gt2_2m, 0.76),
];

pub(super) fn belt(key: &str) -> (BeltProfile, f64) {
    BELTS.iter().find(|b| b.0 == key).map_or((BeltProfile::Htd5m, 1.73), |b| (b.2, b.3))
}

/// Roller chain in millimetres: ANSI B29.1 numbers of the Tsubaki catalogue
#[derive(Clone, Copy)]
pub(super) struct Chain {
    key: &'static str,
    name: &'static str,
    pub pitch: f64,
    pub roller: f64,
    /// Between the inner plates
    inside: f64,
    plate: f64,
    /// Over the pins
    pub over: f64,
    /// Of a tooth
    pub tooth: f64,
}

pub(super) const CHAINS: &[Chain] = &[
    Chain { key: "c25", name: "#25 chain (1/4 in)", pitch: 6.35, roller: 3.302, inside: 3.175, plate: 5.842, over: 8.306, tooth: 2.794 },
    Chain { key: "c35", name: "#35 chain (3/8 in)", pitch: 9.525, roller: 5.08, inside: 4.775, plate: 8.992, over: 12.7, tooth: 4.267 },
];

pub(super) fn chain(key: &str) -> Chain {
    *CHAINS.iter().find(|c| c.key == key).unwrap_or(&CHAINS[0])
}

pub(super) fn defs() -> Vec<Def> {
    let tooth: Vec<(&str, &str)> = TOOTH.iter().map(|t| (t.0, t.1)).collect();
    let belts: Vec<(&str, &str)> = BELTS.iter().map(|t| (t.0, t.1)).collect();
    let chains: Vec<(&str, &str)> = CHAINS.iter().map(|t| (t.key, t.name)).collect();
    let hub = || vec![
        mm("hub_d", "Diameter of the hub", [0.0, 300.0], 0.0, "A round boss on one side. 0 makes none."),
        mm("hub_l", "Height of the hub", [0.0, 200.0], 0.0, "How far the boss stands out."),
    ];
    let with = |mut a: Vec<Field>, more: Vec<Vec<Field>>| { a.extend(more.into_iter().flatten()); a };
    let part = |id, name, about, fields, build| Def { id, class: "part", group: "Drive and power", name, about, fields, single: true, build };
    let set = |id, name, about, fields, build| Def { single: false, ..part(id, name, about, fields, build) };
    let module_help = "Two gears that touch each other need the same tooth size and the same angle.";
    vec![
        part("gear", "Gear", "Spur gear with involute teeth.", with(vec![
            choice("tooth", "Tooth size", &tooth, "dp20", module_help),
            count("teeth", "Number of teeth", [8, 300], 40, "The ratio of two gears is the ratio of their teeth."),
            mm("width", "Width", [1.0, 100.0], 12.7, "Along the shaft."),
            mm("play", "Play between the teeth", [0.0, 0.5], 0.1, "Makes each tooth thinner. About 0.1 mm for a machined and 0.2 mm for a printed gear."),
        ], vec![bore_fields("hex_1_2"), hub(), circle_fields()]), gear),
        part("pulley", "Belt pulley", "Pulley for a timing belt, with flanges that keep the belt on it.", with(vec![
            choice("belt", "Belt", &belts, "htd5", "The pulley and the belt need the same profile."),
            count("teeth", "Number of teeth", [10, 200], 24, "Small pulleys bend the belt more. Use at least 12 teeth, better 18."),
            mm("width", "Width of the belt", [3.0, 60.0], 15.0, "The pulley is 1 mm wider than the belt."),
            mm("flange", "Height of the flanges", [0.0, 10.0], 2.0, "Above the outside of the teeth. 0 makes no flanges."),
            mm("clearance", "Extra width of the grooves", [0.0, 0.2], 0.0, "A 3D print needs about 0.1 mm."),
        ], vec![bore_fields("hex_1_2"), hub(), circle_fields()]), pulley),
        part("sprocket", "Sprocket", "Plate sprocket for #25 or #35 chain.", with(vec![
            choice("chain", "Chain", &chains, "c25", "#25 is light, #35 is stronger."),
            count("teeth", "Number of teeth", [9, 120], 22, "A chain runs well with 15 teeth or more."),
        ], vec![bore_fields("hex_1_2"), hub(), circle_fields()]), sprocket),
        set("belt_set", "Belt and two pulleys", "Gives the exact distance of the shafts for a belt with a whole number of teeth.", with(vec![
            choice("belt", "Belt", &belts, "htd5", "The profile of the belt and of both pulleys."),
            count("teeth_a", "Teeth of the first pulley", [10, 200], 18, "Usually the pulley on the motor."),
            count("teeth_b", "Teeth of the second pulley", [10, 200], 36, "More teeth make this shaft slower."),
            mm("distance", "Wanted distance of the shafts", [10.0, 2000.0], 160.0, "The nearest possible distance is used."),
            count("step", "Belts have teeth in steps of", [1, 10], 5, "Shops sell most HTD belts in steps of 5 teeth. 1 allows every length."),
            mm("width", "Width of the belt", [3.0, 60.0], 9.0, "Wider belts carry more."),
        ], vec![bore_fields("hex_1_2")]), belt_set),
        set("chain_set", "Chain and two sprockets", "Gives the exact distance of the shafts for a chain with an even number of links.", with(vec![
            choice("chain", "Chain", &chains, "c25", "The chain for both sprockets."),
            count("teeth_a", "Teeth of the first sprocket", [9, 120], 16, "Usually the sprocket on the motor."),
            count("teeth_b", "Teeth of the second sprocket", [9, 120], 48, "More teeth make this shaft slower."),
            mm("distance", "Wanted distance of the shafts", [20.0, 2000.0], 250.0, "The nearest possible distance is used."),
        ], vec![bore_fields("hex_1_2")]), chain_set),
        part("spool", "Rope spool", "Drum with two rims for the rope of an elevator or a climber.", with(vec![
            mm("drum", "Diameter of the drum", [8.0, 200.0], 38.1, "The rope moves this diameter times 3.14 for each turn."),
            mm("width", "Width between the rims", [3.0, 200.0], 25.4, "The rope needs one rope diameter for each turn."),
            mm("rim", "Height of the rims", [1.0, 60.0], 8.0, "Above the drum."),
            mm("rim_t", "Thickness of the rims", [1.0, 20.0], 3.0, "Of each rim."),
            mm("rope", "Diameter of the rope", [0.5, 12.0], 3.0, "A hole of this size plus 0.5 mm holds the end of the rope."),
        ], vec![bore_fields("hex_1_2"), circle_fields()]), spool),
        set("roller", "Roller tube with hubs", "Tube with a hub in each end for an intake or a conveyor.", vec![
            mm("outside", "Outside diameter of the tube", [15.0, 200.0], 50.8, "2 in is common for intakes."),
            mm("wall", "Wall of the tube", [0.5, 20.0], 1.5875, "1/16 in is 1.5875 mm."),
            mm("length", "Length of the tube", [20.0, 1500.0], 400.0, "Between its two ends."),
            mm("hub", "Depth of each hub", [5.0, 100.0], 19.05, "How far the hub goes into the tube."),
            mm("fit", "Play of the hub in the tube", [0.0, 1.0], 0.1, "A little play lets you push the hub in."),
            choice("shaft", "Shaft", &[("hex_1_2", "1/2 in hex"), ("hex_3_8", "3/8 in hex"), ("none", "None")], "hex_1_2", "The hubs get the hole for it. It stands out on both sides."),
            mm("out", "Shaft outside of the tube", [0.0, 300.0], 30.0, "On each side, for bearings and a pulley.").when("shaft", &["hex_1_2", "hex_3_8"]),
        ], roller),
        part("gearbox_plate", "Gearbox plate", "Plate with bearing holes at the exact distances of a list of gear pairs.", vec![
            choice("tooth", "Tooth size", &tooth, "dp20", module_help),
            words("pairs", "Gear pairs", "14:50, 20:48", 60, "Teeth of the driving gear, a colon, teeth of the driven gear. A comma separates the pairs."),
            deg("turn", "Bend between two pairs", [0.0, 150.0], 40.0, "0 puts all shafts on one line. A bend makes the gearbox shorter."),
            mm("extra", "Extra distance of the shafts", [0.0, 0.5], 0.05, "Added to the exact distance, so the gears turn freely."),
            choice("motor", "Holes for the motor", &[("c2000", "2 in circle, 4 holes (NEO, Kraken X60)"), ("c1375", "1.375 in circle, 4 holes (Kraken X44)"), ("none", "None, a bearing")], "c2000", "At the first gear."),
            mm("hole", "Hole of the bearings", [5.0, 80.0], BEARING, "28.575 mm is 1.125 in, for the usual bearings of 1/2 in hex shafts."),
            mm("thickness", "Thickness", [1.0, 20.0], 4.7625, "3/16 in is 4.76 mm."),
            mm("edge", "Material around the holes", [2.0, 40.0], 8.0, "Between a hole and the edge of the plate."),
        ], gearbox_plate),
        part("hub_plate", "Plate with a hole circle", "Round plate with a middle hole and up to two circles of screw holes.", with(vec![
            mm("outside", "Outside diameter", [10.0, 500.0], 63.5, "Of the plate."),
            mm("thickness", "Thickness", [1.0, 50.0], 6.35, "1/4 in is 6.35 mm."),
            choice("middle", "Middle hole", &[("bearing", "Bearing, 1.125 in"), ("bearing_7_8", "Bearing, 7/8 in"), ("shaft", "For the shaft"), ("none", "None")], "bearing", "What goes into the middle."),
        ], vec![bore_fields("hex_1_2").into_iter().map(|f| if f.when.is_none() { f.when("middle", &["shaft"]) } else { f }).collect(), circle_fields()]), hub_plate),
    ]
}

/// Hub and screw circle on the side `z` of a part that turns
fn on_axis(v: &Values, steps: &mut Vec<(&'static str, FeatureKind)>, z: f64, root: f64, bore: Bore) -> Done {
    if v.def.iter().any(|f| f.key == "hub_d") && v.mm("hub_l") > 0.0 && v.mm("hub_d") > 0.0 {
        steps.push(("Hub", rod(up(0.0, 0.0, z), v.mm("hub_d"), v.mm("hub_l"), bore)));
    }
    if let Some((circle, n, d)) = circle(v) {
        need(circle * (PI / n as f64).sin() > d + 1.0, "Screw holes around the axis: the holes touch each other")?;
        need(circle / 2.0 + d / 2.0 + 1.0 <= root, "Screw holes around the axis: the circle is too large for this part")?;
        steps.push(("Screw holes", holes(up(0.0, 0.0, z), ring(n, circle, 0.0), d)));
    }
    Ok(())
}

pub(super) fn gear_kind(teeth: u32, (module_mm, pressure_angle): (f64, f64), width: f64, backlash: f64, bore: Bore, z: f64) -> FeatureKind {
    FeatureKind::Gear { frame: up(0.0, 0.0, z), teeth, module_mm, width, pressure_angle, backlash, bore }
}

fn gear(k: &mut Kit, v: &Values) -> Done {
    let (teeth, t, width) = (v.count("teeth"), tooth(v.text("tooth")), v.mm("width"));
    let root = t.0 * (teeth as f64 / 2.0 - 1.25);
    let bore = bore(v, 2.0 * root)?;
    let mut steps = vec![("Teeth", gear_kind(teeth, t, width, v.mm("play"), bore, 0.0))];
    on_axis(v, &mut steps, width, root, bore)?;
    k.one("Gear", ALU, steps, Transform::default());
    k.tell("Pitch diameter", t.0 * teeth as f64, "mm");
    k.tell("Outside diameter", t.0 * (teeth as f64 + 2.0), "mm");
    k.tell("Distance to an equal gear", t.0 * teeth as f64, "mm");
    Ok(())
}

pub(super) const FLANGE: f64 = 1.5;

/// Pulley with flanges from Z = 0 up; the belt runs from `FLANGE` to `FLANGE + width + 1`
pub(super) fn pulley_steps(profile: BeltProfile, teeth: u32, belt: f64, flange: f64, clearance: f64, bore: Bore) -> (Vec<(&'static str, FeatureKind)>, f64) {
    let (width, outside) = (belt + 1.0, 2.0 * profile.outside(teeth));
    let low = if flange > 0.0 { FLANGE } else { 0.0 };
    let mut steps = vec![("Teeth", FeatureKind::Pulley { frame: up(0.0, 0.0, low), teeth, profile, width, clearance, bore })];
    if flange > 0.0 {
        steps.push(("Lower flange", rod(up(0.0, 0.0, 0.0), outside + 2.0 * flange, FLANGE, bore)));
        steps.push(("Upper flange", rod(up(0.0, 0.0, low + width), outside + 2.0 * flange, FLANGE, bore)));
    }
    (steps, 2.0 * low + width)
}

fn pulley(k: &mut Kit, v: &Values) -> Done {
    let (teeth, (profile, _)) = (v.count("teeth"), belt(v.text("belt")));
    let root = profile.outside(teeth) - profile.groove().depth;
    let bore = bore(v, 2.0 * root)?;
    let (mut steps, top) = pulley_steps(profile, teeth, v.mm("width"), v.mm("flange"), v.mm("clearance"), bore);
    on_axis(v, &mut steps, top, root, bore)?;
    k.one("Belt pulley", ALU, steps, Transform::default());
    k.tell("Pitch diameter", profile.groove().pitch * teeth as f64 / PI, "mm");
    k.tell("Outside diameter", 2.0 * profile.outside(teeth), "mm");
    k.tell("Total width", top, "mm");
    Ok(())
}

pub(super) fn sprocket_kind(teeth: u32, c: Chain, bore: Bore, z: f64) -> FeatureKind {
    FeatureKind::Sprocket { frame: up(0.0, 0.0, z), teeth, pitch: c.pitch, roller: c.roller, width: c.tooth, bore }
}

/// Radius of the circle through the pins
pub(super) fn chain_radius(c: Chain, teeth: u32) -> f64 {
    c.pitch / 2.0 / (PI / teeth as f64).sin()
}

fn sprocket(k: &mut Kit, v: &Values) -> Done {
    let (teeth, c) = (v.count("teeth"), chain(v.text("chain")));
    let root = chain_radius(c, teeth) - c.plate / 2.0;
    let bore = bore(v, 2.0 * root)?;
    let mut steps = vec![("Teeth", sprocket_kind(teeth, c, bore, 0.0))];
    on_axis(v, &mut steps, c.tooth, root, bore)?;
    k.one("Sprocket", ALU, steps, Transform::default());
    k.tell("Pitch diameter", 2.0 * chain_radius(c, teeth), "mm");
    k.tell("Thickness", c.tooth, "mm");
    Ok(())
}

/// Length of a band around two circles
pub fn band_length(distance: f64, [a, b]: [f64; 2]) -> f64 {
    let lean = ((b - a) / distance).asin();
    2.0 * distance * lean.cos() + PI * (a + b) + 2.0 * lean * (b - a)
}

/// Distance of two circles for a band of this length; `None` if the band is too short
pub fn band_distance(length: f64, r: [f64; 2]) -> Option<f64> {
    let (mut low, mut high) = ((r[1] - r[0]).abs() + 1e-9, length);
    if band_length(low, r) > length {
        return None;
    }
    for _ in 0..80 {
        let middle = (low + high) / 2.0;
        if band_length(middle, r) < length { low = middle } else { high = middle }
    }
    Some(low)
}

/// Teeth of the belt and the exact distance that is nearest to the wanted one
pub fn belt_for(profile: BeltProfile, teeth: [u32; 2], wanted: f64, step: u32, gap: f64) -> Done<(u32, f64)> {
    let pitch = profile.groove().pitch;
    let r = teeth.map(|z| pitch * z as f64 / PI / 2.0);
    let free = r[0] + r[1] + gap;
    let near = (band_length(wanted.max(free), r) / pitch / step as f64).round() as u32;
    let fit = |n: u32| band_distance(n as f64 * step as f64 * pitch, r).filter(|c| *c > free).map(|c| (n * step, c));
    let best = [near.saturating_sub(1), near, near + 1].into_iter().filter_map(fit).min_by(|a, b| (a.1 - wanted).abs().total_cmp(&(b.1 - wanted).abs()));
    best.or_else(|| (near..near + 50).find_map(fit)).ok_or("no belt fits these pulleys".into())
}

/// Links of the chain, always an even number, and the exact distance: the usual formula of the chain makers
pub fn chain_for(pitch: f64, teeth: [u32; 2], wanted: f64) -> Done<(u32, f64)> {
    let [a, b] = teeth.map(f64::from);
    let r = teeth.map(|z| pitch / 2.0 / (PI / z as f64).sin());
    let k = ((b - a) / 2.0 / PI).powi(2);
    let links = |c: f64| 2.0 * c / pitch + (a + b) / 2.0 + k * pitch / c;
    let distance = |n: f64| {
        let m = n - (a + b) / 2.0;
        (m * m > 8.0 * k).then(|| pitch / 4.0 * (m + (m * m - 8.0 * k).sqrt()))
    };
    let free = r[0] + r[1] + pitch;
    let near = 2 * (links(wanted.max(free)) / 2.0).round() as u32;
    (0..100).flat_map(|i| [near.saturating_sub(2 * i), near + 2 * i]).find_map(|n| distance(n as f64).filter(|c| *c > free).map(|c| (n, c)))
        .ok_or("no chain fits these sprockets".into())
}

/// Smooth band on the outside of two pulleys, from Z = 0 up. Its teeth are not drawn.
pub(super) fn belt_steps(profile: BeltProfile, teeth: [u32; 2], distance: f64, back: f64, width: f64) -> Vec<(&'static str, FeatureKind)> {
    let r = teeth.map(|z| profile.outside(z));
    let line = |more: f64| around(&[([0.0, 0.0], r[0] + more), ([distance, 0.0], r[1] + more)]);
    vec![("Belt", extrude(up(0.0, 0.0, 0.0), sketch(&[line(back), line(0.0)]), width, Mode::Add))]
}

/// The two rows of plates, and the pins where the chain is free. The middle of the chain is at Z = 0.
pub(super) fn chain_steps(c: Chain, teeth: [u32; 2], distance: f64) -> Vec<(&'static str, FeatureKind)> {
    let r = teeth.map(|z| chain_radius(c, z));
    let line = |more: f64| around(&[([0.0, 0.0], r[0] + more), ([distance, 0.0], r[1] + more)]);
    let plates = || sketch(&[line(c.plate / 2.0), line(-c.plate / 2.0)]);
    let thick = (c.over - c.inside) / 2.0;
    let lean = ((r[0] - r[1]) / distance).asin();
    let span = distance * lean.cos();
    // Rows of pins on both free sides, where the teeth do not reach
    let high = 0.5 * c.pitch + c.roller / 2.0;
    let away = r.map(|r| ((r + high).powi(2) - r * r).sqrt());
    let n = ((span - away[0] - away[1]) / c.pitch).floor().max(0.0) as usize;
    let start = away[0] + ((span - away[0] - away[1]) - n as f64 * c.pitch) / 2.0;
    let mut pins = vec![];
    for sign in [1.0, -1.0] {
        let normal = [lean.sin(), sign * lean.cos()];
        let from = [r[0] * normal[0], r[0] * normal[1]];
        let to = [distance + r[1] * normal[0], r[1] * normal[1]];
        for i in (0..=n).step_by(1 + n / 60) {
            let t = (start + i as f64 * c.pitch) / span;
            pins.push(vec![sketch::Segment::Circle { center: [from[0] + (to[0] - from[0]) * t, from[1] + (to[1] - from[1]) * t], radius: c.roller / 2.0 }]);
        }
    }
    vec![
        ("Lower plates", extrude(up(0.0, 0.0, -c.over / 2.0), plates(), thick, Mode::Add)),
        ("Upper plates", extrude(up(0.0, 0.0, c.inside / 2.0), plates(), thick, Mode::Add)),
        ("Rollers", extrude(up(0.0, 0.0, -c.over / 2.0), sketch(&pins), c.over, Mode::Add)),
    ]
}

fn turning(k: &mut Kit, base: Id, wheels: [Id; 2], distance: f64, teeth: [u32; 2]) {
    let axis = [0.0, 0.0, 1.0];
    let first = k.joint("First shaft", JointKind::Revolute, base, wheels[0], [0.0; 3], axis, None);
    let second = k.joint("Second shaft", JointKind::Revolute, base, wheels[1], [distance, 0.0, 0.0], axis, None);
    k.follow(second, first, teeth[0] as f64 / teeth[1] as f64);
}

fn belt_set(k: &mut Kit, v: &Values) -> Done {
    let ((profile, back), teeth, width) = (belt(v.text("belt")), [v.count("teeth_a"), v.count("teeth_b")], v.mm("width"));
    let (n, distance) = belt_for(profile, teeth, v.mm("distance"), v.count("step"), 2.0 * back + 2.0)?;
    let bore = bore(v, 2.0 * (profile.outside(teeth[0].min(teeth[1])) - profile.groove().depth))?;
    let strap = k.one("Belt", "rubber", belt_steps(profile, teeth, distance, back, width), shift(0.0, 0.0, FLANGE + 0.5));
    let wheels = [(0, "First pulley", 0.0), (1, "Second pulley", distance)].map(|(i, name, x)| {
        k.one(name, ALU, pulley_steps(profile, teeth[i], width, back + 0.5, 0.0, bore).0, shift(x, 0.0, 0.0))
    });
    turning(k, strap, wheels, distance, teeth);
    k.tell("Teeth of the belt", n as f64, "");
    k.tell("Length of the belt", n as f64 * profile.groove().pitch, "mm");
    k.tell("Distance of the shafts", distance, "mm");
    k.tell("Ratio", teeth[1] as f64 / teeth[0] as f64, ": 1");
    k.notes.push("The belt is drawn without its teeth.");
    Ok(())
}

fn chain_set(k: &mut Kit, v: &Values) -> Done {
    let (c, teeth) = (chain(v.text("chain")), [v.count("teeth_a"), v.count("teeth_b")]);
    let (n, distance) = chain_for(c.pitch, teeth, v.mm("distance"))?;
    let bore = bore(v, 2.0 * chain_radius(c, teeth[0].min(teeth[1])) - c.plate)?;
    let strap = k.one("Chain", "steel", chain_steps(c, teeth, distance), Transform::default());
    let wheels = [(0, "First sprocket", 0.0), (1, "Second sprocket", distance)].map(|(i, name, x)| {
        k.one(name, ALU, vec![("Teeth", sprocket_kind(teeth[i], c, bore, 0.0))], shift(x, 0.0, -c.tooth / 2.0))
    });
    turning(k, strap, wheels, distance, teeth);
    k.tell("Links of the chain", n as f64, "");
    k.tell("Length of the chain", n as f64 * c.pitch, "mm");
    k.tell("Distance of the shafts", distance, "mm");
    k.tell("Ratio", teeth[1] as f64 / teeth[0] as f64, ": 1");
    k.notes.push("The chain is drawn as two rows of plates with rollers on the free sides.");
    Ok(())
}

fn spool(k: &mut Kit, v: &Values) -> Done {
    let (drum, width, rim, t, rope) = (v.mm("drum"), v.mm("width"), v.mm("rim"), v.mm("rim_t"), v.mm("rope"));
    let b = bore(v, drum)?;
    let wide = drum + 2.0 * rim;
    let mut steps = vec![
        ("Drum", rod(up(0.0, 0.0, 0.0), drum, width + 2.0 * t, b)), ("Lower rim", rod(up(0.0, 0.0, 0.0), wide, t, b)), ("Upper rim", rod(up(0.0, 0.0, t + width), wide, t, b)),
    ];
    // The rope goes through the rim next to the drum
    let d = rope + 0.5;
    if d + 0.5 <= rim {
        steps.push(("Rope hole", blind(up(0.0, 0.0, 2.0 * t + width), vec![[(drum + d) / 2.0 + 0.2, 0.0]], d, t)));
    }
    on_axis(v, &mut steps, 2.0 * t + width, drum / 2.0, b)?;
    k.one("Rope spool", ALU, steps, Transform::default());
    k.tell("Rope for each turn", PI * (drum + rope), "mm");
    k.tell("Turns in one layer", (width / rope).floor(), "");
    k.tell("Rope in one layer", (width / rope).floor() * PI * (drum + rope), "mm");
    Ok(())
}

fn roller(k: &mut Kit, v: &Values) -> Done {
    let (outside, wall, length, hub, fit) = (v.mm("outside"), v.mm("wall"), v.mm("length"), v.mm("hub"), v.mm("fit"));
    let inside = outside - 2.0 * wall;
    need(inside > 0.0 && 2.0 * hub < length, "Depth of each hub: the hubs do not fit into the tube")?;
    let (bore, stock) = match v.text("shaft") {
        "hex_1_2" => (Bore::Hex { across_flats: 12.7 }, Some("wcp-hex-shaft-1-2")),
        "hex_3_8" => (Bore::Hex { across_flats: 9.52 }, Some("wcp-hex-shaft-3-8")),
        _ => (Bore::None, None),
    };
    need(inside - fit > if stock.is_some() { 18.0 } else { 0.0 }, "Outside diameter of the tube: there is no space for the hubs and the shaft")?;
    let tube = k.one("Roller tube", ALU, vec![("Tube", rod(up(0.0, 0.0, 0.0), outside, length, Bore::Round { diameter: inside }))], Transform::default());
    // The rim of a hub stays outside of the tube
    let steps = vec![("Rim", rod(up(0.0, 0.0, -3.0), outside, 3.0, bore)), ("Plug", rod(up(0.0, 0.0, 0.0), inside - fit, hub, bore))];
    let part = k.part("Roller hub", "acetal", steps);
    let mut fixed = vec![k.put("Lower hub", part, Transform::default())];
    fixed.push(k.put("Upper hub", part, shift(0.0, 0.0, length).then_local(&Transform::turn([1.0, 0.0, 0.0], PI))));
    if let Some(key) = stock {
        let out = v.mm("out") + 3.0;
        fixed.push(k.stock("Shaft", key, length + 2.0 * out, shift(0.0, 0.0, -out)));
    }
    k.fix(tube, &fixed);
    k.tell("Surface for each turn", PI * outside, "mm");
    Ok(())
}

/// Shafts of a row of gear pairs
pub(super) struct Train {
    pub pairs: Vec<[u32; 2]>,
    pub shafts: Vec<P>,
    pub module: f64,
}

pub(super) fn pairs(text: &str) -> Done<Vec<[u32; 2]>> {
    let one = |p: &str| {
        let (a, b) = p.split_once([':', '/', '-'])?;
        let (a, b) = (a.trim().parse().ok()?, b.trim().parse().ok()?);
        ((8..=200).contains(&a) && (8..=200).contains(&b)).then_some([a, b])
    };
    let list: Option<Vec<[u32; 2]>> = text.split([',', ';']).filter(|p| !p.trim().is_empty()).map(one).collect();
    list.filter(|l| (1..=5).contains(&l.len())).ok_or("Gear pairs: write 1 to 5 pairs like 12:50, 18:40 with 8 to 200 teeth".into())
}

impl Train {
    /// The shafts go in a zigzag from the origin
    pub fn new(pairs: Vec<[u32; 2]>, module: f64, turn: f64, extra: f64) -> Done<Train> {
        let mut shafts: Vec<P> = vec![[0.0, 0.0]];
        for (i, [a, b]) in pairs.iter().enumerate() {
            let c = module * (a + b) as f64 / 2.0 + extra;
            let angle = if i % 2 == 0 { -turn / 2.0 } else { turn / 2.0 }.to_radians();
            let last = shafts[i];
            let step = polar(c, if pairs.len() == 1 { 0.0 } else { angle });
            shafts.push([last[0] + step[0], last[1] + step[1]]);
        }
        let t = Train { pairs, shafts, module };
        // A gear must be free of the shafts that it does not drive
        for (i, [a, b]) in t.pairs.iter().enumerate() {
            for (at, z) in [(i, a), (i + 1, b)] {
                for (n, s) in t.shafts.iter().enumerate().filter(|(n, _)| *n != i && *n != i + 1) {
                    let gap = (s[0] - t.shafts[at][0]).hypot(s[1] - t.shafts[at][1]) - module * (*z as f64 / 2.0 + 1.0);
                    need(gap > 9.0, &format!("Gear pairs: a gear of pair {} hits shaft {}. Use other teeth or a smaller bend.", i + 1, n + 1))?;
                }
            }
        }
        Ok(t)
    }

    pub fn ratio(&self) -> f64 {
        self.pairs.iter().map(|[a, b]| *b as f64 / *a as f64).product()
    }

    /// Radius of the largest gear on a shaft
    pub fn tip(&self, shaft: usize) -> f64 {
        let on = |i: usize, side: usize| self.pairs.get(i).map_or(0, |p| p[side]);
        let z = on(shaft, 0).max(if shaft > 0 { on(shaft - 1, 1) } else { 0 });
        self.module * (z as f64 / 2.0 + 1.0)
    }
}

fn gearbox_plate(k: &mut Kit, v: &Values) -> Done {
    let (hole, edge, t) = (v.mm("hole"), v.mm("edge"), v.mm("thickness"));
    let train = Train::new(pairs(v.text("pairs"))?, tooth(v.text("tooth")).0, v.mm("turn"), v.mm("extra"))?;
    let motor = match v.text("motor") {
        "c2000" => Some((50.8, 30.0)),
        "c1375" => Some((34.925, 22.0)),
        _ => None,
    };
    let bearings: Vec<P> = train.shafts[motor.map_or(0, |_| 1)..].to_vec();
    for (i, a) in bearings.iter().enumerate() {
        for b in &bearings[i + 1..] {
            need((a[0] - b[0]).hypot(a[1] - b[1]) > hole + 1.0, "Hole of the bearings: two holes touch each other")?;
        }
    }
    let mut circles: Vec<(P, f64)> = bearings.iter().map(|p| (*p, hole / 2.0 + edge)).collect();
    circles.extend(motor.map(|(_, r)| (train.shafts[0], r + edge / 2.0)));
    let top = up(0.0, 0.0, t);
    let mut steps = vec![("Plate", extrude(up(0.0, 0.0, 0.0), sketch(&[around(&circles)]), t, Mode::Add)), ("Bearing holes", holes(top, bearings.clone(), hole))];
    if let Some((circle, _)) = motor {
        need(bearings.iter().all(|b| b[0].hypot(b[1]) > hole / 2.0 + circle / 2.0 + HOLE / 2.0 + 1.0), "Gear pairs: the first bearing hits the holes of the motor. Use more teeth.")?;
        steps.push(("Motor seat", holes(top, vec![[0.0, 0.0]], 19.25)));
        steps.push(("Motor holes", holes(top, ring(4, circle, 45.0), HOLE)));
    }
    k.one("Gearbox plate", ALU, steps, Transform::default());
    for (i, name) in ["Distance of pair 1", "Distance of pair 2", "Distance of pair 3", "Distance of pair 4", "Distance of pair 5"].into_iter().enumerate().take(train.pairs.len()) {
        let ([a, b], [c, d]) = (train.shafts[i], train.shafts[i + 1]);
        k.tell(name, (a - c).hypot(b - d), "mm");
    }
    k.tell("Ratio", train.ratio(), ": 1");
    Ok(())
}

fn hub_plate(k: &mut Kit, v: &Values) -> Done {
    let (d, t) = (v.mm("outside"), v.mm("thickness"));
    let b = match v.text("middle") {
        "bearing" => Bore::Round { diameter: BEARING },
        "bearing_7_8" => Bore::Round { diameter: 22.225 },
        "shaft" => bore(v, d)?,
        _ => Bore::None,
    };
    need(!matches!(b, Bore::Round { diameter } if diameter + 2.0 > d), "Outside diameter: the middle hole does not fit")?;
    let mut steps = vec![("Plate", rod(up(0.0, 0.0, 0.0), d, t, b))];
    if let (Some((c, _, h)), Bore::Round { diameter }) = (circle(v), b) {
        need(c - h > diameter + 1.0, "Screw holes around the axis: the holes hit the middle hole")?;
    }
    on_axis(v, &mut steps, t, d / 2.0, b)?;
    k.one("Hole circle plate", ALU, steps, Transform::default());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn belts_and_chains_have_whole_numbers() {
        // Equal pulleys: the distance is half of the rest of the belt
        let (n, c) = belt_for(BeltProfile::Htd5m, [24, 24], 150.0, 1, 1.0).unwrap();
        assert!((c - (n as f64 - 24.0) * 2.5).abs() < 1e-6, "{n} {c}");
        for (teeth, wanted, step) in [([18, 36], 160.0, 5), ([12, 60], 20.0, 5), ([72, 18], 300.0, 1)] {
            let (n, c) = belt_for(BeltProfile::Htd5m, teeth, wanted, step, 1.0).unwrap();
            assert_eq!(n % step, 0);
            let r = teeth.map(|z| 5.0 * z as f64 / PI / 2.0);
            assert!((band_length(c, r) - 5.0 * n as f64).abs() < 1e-6);
            assert!(c > r[0] + r[1] && (c - wanted).abs() < 5.0 * step as f64 || wanted < r[0] + r[1], "{teeth:?} {c}");
        }
        // An example in the catalogues of chain makers has the same form: 2C/p + (z1+z2)/2 + ((z2-z1)/2π)² p/C
        let (n, c) = chain_for(6.35, [16, 48], 250.0).unwrap();
        let links = 2.0 * c / 6.35 + 32.0 + (32.0 / 2.0 / PI).powi(2) * 6.35 / c;
        assert!(n % 2 == 0 && (links - n as f64).abs() < 1e-9 && (c - 250.0).abs() < 6.35, "{n} {c}");
    }

    #[test]
    fn a_train_finds_gears_that_hit_a_shaft() {
        assert!(Train::new(pairs("14:50, 20:48").unwrap(), 1.27, 40.0, 0.0).is_ok());
        assert!(Train::new(pairs("12:60, 12:14").unwrap(), 1.27, 140.0, 0.0).err().unwrap().contains("hits"));
        assert!(pairs("12").is_err() && pairs("").is_err() && pairs("3:500").is_err());
    }
}
