//! Plates, gussets and small parts that hold a robot together.

use super::*;

pub(super) fn defs() -> Vec<Def> {
    let part = |id, name, about, fields, build| Def { id, class: "part", group: "Structure", name, about, fields, single: true, presets: vec![], build };
    let thickness = || mm("thickness", "Thickness", [0.5, 50.0], 3.175, "1/8 in is 3.175 mm.");
    let hole = || mm("hole", "Diameter of the screw holes", [1.0, 20.0], HOLE, "5.1 mm is a free hole for a #10 screw.");
    vec![
        part("gusset", "Gusset", "Flat plate that joins two or three tubes.", vec![
            choice("shape", "Shape", &[("l", "L, corner"), ("t", "T, crossing"), ("triangle", "Triangle"), ("flat", "Straight")], "l", "How the tubes meet."),
            mm("a", "Length along the first tube", [20.0, 600.0], 101.6, "From the outer corner."),
            mm("b", "Length along the second tube", [20.0, 600.0], 101.6, "From the outer corner.").when("shape", &["l", "t", "triangle"]),
            mm("width", "Width of a leg", [10.0, 200.0], 25.4, "The width of the tube that it lies on."),
            thickness(),
            mm("pitch", "Distance between the holes", [8.0, 100.0], 25.4, "1 in fits most punched tubes."),
            hole(),
        ], gusset),
        part("spacer", "Spacer or bushing", "Round or hex spacer, with a flange if you want one.", vec![
            choice("shape", "Outside shape", &[("round", "Round"), ("hex", "Hex")], "round", "A wrench can hold a hex spacer."),
            mm("outside", "Outside size", [2.0, 200.0], 12.7, "Diameter, or the width across the flats."),
            mm("length", "Length", [0.5, 1000.0], 25.4, "Between the two plates."),
            choice("inside", "Hole", &[("round", "Round"), ("hex", "Hex")], "round", "A hex hole turns with a hex shaft."),
            mm("bore", "Size of the hole", [0.5, 190.0], HOLE, "Diameter, or the width across the flats."),
            mm("flange", "Diameter of the flange", [0.0, 300.0], 0.0, "0 makes no flange."),
            mm("flange_t", "Thickness of the flange", [0.5, 20.0], 1.6, "At the lower end."),
        ], spacer),
        part("tube_plug", "Tube plug", "Plug that closes the end of a tube and can take a screw.", vec![
            choice("shape", "Tube", &[("rectangle", "Rectangular"), ("round", "Round")], "rectangle", "The section of the tube."),
            mm("w", "Width or diameter of the tube", [8.0, 300.0], 50.8, "Outside."),
            mm("h", "Height of the tube", [8.0, 300.0], 25.4, "Outside.").when("shape", &["rectangle"]),
            mm("wall", "Wall of the tube", [0.5, 20.0], 1.5875, "1/16 in is 1.5875 mm."),
            mm("fit", "Play in the tube", [0.0, 2.0], 0.2, "0 to press it in, 0.2 mm for a print."),
            mm("depth", "Depth in the tube", [3.0, 200.0], 19.05, "The part inside of the tube."),
            mm("cap", "Thickness of the cap", [0.0, 30.0], 3.0, "The part that covers the end. 0 makes none."),
            mm("hole", "Hole on the axis", [0.0, 100.0], 4.1, "4.1 mm is the hole for a #10-32 thread. 0 makes none."),
        ], tube_plug),
        part("plate", "Plate with holes", "Your own plate: outline, hole pattern, a middle hole, a slot and a window.", vec![
            mm("w", "Length", [5.0, 2000.0], 152.4, "Along X."),
            mm("d", "Width", [5.0, 2000.0], 76.2, "Along Y."),
            thickness(),
            mm("radius", "Radius of the corners", [0.0, 300.0], 6.35, "0 keeps them sharp."),
            choice("pattern", "Screw holes", &[("edge", "Along the edges"), ("grid", "Everywhere"), ("corners", "In the corners"), ("none", "None")], "edge", "Where the holes are."),
            mm("pitch", "Distance between the holes", [5.0, 200.0], 25.4, "The nearest distance that divides the plate evenly.").when("pattern", &["edge", "grid"]),
            mm("margin", "Distance to the edge", [2.0, 200.0], 12.7, "From the middle of a hole to the edge of the plate.").when("pattern", &["edge", "grid", "corners"]),
            hole().when("pattern", &["edge", "grid", "corners"]),
            choice("middle", "Middle", &[("none", "Closed"), ("bearing", "Bearing hole, 1.125 in"), ("round", "Round hole"), ("window", "Window"), ("slot", "Slot")], "none", "A hole in the middle of the plate."),
            mm("mw", "Length of the middle hole", [1.0, 1900.0], 60.0, "Diameter, or the length along X.").when("middle", &["round", "window", "slot"]),
            mm("mh", "Width of the middle hole", [1.0, 1900.0], 30.0, "Along Y.").when("middle", &["window", "slot"]),
        ], plate),
        part("bearing_block", "Elevator bearing block", "Holder for two bearings that roll on the front and on the side of the outer tube.", vec![
            mm("tube", "Width of the inner tube", [15.0, 100.0], 25.4, "The side of the tube that carries this block."),
            mm("gap", "Gap to the outer tube", [0.0, 60.0], 6.35, "Between the inner and the outer tube."),
            mm("bearing", "Outside diameter of the bearing", [8.0, 60.0], 28.575, "1.125 in is 28.575 mm."),
            mm("bearing_w", "Width of the bearing", [3.0, 30.0], 7.94, "The block keeps this space free."),
            mm("axle", "Screw of the bearing", [2.0, 20.0], HOLE, "Hole for the screw that the bearing turns on."),
            count("rows", "Rows of screws", [1, 6], 3, "On the inner tube, 12.7 mm apart."),
            mm("t", "Thickness", [2.0, 20.0], 6.35, "Of both sides of the block."),
            hole(),
        ], bearing_block),
        part("angle_mount", "Angled mount", "Holds a camera or a sensor at an angle.", vec![
            deg("tilt", "Angle", [0.0, 60.0], 25.0, "0 stands straight up. A larger angle looks up."),
            mm("w", "Width", [10.0, 300.0], 60.0, "Of the base and of the face."),
            mm("depth", "Depth of the base", [15.0, 300.0], 45.0, "On the robot."),
            mm("face", "Height of the face", [10.0, 300.0], 45.0, "Where the camera is."),
            mm("t", "Thickness", [2.0, 20.0], 5.0, "Of the base and of the face."),
            mm("base_x", "Base holes, distance", [0.0, 280.0], 38.1, "Between the two screws on the robot."),
            mm("base_d", "Base holes, diameter", [1.0, 15.0], HOLE, "5.1 mm is a free hole for a #10 screw."),
            mm("face_x", "Face holes, distance across", [0.0, 280.0], 40.0, "Between the left and the right holes. Read it in the drawing of the camera."),
            mm("face_y", "Face holes, distance up", [0.0, 280.0], 25.0, "Between the lower and the upper holes. 0 makes one row."),
            mm("face_d", "Face holes, diameter", [1.0, 15.0], 3.4, "3.4 mm is a free hole for an M3 screw."),
            flag("ribs", "Ribs on both sides", true, "They make the mount stiff."),
        ], angle_mount),
        part("l_bracket", "L bracket", "Joins two parts at a right angle, with holes in both legs.", vec![
            mm("a", "Length of the base leg", [12.0, 200.0], 38.1, "On the first part, measured from the outer corner."),
            mm("b", "Length of the upright leg", [12.0, 200.0], 38.1, "On the second part, measured from the outer corner."),
            mm("w", "Width", [10.0, 200.0], 25.4, "Along the corner."),
            mm("t", "Thickness", [1.5, 15.0], 4.0, "Of both legs and of the ribs."),
            count("n", "Holes in each leg", [1.0, 8.0], 2.0, "In one line."),
            mm("pitch", "Distance between holes", [6.0, 50.0], 12.7, "Also from the end of the leg to its last hole. Hole patterns of tubes have 12.7 mm."),
            hole(),
            flag("ribs", "Ribs on both sides", true, "They make a printed bracket stiff. Without them it can be cut from an aluminium angle."),
        ], l_bracket),
        part("pipe_clamp", "Pipe clamp", "One half of a clamp around a pipe. Two of them hold a pipe on a plate.", vec![
            mm("pipe", "Outside diameter of the pipe", [4.0, 200.0], 25.4, "Measure it with a caliper."),
            mm("grip", "Gap between the halves", [0.0, 6.0], 1.0, "The screws close it and press the pipe."),
            mm("length", "Length along the pipe", [6.0, 200.0], 25.4, "A longer clamp holds better."),
            mm("t", "Wall around the pipe", [2.0, 30.0], 6.0, "The material above the pipe."),
            mm("ear", "Width of the ears", [6.0, 60.0], 14.0, "Where the screws go through."),
            hole(),
        ], pipe_clamp),
    ]
}

