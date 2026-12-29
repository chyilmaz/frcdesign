//! Elevators and climbers: frames of tubes that slide in each other on bearings.

use super::mech::*;
use super::shop::*;
use super::*;
use frc_model::math::scale;

const GROUP: &str = "Elevators and climbers";
/// Between the sides of two tubes that slide. It has the guide plate of one and the screw heads of the other.
const GAP: f64 = 11.0;
const ROLL: f64 = 22.22 / 2.0;
const ROLL_WIDTH: f64 = 7.14;
/// From the middle of a tube to a guide bearing
const AXLE: f64 = IN + ROLL + 0.15;
const GUIDE: f64 = 70.0;
/// Height of the tubes of the carriage
const CARRIAGE: f64 = 165.1;
/// Of the pulleys, sprockets and the shaft
const PULLEY: u32 = 36;
const TEETH: [u32; 2] = [16, 32];

/// A plate on something that moves, for a claw or another tool
#[derive(Clone, Debug)]
pub struct Tool {
    /// What the screws of a tool go through
    pub items: Vec<Item>,
    /// Free places for these screws, from the middle to both sides
    pub spot: f64,
    pub group: Group,
    /// Middle of the front side
    pub at: [f64; 3],
}

#[derive(Clone, Copy, PartialEq)]
pub enum Lift {
    One,
    Cascade,
    Continuous,
}

pub struct Elevator<'a> {
    pub kind: Lift,
    pub height: f64,
    /// 0 for the largest possible one
    pub travel: f64,
    pub motor: &'a str,
    pub motors: u32,
    pub stages: u32,
    pub load: f64,
}

pub(super) fn defs() -> Vec<Def> {
    let fields = |height: f64| vec![
        mm("width", "Width inside of the base", [200.0, 400.0], 260.0, "Between the two base tubes. The carriage is narrower."),
        mm("height", "Height of the fixed frame", [610.0, 1524.0], height, "Above the floor. Look at the largest height of the season."),
        mm("travel", "Travel", [0.0, 3000.0], 0.0, "0 uses the whole height."),
        motor_field("Motor", "wcp-kraken-x60"),
        count("motors", "Number of motors", [1, 2], 2, "One on each side."),
        count("stages", "Stages of the gearbox", [1, 2], 1, "Each stage is 5:1. The chain adds 2:1."),
        number("load", "Load", "kg", [0.5, 30.0], 5.0, "Everything that the elevator lifts with the carriage."),
    ];
    let t = |id, name, about, fields, build| Def { id, class: "template", group: GROUP, name, about, fields, single: false, presets: vec![], build };
    vec![
        t("elevator_one", "Elevator, one stage", "A carriage on a fixed frame, pulled by a belt.", fields(1000.0), one),
        t("elevator_cascade", "Elevator, cascade", "Two stages that move together. The carriage is twice as fast as the first stage.", fields(1000.0), cascade),
        t("elevator_continuous", "Elevator, continuous", "Two stages on one rope. Each stage moves on its own.", fields(1000.0), continuous),
        t("climber", "Climber", "Two telescopic hooks with a winch that pulls the robot up.", vec![
            mm("width", "Width inside of the base", [180.0, 400.0], 260.0, "Between the two base tubes."),
            mm("height", "Height with the hooks down", [406.0, 914.0], 600.0, "Above the floor."),
            motor_field("Motor", "wcp-kraken-x60"),
            count("stages", "Stages of the gearbox", [2, 3], 2, "Each stage is 5:1."),
            number("load", "Mass of the robot", "kg", [10.0, 80.0], 60.0, "With battery and bumpers."),
        ], climb),
    ]
}

/// Two tubes along Z with the wide side to the front. Their outer sides are at ±`y`.
struct Sides {
    x: f64,
    tubes: [Item; 2],
    y: f64,
}

fn sides(shop: &mut Shop, name: &str, x: f64, y: f64, [low, high]: [f64; 2]) -> Sides {
    let mut tubes = [0; 2];
    for (i, s, side) in SIDES {
        tubes[i] = shop.beam(&format!("{side} {name}"), [2.0 * IN, IN], IN / 16.0, [x, s * (y - 12.7), low], Z, X, high - low);
        shop.called(tubes[i], &format!("{}{} 2x1", name[..1].to_uppercase(), &name[1..]));
    }
    Sides { x, tubes, y }
}

