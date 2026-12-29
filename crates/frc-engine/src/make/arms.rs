//! Arms on two posts, turned by a chain from a planetary gearbox.

use super::lift::{Tool, drum};
use super::mech::*;
use super::shop::*;
use super::*;
use frc_model::math::{Vec3, scale};
use frc_model::sketch::Segment;

const GROUP: &str = "Arms";
/// Plates that turn an arm, 1/4 in
const HUB: f64 = 6.35;
/// Turns +X to +Z
pub const LIFT: Vec3 = [0.0, -1.0, 0.0];
/// From the inner side of a post to the outer side of an arm: motor plate, chain, screw heads and hub plate
pub const BESIDE: f64 = T + LAYER + 4.2 + 1.2 + HEAD + HUB;

pub(super) fn defs() -> Vec<Def> {
    let fields = |length: [f64; 2], long: f64, pivot: [f64; 2], wide: [f64; 2], range: [f64; 2]| vec![
        mm("length", "Length of the arm", length, long, "From the pivot to the plate for the tool."),
        mm("pivot", "Height of the pivot", pivot, 450.0, "Above the floor."),
        mm("width", "Width inside of the base", wide, wide[0].max(260.0), "Between the two base tubes."),
        deg("low", "Lowest angle", [-90.0, 0.0], range[0], "0 is to the front. The program stops the arm earlier if it would hit the base or the floor."),
        deg("high", "Highest angle", [0.0, 180.0], range[1], "90 is straight up."),
        motor_field("Motor", "wcp-kraken-x60"),
        count("motors", "Number of motors", [1, 2], 1, "One on each side."),
        count("stages", "Stages of the gearbox", [1, 3], 2, "Each stage is 5:1. The chain adds 3.75:1."),
        number("load", "Load at the end", "kg", [0.1, 15.0], 2.0, "The tool with a game piece."),
    ];
    let t = |id, name, about, fields, build| Def { id, class: "template", group: GROUP, name, about, fields, single: false, presets: vec![], build };
    let mut double = fields([394.0, 800.0], 450.0, [254.0, 1016.0], [240.0, 460.0], [-90.0, 180.0]);
    double.insert(1, mm("second", "Length of the second arm", [267.0, 698.0], 350.0, "From the elbow to the plate for the tool."));
    vec![
        t("arm_single", "Arm", "One arm of two tubes on a shaft.", fields([317.0, 952.0], 600.0, [254.0, 1016.0], [180.0, 460.0], [-60.0, 100.0]), single),
        t("arm_double", "Arm with an elbow", "The motor of the second arm is near the shoulder, so the end stays light.", double, double_alone),
        t("arm_four_bar", "Four bar arm", "Two pairs of links keep the tool level.", fields([317.0, 800.0], 550.0, [254.0, 1016.0], [200.0, 460.0], [-60.0, 60.0]), four_alone),
        t("arm_telescope", "Telescopic arm", "The inner tube slides out with a winch on the arm.", fields([419.0, 952.0], 600.0, [254.0, 1016.0], [180.0, 460.0], [-60.0, 100.0]), telescope_alone),
    ]
}

pub struct Arm<'a> {
    pub length: f64,
    pub pivot: f64,
    pub range: [f64; 2],
    pub motor: &'a str,
    pub motors: u32,
    pub stages: u32,
    pub load: f64,
    /// Space of the tool in front of its plate: depth, above and below the middle
    pub tool: [f64; 3],
    /// Angle at the start, if it is possible
    pub start: f64,
    /// Space of other mechanisms, in X and Z
    pub avoid: Vec<Vec<P>>,
}

impl Arm<'_> {
    /// Space of the plate and the tool on an arm of the length `l`
    fn ahead(&self, l: f64) -> Vec<P> {
        rect([l - 32.0, l + 6.0 + self.tool[0]], [-39.0f64.max(self.tool[2]), 39.0f64.max(self.tool[1])])
    }
}

/// Two posts with a powered shaft between them
pub struct Tower<'a> {
    pub name: &'a str,
    pub at: P,
    /// Of the posts
    pub top: f64,
    pub motor: &'a str,
    pub motors: u32,
    pub stages: u32,
    pub teeth: [u32; 2],
    /// Half of the length of the shaft, at least to the outer sides of the posts
    pub half: f64,
}