/// Holes on a line from `from` with a fixed distance, as many as fit
fn row(length: f64, pitch: f64, margin: f64) -> Vec<f64> {
    let n = ((length - 2.0 * margin) / pitch + 1e-6).floor().max(0.0) as usize;
    (0..=n).map(|i| margin + i as f64 * pitch).collect()
}

fn gusset(k: &mut Kit, v: &Values) -> Done {
    let (a, w, t, pitch, d, shape) = (v.mm("a"), v.mm("width"), v.mm("thickness"), v.mm("pitch"), v.mm("hole"), v.text("shape"));
    let b = if shape == "flat" { w } else { v.mm("b") };
    need(d + 2.0 < w, "Diameter of the screw holes: the leg is too narrow")?;
    need(a >= w && b >= w, "Width of a leg: a leg must be longer than wide")?;
    let (h, r) = (w / 2.0, (w * 0.15).min(4.0));
    let along = |l: f64| row(l, pitch, h);
    let (outline, mut points): (Vec<(P, f64)>, Vec<P>) = match shape {
        "l" => (
            vec![([0.0, 0.0], r), ([a, 0.0], r), ([a, w], r), ([w, w], w * 0.25), ([w, b], r), ([0.0, b], r)],
            along(a).into_iter().map(|x| [x, h]).chain(along(b).into_iter().skip(1).map(|y| [h, y])).collect(),
        ),
        // The second tube starts in the middle of the first one
        "t" => (
            vec![([0.0, 0.0], r), ([a, 0.0], r), ([a, w], r), ([(a + w) / 2.0, w], w * 0.25), ([(a + w) / 2.0, b], r), ([(a - w) / 2.0, b], r), ([(a - w) / 2.0, w], w * 0.25), ([0.0, w], r)],
            along(a).into_iter().map(|x| [x, h]).chain(along(b).into_iter().skip(1).map(|y| [a / 2.0, y])).collect(),
        ),
        "triangle" => (
            vec![([0.0, 0.0], r), ([a, 0.0], r), ([a, w], r), ([w, b], r), ([0.0, b], r)],
            along(a).into_iter().map(|x| [x, h]).chain(along(b).into_iter().skip(1).map(|y| [h, y])).collect(),
        ),
        _ => (vec![([0.0, 0.0], r), ([a, 0.0], r), ([a, w], r), ([0.0, w], r)], along(a).into_iter().map(|x| [x, h]).collect()),
    };
    need(shape != "t" || a >= w + 2.0, "Length along the first tube: it is too short for a T")?;
    // The last hole must be inside of its leg
    points.retain(|p| p[0] + d / 2.0 + 1.0 < a.max(w) && p[1] + d / 2.0 + 1.0 < b.max(w));
    let steps = vec![("Plate", extrude(up(0.0, 0.0, 0.0), sketch(&[rounded(&outline)]), t, Mode::Add)), ("Screw holes", holes(up(0.0, 0.0, t), points.clone(), d))];
    k.one("Gusset", ALU, steps, Transform::default());
    k.tell("Screw holes", points.len() as f64, "");
    Ok(())
}