/// A plate that guides another tube: on one side of the gap between both tubes
struct Guide<'a> {
    /// The tube that holds the plate, and what its screws also go through
    through: &'a [Item],
    x: f64,
    s: f64,
    /// Side of that tube, and 1 if the other tube is on the side of larger y
    face: f64,
    out: f64,
    z: f64,
    high: f64,
    /// Heights in the plate
    axles: &'a [f64],
    taps: &'a [f64],
}

impl Guide<'_> {
    /// The bearings roll on the front and the back of the other tube, on its nearer half
    fn build(&self, shop: &mut Shop) -> Done<Item> {
        let Guide { x, s, face, out, z, .. } = *self;
        let loops = vec![round_box(x - AXLE - 9.0, z, 2.0 * AXLE + 18.0, self.high, 6.0)];
        let plate = shop.side_plate("Guide plate", &loops, T, side_of(s, if out > 0.0 { face } else { face - T }, T));
        for dz in self.taps {
            for dx in [-12.7, 12.7] {
                let p = [x + dx, s * face, z + dz];
                shop.drill(plate, p, Y, THREAD)?;
                // A long screw stands out a little, but nothing touches it in the gap
                shop.screw(self.through, p, scale(Y, -s * out), if self.through.len() > 1 { T + 3.5 } else { T })?;
            }
        }
        let spacer = GAP + 0.2 - T;
        let on = |a: f64, b: f64| (s * a).min(s * b);
        for dz in self.axles {
            for dx in [-AXLE, AXLE] {
                let at = [x + dx, z + dz];
                shop.drill(plate, [at[0], 0.0, at[1]], Y, HOLE)?;
                let (from, to) = (face + out * T, face + out * (T + spacer));
                shop.solid("Bearing spacer", ALU, vec![("Spacer", rod(up(0.0, 0.0, 0.0), 9.525, spacer, Bore::Round { diameter: HOLE }))], on_y(at, on(from, to)));
                shop.bought("Guide bearing", "rev-bearing-10-clearance", on_y(at, on(to, to + out * ROLL_WIDTH)))?;
                shop.fasten([at[0], s * face, at[1]], scale(Y, s * out), T + spacer + ROLL_WIDTH)?;
            }
        }
        Ok(plate)
    }
}

/// Tube between the two tubes; its screws also go through `plates`
fn bar(shop: &mut Shop, f: &Sides, z: f64, plates: Option<[Item; 2]>, name: &str) -> Done<Item> {
    let inner = f.y - IN;
    let bar = shop.beam(name, [2.0 * IN, IN], IN / 16.0, [f.x, -inner, z], Y, X, 2.0 * inner);
    let through = |i: usize| plates.map_or(vec![f.tubes[i]], |p| vec![f.tubes[i], p[i]]);
    shop.butt(bar, 0, &through(1))?;
    shop.butt(bar, 1, &through(0))?;
    Ok(bar)
}