pub struct Axle {
    pub posts: [Item; 2],
    /// Turns with the shaft
    pub group: Group,
    pub ratio: f64,
    /// Space of the motors, in X and Z, beside the outer side of the arm
    pub motor: Vec<P>,
    pub post: Vec<P>,
}

pub fn hexagon([x, z]: P, across: f64) -> Vec<Segment> {
    let r = across / 2.0 / 30f64.to_radians().cos();
    lines(&std::array::from_fn::<P, 6, _>(|i| { let [a, b] = polar(r, i as f64 * std::f64::consts::FRAC_PI_3); [x + a, z + b] }))
}

pub fn tower(shop: &mut Shop, deck: &Deck, t: &Tower) -> Done<Axle> {
    let base = shop.group;
    let (inner, outer, [x, z]) = (deck.inner(), deck.outer(), t.at);
    let posts = deck.posts(shop, &format!("{} post", t.name), x, t.top)?;
    deck.tie(shop, posts, x, deck.top + 13.7)?;
    // The gearbox is behind the posts and above the space for the wheels
    let wanted = (z - 80.0).max(deck.clear + 34.0);
    let dz = wanted - z;
    let mut dx = 0.0;
    for i in 0..12 {
        let far_c = chain_far(t.teeth, dz.hypot(66.0 + 3.0 * i as f64))?;
        dx = (far_c * far_c - dz * dz).max(0.0).sqrt();
        if dx >= 62.0 {
            break;
        }
    }
    let motor_at = [x - dx, wanted];
    let group = shop.body(base);
    shop.group = base;
    let mut ratio = 0.0;
    for (i, s, side) in SIDES {
        shop.bearing(&[posts[i]], t.at, s, inner, -1.0)?;
        shop.bearing(&[posts[i]], t.at, s, outer, 1.0)?;
        if i >= t.motors as usize {
            continue;
        }
        let first = (motor_at[1] + 12.7).min(z - 28.0);
        let mut circles = vec![(motor_at, 38.0)];
        for bz in [first, first - IN] {
            circles.extend([([x - 12.7, bz], 9.0), ([x + 12.7, bz], 9.0)]);
        }
        let plate = shop.side_plate(&format!("{side} {} motor plate", t.name), &band(&circles), T, side_of(s, inner - T, T));
        shop.called(plate, &format!("{}{} motor plate", t.name[..1].to_uppercase(), &t.name[1..]));
        shop.drill(plate, [x, 0.0, z], Y, FLANGE[0] + 1.0)?;
        for bz in [first, first - IN] {
            for bx in [x - 12.7, x + 12.7] {
                shop.bolt(&[posts[i], plate], [bx, s * inner, bz], scale(Y, -s))?;
            }
        }
        let name = format!("{side} {}", t.name);
        ratio = shop.unit(&Unit { name: &name, motor: t.motor, stages: t.stages, plates: &[plate], side: s, y: [inner - T, inner], at: motor_at, shaft: t.at, teeth: t.teeth, turning: group })?;
    }
    let half = t.half.max(outer + FLANGE[1]);
    shop.within(group, |s| s.shaft(&format!("{}{} shaft", t.name[..1].to_uppercase(), &t.name[1..]), t.at, [-half, half]))?;
    let motor = rect([motor_at[0] - 40.0, motor_at[0] + 34.0], [motor_at[1] - 40.0, motor_at[1] + 40.0]);
    Ok(Axle { posts, group, ratio, motor, post: rect([x - 27.0, x + 27.0], [0.0, t.top + 1.0]) })
}

/// Everything that a tool can hit in the middle: base, tie between the posts, floor, other mechanisms
fn below(deck: &Deck, x: f64, a: &Arm) -> Vec<Vec<P>> {
    let own = vec![rect([-3000.0, 3000.0], [-3000.0, 3.0]), rect(deck.frame, [0.0, deck.middle + 2.0]), rect([x - 27.0, x + 27.0], [0.0, deck.top + 28.0])];
    [own, a.avoid.clone()].concat()
}