fn spacer(k: &mut Kit, v: &Values) -> Done {
    let (o, l, b) = (v.mm("outside"), v.mm("length"), v.mm("bore"));
    let across = |hex: bool, d: f64| if hex { d / 30f64.to_radians().cos() } else { d };
    need(across(v.text("inside") == "hex", b) + 0.8 <= o, "Size of the hole: it is too large for the outside")?;
    let bore = if v.text("inside") == "hex" { Bore::Hex { across_flats: b } } else { Bore::Round { diameter: b } };
    let body = if v.text("shape") == "hex" {
        FeatureKind::HexShaft { frame: up(0.0, 0.0, 0.0), across_flats: o, length: l, bore }
    } else {
        rod(up(0.0, 0.0, 0.0), o, l, bore)
    };
    let mut steps = vec![("Body", body)];
    if v.mm("flange") > 0.0 {
        need(v.mm("flange") > o && v.mm("flange_t") < l, "Diameter of the flange: it must be larger than the body, and thinner than its length")?;
        steps.push(("Flange", rod(up(0.0, 0.0, 0.0), v.mm("flange"), v.mm("flange_t"), bore)));
    }
    k.one("Spacer", ALU, steps, Transform::default());
    Ok(())
}

fn tube_plug(k: &mut Kit, v: &Values) -> Done {
    let (w, wall, fit, depth, cap, hole) = (v.mm("w"), v.mm("wall"), v.mm("fit"), v.mm("depth"), v.mm("cap"), v.mm("hole"));
    let less = 2.0 * wall + fit;
    let round = v.text("shape") == "round";
    let h = if round { w } else { v.mm("h") };
    need(w.min(h) - less > hole + 2.0, "Wall of the tube: there is no space for the plug")?;
    let mut steps = vec![];
    if round {
        steps.push(("Plug", rod(up(0.0, 0.0, 0.0), w - less, depth, Bore::None)));
        if cap > 0.0 {
            steps.push(("Cap", rod(up(0.0, 0.0, -cap), w, cap, Bore::None)));
        }
    } else {
        let one = |w: f64, h: f64, r: f64| sketch(&[round_box(-w / 2.0, -h / 2.0, w, h, r)]);
        steps.push(("Plug", extrude(up(0.0, 0.0, 0.0), one(w - less, h - less, 1.0), depth, Mode::Add)));
        if cap > 0.0 {
            steps.push(("Cap", extrude(up(0.0, 0.0, -cap), one(w, h, 1.5), cap, Mode::Add)));
        }
    }
    if hole > 0.0 {
        steps.push(("Hole", holes(up(0.0, 0.0, depth), vec![[0.0, 0.0]], hole)));
    }
    k.one("Tube plug", PRINT, steps, Transform::default());
    Ok(())
}

