//! Holders, boxes and signs, mostly for a 3D printer.

use super::*;
use frc_model::sketch::Segment;
use frc_model::text;

pub(super) fn defs() -> Vec<Def> {
    let part = |id, group, name, about, fields, build| Def { id, class: "part", group, name, about, fields, single: true, presets: vec![], build };
    let (holders, signs) = ("Holders and boxes", "Text and signs");
    let screw = |key, name, help| mm(key, name, [0.0, 20.0], HOLE, help);
    vec![
        part("cable_clip", holders, "Cable clip", "Keeps cables in open channels. They click in from above.", vec![
            count("n", "Number of cables", [1, 20], 4, "Side by side."),
            mm("cable", "Diameter of a cable", [1.0, 40.0], 6.0, "Measure it with a caliper."),
            number("mouth", "Opening", "%", [40.0, 100.0], 75.0, "Of the cable diameter. A small opening holds better, 75 % is a good start."),
            mm("wall", "Wall between the cables", [1.0, 10.0], 2.4, "At least 1.6 mm for a print."),
            mm("length", "Length along the cables", [3.0, 100.0], 12.0, "How long the clip is."),
            screw("hole", "Screw hole on each side", "0 makes no ears for screws."),
        ], cable_clip),
        part("knob", holders, "Knob", "Hand wheel for a screw or a nut.", vec![
            mm("d", "Diameter", [12.0, 120.0], 32.0, "Of the knob."),
            mm("h", "Height", [6.0, 80.0], 14.0, "Of the knob."),
            choice("nut", "Nut or screw head", &[("n10", "#10-32 (3/8 in wide)"), ("n14", "1/4-20 (7/16 in wide)"), ("m3", "M3 (5.5 mm wide)"), ("m4", "M4 (7 mm wide)"), ("m5", "M5 (8 mm wide)")], "n10", "Goes into a hex pocket from below."),
            mm("nut_h", "Depth of the pocket", [1.0, 30.0], 5.0, "The height of the nut or of the head."),
            mm("fit", "Play of the pocket", [0.0, 1.0], 0.2, "A 3D print needs about 0.2 mm."),
            count("notches", "Finger notches", [0, 24], 8, "0 makes a smooth knob."),
        ], knob),
        Def { single: false, ..part("box", holders, "Electronics box with lid", "Box with screw posts, a lid, a cable opening and holes for the robot.", vec![
            mm("w", "Inside length", [15.0, 400.0], 100.0, "The free space along X."),
            mm("d", "Inside width", [15.0, 400.0], 60.0, "The free space along Y."),
            mm("h", "Inside height", [8.0, 300.0], 30.0, "Below the lid."),
            mm("wall", "Wall", [1.2, 10.0], 2.4, "Of the box and of the lid."),
            mm("screw", "Core hole of the lid screws", [1.0, 6.0], 2.5, "2.5 mm for an M3 screw that cuts its own thread."),
            mm("free", "Free hole of the lid screws", [1.2, 8.0], 3.4, "3.4 mm for an M3 screw."),
            mm("cable", "Cable opening", [0.0, 60.0], 12.0, "A round hole in one side. 0 makes none."),
            mm("mount", "Holes to the robot", [0.0, 12.0], HOLE, "Two holes in the bottom. 0 makes none."),
        ], electronics_box) },
        part("tray", holders, "Divided tray", "Tray with equal boxes for screws and small parts.", vec![
            mm("w", "Length", [20.0, 600.0], 160.0, "Outside, along X."),
            mm("d", "Width", [20.0, 600.0], 100.0, "Outside, along Y."),
            mm("h", "Height", [5.0, 200.0], 25.0, "Outside."),
            count("nx", "Boxes along the length", [1, 20], 4, ""),
            count("ny", "Boxes along the width", [1, 20], 2, ""),
            mm("wall", "Wall", [0.8, 10.0], 1.6, "Between the boxes and around them."),
            mm("bottom", "Bottom", [0.6, 10.0], 1.6, "Thickness of the bottom."),
        ], tray),
        part("name_plate", signs, "Name plate", "Plate with raised, engraved or cut text.", vec![
            words("text", "Text", "FRC 0000", text::LONGEST, "Turkish letters are possible."),
            mm("size", "Height of a capital letter", [4.0, 200.0], 14.0, "Bumper numbers must be at least 3.75 in (95.3 mm) high in 2026 (R412)."),
            choice("style", "Letters", &[("raised", "Raised"), ("engraved", "Engraved"), ("through", "Cut through")], "raised", "Cut through letters like O and A lose their middle."),
            mm("deep", "Height or depth of the letters", [0.2, 20.0], 1.2, "Not used for letters that are cut through."),
            mm("t", "Thickness of the plate", [0.8, 30.0], 3.0, "Without raised letters."),
            mm("margin", "Space around the text", [2.0, 100.0], 8.0, "On every side."),
            mm("radius", "Radius of the corners", [0.0, 50.0], 4.0, "0 keeps them sharp."),
            screw("hole", "Hole on each side", "0 makes no holes."),
        ], name_plate),
        part("key_ring", signs, "Key ring", "Small sign with a hole for a ring.", vec![
            words("text", "Text", "0000", 24, "A short text is easier to read."),
            mm("size", "Height of a capital letter", [3.0, 60.0], 10.0, "Of the text."),
            mm("deep", "Height of the letters", [0.4, 5.0], 1.0, "Above the plate."),
            mm("t", "Thickness of the plate", [1.0, 10.0], 3.0, "Without the letters."),
            mm("hole", "Hole for the ring", [2.0, 15.0], 5.0, "At the left side."),
        ], key_ring),
    ]
}

