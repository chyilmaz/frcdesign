//! Frames that drive.

use super::drive::{chain, chain_for, gear_kind};
use super::mech::*;
use super::shop::*;
use super::*;
use crate::library::Shape;
use frc_model::math::scale;

pub const GROUP: &str = "Drive bases";
const PAN: f64 = 2.286;

pub(super) fn defs(library: &Library) -> Vec<Def> {
    let t = |id, name, about, fields, build| Def { id, class: "template", group: GROUP, name, about, fields, single: false, presets: vec![], build };
    let modules: Vec<(&str, &str)> = library.all().filter(|c| matches!(c.shape, Some(Shape::Swerve { .. }))).map(|c| (&*c.id, &*c.name)).collect();
    let size = || vec![
        mm("length", "Length of the frame", [508.0, 800.0], 660.4, "Along the driving direction, without bumpers."),
        mm("width", "Width of the frame", [508.0, 800.0], 660.4, "Without bumpers."),
    ];
    let with = |mut a: Vec<Field>, b: Vec<Field>| { a.extend(b); a };
    let wheels = || vec![
        choice("wheel", "Wheel", &[("wcp-colson-5in", "Colson, 5 in"), ("wcp-colson-6in", "Colson, 6 in")], "wcp-colson-5in", "The middle wheels are 3.2 mm lower, so the robot turns more easily."),
        motor_field("Drive motor", "wcp-kraken-x60"),
        count("motors", "Motors on each side", [1, 2], 2, "The season rules limit the number of drive motors."),
    ];
    vec![
        t("swerve_chassis", "Swerve drive", "Frame of 2x1 tube with four swerve modules and a belly pan.", with(size(), vec![
            choice("module", "Swerve module", &modules, "sds-mk4i", "The size of the module comes from its drawing."),
            choice("drive", "Drive motor", &[("wcp-kraken-x60", "Kraken X60"), ("rev-neo-v1-1", "NEO V1.1"), ("rev-neo-vortex", "NEO Vortex"), ("ctre-falcon-500", "Falcon 500")], "wcp-kraken-x60", "One in each module. For the calculation of speed and power."),
        ]), swerve_alone),
        t("west_coast", "West Coast tank drive", "Six wheels on live shafts outside of the frame, driven by chains.", with(size(), wheels()), west_alone),
        t("kit_tank", "Tank drive with covered wheels", "Six wheels between two tubes on each side, driven by chains.", with(size(), wheels()), kit_alone),
    ]
}

pub struct Chassis {
    pub deck: Deck,
    rails: Rails,
    /// Tubes that hold the belly pan
    tubes: Vec<Item>,
    /// Outline of the pan, and windows for the gears
    pan: Vec<Vec<P>>,
    /// Free space on the pan between the base tubes and the side rails: the ways along X, and both ends of y on the left side
    pub bays: Vec<[f64; 2]>,
    pub bay: [f64; 2],
    pub drive: DriveData,
}

/// Where the short tubes between the base and the sides go
struct Rails {
    side: [Item; 2],
    /// Inner side of the side rails
    y: f64,
    /// Middle of the first and of the last possible place, at the back and at the front
    places: [[f64; 2]; 2],
}

pub struct DriveData {
    pub motor: String,
    pub motors: u32,
    pub ratio: f64,
    pub wheel: f64,
    pub base: f64,
    pub track: f64,
}

