//! Bumpers, game pieces, simple field elements and cylinders.

use super::*;
use frc_model::sketch::Segment;
use std::f64::consts::PI;

/// Game pieces with the numbers of the official manuals: shape, sizes in inches (outside, inside or height, thickness), mass in kg
const PIECES: &[(&str, &str, Piece, Option<f64>, &str)] = &[
    ("fuel_2026", "2026 fuel", Piece::Ball(150.0), Some(0.215), "#f2d633"),
    ("coral_2025", "2025 coral", Piece::Pipe(114.3, 101.6, 301.625), Some(0.658), "#f4f4f2"),
    ("algae_2025", "2025 algae", Piece::Ball(412.75), None, "#3fb39d"),
    ("note_2024", "2024 note", Piece::Ring(355.6, 254.0, 50.8), Some(0.2353), "#f08b2c"),
    ("cube_2023", "2023 cube", Piece::Cube(241.3), Some(0.071), "#7a4fc0"),
    ("cargo_2022", "2022 cargo", Piece::Ball(241.3), Some(0.27), "#d4453a"),
    ("artifact_ftc", "FTC artifact, 5 in", Piece::Ball(127.0), Some(0.0748), "#8a56c8"),
    ("sample_ftc", "FTC sample", Piece::Brick(88.9, 38.1, 38.1), None, "#e9c435"),
];

/// How far rollers may be apart for the piece of a season, in mm
pub fn piece_size(year: u16) -> Option<f64> {
    PIECES.iter().find(|p| p.0.strip_suffix(&year.to_string()).is_some()).map(|p| match p.2 {
        Piece::Ball(d) | Piece::Cube(d) | Piece::Pipe(d, ..) => d,
        Piece::Ring(_, _, d) | Piece::Brick(_, _, d) => d,
    })
}

#[derive(Clone, Copy)]
enum Piece {
    Ball(f64),
    Cube(f64),
    Pipe(f64, f64, f64),
    /// Ring of a round section: outside, inside, thickness
    Ring(f64, f64, f64),
    Brick(f64, f64, f64),
}