/// Plate on the side of an arm with a hexagon hole on the shaft
fn hub(shop: &mut Shop, at: P, s: f64, near: f64, reach: f64) -> Item {
    let [x, z] = at;
    let circles = [(at, 21.0), ([x + reach, z - 12.7], 9.0), ([x + reach, z + 12.7], 9.0)];
    shop.side_plate("Hub plate", &[around(&circles), hexagon(at, 12.7)], HUB, side_of(s, near, HUB))
}

/// Two arm tubes along +X from the shaft, their outer sides at ±`y`; gives the tubes
fn pair(shop: &mut Shop, name: &str, at: P, y: f64, end: f64) -> Done<[Item; 2]> {
    let mut tubes = [0; 2];
    for (i, s, side) in SIDES {
        tubes[i] = shop.beam(&format!("{side} {name}"), [2.0 * IN, IN], IN / 16.0, [at[0] - 27.0, s * (y - 12.7), at[1]], X, Z, end + 27.0);
        shop.called(tubes[i], &format!("{}{} 2x1", name[..1].to_uppercase(), &name[1..]));
        shop.drill(tubes[i], [at[0], 0.0, at[1]], Y, HEX_FREE)?;
        let plate = hub(shop, at, s, y, 70.0);
        for x in [45.0, 70.0] {
            for z in [-12.7, 12.7] {
                shop.bolt(&[tubes[i], plate], [at[0] + x, s * y, at[1] + z], scale(Y, s))?;
            }
        }
    }
    Ok(tubes)
}

fn mechanism(shop: &mut Shop, name: &str, a: &Arm, ratio: f64, joint: usize, [low, high]: [f64; 2], long: f64) {
    let kind = MechanismKind::Arm { cg_distance_mm: 0.75 * long, load_kg: a.load + 1.5, from_deg: low, to_deg: high };
    shop.power(name, a.motor, a.motors, ratio, 40.0, Some(joint), kind);
}

fn check_range([low, high]: [f64; 2]) -> Done {
    need(high - low >= 20.0, "Height of the pivot: the arm has no space to move")
}

pub fn arm(shop: &mut Shop, deck: &Deck, x: f64, a: &Arm) -> Done<Tool> {
    let base = shop.group;
    let at = [x, a.pivot];
    let axle = tower(shop, deck, &Tower { name: "arm", at, top: a.pivot + 32.0, motor: a.motor, motors: a.motors, stages: a.stages, teeth: [16, 60], half: 0.0 })?;
    let y = deck.inner() - BESIDE;
    need(y > 48.0, "Width inside of the base: it is too small for this arm")?;
    shop.group = axle.group;
    let end = a.length - IN - T;
    let tubes = pair(shop, "arm tube", at, y, end)?;
    let cross = shop.beam("Arm end tube", [2.0 * IN, IN], IN / 8.0, [x + end + 12.7, -y, a.pivot], Y, Z, 2.0 * y);
    shop.called(cross, "Arm end tube 2x1");
    let tool = shop.front_plate("Tool plate", &[round_box(-y, a.pivot - 38.0, 2.0 * y, 76.0, 6.0)], T, x + end + IN);
    for t in tubes {
        shop.butt(t, 1, &[cross, tool])?;
    }
    let shapes = [rect([-27.0, a.length - 30.0], [-26.0, 26.0]), a.ahead(a.length)];
    let solid = below(deck, x, a);
    let range = range_of(a.range, |d| shapes.iter().all(|s| { let s = placed(s, at, d); solid.iter().all(|o| !hits(&s, o)) }));
    check_range(range)?;
    let joint = shop.joint("Arm", JointKind::Revolute, base, axle.group, [x, 0.0, a.pivot], LIFT, Some(range));
    shop.moves[joint].value = a.start.clamp(range[0], range[1]);
    mechanism(shop, "Arm", a, axle.ratio, joint, range, a.length);
    shop.tell("Lowest angle", range[0], "°");
    shop.tell("Highest angle", range[1], "°");
    shop.tell("Ratio", axle.ratio, ": 1");
    shop.group = base;
    Ok(Tool { items: vec![cross, tool], spot: 25.0, group: axle.group, at: [x + a.length, 0.0, a.pivot] })
}