fn plate(k: &mut Kit, v: &Values) -> Done {
    let (w, d, t, r) = (v.mm("w"), v.mm("d"), v.mm("thickness"), v.mm("radius"));
    need(r <= w.min(d) / 2.0, "Radius of the corners: it is too large for this plate")?;
    let mut steps = vec![("Plate", extrude(up(0.0, 0.0, 0.0), sketch(&[round_box(0.0, 0.0, w, d, r)]), t, Mode::Add))];
    let middle = [w / 2.0, d / 2.0];
    let (mw, mh) = (v.mm("mw"), v.mm("mh"));
    let inside = |x: f64, y: f64| x + 2.0 < w && y + 2.0 < d;
    let open = match v.text("middle") {
        "bearing" => { steps.push(("Bearing hole", holes(up(0.0, 0.0, t), vec![middle], BEARING))); [BEARING, BEARING] }
        "round" => { steps.push(("Middle hole", holes(up(0.0, 0.0, t), vec![middle], mw))); [mw, mw] }
        "window" => {
            let line = round_box(middle[0] - mw / 2.0, middle[1] - mh / 2.0, mw, mh, 3.0);
            steps.push(("Window", extrude(up(0.0, 0.0, 0.0), sketch(&[line]), t, Mode::Cut)));
            [mw, mh]
        }
        "slot" => {
            need(mw > mh, "Length of the middle hole: a slot must be longer than wide")?;
            let half = (mw - mh) / 2.0;
            steps.push(("Slot", extrude(up(0.0, 0.0, 0.0), sketch(&[slot([middle[0] - half, middle[1]], [middle[0] + half, middle[1]], mh)]), t, Mode::Cut)));
            [mw, mh]
        }
        _ => [0.0, 0.0],
    };
    need(open[0] == 0.0 || inside(open[0], open[1]), "Middle: the hole is larger than the plate")?;
    let (pattern, m) = (v.text("pattern"), v.mm("margin"));
    if pattern != "none" {
        let hole = v.mm("hole");
        need(m > hole / 2.0 + 0.5 && w >= 2.0 * m && d >= 2.0 * m, "Distance to the edge: the holes do not fit on the plate")?;
        let even = |l: f64| -> Vec<f64> {
            let n = if pattern == "corners" { 1.0 } else { ((l - 2.0 * m) / v.mm("pitch")).round().max(1.0) };
            if l - 2.0 * m < hole + 1.0 { vec![l / 2.0] } else { (0..=n as usize).map(|i| m + (l - 2.0 * m) * i as f64 / n).collect() }
        };
        let (xs, ys) = (even(w), even(d));
        let edge = |i: usize, n: usize| i == 0 || i + 1 == n;
        let mut points = vec![];
        for (i, x) in xs.iter().enumerate() {
            for (j, y) in ys.iter().enumerate() {
                let free = (x - middle[0]).abs() > open[0] / 2.0 + hole / 2.0 + 1.0 || (y - middle[1]).abs() > open[1] / 2.0 + hole / 2.0 + 1.0;
                if free && (pattern != "edge" || edge(i, xs.len()) || edge(j, ys.len())) {
                    points.push([*x, *y]);
                }
            }
        }
        need(points.len() <= 2000, "Distance between the holes: there would be more than 2000 holes")?;
        if xs.len() > 1 {
            need(xs[1] - xs[0] > hole + 1.0, "Distance between the holes: the holes touch each other")?;
        }
        k.tell("Screw holes", points.len() as f64, "");
        if !points.is_empty() {
            steps.push(("Screw holes", holes(up(0.0, 0.0, t), points, hole)));
        }
    }
    k.one("Plate", ALU, steps, Transform::default());
    Ok(())
}