pub(super) fn defs() -> Vec<Def> {
    let part = |id, group, name, about, fields, build| Def { id, class: "part", group, name, about, fields, single: true, presets: vec![], build };
    let set = |id, group, name, about, fields, build| Def { single: false, ..part(id, group, name, about, fields, build) };
    let game = "Game and field";
    let mut pieces: Vec<(&str, &str)> = PIECES.iter().map(|p| (p.0, p.1)).collect();
    pieces.extend([("ball", "Own ball"), ("box", "Own box"), ("ring", "Own ring")]);
    vec![
        set("bumper", game, "Bumpers with team number", "Four padded bumpers around the frame, with the number of the team.", vec![
            mm("l", "Length of the frame", [200.0, 1500.0], 660.4, "Along the driving direction, without bumpers."),
            mm("w", "Width of the frame", [200.0, 1500.0], 660.4, "Without bumpers."),
            mm("low", "Height above the floor", [0.0, 300.0], 63.5, "The bumper zone of 2026 is 2.5 in to 5.75 in above the floor (R405)."),
            mm("h", "Height of the bumper", [50.0, 300.0], 114.3, "At least 4.5 in in 2026 (R402)."),
            mm("wood", "Thickness of the backing", [5.0, 40.0], 19.05, "3/4 in plywood is 19.05 mm."),
            mm("pad", "Thickness of the padding", [20.0, 120.0], 57.15, "At least 2.25 in in 2026 (R402)."),
            words("team", "Team number", "0000", 6, "On all four sides."),
            mm("digit", "Height of the numbers", [30.0, 250.0], 96.0, "At least 3.75 in (95.3 mm) in 2026 (R412)."),
            choice("color", "Colour", &[("red", "Red"), ("blue", "Blue")], "red", "The colour of the alliance."),
        ], bumper),
        part("piece", game, "Game piece", "Ball, box or ring. The sizes of official pieces come from the game manuals.", vec![
            choice("piece", "Game piece", &pieces, "fuel_2026", "Choose an official piece or your own shape."),
            mm("d", "Outside diameter or length", [5.0, 2000.0], 150.0, "Of your own shape.").when("piece", &["ball", "box", "ring"]),
            mm("inside", "Inside diameter or width", [1.0, 1900.0], 100.0, "Of your own shape.").when("piece", &["box", "ring"]),
            mm("t", "Thickness or height", [1.0, 1900.0], 50.0, "Of your own shape.").when("piece", &["box", "ring"]),
        ], piece),
        part("field", game, "Field element", "Simple walls, pipes and ramps to test the reach of the robot.", vec![
            choice("shape", "Shape", &[("box", "Box or wall"), ("pipe_up", "Pipe, standing"), ("pipe_across", "Pipe, lying"), ("ramp", "Ramp")], "box", "What stands on the field."),
            mm("l", "Length", [1.0, 17000.0], 1000.0, "Along Y. For a standing pipe this is its height."),
            mm("w", "Depth", [1.0, 17000.0], 50.0, "Along X.").when("shape", &["box", "ramp"]),
            mm("h", "Height", [1.0, 5000.0], 500.0, "Above the floor. For a lying pipe this is its middle.").when("shape", &["box", "ramp", "pipe_across"]),
            mm("d", "Outside diameter", [2.0, 1000.0], 42.2, "1 1/4 in schedule 40 pipe is 42.2 mm.").when("shape", &["pipe_up", "pipe_across"]),
            mm("wall", "Wall of the pipe", [0.5, 100.0], 3.56, "1 1/4 in schedule 40 pipe has 3.56 mm.").when("shape", &["pipe_up", "pipe_across"]),
        ], field),
        set("cylinder", "Structure", "Pneumatic cylinder", "Body and rod with a joint that shows the stroke.", vec![
            mm("bore", "Bore", [4.0, 200.0], 19.05, "The diameter of the piston. It gives the force."),
            mm("rod", "Diameter of the rod", [2.0, 100.0], 6.35, "It must be thinner than the bore."),
            mm("stroke", "Stroke", [5.0, 1500.0], 101.6, "How far the rod goes out."),
            mm("wall", "Wall of the body", [0.5, 20.0], 1.0, "Around the bore."),
            mm("ends", "Length of both ends", [5.0, 200.0], 50.0, "The body is this much longer than the stroke."),
            number("pressure", "Pressure", "psi", [1.0, 150.0], 60.0, "FRC robots work with at most 60 psi (R808 of 2026)."),
        ], cylinder),
    ]
}