/// `second` is the length of the second arm
pub fn double_arm(shop: &mut Shop, deck: &Deck, x: f64, a: &Arm, second: f64) -> Done<Tool> {
    let base = shop.group;
    let at = [x, a.pivot];
    let axle = tower(shop, deck, &Tower { name: "shoulder", at, top: a.pivot + 32.0, motor: a.motor, motors: a.motors, stages: a.stages, teeth: [16, 60], half: 0.0 })?;
    let y = deck.inner() - BESIDE;
    let face = y - IN;
    // Second arm of one tube in the middle: hub plates, screw heads, then the chain
    let room = 12.7 + HUB + HEAD;
    need(face - T - LAYER - 4.2 >= room + 0.5, "Width inside of the base: it is too small for an arm with an elbow")?;
    shop.group = axle.group;
    let first = axle.group;
    let tubes = pair(shop, "first arm tube", at, y, a.length + 27.0)?;
    let elbow = [x + a.length, a.pivot];
    let turning = shop.body(base);
    shop.group = first;
    for (i, s, _) in SIDES {
        shop.bearing(&[tubes[i]], elbow, s, face, -1.0)?;
        shop.bearing(&[tubes[i]], elbow, s, y, 1.0)?;
    }
    // Motor of the elbow above the left tube
    let (teeth, up_z) = ([16, 48], 64.0f64);
    let far_c = chain_far(teeth, up_z.hypot(a.length - 160.0))?;
    let motor_at = [elbow[0] - (far_c * far_c - up_z * up_z).sqrt(), a.pivot + up_z];
    let bolts = [[motor_at[0] - 30.0, a.pivot], [motor_at[0] + 30.0, a.pivot]];
    let mut circles = vec![(motor_at, 38.0)];
    circles.extend(bolts.iter().flat_map(|[bx, bz]| [([*bx, bz - 12.7], 9.0), ([*bx, bz + 12.7], 9.0)]));
    let plate = shop.side_plate("Elbow motor plate", &band(&circles), T, face - T);
    for [bx, bz] in bolts {
        for dz in [-12.7, 12.7] {
            shop.bolt(&[tubes[0], plate], [bx, face, bz + dz], scale(Y, -1.0))?;
        }
    }
    let ratio = shop.unit(&Unit { name: "Elbow", motor: a.motor, stages: a.stages, plates: &[plate], side: 1.0, y: [face - T, face], at: motor_at, shaft: elbow, teeth, turning })?;
    let bar_x = 100.0;
    let cross = shop.beam("First arm cross tube", [2.0 * IN, IN], IN / 16.0, [x + bar_x, -face, a.pivot], Y, Z, 2.0 * face);
    shop.butt(cross, 0, &[tubes[1]])?;
    shop.butt(cross, 1, &[tubes[0]])?;

    shop.group = turning;
    shop.shaft("Elbow shaft", elbow, [-y - FLANGE[1], y + FLANGE[1]])?;
    let end = second - T;
    let tube = shop.beam("Second arm tube", [2.0 * IN, IN], IN / 8.0, [elbow[0] - 27.0, 0.0, elbow[1]], X, Z, end + 27.0);
    shop.drill(tube, [elbow[0], 0.0, elbow[1]], Y, HEX_FREE)?;
    let plates = SIDES.map(|(_, s, _)| hub(shop, elbow, s, 12.7, 60.0));
    for dx in [40.0, 60.0] {
        for dz in [-12.7, 12.7] {
            shop.bolt(&[plates[1], tube, plates[0]], [elbow[0] + dx, 0.0, elbow[1] + dz], Y)?;
        }
    }
    let half = [36.0, 38.0];
    let tool = shop.front_plate("Tool plate", &[round_box(-half[0], a.pivot - half[1], 2.0 * half[0], 2.0 * half[1], 6.0)], T, elbow[0] + end);
    shop.butt(tube, 1, &[tool])?;

    // Every position of the elbow must be possible at every position of the shoulder
    let own = [rect([bar_x - 14.0, bar_x + 14.0], [-26.0, 26.0]), rect([-9.0, 9.0], [-9.0, 9.0])];
    let outer = [rect([-27.0, second], [-26.0, 26.0]), a.ahead(second)];
    // A tool is wide, so it does not pass beside the motor plate of the elbow
    let plate = rect([motor_at[0] - x - 40.0, motor_at[0] - x + 40.0], [-26.0, up_z + 38.0]);
    let bend = range_of([0.0, 150.0], |e| {
        let at = |s: &[P]| placed(s, [a.length, 0.0], e);
        outer.iter().all(|s| own.iter().all(|o| !hits(&at(s), o))) && (a.tool[0] == 0.0 || !hits(&at(&outer[1]), &plate))
    });
    let mut solid = below(deck, x, a);
    let tall = [vec![axle.post.clone(), axle.motor.clone()], solid.clone()].concat();
    // Tubes of the tower beside the second arm are not in its way, but its tie is
    solid.push(rect([x - 9.0, x + 9.0], [a.pivot - 9.0, a.pivot + 9.0]));
    let gearbox = rect([motor_at[0] - x - 40.0, motor_at[0] - x + 40.0], [up_z - 32.0, up_z + 32.0]);
    let link = rect([-27.0, a.length + 28.0], [-26.0, 26.0]);
    let free = |d: f64| {
        let clear = |s: &[P], o: &[Vec<P>]| { let s = placed(s, at, d); o.iter().all(|o| !hits(&s, o)) };
        clear(&gearbox, &tall) && clear(&link, &solid[..solid.len() - 1]) && (0..=(bend[1] / 5.0) as u32).all(|i| {
            let e = i as f64 * 5.0;
            outer.iter().all(|s| clear(&placed(s, [a.length, 0.0], e), &solid))
        })
    };
    let range = range_of(a.range, free);
    check_range(range)?;
    let shoulder = shop.joint("Shoulder", JointKind::Revolute, base, first, [x, 0.0, a.pivot], LIFT, Some(range));
    let e = shop.joint("Elbow", JointKind::Revolute, first, turning, [elbow[0], 0.0, elbow[1]], LIFT, Some(bend));
    shop.moves[shoulder].value = a.start.clamp(range[0], range[1]);
    mechanism(shop, "Shoulder", a, axle.ratio, shoulder, range, a.length + 0.5 * second);
    let kind = MechanismKind::Arm { cg_distance_mm: 0.75 * second, load_kg: a.load + 0.5, from_deg: bend[0], to_deg: bend[1] };
    shop.power("Elbow", a.motor, 1, ratio, 40.0, Some(e), kind);
    shop.tell("Lowest angle", range[0], "°");
    shop.tell("Highest angle", range[1], "°");
    shop.tell("Largest angle of the elbow", bend[1], "°");
    shop.tell("Ratio of the shoulder", axle.ratio, ": 1");
    shop.tell("Ratio of the elbow", ratio, ": 1");
    shop.group = base;
    Ok(Tool { items: vec![tool], spot: 25.0, group: turning, at: [elbow[0] + second, 0.0, a.pivot] })
}