impl Chassis {
    /// Short tubes from the base to the side rails, where nothing else is; it comes after the mechanisms
    pub fn braces(&mut self, shop: &mut Shop) -> Done {
        let (deck, r) = (&self.deck, &self.rails);
        let z = deck.low + IN;
        let long = r.y - deck.b - 12.7;
        for ([from, to], end) in r.places.into_iter().zip(["back", "front"]) {
            let step = if to > from { 3.0 } else { -3.0 };
            let all = (0..=((to - from) / step) as usize).map(|i| from + step * i as f64);
            let free = |x: &f64| deck.rails.iter().all(|t| !shop.near(*t, x - deck.x[0], 27.0)) && r.side.iter().all(|t| !shop.near(*t, x - shop.at(*t).at[0], 17.0));
            let Some(x) = all.into_iter().find(free) else { continue };
            shop.group = 0;
            for (i, s, name) in SIDES {
                let from = if s > 0.0 { deck.b + 12.7 } else { -r.y };
                let brace = shop.beam(&format!("{name} {end} brace"), [2.0 * IN, IN], IN / 8.0, [x, from, z], Y, Z, long);
                shop.called(brace, "Brace 2x1");
                let (a, c) = if s > 0.0 { (deck.rails[i], r.side[i]) } else { (r.side[i], deck.rails[i]) };
                shop.butt(brace, 0, &[a])?;
                shop.butt(brace, 1, &[c])?;
                self.tubes.push(brace);
            }
            // The bay is shorter now
            self.bays = self.bays.iter().flat_map(|[a, b]| if x > *a && x < *b { vec![[*a, x - 14.0], [x + 14.0, *b]] } else { vec![[*a, *b]] }).collect();
        }
        Ok(())
    }

    /// Belly pan with screws where the tubes are free, and the data for the calculation of the drive
    pub fn finish(&self, shop: &mut Shop) -> Done<Item> {
        shop.group = 0;
        let pan = shop.flat_plate("Belly pan", &self.pan.iter().map(|l| lines(l)).collect::<Vec<_>>(), PAN, self.deck.low - PAN);
        shop.material(pan, "aluminium_5052");
        for t in &self.tubes {
            let at = shop.at(*t);
            let long = shop.length(*t);
            let n = (long / 130.0).round().max(1.0) as usize;
            for i in 0..n {
                let z = 32.0 + (long - 64.0) * if n == 1 { 0.5 } else { i as f64 / (n - 1) as f64 };
                // Beside other screws, and inside of the pan
                let free = [0.0, 12.7, -12.7, 25.4, -25.4].into_iter().map(|d| z + d).find(|z| {
                    let p = at.point([0.0, 0.0, *z]);
                    (26.0..long - 26.0).contains(z) && !shop.near(*t, *z, 20.0) && inside(&self.pan[0], [p[0], p[1]], 7.0)
                });
                if let Some(z) = free {
                    let p = at.point([0.0, 0.0, z]);
                    shop.bolt(&[*t, pan], p, [0.0, 0.0, -1.0])?;
                }
            }
        }
        let d = &self.drive;
        let kind = MechanismKind::Drivetrain { wheel_diameter_mm: d.wheel, robot_mass_kg: 60.0, friction: 1.0, wheel_base_mm: d.base, track_width_mm: d.track, cg_height_mm: 200.0 };
        shop.power("Drivetrain", &d.motor, d.motors, d.ratio, 60.0, None, kind);
        Ok(pan)
    }
}

fn inside(outline: &[P], p: P, edge: f64) -> bool {
    [[-edge, -edge], [edge, -edge], [edge, edge], [-edge, edge]].into_iter().all(|d| {
        let q = [p[0] + d[0], p[1] + d[1]];
        (0..outline.len()).map(|i| (outline[i], outline[(i + 1) % outline.len()])).filter(|(a, b)| (a[1] > q[1]) != (b[1] > q[1]) && q[0] < (b[0] - a[0]) * (q[1] - a[1]) / (b[1] - a[1]) + a[0]).count() % 2 == 1
    })
}

/// Rectangle whose four corners are cut out
fn cross_shape([l, w]: P, [cx, cy]: P) -> Vec<P> {
    let (x, y) = (l / 2.0 - 1.0, w / 2.0 - 1.0);
    let (i, j) = (x - cx, y - cy);
    vec![[-i, -y], [i, -y], [i, -j], [x, -j], [x, j], [i, j], [i, y], [-i, y], [-i, j], [-x, j], [-x, -j], [-i, -j]]
}

/// Screws at the ends of a tube between the plates of a module
fn module_screws(shop: &mut Shop, tube: Item, plates: [f64; 4], ends: &[P]) -> Done {
    for [x, y] in ends {
        shop.drill(tube, [*x, *y, 0.0], Z, HOLE)?;
        shop.long_screw([*x, *y, plates[3]], plates[3] - plates[0])?;
    }
    Ok(())
}

