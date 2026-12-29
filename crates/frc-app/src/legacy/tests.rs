use super::*;
use serde_json::json;

fn import(project: Value) -> Import {
    read(project.to_string().as_bytes(), &Library::builtin(), &|_| None).unwrap()
}

fn plate(id: &str, name: &str, at: Vec3) -> Value {
    json!({ "kind": "plate", "id": id, "name": name, "position": at, "orient": 0, "material": "al6061", "width": 100, "depth": 50, "thickness": 5, "holeDiameter": 5 })
}

fn count(i: &Import, what: What) -> usize {
    i.notes.iter().find(|(w, _)| *w == what).map_or(0, |(_, l)| l.count)
}

fn near(a: Vec3, b: Vec3) {
    assert!(length(sub(a, b)) < 1e-6, "{a:?} is not {b:?}");
}

/// Place of an old part in the robot
fn place(i: &Import, id: &str) -> Transform {
    let robot = &i.document.assemblies[0];
    let mut path = i.places[id].iter();
    let node = robot.instances.iter().find(|n| n.id == *path.clone().next().unwrap()).unwrap();
    path.next();
    let Some(inner) = path.next() else { return node.transform };
    let Source::Assembly { id } = &node.source else { panic!() };
    let group = i.document.assemblies.iter().find(|a| a.id == *id).unwrap();
    node.transform.then_local(&group.instances.iter().find(|n| n.id == *inner).unwrap().transform)
}

#[test]
fn the_24_orientations_and_a_free_one() {
    let all = squares();
    assert_eq!(all.len(), 24);
    // The first ones by hand: none, then a quarter turn about X, Y and Z
    let parts: Vec<Value> = (0..24).map(|n| { let mut p = plate(&format!("p{n}"), "Plate", [n as f64, 0.0, 0.0]); p["orient"] = json!(n); p }).collect();
    let i = import(json!({ "version": 1, "name": "Turned", "parts": parts }));
    near(place(&i, "p0").direction([1.0, 2.0, 3.0]), [1.0, 2.0, 3.0]);
    near(place(&i, "p1").direction([1.0, 2.0, 3.0]), [1.0, -3.0, 2.0]);
    near(place(&i, "p2").direction([1.0, 2.0, 3.0]), [3.0, 2.0, -1.0]);
    near(place(&i, "p3").direction([1.0, 2.0, 3.0]), [-2.0, 1.0, 3.0]);
    near(place(&i, "p7").at, [7.0, 0.0, 0.0]);
    for (n, m) in all.iter().enumerate() {
        near(place(&i, &format!("p{n}")).direction([0.0, 1.0, 0.0]), [m[0][1] as f64, m[1][1] as f64, m[2][1] as f64]);
    }
    // Equal parts are one part
    assert_eq!((i.document.parts.len(), i.document.assemblies[0].instances.len()), (1, 24));

    let mut free = plate("f", "Plate", [1.0, 2.0, 3.0]);
    free["orient"] = json!([0.5f64.sqrt(), 0.0, 0.0, 0.5f64.sqrt()]);
    let mut wrong = plate("w", "Wrong 3", [0.0; 3]);
    wrong["orient"] = json!(24);
    let i = import(json!({ "version": 1, "name": "", "parts": [free, wrong] }));
    near(place(&i, "f").point([1.0, 0.0, 0.0]), [1.0, 3.0, 3.0]);
    assert_eq!((count(&i, What::Part), i.places.len()), (1, 1));
}