fn cable_clip(k: &mut Kit, v: &Values) -> Done {
    let (n, d, wall, l, hole) = (v.count("n"), v.mm("cable") + 0.3, v.mm("wall"), v.mm("length"), v.mm("hole"));
    let mouth = v.mm("mouth") / 100.0 * v.mm("cable");
    let (r, pitch) = (d / 2.0, d + wall);
    let width = n as f64 * pitch + wall;
    let ear = if hole > 0.0 { hole + 8.0 } else { 0.0 };
    need(ear == 0.0 || hole + 2.0 < l, "Screw hole on each side: the clip is too short for this hole")?;
    let base = 2.4;
    // Lips above the middle of the cable hold it
    let height = base + d * 0.86;
    let mut steps = vec![("Body", block(up(0.0, 0.0, 0.0), [width, l, height], Mode::Add))];
    if hole > 0.0 {
        steps.push(("Ears", block(up(-ear, 0.0, 0.0), [width + 2.0 * ear, l, base + 0.6], Mode::Add)));
    }
    let xs: Vec<f64> = (0..n).map(|i| wall + r + i as f64 * pitch).collect();
    let round = |x: f64| vec![Segment::Circle { center: [x, base + r], radius: r }];
    steps.push(("Channels", extrude(front(0.0, l, 0.0), sketch(&xs.iter().map(|x| round(*x)).collect::<Vec<_>>()), l, Mode::Cut)));
    let gate = |x: f64| lines(&[[x - mouth / 2.0, base + r], [x + mouth / 2.0, base + r], [x + mouth / 2.0, height + 1.0], [x - mouth / 2.0, height + 1.0]]);
    steps.push(("Openings", extrude(front(0.0, l, 0.0), sketch(&xs.iter().map(|x| gate(*x)).collect::<Vec<_>>()), l, Mode::Cut)));
    if hole > 0.0 {
        steps.push(("Screw holes", holes(up(0.0, 0.0, base + 0.6), vec![[-ear / 2.0, l / 2.0], [width + ear / 2.0, l / 2.0]], hole)));
    }
    k.one("Cable clip", PRINT, steps, Transform::default());
    k.tell("Width", width + 2.0 * ear, "mm");
    Ok(())
}