pub fn four_bar(shop: &mut Shop, deck: &Deck, x: f64, a: &Arm) -> Done<Tool> {
    const HIGH: f64 = 76.0;
    let base = shop.group;
    let at = [x, a.pivot];
    let axle = tower(shop, deck, &Tower { name: "lower link", at, top: a.pivot + HIGH + 32.0, motor: a.motor, motors: a.motors, stages: a.stages, teeth: [16, 60], half: 0.0 })?;
    let y = deck.inner() - BESIDE;
    // Lower link, nuts, upper link, carrier with its bearings
    let upper_y = y - IN - 7.0;
    let carrier_y = upper_y - HUB - 2.0;
    let half = carrier_y - T;
    need(half > 36.0, "Width inside of the base: it is too small for this arm")?;
    // The tool is in front of the end of the links
    let long = a.length - 60.0;
    let (end, high, far_high) = ([x + long, a.pivot], [x, a.pivot + HIGH], [x + long, a.pivot + HIGH]);
    for (i, s, _) in SIDES {
        shop.bearing(&[axle.posts[i]], high, s, deck.inner(), -1.0)?;
        shop.bearing(&[axle.posts[i]], high, s, deck.outer(), 1.0)?;
    }
    let lower = axle.group;
    shop.group = lower;
    let tubes = pair(shop, "lower link", at, y, long + 27.0)?;
    for (i, s, _) in SIDES {
        shop.drill(tubes[i], [end[0], 0.0, end[1]], Y, HEX_FREE)?;
        let circles = [(end, 21.0), ([end[0] - 70.0, end[1] - 12.7], 9.0), ([end[0] - 70.0, end[1] + 12.7], 9.0)];
        let plate = shop.side_plate("Hub plate, end", &[around(&circles), hexagon(end, 12.7)], HUB, side_of(s, y, HUB));
        for dx in [45.0, 70.0] {
            for dz in [-12.7, 12.7] {
                shop.bolt(&[tubes[i], plate], [end[0] - dx, s * y, end[1] + dz], scale(Y, s))?;
            }
        }
    }
    shop.shaft("Lower end shaft", end, [-y - HUB, y + HUB])?;
    let upper = shop.body(base);
    shop.shaft("Upper shaft", high, [-deck.outer() - FLANGE[1], deck.outer() + FLANGE[1]])?;
    shop.shaft("Upper end shaft", far_high, [-upper_y, upper_y])?;
    for (_, s, _) in SIDES {
        shop.side_plate("Upper link", &[slot(high, far_high, 34.0), hexagon(high, 12.7), hexagon(far_high, 12.7)], HUB, side_of(s, upper_y - HUB, HUB));
    }
    let carrier = shop.body(base);
    let front = x + a.length - T;
    let tool = shop.front_plate("Tool plate", &[round_box(-half - T - 16.0, a.pivot - 25.0, 2.0 * (half + T + 16.0), HIGH + 50.0, 6.0)], T, front);
    for (_, s, _) in SIDES {
        let ends = [a.pivot - 16.0, a.pivot + HIGH + 16.0];
        let plate = shop.side_plate("Carrier plate", &band(&[(end, 21.0), (far_high, 21.0), ([front - 9.0, ends[0]], 9.0), ([front - 9.0, ends[1]], 9.0)]), T, side_of(s, half, T));
        for p in [end, far_high] {
            shop.bearing(&[plate], p, s, half, -1.0)?;
        }
        // A bar with threads in both directions joins the side plate and the tool plate
        let from = a.pivot - 24.0;
        let bar = shop.solid("Corner bar", ALU, vec![("Bar", centred(0.0, 0.0, 0.0, [16.0, 16.0, HIGH + 48.0], Mode::Add))], shift(front - 8.0, s * (half + T + 8.0), from));
        for z in ends {
            let (across, ahead) = ([front - 8.0, s * (half + T), z], [front, s * (half + T + 8.0), (z - a.pivot).clamp(-4.0, HIGH + 4.0) + a.pivot]);
            shop.drill(bar, across, Y, THREAD)?;
            shop.screw(&[plate], across, scale(Y, -s), 14.0)?;
            shop.drill(bar, ahead, X, THREAD)?;
            shop.screw(&[tool], ahead, X, 14.0)?;
        }
    }
    let sweep = [rect([-27.0, long + 28.0], [-26.0, 26.0])];
    let ahead = rect([long - 22.0, a.length + 6.0 + a.tool[0]], [(-26.0f64).min(HIGH / 2.0 - a.tool[2]), (HIGH + 26.0).max(HIGH / 2.0 + a.tool[1])]);
    let solid = below(deck, x, a);
    let free = |d: f64| {
        let (sin, cos) = d.to_radians().sin_cos();
        let moved = placed(&ahead, [x + long * (cos - 1.0), a.pivot + long * sin], 0.0);
        sweep.iter().map(|s| placed(s, at, d)).chain([moved]).all(|s| solid.iter().all(|o| !hits(&s, o)))
    };
    let range = range_of([a.range[0].max(-60.0), a.range[1].min(60.0)], free);
    check_range(range)?;
    let joint = shop.joint("Arm", JointKind::Revolute, base, lower, [x, 0.0, a.pivot], LIFT, Some(range));
    let second = shop.joint("Upper link", JointKind::Revolute, base, upper, [x, 0.0, high[1]], LIFT, None);
    shop.follow(second, joint, 1.0);
    let level = shop.joint("Level", JointKind::Revolute, lower, carrier, [end[0], 0.0, end[1]], LIFT, None);
    shop.follow(level, joint, -1.0);
    shop.moves[joint].value = a.start.clamp(range[0], range[1]);
    mechanism(shop, "Arm", a, axle.ratio, joint, range, a.length);
    shop.tell("Lowest angle", range[0], "°");
    shop.tell("Highest angle", range[1], "°");
    shop.tell("Ratio", axle.ratio, ": 1");
    shop.group = base;
    Ok(Tool { items: vec![tool], spot: 25.0, group: carrier, at: [x + a.length, 0.0, a.pivot + HIGH / 2.0] })
}