pub fn swerve(shop: &mut Shop, [l, w]: P, module: &str, motor: &str) -> Done<Chassis> {
    let c = shop.component(module)?;
    let Some(Shape::Swerve { footprint: [fx, fy], height, wheel_diameter, slot }) = c.shape.clone() else { return Err("the module has no documented size".into()) };
    let big = fx.max(fy);
    let (hx, hy) = (l / 2.0, w / 2.0);
    let low = slot.as_ref().map_or(60.0, |s| s.lower[1]);
    let z = low + IN;
    let tube = [2.0 * IN, IN];
    // Inner side of the modules
    let (inner, wheel) = match &slot {
        Some(s) => (big, [hx - s.to_edge, hy - s.to_edge]),
        // A module is turned for each corner, so both directions need the longer side
        None => (big + IN + 1.0 + 35.0, [hx - IN - 1.0 - big / 2.0, hy - IN - 1.0 - big / 2.0]),
    };
    let b = (hy - inner - 1.0 - T - HEAD - IN - 12.7).min(160.0);
    // A battery that lies on its side needs its place between the posts and the side rail
    let beside = hy - 246.5;
    let b = if beside >= 70.0 { b.min(beside) } else { b };
    need(b >= 48.0 && hx - inner > 40.0, "Width of the frame: it is too small for this module")?;
    let mut sides = [0; 2];
    let mut ends = [0; 2];
    match &slot {
        Some(s) => {
            // Four tubes from module to module. The modules are the corners.
            for (i, side, name) in SIDES {
                let e = hx - s.tube_from;
                sides[i] = shop.beam(&format!("{name} rail"), tube, IN / 8.0, [-e, side * (hy - 12.7), z], X, Z, 2.0 * e);
                shop.called(sides[i], "Side rail 2x1");
            }
            for (i, x, name) in [(0, -1.0, "Back rail"), (1, 1.0, "Front rail")] {
                let e = hy - s.tube_from;
                ends[i] = shop.beam(name, tube, IN / 8.0, [x * (hx - 12.7), -e, z], Y, Z, 2.0 * e);
                shop.called(ends[i], "End rail 2x1");
            }
        }
        None => {
            for (i, side, name) in SIDES {
                sides[i] = shop.beam(&format!("{name} rail"), tube, IN / 8.0, [-hx, side * (hy - 12.7), z], X, Z, l);
                shop.called(sides[i], "Side rail 2x1");
            }
            for (i, x, name) in [(0, -1.0, "Back rail"), (1, 1.0, "Front rail")] {
                ends[i] = shop.beam(name, tube, IN / 8.0, [x * (hx - 12.7), IN - hy, z], Y, Z, w - 2.0 * IN);
                shop.called(ends[i], "End rail 2x1");
                shop.butt(ends[i], 0, &[sides[1]])?;
                shop.butt(ends[i], 1, &[sides[0]])?;
            }
            shop.note("The screws between the modules and the frame are not drawn, because the hole pattern of this module is not in the library.");
        }
    }
    for (name, x, y, turn) in [("Front left module", 1.0, 1.0, 0.0), ("Back left module", -1.0, 1.0, 90.0), ("Back right module", -1.0, -1.0, 180.0), ("Front right module", 1.0, -1.0, 270.0)] {
        // The library shows the module of the front left corner
        let at = shift(x * wheel[0], y * wheel[1], 0.0).then_local(&Transform::turn(Z, f64::to_radians(turn)));
        shop.bought(name, module, at)?;
        if let Some(s) = &slot {
            let plates = [s.lower[0], s.lower[1], s.upper[0], s.upper[1]];
            let (i, j) = (if y > 0.0 { 0 } else { 1 }, if x > 0.0 { 1 } else { 0 });
            module_screws(shop, sides[i], plates, &s.holes.iter().map(|h| [x * (hx - h), y * (hy - 12.7)]).collect::<Vec<_>>())?;
            module_screws(shop, ends[j], plates, &s.holes.iter().map(|h| [x * (hx - 12.7), y * (hy - h)]).collect::<Vec<_>>())?;
        }
    }
    let rails = deck_rails(shop, b, z, [IN - hx, hx - IN], ends)?;
    let tubes = sides.into_iter().chain(ends).chain(rails).collect();
    let corner = slot.as_ref().map_or(inner - 4.0, |s| big.max(s.leg)) + 4.0;
    let ratio = c.specs.get("driveRatios").and_then(|r| r[0]["ratio"].as_f64()).ok_or("the module has no documented ratio")?;
    let reach = hx - inner - 14.0;
    Ok(Chassis {
        deck: Deck { b, low, top: low + 2.0 * IN, middle: low + 2.0 * IN, clear: height.max(150.0) + 4.0, x: [IN - hx, hx - IN], rails, frame: [-hx, hx] },
        rails: Rails { side: sides, y: hy - IN, places: [[-reach, -60.0], [reach, 60.0]] },
        tubes, pan: vec![cross_shape([l, w], [corner, corner])], bays: vec![[-reach - 12.7, reach + 12.7]], bay: [b + 12.7, hy - IN],
        drive: DriveData { motor: motor.into(), motors: 4, ratio, wheel: wheel_diameter, base: 2.0 * wheel[0], track: 2.0 * wheel[1] },
    })
}