pub fn elevator(shop: &mut Shop, deck: &Deck, x: f64, e: &Elevator) -> Done<Tool> {
    let base = shop.group;
    let (two, belt) = (e.kind != Lift::One, e.kind != Lift::Continuous);
    let (inner, outer, top) = (deck.inner(), deck.outer(), e.height);
    need(inner - GAP - if two { 2.0 * IN + GAP } else { IN } > 26.0, "Width inside of the base: it is too small for this elevator")?;
    let posts = deck.posts(shop, "elevator post", x, top)?;

    // A shaft behind the posts, and the gearbox above the space for the wheels
    let low = [x - 86.0, deck.top + 41.0];
    let far_c = chain_far(TEETH, 98.0)?;
    let rise = (deck.clear + 34.0 - low[1]).clamp(56.0, far_c - 6.0);
    let motor_at = [low[0] - (far_c * far_c - rise * rise).sqrt(), low[1] + rise];
    let high = [low[0], top - 38.0];
    let tie_x = low[0] - 52.0;
    let shaft_group = shop.body(base);
    let upper_group = shop.body(base);
    shop.group = base;
    let mut ratio = 0.0;
    let mut upper = [0; 2];
    let ends = [top - GUIDE + 12.0, top - GUIDE + 36.0];
    for (i, s, name) in SIDES {
        let driven = i < e.motors as usize;
        // High enough for a battery beside the base
        let z = [deck.top + 40.0, deck.top + 60.0, deck.top + 80.0];
        let mut circles = vec![([x, z[0]], 9.0), ([x, z[2]], 9.0), (low, 24.0)];
        if driven {
            circles.push((motor_at, 38.0));
        }
        let plate = shop.side_plate(&format!("{name} drive plate"), &band(&circles), T, side_of(s, outer, T));
        shop.called(plate, if driven { "Drive plate" } else { "Shaft plate" });
        // The heads are on the inner side, in the middle, where nothing slides
        for z in z {
            shop.bolt(&[posts[i], plate], [x, s * outer, z], scale(Y, -s))?;
        }
        shop.bearing(&[plate], low, side_of(s, outer, BEARING_WIDTH))?;
        let circles = [([x + 12.7, ends[0]], 9.0), ([x + 12.7, ends[1]], 9.0), (high, 24.0), ([tie_x, high[1] - 18.0], 9.0), ([tie_x, high[1] + 18.0], 9.0)];
        upper[i] = shop.side_plate(&format!("{name} upper plate"), &band(&circles), T, side_of(s, outer, T));
        shop.called(upper[i], "Upper shaft plate");
        if !two {
            for z in ends {
                shop.bolt(&[posts[i], upper[i]], [x, s * outer, z], scale(Y, -s))?;
            }
        }
        shop.bearing(&[upper[i]], high, side_of(s, outer, BEARING_WIDTH))?;
        if driven {
            ratio = shop.unit(&Unit {
                name: &format!("{name} elevator"), motor: e.motor, stages: e.stages, plates: &[plate], side: s, y: [outer, outer + T], at: motor_at, shaft: low,
                teeth: TEETH, turning: shaft_group,
            })?;
        }
    }
    let tie = shop.beam("Upper cross tie", [2.0 * IN, IN], IN / 16.0, [tie_x, -outer, high[1]], Y, Z, 2.0 * outer);
    shop.butt(tie, 0, &[upper[1]])?;
    shop.butt(tie, 1, &[upper[0]])?;
    let half = outer + BEARING_WIDTH;
    shop.within(shaft_group, |s| s.shaft("Lower shaft", low, [-half, half]))?;
    shop.within(upper_group, |s| s.shaft("Upper shaft", high, [-half, half]))?;

    let rest = deck.top + 48.0;
    let mut y = inner - GAP;
    let mut stage = None;
    if two {
        let group = shop.body(base);
        let f = sides(shop, "stage tube", x, y, [rest, top]);
        let mut plates = [0; 2];
        for (i, s, _) in SIDES {
            plates[i] = Guide { through: &[f.tubes[i]], x, s, face: y, out: 1.0, z: rest, high: GUIDE, axles: &[46.0], taps: &[31.0, 45.0] }.build(shop)?;
            let fixed = Guide { through: &[posts[i], upper[i]], x, s, face: inner, out: -1.0, z: top - GUIDE, high: GUIDE, axles: &[24.0], taps: &[12.0, 36.0] };
            shop.within(base, |shop| fixed.build(shop))?;
        }
        let lower = bar(shop, &f, rest + 12.7, Some(plates), "Lower stage bar")?;
        bar(shop, &f, top - 12.7, None, "Upper stage bar")?;
        y -= IN + GAP;
        stage = Some((group, lower));
    }
    // The carriage stands above the lower bar of the stage and the clamp on it
    let from = if two { rest + IN + 12.7 + 14.0 } else { rest };
    let carriage = shop.body(base);
    let f = sides(shop, "carriage tube", x, y, [from, from + CARRIAGE]);
    let mut plates = [0; 2];
    for (i, s, _) in SIDES {
        let g = Guide { through: &[f.tubes[i]], x, s, face: y, out: 1.0, z: from, high: CARRIAGE, axles: &[24.0, CARRIAGE - 24.0], taps: &[44.0, CARRIAGE - 44.0] };
        plates[i] = g.build(shop)?;
    }
    let lower_bar = bar(shop, &f, from + 12.7, Some(plates), "Lower carriage bar")?;
    bar(shop, &f, from + CARRIAGE - 12.7, Some(plates), "Upper carriage bar")?;
    let half = y - 2.0;
    let tool = shop.front_plate("Tool plate", &[round_box(-half, from, 2.0 * half, CARRIAGE, 6.0)], T, x + IN);
    for (i, s, _) in SIDES {
        for dz in [28.35, CARRIAGE - 28.35] {
            shop.bolt(&[f.tubes[i], tool], [x, s * (y - 12.7), from + dz], X)?;
        }
    }

    // How far everything can go
    let under = |bar: f64| high[1] - 35.0 - (bar + IN + 12.7 + 1.0);
    let whole = |v: f64| v.floor().max(0.0);
    let (first, second) = if two {
        let free = top - 2.0 * GUIDE - 4.0 - rest;
        (whole(if belt { free.min(under(rest)) } else { free }), whole(top - IN - 4.0 - from - CARRIAGE))
    } else {
        (whole((top - 2.0 - from - CARRIAGE).min(under(from))), 0.0)
    };
    let most = match e.kind { Lift::One => first, Lift::Cascade => 2.0 * first.min(second), Lift::Continuous => first + second };
    need(most > 50.0, "Height of the fixed frame: it is too small for this elevator")?;
    let travel = if e.travel > 0.0 { e.travel.min(most) } else { most };
    let slider = |shop: &mut Shop, name: &str, parent, child, z, limits| shop.joint(name, JointKind::Slider, parent, child, [x, 0.0, z], Z, limits);
    let (joint, stages) = match (e.kind, stage) {
        (Lift::Cascade, Some((stage, _))) => {
            let j = slider(shop, "Elevator", base, carriage, from, Some([0.0, travel]));
            let s = slider(shop, "Elevator stage", base, stage, rest, None);
            shop.follow(s, j, 0.5);
            (j, 2)
        }
        (_, Some((stage, _))) => {
            // The carriage usually goes first, because it is lighter
            let share = second.min(travel);
            slider(shop, "Elevator stage", base, stage, rest, Some([0.0, (travel - share).max(1.0)]));
            (slider(shop, "Elevator carriage", stage, carriage, from, Some([0.0, share])), 1)
        }
        _ => (slider(shop, "Elevator", base, carriage, from, Some([0.0, travel])), 1),
    };

    // Belt or rope in the middle
    let (profile, back) = super::drive::belt("htd5");
    let pitch = profile.groove().pitch * PULLEY as f64 / std::f64::consts::PI;
    shop.group = base;
    if belt {
        shop.belt("Elevator", [PULLEY; 2], [low, high], 0.0, 15.0, [HEX; 2], [shaft_group, upper_group])?;
        let (bar_z, group, on) = stage.map_or((from, carriage, lower_bar), |(g, b)| (rest, g, b));
        shop.within(group, |shop| clamp(shop, on, x, bar_z + IN, low[0] + profile.outside(PULLEY), back))?;
    } else {
        for (name, at, group) in [("Rope spool", low, shaft_group), ("Rope pulley", high, upper_group)] {
            shop.within(group, |s| s.solid(name, ALU, drum(pitch, 30.0, 2.5, 5.0), on_y(at, -15.0)));
        }
        let rope = vec![("Rope", rod(up(0.0, 0.0, 0.0), 3.0, high[1] - low[1], Bore::None))];
        shop.solid("Rope", "nylon", rope, shift(low[0] - pitch / 2.0 - 1.6, 0.0, low[1]));
        shop.note("Only the fixed part of the rope is drawn, because the other parts change their length.");
    }
    if e.kind == Lift::Cascade {
        shop.note("The ropes from the frame to the carriage are not drawn, because they change their length.");
    }
    let kind = MechanismKind::Elevator { spool_diameter_mm: pitch, load_kg: e.load, travel_mm: travel, stages };
    shop.power("Elevator", e.motor, e.motors, ratio, 40.0, Some(joint), kind);
    shop.tell("Travel", travel, "mm");
    shop.tell("Ratio", ratio, ": 1");
    Ok(Tool { items: vec![tool], spot: (y - IN - 6.0).min(25.0), group: carriage, at: [x + IN + T, 0.0, from + CARRIAGE / 2.0] })
}