fn knob(k: &mut Kit, v: &Values) -> Done {
    let (d, h, deep, fit) = (v.mm("d"), v.mm("h"), v.mm("nut_h"), v.mm("fit"));
    // Width across the flats, and the free hole of the screw
    let (flats, free) = match v.text("nut") { "n14" => (11.1125, 6.6), "m3" => (5.5, 3.4), "m4" => (7.0, 4.5), "m5" => (8.0, 5.5), _ => (9.525, HOLE) };
    let corner = (flats + fit) / 30f64.to_radians().cos();
    need(corner + 6.0 < d, "Diameter: the knob is too small for this nut")?;
    need(deep + 1.5 < h, "Depth of the pocket: the knob is too low")?;
    let mut steps = vec![("Body", rod(up(0.0, 0.0, 0.0), d, h, Bore::None))];
    let n = v.count("notches");
    if n > 0 {
        let r = (d * 0.09).max(1.5).min((d - corner) / 3.0).min(d / 2.0 * (std::f64::consts::PI / n as f64).sin() * 0.8);
        let list: Vec<Vec<Segment>> = ring(n, d + r * 0.8, 0.0).into_iter().map(|center| vec![Segment::Circle { center, radius: r }]).collect();
        steps.push(("Finger notches", extrude(up(0.0, 0.0, 0.0), sketch(&list), h, Mode::Cut)));
    }
    let hex: Vec<P> = ring(6, corner, 0.0);
    steps.push(("Nut pocket", extrude(up(0.0, 0.0, 0.0), sketch(&[lines(&hex)]), deep, Mode::Cut)));
    steps.push(("Screw hole", holes(up(0.0, 0.0, h), vec![[0.0, 0.0]], free)));
    k.one("Knob", PRINT, steps, Transform::default());
    Ok(())
}

fn electronics_box(k: &mut Kit, v: &Values) -> Done {
    let (w, d, h, t, screw, free) = (v.mm("w"), v.mm("d"), v.mm("h"), v.mm("wall"), v.mm("screw"), v.mm("free"));
    need(free > screw, "Free hole of the lid screws: it must be larger than the core hole")?;
    let post = screw + 4.0;
    need(w.min(d) > 2.0 * post + 4.0, "Inside width: there is no space for the screw posts")?;
    let r = 3.0f64.max(t);
    let mut steps = vec![
        ("Body", extrude(up(0.0, 0.0, 0.0), sketch(&[round_box(-t, -t, w + 2.0 * t, d + 2.0 * t, r)]), h + t, Mode::Add)),
        ("Inside", block(up(0.0, 0.0, t), [w, d, h], Mode::Cut)),
    ];
    let e = post / 2.0;
    let posts = vec![[e, e], [w - e, e], [w - e, d - e], [e, d - e]];
    let list: Vec<Vec<Segment>> = posts.iter().map(|[x, y]| lines(&[[x - e, y - e], [x + e, y - e], [x + e, y + e], [x - e, y + e]])).collect();
    steps.push(("Screw posts", extrude(up(0.0, 0.0, t), sketch(&list), h, Mode::Add)));
    steps.push(("Core holes", blind(up(0.0, 0.0, h + t), posts.clone(), screw, (h - 1.0).min(14.0))));
    let cable = v.mm("cable");
    if cable > 0.0 {
        need(cable + 2.0 <= h && cable + 2.0 * post + 2.0 < d, "Cable opening: it is larger than the side of the box")?;
        steps.push(("Cable opening", blind(right(w + t, d / 2.0, t + h / 2.0), vec![[0.0, 0.0]], cable, t)));
    }
    let mount = v.mm("mount");
    if mount > 0.0 {
        need(w / 2.0 > 2.0 * post + mount || d > 2.0 * post + mount + 2.0, "Holes to the robot: there is no space on the bottom")?;
        steps.push(("Holes to the robot", blind(up(0.0, 0.0, t), vec![[w * 0.25, d / 2.0], [w * 0.75, d / 2.0]], mount, t)));
    }
    let body = k.one("Box", PRINT, steps, Transform::default());
    let lid = vec![
        ("Lid", extrude(up(0.0, 0.0, 0.0), sketch(&[round_box(-t, -t, w + 2.0 * t, d + 2.0 * t, r)]), t, Mode::Add)),
        ("Screw holes", holes(up(0.0, 0.0, t), posts, free)),
    ];
    let lid = k.one("Lid", PRINT, lid, shift(0.0, 0.0, h + t));
    k.fix(body, &[lid]);
    k.tell("Outside length", w + 2.0 * t, "mm");
    k.tell("Outside width", d + 2.0 * t, "mm");
    k.tell("Outside height", h + 2.0 * t, "mm");
    Ok(())
}