/// Base, arm on a turning joint, wheel that follows the arm, slider that is driven from the other side, and a part that closes a loop
fn machine() -> Value {
    let motion = |id: &str, kind: &str, a: &str, b: &str, more: Value| {
        let mut m = json!({ "id": id, "name": id, "type": kind, "a": a, "b": b, "origin": [10, 0, 0], "axis": [0, 0, 1], "min": null, "max": null, "frees": [], "couple": null });
        more.as_object().unwrap().iter().for_each(|(k, v)| m[k] = v.clone());
        m
    };
    let base2 = plate("base2", "Base 2", [0.0, 0.0, 5.0]);
    let joint = |id: &str, a: &str, b: &str| json!({ "id": id, "a": a, "b": b, "holes": [{ "ka": "h", "kb": "h", "kind": "bolt", "system": "frc10", "length": 19.05, "nut": true, "washer": false }] });
    // The axis of the wheel is opposite to the one of the arm
    let wheel = plate("wheel", "Wheel", [200.0, 0.0, 0.0]);
    json!({
        "version": 1, "name": "Machine",
        "parts": [plate("base", "Base 1", [0.0; 3]), base2, plate("arm", "Arm", [100.0, 0.0, 0.0]), wheel, plate("slide", "Slide", [0.0, 100.0, 0.0]), plate("bar", "Bar", [0.0, 200.0, 0.0])],
        "joints": [joint("j1", "base", "base2"), joint("j2", "arm", "bar"), joint("j3", "base", "lost")],
        "motions": [
            motion("turn", "donme", "base", "arm", json!({ "min": -30, "max": 90, "frees": ["j9"] })),
            motion("gear", "donme", "arm", "wheel", json!({ "couple": { "to": "turn", "kind": "disli", "driver": 20, "driven": 40 }, "axis": [0, 0, -1], "min": -20, "max": 45 })),
            motion("lift", "kayma", "base", "slide", json!({ "max": 300, "couple": { "to": "turn", "kind": "tambur", "driver": 36, "driven": 1 } })),
            motion("stuck", "donme", "base", "base2", json!({})),
            motion("close", "donme", "slide", "bar", json!({})),
        ],
        "poses": [{ "id": "up", "name": "Up", "values": { "turn": 45.126 } }],
        "extras": [{ "name": "Battery cable", "grams": 350 }],
        "notes": [{ "id": "n", "text": "Look here\nagain", "part": "arm", "done": true }, { "id": "m", "text": "Later", "part": null, "done": false }],
        "hidden": ["slide"],
        "wires": [
            { "id": "w1", "kind": "guc", "core": "arti", "a": "base", "b": "arm", "awg": 12, "breaker": 40, "via": ["base2"], "slack": 10 },
            { "id": "w2", "kind": "can", "a": "base", "b": "nothing", "awg": 22, "breaker": null, "via": [], "slack": 0 },
        ],
        "checks": { "season": "frc-2026", "startPose": "up", "bumper": { "x": 1 } },
    })
}

#[test]
fn movements_become_joints_that_turn_the_same_way() {
    let i = import(machine());
    let robot = &i.document.assemblies[0];
    let joint = |id: &str| robot.joints.iter().find(|j| Some(&j.id) == i.moves.get(id)).unwrap();
    assert_eq!(i.moves.len(), 3);
    let turn = joint("turn");
    assert_eq!((turn.kind, turn.name.as_str()), (JointKind::Revolute, "turn"));
    near(turn.origin, [10.0, 0.0, 0.0]);
    near(turn.axis, [0.0, 0.0, 1.0]);
    assert_eq!((turn.parent, turn.child), (i.places["base"][0], i.places["arm"][0]));

    // 20 teeth on 40, and opposite axes: the same sign in the two coordinate systems of the axes
    let gear = joint("gear");
    assert_eq!(gear.follows.unwrap().joint, turn.id);
    let world = gear.axis;
    assert!(gear.follows.unwrap().ratio * world[2] < 0.0, "gears turn against each other");
    assert_eq!(gear.follows.unwrap().ratio.abs(), 0.5);
    // The gear would stop the arm at -40, which is after its own limit
    assert_eq!(turn.limits, Some([-30.0, 90.0]));

    let lift = joint("lift");
    assert_eq!((lift.kind, lift.follows.unwrap().ratio), (JointKind::Slider, 0.1));
    assert_eq!(lift.limits, Some([-10_000.0, 300.0]));
    let kinds = [What::OneLimit, What::Stuck, What::Loops, What::LostJoints, What::Poses, What::Extras, What::WireRoutes, What::Settings];
    assert_eq!(kinds.map(|w| count(&i, w)), [1, 1, 1, 2, 0, 1, 1, 1]);
    let pose = &i.document.poses()[0];
    assert_eq!((&*pose.name, pose.start, pose.values.get(&turn.id)), ("Up", true, Some(&45.126)));
}