pub fn telescope(shop: &mut Shop, deck: &Deck, x: f64, a: &Arm) -> Done<Tool> {
    let base = shop.group;
    let at = [x, a.pivot];
    let axle = tower(shop, deck, &Tower { name: "arm", at, top: a.pivot + 32.0, motor: a.motor, motors: a.motors, stages: a.stages, teeth: [16, 60], half: 0.0 })?;
    let (big, small) = (2.0 * IN, 1.5 * IN);
    let chain_side = deck.inner() - T - LAYER - 4.2;
    need(chain_side > IN + HUB + HEAD + 1.0, "Width inside of the base: it is too small for this arm")?;
    shop.group = axle.group;
    let end = a.length - 60.0;
    let outer = shop.beam("Outer arm tube", [big, big], IN / 8.0, [x - 27.0, 0.0, a.pivot], X, Z, end + 27.0);
    shop.called(outer, "Outer arm tube 2x2");
    shop.plain(outer);
    shop.drill(outer, [x, 0.0, a.pivot], Y, HEX_FREE)?;
    let plates = SIDES.map(|(_, s, _)| {
        let p = hub(shop, at, s, IN, 58.0);
        shop.collar(at, side_of(s, IN + HUB, chain_side - IN - HUB - 1.0), chain_side - IN - HUB - 1.0);
        p
    });
    for dx in [36.0, 58.0] {
        for dz in [-12.7, 12.7] {
            shop.bolt(&[plates[1], outer, plates[0]], [x + dx, 0.0, a.pivot + dz], Y)?;
        }
    }
    // Winch above the tube, behind it the screws of the hub plates
    let winch = [x + 132.0, a.pivot + 62.0];
    let mut sides = [0; 2];
    for (i, s, side) in SIDES {
        let bolts = [-22.0, 22.0].map(|d| [winch[0] + d, a.pivot + 12.7]);
        let circles = [(winch, 38.0), (bolts[0], 9.0), (bolts[1], 9.0)];
        sides[i] = shop.side_plate(&format!("{side} slide winch plate"), &band(&circles), T, side_of(s, IN, T));
        shop.called(sides[i], if i == 0 { "Slide winch plate with gearbox" } else { "Slide winch plate" });
        for [bx, bz] in bolts {
            let p = [bx, s * IN, bz];
            shop.drill(outer, p, Y, THREAD)?;
            shop.screw(&[sides[i]], p, scale(Y, s), 6.2)?;
        }
    }
    let ratio = shop.planetary("Slide", a.motor, 1, &[sides[0]], lay([winch[0], IN + T, winch[1]], Y, X))?;
    shop.bearing(&[sides[1]], winch, -1.0, IN + T, 1.0)?;
    let square = |v: f64| lines(&[[-v / 2.0, -v / 2.0], [v / 2.0, -v / 2.0], [v / 2.0, v / 2.0], [-v / 2.0, v / 2.0]]);
    let ring = |a: f64, b: f64| vec![("Ring", extrude(up(0.0, 0.0, 0.0), sketch(&[square(a), square(b)]), IN, Mode::Add))];
    let gap = big - IN / 4.0;
    shop.solid("Outer slide ring", "acetal", ring(gap, small + 0.3), lay([x + end - IN, 0.0, a.pivot], X, Z));
    shop.body(axle.group);
    shop.shaft("Slide winch shaft", winch, [-IN - BEARING_WIDTH, IN + T + 10.5])?;
    let d = 30.0;
    shop.solid("Slide winch spool", ALU, drum(d, 36.0, 3.0, 8.0), on_y(winch, -18.0));

    let slide = shop.body(axle.group);
    let from = 72.0;
    let inner = shop.beam("Inner arm tube", [small, small], IN / 8.0, [x + from, 0.0, a.pivot], X, Z, a.length - T - from);
    shop.called(inner, "Inner arm tube 1.5x1.5");
    shop.plain(inner);
    shop.solid("Inner slide ring", "acetal", ring(gap - 0.3, small), lay([x + from, 0.0, a.pivot], X, Z));
    let half = [38.0, 38.0];
    let tool = shop.front_plate("Tool plate", &[round_box(-half[0], a.pivot - half[1], 2.0 * half[0], 2.0 * half[1], 6.0)], T, x + a.length - T);
    shop.butt(inner, 1, &[tool])?;
    let travel = (end - 2.0 * IN - from - 42.0).floor();
    need(travel > 40.0, "Length of the arm: it is too short to slide")?;

    let over = a.length + travel;
    let shapes = [rect([-27.0, over], [-26.0, 26.0]), { let mut s = a.ahead(over); (s[0][0], s[3][0]) = (end, end); s }];
    let gearbox = rect([92.0, 172.0], [27.0, 102.0]);
    let solid = below(deck, x, a);
    let tall = [vec![axle.post.clone(), axle.motor.clone()], solid.clone()].concat();
    let free = |d: f64| shapes.iter().all(|s| { let s = placed(s, at, d); solid.iter().all(|o| !hits(&s, o)) }) && { let g = placed(&gearbox, at, d); tall.iter().all(|o| !hits(&g, o)) };
    let range = range_of(a.range, free);
    check_range(range)?;
    let joint = shop.joint("Arm", JointKind::Revolute, base, axle.group, [x, 0.0, a.pivot], LIFT, Some(range));
    let out = shop.joint("Slide", JointKind::Slider, axle.group, slide, [x + from, 0.0, a.pivot], X, Some([0.0, travel]));
    shop.moves[joint].value = a.start.clamp(range[0], range[1]);
    mechanism(shop, "Arm", a, axle.ratio, joint, range, a.length + travel);
    shop.power("Slide", a.motor, 1, ratio, 40.0, Some(out), MechanismKind::Elevator { spool_diameter_mm: d, load_kg: a.load + 0.5, travel_mm: travel, stages: 1 });
    shop.note("The rope of the slide is not drawn, because it changes its length.");
    shop.tell("Travel", travel, "mm");
    shop.tell("Lowest angle", range[0], "°");
    shop.tell("Highest angle", range[1], "°");
    shop.tell("Ratio", axle.ratio, ": 1");
    shop.group = base;
    Ok(Tool { items: vec![tool], spot: 27.0, group: slide, at: [x + a.length, 0.0, a.pivot] })
}