fn deck_rails(shop: &mut Shop, b: f64, z: f64, [x0, x1]: [f64; 2], ends: [Item; 2]) -> Done<[Item; 2]> {
    let mut rails = [0; 2];
    for (i, s, name) in SIDES {
        rails[i] = shop.beam(&format!("{name} base tube"), [2.0 * IN, IN], IN / 8.0, [x0, s * b, z], X, Z, x1 - x0);
        shop.called(rails[i], "Base tube 2x1");
        shop.butt(rails[i], 0, &[ends[0]])?;
        shop.butt(rails[i], 1, &[ends[1]])?;
    }
    Ok(rails)
}

/// Teeth of the chains between the wheels
const WHEEL_TEETH: u32 = 16;
/// Two pairs of 20 DP gears from the motors to the middle wheel
const STAGES: [[u32; 2]; 2] = [[14, 50], [18, 48]];

/// Tank drive with six wheels. `covered`: a second tube outside of the wheels.
pub fn tank(shop: &mut Shop, [l, w]: P, wheel: &str, motor: &str, per_side: u32, covered: bool) -> Done<Chassis> {
    let c = shop.component(wheel)?;
    let Some(Shape::Wheel { diameter, width, bore: Some(hole) }) = c.shape.clone() else { return Err("the wheel has no documented size".into()) };
    let r = diameter / 2.0;
    // The middle wheel touches the floor, the others are higher by the drop
    const DROP: f64 = 3.175;
    let low = r + DROP - IN;
    let z = low + IN;
    let c25 = chain("c25");
    // Two chains next to the tube, then the wheel
    let chains = [LAYER, LAYER + 9.5];
    let out = LAYER + 15.7;
    let space = out + width + 2.0;
    let outer = w / 2.0;
    let rail = if covered { outer - IN } else { outer } - space - IN;
    let most = l / 2.0 - (r + 2.0 + if covered { IN } else { 0.0 }).max(36.0);
    let step = (0..20).map(|i| chain_for(c25.pitch, [WHEEL_TEETH; 2], most - 3.0 * i as f64)).collect::<Done<Vec<_>>>()?.into_iter().map(|c| c.1).find(|c| *c <= most).unwrap_or(0.0);
    need(step > diameter + 4.0, "Length of the frame: the wheels do not fit")?;
    let tube = [2.0 * IN, IN];
    let half = l / 2.0;
    let mut sides = [0; 2];
    let mut ends = [0; 2];
    let mut covers = vec![];
    for (i, s, name) in SIDES {
        sides[i] = shop.beam(&format!("{name} rail"), tube, IN / 8.0, [-half + if covered { IN } else { 0.0 }, s * (rail + 12.7), z], X, Z, l - if covered { 2.0 * IN } else { 0.0 });
        shop.called(sides[i], "Side rail 2x1");
        if covered {
            let c = shop.beam(&format!("{name} outer rail"), tube, IN / 8.0, [IN - half, s * (outer - 12.7), z], X, Z, l - 2.0 * IN);
            shop.called(c, "Side rail 2x1");
            covers.push(c);
        }
    }
    for (i, x, name) in [(0, -1.0, "Back rail"), (1, 1.0, "Front rail")] {
        let y = if covered { outer } else { rail };
        ends[i] = shop.beam(name, tube, IN / 8.0, [x * (half - 12.7), -y, z], Y, Z, 2.0 * y);
        shop.called(ends[i], "End rail 2x1");
        if covered {
            for t in sides.iter().chain(&covers) {
                shop.butt(*t, i, &[ends[i]])?;
            }
        } else {
            shop.butt(ends[i], 0, &[sides[1]])?;
            shop.butt(ends[i], 1, &[sides[0]])?;
        }
    }
    let mut ratio = 0.0;
    let mut highest = 0.0f64;
    for (i, s, name) in SIDES {
        let face = rail + IN;
        for (n, x) in [(0, 0.0), (1, step), (2, -step)] {
            let at = [x, if n == 0 { r } else { r + DROP }];
            let place = ["Middle", "Front", "Back"][n];
            let near = if n == 2 { rail - GEARS - T - 9.0 } else { rail - 6.0 };
            let tip = if covered { outer - 6.0 } else { face + out + width + 1.0 };
            let ends = [s * near, s * tip];
            shop.shaft(&format!("{name} {} wheel shaft", place.to_lowercase()), at, [ends[0].min(ends[1]), ends[0].max(ends[1])])?;
            shop.bearing(&[sides[i]], at, s, face, 1.0)?;
            if n < 2 {
                shop.bearing(&[sides[i]], at, s, rail, -1.0)?;
            } else {
                shop.drill(sides[i], [at[0], s * rail, at[1]], Y, BEARING)?;
            }
            if covered {
                // Its flange is not outside, because that makes the frame wider
                shop.bearing(&[covers[i]], at, s, outer - IN, -1.0)?;
            }
            let hub = shop.solid("Wheel hub", ALU, vec![("Hub", rod(up(0.0, 0.0, 0.0), hole, width, HEX))], on_y(at, side_of(s, face + out, width)));
            shop.color(hub, "#8a939e");
            shop.bought(&format!("{name} {} wheel", place.to_lowercase()), wheel, on_y(at, side_of(s, face + out, width)))?;
            if n > 0 {
                let y = s * (face + chains[n - 1]);
                shop.chain(&format!("{name} {}", place.to_lowercase()), c25, [WHEEL_TEETH; 2], [[0.0, r], at], y, [shop.group; 2])?;
            }
        }
        ratio = tank_gearbox(shop, name, s, rail, [-step, r + DROP], sides[i], z, motor, per_side, &mut highest)?;
    }
    // The motors are above the base tubes, only the gearbox plates are beside them
    let b = (rail - GEARS - 2.0 * T - 22.0).min(125.0);
    need(b >= 48.0, "Width of the frame: it is too small for the gearboxes")?;
    let rails = deck_rails(shop, b, z, [IN - half, half - IN], ends)?;
    let tubes = sides.into_iter().chain(ends).chain(rails).collect();
    let y = rail + if covered { 0.0 } else { IN } - 1.0;
    Ok(Chassis {
        deck: Deck { b, low, top: low + 2.0 * IN, middle: low + 2.0 * IN + 28.0, clear: highest + 3.0, x: [IN - half, half - IN], rails, frame: [-half, half] },
        rails: Rails { side: sides, y: rail, places: [[100.0 - step, -32.0], [step - 32.0, 32.0]] },
        tubes, pan: [vec![vec![[1.0 - half, -y], [half - 1.0, -y], [half - 1.0, y], [1.0 - half, y]]], SIDES.iter().map(|(_, s, _)| {
            let y = [s * (rail - T - 2.0), s * (rail - T - 20.0)];
            vec![[-step - 36.0, y[0]], [36.0 - step, y[0]], [36.0 - step, y[1]], [-step - 36.0, y[1]]]
        }).collect()].concat(),
        bays: vec![[80.0 - step, half - IN - 2.0]], bay: [b + 12.7, rail - 9.0],
        drive: DriveData { motor: motor.into(), motors: 2 * per_side, ratio, wheel: diameter, base: 2.0 * step, track: 2.0 * (rail + IN + out + width / 2.0) },
    })
}