fn bumper(k: &mut Kit, v: &Values) -> Done {
    let (l, w, low, h, wood, pad, digit) = (v.mm("l"), v.mm("w"), v.mm("low"), v.mm("h"), v.mm("wood"), v.mm("pad"), v.mm("digit"));
    let team = v.text("team").trim().to_owned();
    need(digit * 1.02 < h, "Height of the numbers: they are higher than the bumper")?;
    let color = if v.text("color") == "blue" { "#2456a6" } else { "#b3262e" };
    let gap = 1.0;
    // The front and the back are as long as the padding of the corners, the sides fit between them
    let (x, y) = (l / 2.0 + gap, w / 2.0 + gap);
    let deep = wood + pad;
    let mut first = None;
    let number = !team.is_empty();
    let run = [("Front bumper", 0.0, x, y + deep), ("Left bumper", 90.0, y, x), ("Back bumper", 180.0, x, y + deep), ("Right bumper", 270.0, y, x)];
    for (name, turn, out, half) in run {
        let side = if turn == 0.0 || turn == 180.0 { "Bumper, front and back" } else { "Bumper, sides" };
        if number {
            need(frc_model::text::width(&team, digit) + 20.0 < 2.0 * half, "Height of the numbers: the text is longer than the bumper")?;
        }
        let at = shift(0.0, 0.0, low).then_local(&Transform::turn([0.0, 0.0, 1.0], f64::to_radians(turn))).then_local(&shift(out, 0.0, 0.0));
        let backing = k.part(&format!("{side}, backing"), "plywood", vec![("Backing", block(up(0.0, -half, 0.0), [wood, 2.0 * half, h], Mode::Add))]);
        let soft = k.part(&format!("{side}, padding"), "", vec![("Padding", block(up(wood, -half, 0.0), [pad, 2.0 * half, h], Mode::Add)), ("Edges", FeatureKind::Fillet { edges: EdgeSet::Parallel { direction: [0.0, 1.0, 0.0] }, radius: (pad * 0.3).min(h * 0.2) })]);
        k.color(soft, color);
        k.color(backing, "#cda671");
        let b = k.put(name, backing, at);
        let mut fixed = vec![k.put(&format!("{name}, padding"), soft, at)];
        if number {
            let sign = k.part("Team number", "", vec![("Number", FeatureKind::Text { frame: right(0.0, 0.0, 0.0), text: team.clone(), height: digit, depth: 0.5, mode: Mode::Add })]);
            k.color(sign, "#ffffff");
            fixed.push(k.put(&format!("{name}, number"), sign, at.then_local(&shift(deep, 0.0, h / 2.0))));
        }
        k.fix(b, &fixed);
        match first {
            None => first = Some(b),
            Some(f) => k.fix(f, &[b]),
        }
    }
    k.tell("Outside length", 2.0 * (x + deep), "mm");
    k.tell("Outside width", 2.0 * (y + deep), "mm");
    k.tell("From the frame to the outside", gap + deep, "mm");
    k.notes.push("The mass of the padding and of the fabric is not known. Weigh your bumpers.");
    Ok(())
}

/// Turned about the Y axis of its frame, so the frame stands the ring on Z
fn turned(outline: Vec<Segment>) -> FeatureKind {
    FeatureKind::Revolve { frame: front(0.0, 0.0, 0.0), sketch: sketch(&[outline]), angle: 360.0, mode: Mode::Add }
}

fn ball(d: f64) -> FeatureKind {
    let r = d / 2.0;
    turned(vec![Segment::Arc { from: [0.0, 0.0], mid: [r, r], to: [0.0, d] }, Segment::Line { from: [0.0, d], to: [0.0, 0.0] }])
}

fn piece(k: &mut Kit, v: &Values) -> Done {
    let known = PIECES.iter().find(|p| p.0 == v.text("piece"));
    let (d, inside, t) = (v.mm("d"), v.mm("inside"), v.mm("t"));
    let shape = known.map(|p| p.2).unwrap_or(match v.text("piece") { "ball" => Piece::Ball(d), "box" => Piece::Brick(d, inside, t), _ => Piece::Ring(d, inside, t) });
    let kind = match shape {
        Piece::Ball(d) => ball(d),
        Piece::Cube(s) => centred(0.0, 0.0, 0.0, [s, s, s], Mode::Add),
        Piece::Brick(a, b, c) => centred(0.0, 0.0, 0.0, [a, b, c], Mode::Add),
        Piece::Pipe(o, i, l) => rod(up(0.0, 0.0, 0.0), o, l, Bore::Round { diameter: i }),
        Piece::Ring(o, i, t) => {
            need(i + 2.0 < o, "Inside diameter or width: it must be smaller than the outside")?;
            if ((o - i) / 2.0 - t).abs() < 0.01 {
                turned(vec![Segment::Circle { center: [(o + i) / 4.0, t / 2.0], radius: t / 2.0 }])
            } else {
                rod(up(0.0, 0.0, 0.0), o, t, Bore::Round { diameter: i })
            }
        }
    };
    let name = known.map_or("Game piece", |p| p.1);
    let mut steps = vec![("Shape", kind)];
    if let Piece::Cube(s) = shape {
        steps.push(("Edges", FeatureKind::Fillet { edges: EdgeSet::All, radius: s * 0.12 }));
    }
    let part = k.part(name, "", steps);
    k.color(part, known.map_or("#e6b422", |p| p.4));
    k.put(name, part, Transform::default());
    if let Some(mass) = known.and_then(|p| p.3) {
        k.mass(part, mass);
        k.tell("Mass", mass, "kg");
    } else {
        k.notes.push("The mass of this piece is not known.");
    }
    Ok(())
}