#[test]
fn a_movement_whose_second_part_is_the_frame() {
    let mut m = machine();
    m["motions"] = json!([
        { "id": "a", "name": "a", "type": "donme", "a": "arm", "b": "base", "origin": [0, 0, 0], "axis": [0, 0, 1], "min": 0, "max": 10, "couple": null },
        { "id": "b", "name": "b", "type": "donme", "a": "base", "b": "arm", "origin": [0, 0, 0], "axis": [0, 0, 1], "min": 0, "max": 10, "couple": null },
        { "id": "c", "name": "c", "type": "donme", "a": "slide", "b": "base", "origin": [0, 0, 0], "axis": [0, 0, 1], "min": 0, "max": 10, "couple": null },
    ]);
    let i = import(m);
    let robot = &i.document.assemblies[0];
    let of = |id: &str| robot.joints.iter().find(|j| Some(&j.id) == i.moves.get(id));
    // `slide` is not driven, so it is the root; the base turns on it
    let c = of("c").unwrap();
    assert_eq!(c.parent, i.places["slide"][0]);
    near(c.axis, [0.0, 0.0, 1.0]);
    // The two axes between base and arm are at different places, so together they would let nothing move
    assert_eq!((of("a").is_some() as u8 + of("b").is_some() as u8, count(&i, What::Loops), robot.loops.len()), (1, 1, 0));
    if let Some(a) = of("a") {
        near(a.axis, [0.0, 0.0, -1.0]);
        assert_eq!(a.limits, Some([0.0, 10.0]));
    }
}

#[test]
fn notes_wires_and_season_are_kept() {
    let d = import(machine()).document;
    assert_eq!((d.season, d.name.as_str()), (Some(2026), "Machine"));
    let texts: Vec<(&str, &str)> = d.notes.iter().map(|n| (&*n.name, &*n.text)).collect();
    assert_eq!(texts, [("✓ Arm: Look here", "Look here\nagain"), ("Later", "Later"), ("Battery cable", "350 g")]);
    assert_eq!(d.wires.len(), 1);
    assert_eq!((&*d.wires[0].name, d.wires[0].awg, d.wires[0].breaker_a), ("Power +: Base 1 - Arm", Some(12), Some(40.0)));
    let slide = d.assemblies[0].instances.iter().find(|i| i.name == "Slide").unwrap();
    assert!(slide.hidden);
}

#[test]
fn a_group_is_an_assembly_and_screws_are_in_their_holes() {
    let tube = |id: &str, at: Vec3| json!({ "kind": "profile", "id": id, "name": format!("Rail {id}"), "position": at, "orient": 0, "material": "al6061", "width": 25.4, "height": 25.4, "wall": 3.175, "length": 300, "holeDiameter": 5 });
    let base = json!({ "version": 1, "name": "Group", "parts": [tube("1", [0.0; 3]), plate("p", "Plate", [0.0, 25.4, 0.0]), plate("q", "Loose", [0.0, 80.0, 0.0])] });
    // Any two holes, so the test does not depend on their names
    let hole = |n: usize| {
        let made = shapes::made(&Kind::deserialize(&base["parts"][n]).unwrap()).unwrap();
        let key = made.keys().min().unwrap().to_string();
        (made.find(&key).unwrap(), key)
    };
    let ((in_tube, key), (in_plate, plate_key)) = (hole(0), hole(1));
    let mut p = base;
    p["joints"] = json!([{ "id": "j", "a": "1", "b": "p", "holes": [
        { "ka": key, "kb": plate_key, "kind": "bolt", "system": "frc10", "length": 19.05, "nut": true, "washer": false },
        { "ka": key, "kb": plate_key, "kind": "bolt", "system": "m5", "length": 20, "nut": true, "washer": false },
        { "ka": key, "kb": plate_key, "kind": "bolt", "system": "percin", "length": 0, "nut": false, "washer": false },
        { "ka": key, "kb": plate_key, "kind": "press", "system": "frc10", "length": 0, "nut": false, "washer": false },
        { "ka": "no", "kb": "no", "kind": "bolt", "system": "frc10", "length": 19.05, "nut": true, "washer": false },
    ] }]);
    p["groups"] = json!([{ "id": "g", "name": "Frame", "parts": ["1", "p", "q"] }]);
    let i = import(p);
    let d = &i.document;
    let robot = &d.assemblies[0];
    assert_eq!(robot.instances.iter().map(|n| &*n.name).collect::<Vec<_>>(), ["Frame", "Screws"]);
    assert_eq!(robot.joints.len(), 1);
    near(place(&i, "q").at, [0.0, 80.0, 0.0]);
    let group = d.assemblies.iter().find(|a| a.name == "Frame").unwrap();
    assert_eq!((group.instances.len(), group.joints.len()), (3, 2));

    // Two screws with nuts and a rivet with its closed end
    let screws = d.assemblies.iter().find(|a| a.name == "Screws").unwrap();
    assert_eq!(screws.instances.len(), 6);
    let own = screws.instances.iter().filter(|s| matches!(s.source, Source::Part { .. })).count();
    assert_eq!((own, count(&i, What::OwnScrews), count(&i, What::ScrewsLeft)), (4, 2 + 2, 1));
    // The head is on the plate, because the other part is a tube
    let head = screws.instances[0].transform;
    near(head.at, add(in_tube.center, scale(in_plate.normal, -in_plate.thickness)));
    near(head.direction([0.0, 0.0, 1.0]), scale(in_plate.normal, -1.0));
}