/// Space between the two plates of a gearbox
const GEARS: f64 = 38.1;

/// Gearbox on the inner side of a rail; `out` is the shaft of the middle wheel. Gives the ratio.
#[allow(clippy::too_many_arguments)]
fn tank_gearbox(shop: &mut Shop, name: &str, s: f64, rail: f64, out: P, tube: Item, tube_z: f64, motor: &str, motors: u32, highest: &mut f64) -> Done<f64> {
    const PLAY: f64 = 0.05;
    let m = 1.27;
    let far = |[a, b]: [u32; 2]| m * (a + b) as f64 / 2.0 + PLAY;
    let middle = [out[0], out[1] + far(STAGES[1])];
    // The back rail is near, so everything is a little to the front
    let angles: &[f64] = if motors == 1 { &[90.0] } else { &[22.0, 124.5] };
    let seats: Vec<P> = angles.iter().map(|a| { let p = polar(far(STAGES[0]), a.to_radians()); [middle[0] + p[0], middle[1] + p[1]] }).collect();
    *highest = highest.max(seats.iter().map(|p| p[1] + 34.0).fold(0.0, f64::max));
    let upper = if motors == 1 { [44.0, 60.0] } else { [16.0, 90.0] };
    let posts = [[56.0, -6.0], [-34.0, 20.0], upper].map(|[x, z]| [out[0] + x, out[1] + z]);
    let mut circles: Vec<(P, f64)> = seats.iter().map(|p| (*p, 33.0)).collect();
    circles.extend(posts.iter().map(|p| (*p, 9.0)));
    circles.push((out, 20.0));
    let outline = band(&circles);
    let first = shop.side_plate(&format!("{name} gearbox plate, rail side"), &outline, T, side_of(s, rail - T, T));
    let second = shop.side_plate(&format!("{name} gearbox plate, motor side"), &outline, T, side_of(s, rail - GEARS - 2.0 * T, T));
    shop.called(first, "Gearbox plate, rail side");
    shop.called(second, "Gearbox plate, motor side");
    let inner = rail - T;
    for p in posts {
        // The lower ones also hold the rail
        let on_rail = (p[1] - tube_z).abs() < IN - 5.0;
        let bore = Bore::Round { diameter: if on_rail { THREAD } else { HOLE } };
        shop.solid("Gearbox spacer", ALU, vec![("Spacer", rod(up(0.0, 0.0, 0.0), 12.7, GEARS, bore))], on_y(p, side_of(s, inner - GEARS, GEARS)));
        for i in [first, second] {
            shop.drill(i, [p[0], 0.0, p[1]], Y, HOLE)?;
        }
        let end = [p[0], s * (inner - GEARS - T), p[1]];
        if on_rail {
            shop.screw(&[tube], end, scale(Y, s), 22.0)?;
            shop.screw(&[second], end, scale(Y, -s), 14.0)?;
        } else {
            shop.fasten(end, scale(Y, s), GEARS + 2.0 * T)?;
        }
    }
    // Shaft of the wheel in the motor side plate, and the shaft between the two pairs
    shop.bearing(&[second], out, s, inner - GEARS - T, -1.0)?;
    shop.drill(first, [out[0], 0.0, out[1]], Y, BEARING)?;
    shop.bearing(&[first], out, s, inner, -1.0)?;
    // The motors are near, so this one ends at the other side of the plate and stands on a ring
    shop.flush_bearing(second, middle, s, inner - GEARS, 1.0)?;
    shop.bearing(&[first], middle, s, inner, -1.0)?;
    let ends = [s * (inner - GEARS - T), s * rail];
    shop.shaft(&format!("{name} middle gear shaft"), middle, [ends[0].min(ends[1]), ends[0].max(ends[1])])?;
    let gear = |shop: &mut Shop, teeth: u32, bore: Bore, at: P, depth: f64, width: f64, turn: f64| {
        let i = shop.solid(&format!("Gear {teeth}T"), if teeth < 30 { "steel" } else { ALU }, vec![("Teeth", gear_kind(teeth, (m, 14.5), width, 0.1, bore, 0.0))], on_y(at, side_of(s, inner - depth - width, width)).then_local(&Transform::turn(Z, turn)));
        shop.color(i, if teeth < 30 { "#5b6470" } else { "#9aa4af" });
    };
    // The second pair is next to the rail, the first one next to the motors
    let (a, b) = (4.2, 18.7);
    gear(shop, STAGES[1][1], HEX, out, a, 12.7, 0.0);
    // Two gears on one line: the teeth of one stand in the gaps of the other
    gear(shop, STAGES[1][0], HEX, middle, a, 12.7, mesh(STAGES[1][1], STAGES[1][0], 0.0, line(out, middle), true));
    gear(shop, STAGES[0][1], HEX, middle, b, 12.7, 0.0);
    for p in &seats {
        gear(shop, STAGES[0][0], Bore::Round { diameter: 8.0 }, *p, b, 12.7, mesh(STAGES[0][1], STAGES[0][0], 0.0, line(middle, *p), false));
    }
    for (n, p) in seats.iter().enumerate() {
        let number = if seats.len() > 1 { format!(" {}", n + 1) } else { String::new() };
        // The connector is on the +Y side: of the lower motor to the front, of the upper one up
        let x = if n == 0 { scale(Z, -s) } else { scale(X, s) };
        shop.motor(&format!("{name} drive motor{number}"), motor, &[second], lay([p[0], s * (inner - GEARS - T), p[1]], [0.0, -s, 0.0], x))?;
    }
    Ok(STAGES.iter().map(|[a, b]| *b as f64 / *a as f64).product())
}