fn field(k: &mut Kit, v: &Values) -> Done {
    let (l, w, h, d) = (v.mm("l"), v.mm("w"), v.mm("h"), v.mm("d"));
    let shape = v.text("shape");
    let pipe = shape.starts_with("pipe");
    let bore = Bore::Round { diameter: d - 2.0 * v.mm("wall") };
    need(!pipe || 2.0 * v.mm("wall") + 0.5 < d, "Wall of the pipe: it is too thick for this pipe")?;
    need(shape != "pipe_across" || h >= d / 2.0, "Height: the pipe would be below the floor")?;
    let kind = match shape {
        "pipe_up" => rod(up(0.0, 0.0, 0.0), d, l, bore),
        "pipe_across" => rod(side(0.0, -l / 2.0, h), d, l, bore),
        "ramp" => extrude(front(0.0, l / 2.0, 0.0), sketch(&[lines(&[[-w / 2.0, 0.0], [w / 2.0, 0.0], [w / 2.0, h]])]), l, Mode::Add),
        _ => centred(0.0, 0.0, 0.0, [w, l, h], Mode::Add),
    };
    let part = k.part("Field element", "", vec![("Shape", kind)]);
    k.color(part, "#8f98a3");
    k.put("Field element", part, Transform::default());
    if shape == "ramp" {
        k.tell("Slope", (h / w).atan().to_degrees(), "°");
    }
    k.notes.push("A field element is not a part of the robot. Hide or delete it before you look at the weight and the rules.");
    Ok(())
}

fn cylinder(k: &mut Kit, v: &Values) -> Done {
    let (bore, d, stroke, wall, ends) = (v.mm("bore"), v.mm("rod"), v.mm("stroke"), v.mm("wall"), v.mm("ends"));
    need(d + 1.0 < bore, "Diameter of the rod: it must be thinner than the bore")?;
    let (outside, l) = (bore + 2.0 * wall, stroke + ends);
    // The piston has its lowest place 20 % of the ends above the bottom
    let low = ends * 0.2;
    let head = ends * 0.3;
    let body = vec![
        ("Tube", rod(up(0.0, 0.0, 0.0), outside, l, Bore::None)), ("Space", bored(up(0.0, 0.0, low), bore, l - low - head)),
        ("Rod hole", bored(up(0.0, 0.0, l - head - 1.0), d + 0.2, head + 2.0)),
        ("Foot", rod(up(0.0, 0.0, -outside * 0.6), outside * 0.6, outside * 0.6, Bore::None)),
    ];
    let body = k.one("Cylinder body", "aluminium_6061", body, Transform::default());
    let piston = l - low - head - stroke;
    let rod_l = l - low + ends * 0.3;
    let rod_steps = vec![("Rod", rod(up(0.0, 0.0, 0.0), d, rod_l, Bore::None)), ("Piston", rod(up(0.0, 0.0, 0.0), bore - 0.2, piston, Bore::None))];
    let moving = k.one("Cylinder rod", "steel", rod_steps, shift(0.0, 0.0, low));
    k.joint("Stroke", JointKind::Slider, body, moving, [0.0; 3], [0.0, 0.0, 1.0], Some([0.0, stroke]));
    let pa = v.mm("pressure") * 6894.757;
    let area = |d: f64| PI * d * d / 4.0 * 1e-6;
    k.tell("Force, out", pa * area(bore), "N");
    k.tell("Force, in", pa * (area(bore) - area(d)), "N");
    k.tell("Air for one stroke out", area(bore) * stroke * 1e3, "l at pressure");
    Ok(())
}