fn alone(k: &mut Kit, v: &Values, build: impl FnOnce(&mut Shop, &Deck, &Arm) -> Done<Tool>) -> Done {
    let mut shop = Shop::new(k.library);
    let deck = Deck::alone(&mut shop, v.mm("width") / 2.0 + 12.7, [-200.0, 120.0])?;
    let a = Arm {
        length: v.mm("length"), pivot: v.mm("pivot"), range: [v.mm("low"), v.mm("high")], motor: v.text("motor"), motors: v.count("motors"), stages: v.count("stages"),
        load: v.mm("load"), tool: [0.0; 3], start: 0.0, avoid: vec![],
    };
    build(&mut shop, &deck, &a)?;
    shop.finish(k)
}

fn single(k: &mut Kit, v: &Values) -> Done {
    alone(k, v, |s, d, a| arm(s, d, 0.0, a))
}

fn double_alone(k: &mut Kit, v: &Values) -> Done {
    alone(k, v, |s, d, a| double_arm(s, d, 0.0, a, v.mm("second")))
}

fn four_alone(k: &mut Kit, v: &Values) -> Done {
    alone(k, v, |s, d, a| four_bar(s, d, 0.0, a))
}

fn telescope_alone(k: &mut Kit, v: &Values) -> Done {
    alone(k, v, |s, d, a| telescope(s, d, 0.0, a))
}