/// The inner tube is along Z behind the block (its face is at Y = 0). The outer tube starts at X = width + gap.
fn bearing_block(k: &mut Kit, v: &Values) -> Done {
    let (w, gap, od, bw, axle, t, hole) = (v.mm("tube"), v.mm("gap"), v.mm("bearing"), v.mm("bearing_w"), v.mm("axle"), v.mm("t"), v.mm("hole"));
    need(axle + 2.0 < od, "Screw of the bearing: it must be thinner than the bearing")?;
    let rows = v.count("rows");
    let height = (rows as f64 * 12.7).max(od) + 6.0;
    need(hole + 2.0 < w, "Diameter of the screw holes: the tube is too narrow")?;
    // The front bearing rolls on the face of the outer tube, on a screw along X in the lip
    let lip = w + gap - bw - 1.0 - t;
    need(gap + w > bw + t + 1.0, "Gap to the outer tube: there is no space for the bearing")?;
    let deep = od / 2.0 + 2.0;
    let mut steps = vec![
        ("Base", block(up(0.0, 0.0, 0.0), [w + gap, t, height], Mode::Add)),
        ("Lip", block(up(lip, 0.0, 0.0), [t, t + deep + axle, height], Mode::Add)),
    ];
    steps.push(("Front bearing screw", holes(right(lip + t, od / 2.0, height / 2.0), vec![[0.0, 0.0]], axle)));
    let (left, z0) = (if lip > hole + 3.0 { lip / 2.0 } else { w / 2.0 }, height / 2.0 - (rows - 1) as f64 * 12.7 / 2.0);
    let points = (0..rows).map(|i| [left, z0 + i as f64 * 12.7]).collect();
    steps.push(("Tube screws", FeatureKind::Hole { frame: Frame { origin: [0.0, 0.0, 0.0], z: [0.0, -1.0, 0.0], x: [1.0, 0.0, 0.0] }, points, diameter: hole, depth: Some(t), counterbore: None }));
    // The side bearing rolls on the inner side of the outer tube, on a screw along Y in an arm
    let arm = height;
    steps.push(("Side arm", block(up(0.0, 0.0, arm), [w + gap, t, od + 3.0], Mode::Add)));
    let x = w + gap - od / 2.0;
    need(x > axle / 2.0 + 1.0, "Outside diameter of the bearing: it is wider than the block")?;
    let frame = Frame { origin: [0.0, 0.0, 0.0], z: [0.0, -1.0, 0.0], x: [1.0, 0.0, 0.0] };
    steps.push(("Side bearing screw", FeatureKind::Hole { frame, points: vec![[x, arm + od / 2.0 + 1.5]], diameter: axle, depth: Some(t), counterbore: None }));
    k.one("Elevator bearing block", PRINT, steps, Transform::default());
    k.notes.push("A bearing turns on each of the two large screws. Print or cut one block and its mirror image.");
    Ok(())
}