/// Spool from Z = 0 up
pub fn drum(d: f64, width: f64, rim: f64, high: f64) -> Vec<(&'static str, FeatureKind)> {
    let ring = |z: f64| rod(up(0.0, 0.0, z), d + 2.0 * high, rim, HEX);
    vec![("Drum", rod(up(0.0, 0.0, 0.0), d, width, HEX)), ("Lower rim", ring(0.0)), ("Upper rim", ring(width - rim))]
}

/// Holds the front side of the belt on a bar whose upper side is at `z`; the belt goes from `strand` to `strand + back`
fn clamp(shop: &mut Shop, bar: Item, x: f64, z: f64, strand: f64, back: f64) -> Done {
    let front = strand + back;
    let block = shop.slab("Belt clamp", ALU, vec![("Block", block(up(front, -20.0, 0.0), [x - front, 40.0, 12.7], Mode::Add))], 12.7, shift(0.0, 0.0, z));
    let jaw = shop.front_plate("Belt clamp plate", &[round_box(-20.0, z, 40.0, 12.7, 2.0)], T, strand - T);
    for y in [-12.7, 12.7] {
        shop.bolt(&[bar, block], [x - 12.7, y, z], Z)?;
        let p = [strand, 1.063 * y, z + 6.35];
        shop.drill(jaw, p, X, HOLE)?;
        shop.drill(block, p, X, THREAD)?;
        shop.solid("Clamp spacer", ALU, vec![("Ring", rod(up(0.0, 0.0, 0.0), 9.525, back, Bore::Round { diameter: HOLE }))], lay(p, X, Y));
        shop.head([strand - T, p[1], p[2]], [-1.0, 0.0, 0.0], [T + back + 4.0, T + back + 14.0])?;
    }
    Ok(())
}