#[test]
fn library_parts_are_found_and_unknown_ones_are_named() {
    let part = |id: &str, item: &str| json!({ "kind": "library", "id": id, "name": item, "item": item, "position": [10, 20, 30], "orient": 0 });
    let i = import(json!({ "version": 1, "name": "Library", "parts": [part("a", "NI-roboRIO-2"), part("b", "Something-Else")],
        "stand": [{ "id": "NI-roboRIO-2", "min": [0, 0, 0], "max": [100, 60, 20] }] }));
    let robot = &i.document.assemblies[0];
    let keys: Vec<&Source> = robot.instances.iter().map(|n| &n.source).collect();
    assert_eq!(keys, [&Source::Component { key: "ni-roborio-2".into(), length: None }, &Source::Component { key: "Something-Else".into(), length: None }]);
    // Our component stands on the middle of its lower side
    near(place(&i, "a").at, [60.0, 50.0, 30.0]);
    assert_eq!((count(&i, What::NoMakerFile), count(&i, What::MissingComponent)), (1, 1));
}

#[test]
fn a_file_that_is_no_project_gives_a_message() {
    let error = |text: &str| read(text.as_bytes(), &Library::builtin(), &|_| None).err().unwrap();
    for text in ["", "[]", "{}", "{\"project\": 3}", "{\"version\": 1}", "{\"version\": 1, \"name\": \"x\", \"parts\": 5}"] {
        assert!(error(text).starts_with("this is not a project of FRC Tasarım"), "{text}: {}", error(text));
    }
    assert!(error(r#"{"version": 2, "name": "x", "parts": []}"#).contains("format 2"));
}

#[test]
fn numbers_at_the_end_of_a_name() {
    assert_eq!(["Rail 2", "NEO 550", "M5", "7", " 3", "Arm"].map(without_number), ["Rail", "NEO", "M5", "7", " 3", "Arm"]);
}

#[test]
fn a_linkage_with_four_bars_moves() {
    // A parallelogram: two cranks of 100 on a base and a coupler between them
    let bar = |id: &str, at: Vec3| { let mut p = plate(id, id, at); p["width"] = json!(20); p["depth"] = json!(20); p };
    let hinge = |id: &str, a: &str, b: &str, origin: Vec3, min: Value, max: Value| {
        json!({ "id": id, "name": id, "type": "donme", "a": a, "b": b, "origin": origin, "axis": [0, 0, 1], "min": min, "max": max, "frees": [], "couple": null })
    };
    let i = import(json!({
        "version": 1, "name": "Linkage", "joints": [], "checks": null,
        "parts": [plate("base", "base", [0.0; 3]), bar("left", [0.0, 0.0, 10.0]), bar("right", [200.0, 0.0, 10.0]), bar("top", [0.0, 100.0, 20.0])],
        "motions": [
            hinge("top left", "left", "top", [0.0, 100.0, 0.0], Value::Null, Value::Null),
            hinge("crank", "base", "left", [0.0; 3], json!(-60), json!(60)),
            hinge("right", "base", "right", [200.0, 0.0, 0.0], Value::Null, Value::Null),
            hinge("top right", "right", "top", [0.0, 100.0, 0.0], Value::Null, Value::Null),
        ],
    }));
    let robot = &i.document.assemblies[0];
    assert_eq!((robot.loops.len(), robot.joints.iter().filter(|j| robot.is_free(j)).count(), count(&i, What::Loops)), (1, 1, 0));
    let crank = robot.joints.iter().find(|j| robot.is_free(j)).unwrap();
    assert_eq!(crank.name, "crank");
    let poses = robot.poses(&HashMap::from([(crank.id, 30.0)]));
    // The coupler moves on a circle and does not turn
    let top = &poses[&i.places["top"][0]];
    near(top.direction([1.0, 0.0, 0.0]), [1.0, 0.0, 0.0]);
    near(top.at, [-50.0, 100.0 * 30f64.to_radians().cos(), 20.0]);
}