fn angle_mount(k: &mut Kit, v: &Values) -> Done {
    let (w, depth, face, t) = (v.mm("w"), v.mm("depth"), v.mm("face"), v.mm("t"));
    let a = v.mm("tilt").to_radians();
    // The section stands in the XZ plane of the frame and goes along the width. The face starts at the front of the base and leans back.
    let (s, c) = a.sin_cos();
    let front = [0.0, 0.0];
    let top = [s * face, c * face];
    let inner = [top[0] + c * t, top[1] - s * t];
    // Where the back of the face meets the top of the base
    let x = t / c + t * s / c;
    need(x + 8.0 < depth, "Depth of the base: it is too short for this angle")?;
    let section = lines(&[front, [depth, 0.0], [depth, t], [x, t], inner, top]);
    let frame = Frame { origin: [0.0, w, 0.0], z: [0.0, -1.0, 0.0], x: [1.0, 0.0, 0.0] };
    let mut steps = vec![("Section", extrude(frame, sketch(&[section]), w, Mode::Add))];
    let (bx, fx, fy) = (v.mm("base_x"), v.mm("face_x"), v.mm("face_y"));
    let ribs = v.on("ribs");
    let side = if ribs { 2.0 * 4.0 } else { 0.0 };
    need(bx + v.mm("base_d") + 1.0 + side <= w, "Base holes, distance: the holes are outside of the base")?;
    need(fx + v.mm("face_d") + 1.0 + side <= w, "Face holes, distance across: the holes are outside of the face")?;
    need(fy + v.mm("face_d") + t + 2.0 <= face, "Face holes, distance up: the holes are outside of the face")?;
    let pair = |d: f64| if d < 1.0 { vec![0.0] } else { vec![-d / 2.0, d / 2.0] };
    if ribs {
        let reach = (depth - 2.0).min(x + face * 0.6);
        let high = face * 0.75;
        let rib = [[1.0, 1.0], [reach, 1.0], [reach, t], [s * high + c * t * 0.5, c * high - s * t * 0.5]];
        for (name, y) in [("Left rib", w), ("Right rib", 4.0)] {
            let frame = Frame { origin: [0.0, y, 0.0], z: [0.0, -1.0, 0.0], x: [1.0, 0.0, 0.0] };
            steps.push((name, extrude(frame, sketch(&[lines(&rib)]), 4.0, Mode::Add)));
        }
    }
    let base = pair(bx).into_iter().map(|y| [(x + depth) / 2.0, w / 2.0 + y]).collect();
    steps.push(("Base holes", blind(up(0.0, 0.0, t), base, v.mm("base_d"), t)));
    // The front side looks to -X and up
    let normal = Frame { origin: [0.0, w / 2.0, 0.0], z: [-c, 0.0, s], x: [0.0, -1.0, 0.0] };
    let middle = (face + t) / 2.0;
    let points = pair(fx).into_iter().flat_map(|x| pair(fy).into_iter().map(move |y| [x, y + middle])).collect();
    steps.push(("Face holes", blind(normal, points, v.mm("face_d"), t)));
    k.one("Angled mount", PRINT, steps, Transform::default());
    Ok(())
}