fn tray(k: &mut Kit, v: &Values) -> Done {
    let (w, d, h, t, low, nx, ny) = (v.mm("w"), v.mm("d"), v.mm("h"), v.mm("wall"), v.mm("bottom"), v.count("nx"), v.count("ny"));
    let (x, y) = ((w - t) / nx as f64 - t, (d - t) / ny as f64 - t);
    need(x > 3.0 && y > 3.0 && low + 2.0 < h, "The boxes are too small. Use fewer boxes or a larger tray.")?;
    let r = 3.0f64.min(x / 3.0).min(y / 3.0);
    let one = |i: u32, j: u32| round_box(t + i as f64 * (x + t), t + j as f64 * (y + t), x, y, r);
    let list: Vec<Vec<Segment>> = (0..nx).flat_map(|i| (0..ny).map(move |j| (i, j))).map(|(i, j)| one(i, j)).collect();
    let steps = vec![
        ("Body", extrude(up(0.0, 0.0, 0.0), sketch(&[round_box(0.0, 0.0, w, d, r + t)]), h, Mode::Add)),
        ("Boxes", extrude(up(0.0, 0.0, low), sketch(&list), h - low, Mode::Cut)),
    ];
    k.one("Tray", PRINT, steps, Transform::default());
    k.tell("Length of a box", x, "mm");
    k.tell("Width of a box", y, "mm");
    Ok(())
}

fn letters(k: &mut Kit, text: &str, size: f64) -> Done<f64> {
    text::check(text).map_err(|e| format!("Text: {}", e.text()))?;
    let width = text::width(text, size);
    k.tell("Width of the text", width, "mm");
    Ok(width)
}

fn name_plate(k: &mut Kit, v: &Values) -> Done {
    let (text, size, deep, t, m, hole) = (v.text("text").trim().to_owned(), v.mm("size"), v.mm("deep"), v.mm("t"), v.mm("margin"), v.mm("hole"));
    let wide = letters(k, &text, size)?;
    let ear = if hole > 0.0 { hole + 6.0 } else { 0.0 };
    // Letters like g and Ş go below the line, Ü and Ğ above the capital height
    let (w, h) = (wide + 2.0 * m + 2.0 * ear, size * 1.5 + 2.0 * m);
    need(v.mm("radius") <= h / 2.0, "Radius of the corners: it is too large for this plate")?;
    let mut steps = vec![("Plate", extrude(up(0.0, 0.0, 0.0), sketch(&[round_box(-w / 2.0, -h / 2.0, w, h, v.mm("radius"))]), t, Mode::Add))];
    let style = v.text("style");
    need(style != "engraved" || deep < t, "Height or depth of the letters: they are deeper than the plate")?;
    let (z, depth, mode) = match style { "engraved" => (t - deep, deep, Mode::Cut), "through" => (0.0, t, Mode::Cut), _ => (t, deep, Mode::Add) };
    steps.push(("Text", FeatureKind::Text { frame: up(0.0, 0.0, z), text, height: size, depth, mode }));
    if hole > 0.0 {
        let x = w / 2.0 - m / 2.0 - hole / 2.0 - 1.0;
        steps.push(("Screw holes", blind(up(0.0, 0.0, t), vec![[-x, 0.0], [x, 0.0]], hole, t)));
    }
    k.one("Name plate", PRINT, steps, Transform::default());
    k.tell("Length of the plate", w, "mm");
    k.tell("Height of the plate", h, "mm");
    Ok(())
}

fn key_ring(k: &mut Kit, v: &Values) -> Done {
    let (text, size, deep, t, hole) = (v.text("text").trim().to_owned(), v.mm("size"), v.mm("deep"), v.mm("t"), v.mm("hole"));
    let wide = letters(k, &text, size)?;
    let h = size * 1.7 + 2.0;
    let eye = hole / 2.0 + 3.0;
    let left = -wide / 2.0 - size * 0.4;
    let steps = vec![
        ("Plate", extrude(up(0.0, 0.0, 0.0), sketch(&[round_box(left, -h / 2.0, wide + size * 0.8, h, h * 0.25)]), t, Mode::Add)),
        ("Eye", rod(up(left - hole / 2.0, 0.0, 0.0), 2.0 * eye, t, Bore::None)),
        ("Text", FeatureKind::Text { frame: up(0.0, 0.0, t), text, height: size, depth: deep, mode: Mode::Add }),
        ("Hole for the ring", blind(up(left - hole / 2.0, 0.0, t), vec![[0.0, 0.0]], hole, t)),
    ];
    k.one("Key ring", PRINT, steps, Transform::default());
    Ok(())
}