fn alone(k: &mut Kit, v: &Values, kind: Lift) -> Done {
    let mut shop = Shop::new(k.library);
    let deck = Deck::alone(&mut shop, v.mm("width") / 2.0 + 12.7, [-200.0, 160.0])?;
    let e = Elevator { kind, height: v.mm("height"), travel: v.mm("travel"), motor: v.text("motor"), motors: v.count("motors"), stages: v.count("stages"), load: v.mm("load") };
    elevator(&mut shop, &deck, 0.0, &e)?;
    shop.finish(k)
}

fn one(k: &mut Kit, v: &Values) -> Done {
    alone(k, v, Lift::One)
}

fn cascade(k: &mut Kit, v: &Values) -> Done {
    alone(k, v, Lift::Cascade)
}

fn continuous(k: &mut Kit, v: &Values) -> Done {
    alone(k, v, Lift::Continuous)
}

/// Two telescopic tubes beside the base, `height` above the floor, and one winch behind or in front of them
pub fn climber(shop: &mut Shop, deck: &Deck, x: f64, height: f64, motor: &str, stages: u32, load: f64) -> Done {
    let base = shop.group;
    let (rail_side, big, small) = (deck.inner(), 2.0 * IN, 1.5 * IN);
    let (from, tube_top, low) = (deck.low, height - 75.0, deck.top + 25.0);
    let y = rail_side + IN;
    let travel = (tube_top - 2.0 * IN - 42.0 - low).floor();
    need(travel > 40.0, "Height with the hooks down: it is too small for this climber")?;
    let winch = [x + if x < 0.0 { 1.0 } else { -1.0 } * 80.0, deck.clear + 34.0];
    let near = rail_side - IN - T;
    let mut plates = [0; 2];
    let mut hooks = [0; 2];
    for (i, s, name) in SIDES {
        shop.group = base;
        let outer = shop.beam(&format!("{name} climber tube"), [big, big], IN / 8.0, [x, s * y, from], Z, X, tube_top - from);
        shop.called(outer, "Climber tube 2x2");
        shop.plain(outer);
        for (dx, dz) in [(-12.7, 12.7), (12.7, 12.7), (-12.7, 38.1), (12.7, 38.1)] {
            let p = [x + dx, s * rail_side, from + dz];
            shop.drill(outer, p, Y, THREAD)?;
            shop.screw(&[deck.rails[i]], p, scale(Y, -s), 12.0)?;
        }
        // Winch plate on the inner side of the base tube
        let px = [winch[0] - 25.4, winch[0] + 25.4];
        let circles = [([px[0], from + 12.7], 9.0), ([px[1], from + 12.7], 9.0), (winch, 38.0)];
        plates[i] = shop.side_plate(&format!("{name} winch plate"), &band(&circles), T, side_of(s, near, T));
        shop.called(plates[i], if i == 0 { "Winch plate with gearbox" } else { "Winch plate" });
        for px in px {
            for dz in [12.7, 38.1] {
                shop.bolt(&[deck.rails[i], plates[i]], [px, s * (rail_side - 12.7), from + dz], scale(Y, s))?;
            }
        }
        // Plastic rings: the upper one is fixed, the lower one moves with the hook
        let square = |v: f64| lines(&[[-v / 2.0, -v / 2.0], [v / 2.0, -v / 2.0], [v / 2.0, v / 2.0], [-v / 2.0, v / 2.0]]);
        let ring = |a: f64, b: f64| vec![("Ring", extrude(up(0.0, 0.0, 0.0), sketch(&[square(a), square(b)]), IN, Mode::Add))];
        let gap = big - IN / 4.0;
        shop.solid("Upper slide ring", "acetal", ring(gap, small + 0.3), shift(x, s * y, tube_top - IN));
        hooks[i] = shop.body(base);
        let z = tube_top + IN;
        let tube = shop.beam(&format!("{name} hook tube"), [small, small], IN / 8.0, [x, s * y, low], Z, X, z - low);
        shop.called(tube, "Hook tube 1.5x1.5");
        shop.plain(tube);
        shop.solid("Lower slide ring", "acetal", ring(gap - 0.3, small), shift(x, s * y, low));
        let shape = [[-19.0, z - 22.0], [19.0, z - 22.0], [19.0, z + 4.0], [62.0, z + 4.0], [62.0, z + 40.0], [50.0, z + 40.0], [50.0, z + 16.0], [-7.0, z + 16.0], [-19.0, z + 4.0]];
        let shape = lines(&shape.map(|[dx, z]| [x + dx, z]));
        let pair = [y + small / 2.0, y - small / 2.0 - THIN].map(|near| {
            let p = shop.side_plate("Hook plate", std::slice::from_ref(&shape), THIN, side_of(s, near, THIN));
            shop.material(p, "steel");
            p
        });
        for dx in [-9.0, 9.0] {
            shop.bolt(&[pair[0], tube, pair[1]], [x + dx, s * y, z - 11.0], scale(Y, s))?;
        }
    }
    shop.group = base;
    let ratio = shop.planetary("Climber", motor, stages, &[plates[0]], lay([winch[0], near + T, winch[1]], Y, X))?;
    shop.bearing(&[plates[1]], winch, -near - BEARING_WIDTH)?;
    shop.body(base);
    shop.shaft("Winch shaft", winch, [-near - BEARING_WIDTH, near + T + 10.5])?;
    let d = 30.0;
    for (_, s, _) in SIDES {
        shop.solid("Winch spool", ALU, drum(d, 32.0, 3.0, 8.0), on_y(winch, side_of(s, near - HEAD - 36.0, 32.0)));
    }
    shop.group = base;
    let a = shop.joint("Climber", JointKind::Slider, base, hooks[0], [x, y, low], Z, Some([0.0, travel]));
    let b = shop.joint("Right climber", JointKind::Slider, base, hooks[1], [x, -y, low], Z, None);
    shop.follow(b, a, 1.0);
    shop.power("Climber", motor, 1, ratio, 40.0, Some(a), MechanismKind::Elevator { spool_diameter_mm: d, load_kg: load, travel_mm: travel, stages: 1 });
    shop.note("The ropes of the climber are not drawn. They go from the spools over the lower end of the hook tubes.");
    shop.tell("Travel", travel, "mm");
    shop.tell("Ratio", ratio, ": 1");
    Ok(())
}

fn climb(k: &mut Kit, v: &Values) -> Done {
    let mut shop = Shop::new(k.library);
    let deck = Deck::alone(&mut shop, v.mm("width") / 2.0 + 12.7, [-120.0, 170.0])?;
    climber(&mut shop, &deck, -40.0, v.mm("height"), v.text("motor"), v.count("stages"), v.mm("load"))?;
    shop.finish(k)
}