fn l_bracket(k: &mut Kit, v: &Values) -> Done {
    let (a, b, w, t, d, pitch) = (v.mm("a"), v.mm("b"), v.mm("w"), v.mm("t"), v.mm("hole"), v.mm("pitch"));
    let ribs = v.on("ribs");
    need(a > t + 5.0 && b > t + 5.0, "Thickness: it is too large for the legs")?;
    // The head of a screw is about two times as wide as its hole
    need(if ribs { 2.0 * t + 2.0 * d <= w } else { d + 4.0 <= w }, "Width: the screws have no room")?;
    need(d + 1.0 <= pitch, "Distance between holes: the holes touch each other")?;
    let along = |leg: f64| -> Vec<f64> { (0..v.mm("n") as usize).map(|i| leg - pitch * (i + 1) as f64).collect() };
    need(along(a.min(b)).iter().all(|x| x - d >= t), "Holes in each leg: a leg is too short for them")?;
    // The section stands in the XZ plane and goes along the width
    let side = |y: f64| Frame { origin: [0.0, y, 0.0], z: [0.0, -1.0, 0.0], x: [1.0, 0.0, 0.0] };
    let r = t.min(3.0);
    let outline = [([0.0, 0.0], 0.0), ([a, 0.0], r * 0.4), ([a, t], r * 0.4), ([t, t], r), ([t, b], r * 0.4), ([0.0, b], r * 0.4)];
    let mut steps = vec![("Section", extrude(side(w), sketch(&[rounded(&outline)]), w, Mode::Add))];
    if ribs {
        for (name, y) in [("Left rib", w), ("Right rib", t)] {
            steps.push((name, extrude(side(y), sketch(&[lines(&[[t * 0.5, t * 0.5], [a - r * 0.4, t * 0.5], [a - r * 0.4, t], [t, b - r * 0.4], [t * 0.5, b - r * 0.4]])]), t, Mode::Add)));
        }
    }
    steps.push(("Base holes", blind(up(0.0, 0.0, t), along(a).into_iter().map(|x| [x, w / 2.0]).collect(), d, t)));
    let wall = Frame { origin: [t, w / 2.0, 0.0], z: [1.0, 0.0, 0.0], x: [0.0, 1.0, 0.0] };
    steps.push(("Upright holes", blind(wall, along(b).into_iter().map(|z| [0.0, z]).collect(), d, t)));
    k.one("L bracket", if ribs { PRINT } else { ALU }, steps, Transform::default());
    Ok(())
}

fn pipe_clamp(k: &mut Kit, v: &Values) -> Done {
    let (d, gap, l, t, ear, hole) = (v.mm("pipe"), v.mm("grip"), v.mm("length"), v.mm("t"), v.mm("ear"), v.mm("hole"));
    need(hole + 2.0 < ear && hole + 2.0 < l, "Diameter of the screw holes: the ear is too small")?;
    let (r, half) = (d / 2.0, gap / 2.0);
    need(half < r / 2.0, "Gap between the halves: it is too large for this pipe")?;
    let (w, foot) = (r + ear + 1.0, half + t.min(8.0));
    // Section with the pipe along the normal: the lower side is the middle of the pipe plus half of the gap
    let a = (half / r).asin();
    let bite = [r * a.cos(), half];
    let round = |p: P, rad: f64| (p, rad);
    let outline = rounded(&[round([-w, half], 0.0), round([-bite[0], half], 0.0), round([bite[0], half], 0.0), round([w, half], 0.0), round([w, foot], 1.0), round([r + 1.0, foot], 0.0), round([r + 1.0, r + t], 3.0_f64.min(t)), round([-r - 1.0, r + t], 3.0_f64.min(t)), round([-r - 1.0, foot], 0.0), round([-w, foot], 1.0)]);
    let mut steps = vec![("Body", extrude(front(0.0, l, 0.0), sketch(&[outline]), l, Mode::Add))];
    steps.push(("Pipe", FeatureKind::Cylinder { frame: front(0.0, l, 0.0), diameter: d, length: l, bore: Bore::None, mode: Mode::Cut }));
    let x = r + 1.0 + ear / 2.0;
    let n = if l > 45.0 { vec![l * 0.25, l * 0.75] } else { vec![l / 2.0] };
    let points = n.into_iter().flat_map(|y| [[-x, y], [x, y]]).collect();
    steps.push(("Screw holes", holes(up(0.0, 0.0, r + t), points, hole)));
    k.one("Pipe clamp", PRINT, steps, Transform::default());
    k.tell("Distance of the screws", 2.0 * x, "mm");
    Ok(())
}