/// Angle of the line from `a` to `b` in the coordinates of a wheel along Y, whose Y axis points down
pub fn line(a: P, b: P) -> f64 {
    (a[1] - b[1]).atan2(b[0] - a[0])
}

/// Turn of the second gear so that its teeth stand in the gaps of the first one. A tooth of a gear is on its X axis.
/// `hex` keeps the hole on a hex shaft in place, so the turn is a multiple of 60 degrees and the play takes the rest.
pub fn mesh(first: u32, second: u32, turn: f64, line: f64, hex: bool) -> f64 {
    let step = |z: u32| std::f64::consts::TAU / z as f64;
    // Where the line cuts a tooth of the first gear, as a part of its pitch
    let part = ((line - turn) / step(first)).rem_euclid(1.0);
    let exact = line + std::f64::consts::PI - (0.5 - part) * step(second);
    if !hex {
        return exact;
    }
    let sixth = std::f64::consts::FRAC_PI_3;
    let off = |k: i32| { let d = ((exact - k as f64 * sixth) / step(second)).rem_euclid(1.0); d.min(1.0 - d) };
    let best = (0..6).min_by(|a, b| off(*a).total_cmp(&off(*b))).unwrap_or(0);
    best as f64 * sixth
}

fn alone(k: &mut Kit, build: impl FnOnce(&mut Shop) -> Done<Chassis>) -> Done {
    let mut shop = Shop::new(k.library);
    let mut c = build(&mut shop)?;
    c.braces(&mut shop)?;
    c.finish(&mut shop)?;
    shop.tell("Ratio", c.drive.ratio, ": 1");
    shop.tell("Wheel base", c.drive.base, "mm");
    shop.tell("Track width", c.drive.track, "mm");
    shop.finish(k)
}

fn swerve_alone(k: &mut Kit, v: &Values) -> Done {
    alone(k, |s| swerve(s, [v.mm("length"), v.mm("width")], v.text("module"), v.text("drive")))
}

fn west_alone(k: &mut Kit, v: &Values) -> Done {
    alone(k, |s| tank(s, [v.mm("length"), v.mm("width")], v.text("wheel"), v.text("motor"), v.count("motors"), false))
}

fn kit_alone(k: &mut Kit, v: &Values) -> Done {
    alone(k, |s| tank(s, [v.mm("length"), v.mm("width")], v.text("wheel"), v.text("motor"), v.count("motors"), true))
}
