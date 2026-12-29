//! Groups, locks, copies and mirrored parts

use frc_model::math::{Vec3, length, sub};
use frc_model::sketch::Sketch;
use frc_model::*;
use std::collections::HashMap;

fn item(name: &str, at: Vec3, degrees: f64) -> Instance {
    let place = Transform::translation(at).then_local(&Transform::turn([0.3, 0.1, 1.0], degrees.to_radians()));
    Instance::new(name, Source::Component { key: "box".into(), length: None }, place)
}

struct Robot {
    h: History,
    root: Id,
    base: Id,
    arm: Id,
    claw: Id,
    finger: Id,
    loose: Id,
    shoulder: Id,
}

/// base –(turns 30°)– arm –(fixed)– claw –(slides 12)– finger, and an item that is not joined
fn robot() -> Robot {
    let mut h = History::new(Document::new("R"));
    let root = h.doc().root;
    let items = [item("Base", [0.0; 3], 0.0), item("Arm", [100.0, 20.0, 5.0], 25.0), item("Claw", [300.0, 0.0, 50.0], -40.0), item("Finger", [330.0, 10.0, 50.0], 70.0), item("Loose", [-50.0, 0.0, 9.0], 10.0)];
    let [base, arm, claw, finger, loose] = items.each_ref().map(|i| i.id);
    let turns = Joint { kind: JointKind::Revolute, origin: [90.0, 5.0, 0.0], axis: [0.0, 1.0, 0.0], limits: Some([-90.0, 90.0]), value: 30.0, ..Joint::fixed(base, arm) };
    let slides = Joint { kind: JointKind::Slider, origin: [1.0, 2.0, 3.0], axis: [1.0, 0.0, 0.0], value: 12.0, ..Joint::fixed(claw, finger) };
    let shoulder = turns.id;
    let mut a = (**h.doc().assembly(root).unwrap()).clone();
    a.instances = items.into_iter().map(Into::into).collect();
    a.joints = vec![turns, Joint::fixed(arm, claw), slides];
    let mechanism = serde_json::from_value(serde_json::json!({ "name": "Shoulder", "motor": "neo", "motors": 1, "ratio": 60.0, "type": "arm", "cg_distance_mm": 400.0, "load_kg": 3.5, "from_deg": -10.0, "to_deg": 95.0, "joint": shoulder })).unwrap();
    let wire = serde_json::from_value(serde_json::json!({ "name": "W", "from": { "instance": base }, "to": { "instance": finger, "port": "V+" } })).unwrap();
    h.run(&Command::Batch { label: "Setup".into(), commands: vec![Command::PutAssembly { assembly: a, place: None }, Command::PutMechanism { mechanism }, Command::PutWire { wire }] }).unwrap();
    Robot { h, root, base, arm, claw, finger, loose, shoulder }
}

/// Places in the robot of every instance that is not a group, by name
fn seen(d: &Document, values: &HashMap<Id, f64>) -> HashMap<String, Transform> {
    fn into(d: &Document, a: Id, at: Transform, values: &HashMap<Id, f64>, out: &mut HashMap<String, Transform>) {
        let a = d.assembly(a).unwrap();
        for (id, pose) in a.poses(values) {
            let i = a.instance(id).unwrap();
            match i.source {
                Source::Assembly { id } => into(d, id, at.then_local(&pose), values, out),
                _ => {
                    out.insert(i.name.clone(), at.then_local(&pose));
                }
            }
        }
    }
    let mut out = HashMap::new();
    into(d, d.root, Transform::default(), values, &mut out);
    out
}

fn same(a: &HashMap<String, Transform>, b: &HashMap<String, Transform>) {
    assert_eq!(a.len(), b.len());
    for (name, t) in a {
        let u = b[name];
        for p in [[0.0; 3], [100.0, 0.0, 0.0], [0.0, 100.0, 0.0]] {
            assert!(length(sub(t.point(p), u.point(p))) < 1e-6, "{name}: {t:?} {u:?}");
        }
    }
}

#[test]
fn a_group_moves_nothing_and_keeps_joints_and_wires() {
    let mut r = robot();
    let (before, at) = (r.h.doc().clone(), HashMap::from([(r.shoulder, -50.0)]));
    for chosen in [vec![r.arm, r.claw, r.finger], vec![r.arm, r.claw], vec![r.base, r.loose], vec![r.claw, r.finger], vec![r.base, r.arm, r.claw, r.finger]] {
        let ids = r.h.run(&Command::Group { assembly: r.root, instances: chosen.clone(), name: "Group".into() }).unwrap();
        let d = r.h.doc();
        assert_eq!(d.assembly(ids[1]).unwrap().instances.len(), chosen.len());
        same(&seen(d, &HashMap::new()), &seen(&before, &HashMap::new()));
        // Also where the joint is not now
        same(&seen(d, &at), &seen(&before, &at));
        assert_eq!(d.assemblies.iter().map(|a| a.joints.len()).sum::<usize>(), 3);
        assert_eq!((d.wires.len(), d.mechanisms[0].joint), (1, Some(r.shoulder)));

        r.h.run(&Command::Ungroup { assembly: r.root, instance: ids[0] }).unwrap();
        let d = r.h.doc();
        assert_eq!(d.assemblies.len(), 1);
        same(&seen(d, &at), &seen(&before, &at));
        let (a, b) = (d.assembly(r.root).unwrap(), before.assembly(r.root).unwrap());
        for j in &b.joints {
            let k = a.joints.iter().find(|k| k.id == j.id).unwrap();
            assert_eq!((k.parent, k.child, k.kind, k.value, k.extra.len()), (j.parent, j.child, j.kind, j.value, 0));
            assert!(length(sub(k.origin, j.origin)) < 1e-6 && length(sub(k.axis, j.axis)) < 1e-9);
        }
        assert_eq!(d.wires[0], before.wires[0]);
        while r.h.doc() != &before {
            r.h.undo().unwrap();
        }
    }
}

#[test]
fn a_group_that_would_change_a_movement_is_refused() {
    let mut r = robot();
    let mut refuse = |instances: Vec<Id>, words: &str| {
        let e = r.h.run(&Command::Group { assembly: r.root, instances, name: "G".into() }).unwrap_err().text();
        assert!(e.contains(words), "{e}");
    };
    // The arm turns and the loose item does not
    refuse(vec![r.arm, r.loose], "join them first");
    refuse(vec![r.base, r.claw], "between the chosen ones");
    // The claw would move in the group, and the finger is outside
    refuse(vec![r.base, r.arm, r.claw], "choose both or none");
    refuse(vec![r.base], "two items");
    refuse(vec![r.base, r.finger], "join them first");
}

#[test]
fn a_dissolved_group_that_is_used_twice_gets_new_items() {
    let mut r = robot();
    let ids = r.h.run(&Command::Group { assembly: r.root, instances: vec![r.claw, r.finger], name: "Hand".into() }).unwrap();
    let second = r.h.run(&Command::Duplicate { assembly: r.root, instances: vec![ids[0]], by: Transform::translation([0.0, 500.0, 0.0]) }).unwrap()[0];
    let wire = Wire { id: Id::new(), to: WireEnd { instance: r.finger, port: "V+".into(), path: vec![second] }, ..(*r.h.doc().wires[0]).clone() };
    r.h.run(&Command::PutWire { wire: wire.clone() }).unwrap();
    let made = r.h.run(&Command::Ungroup { assembly: r.root, instance: second }).unwrap();
    let d = r.h.doc();
    assert_eq!(d.assemblies.len(), 2);
    let end = &d.wires.iter().find(|w| w.id == wire.id).unwrap().to;
    assert!(made.contains(&end.instance) && end.path.is_empty() && end.instance != r.finger);
    assert_eq!(d.instance(end.instance).unwrap().0.id, r.root);
    // The first one is as before
    assert_eq!(d.assembly(ids[1]).unwrap().instances.len(), 2);
}

#[test]
fn a_locked_item_stays() {
    let mut r = robot();
    r.h.run(&Command::Lock { ids: vec![r.claw], locked: true }).unwrap();
    let by = Transform::translation([1.0, 0.0, 0.0]);
    let i = (**r.h.doc().instance(r.claw).unwrap().1).clone();
    let other = Source::Component { key: "other".into(), length: None };
    for command in [
        Command::Move { assembly: r.root, instances: vec![r.claw], by, values: HashMap::new() },
        // The claw is joined to the arm
        Command::Move { assembly: r.root, instances: vec![r.arm], by, values: HashMap::new() },
        Command::Delete { ids: vec![r.claw] },
        Command::PutInstance { assembly: r.root, instance: Instance { source: other, ..i.clone() } },
        Command::Batch { label: "B".into(), commands: vec![Command::Move { assembly: r.root, instances: vec![r.claw], by, values: HashMap::new() }] },
    ] {
        assert_eq!(r.h.run(&command).unwrap_err().text(), "\"Claw\" is locked", "{command:?}");
    }
    r.h.run(&Command::Move { assembly: r.root, instances: vec![r.loose, r.finger], by, values: HashMap::new() }).unwrap();
    r.h.run(&Command::PutInstance { assembly: r.root, instance: Instance { color: Some("#ff0000".into()), ..i } }).unwrap();

    // A copy is free, and a locked group protects its content
    let copy = r.h.run(&Command::Duplicate { assembly: r.root, instances: vec![r.claw], by }).unwrap()[0];
    r.h.run(&Command::Delete { ids: vec![copy] }).unwrap();
    let ids = r.h.run(&Command::Group { assembly: r.root, instances: vec![r.claw, r.finger], name: "Hand".into() }).unwrap();
    r.h.run(&Command::Lock { ids: vec![r.claw], locked: false }).unwrap();
    r.h.run(&Command::Lock { ids: vec![ids[0]], locked: true }).unwrap();
    for command in [
        Command::Move { assembly: ids[1], instances: vec![r.finger], by, values: HashMap::new() },
        Command::Delete { ids: vec![r.finger] },
        Command::Ungroup { assembly: r.root, instance: ids[0] },
        Command::Move { assembly: r.root, instances: vec![r.arm], by, values: HashMap::new() },
    ] {
        assert_eq!(r.h.run(&command).unwrap_err().text(), "\"Hand\" is locked", "{command:?}");
    }
    r.h.run(&Command::Lock { ids: vec![ids[0]], locked: false }).unwrap();
    r.h.run(&Command::Ungroup { assembly: r.root, instance: ids[0] }).unwrap();
    // The field is not in the file when it is off
    assert!(!serde_json::to_string(r.h.doc()).unwrap().contains("locked"));
}

#[test]
fn copies_keep_their_joints() {
    let mut r = robot();
    let by = |x: f64| Copies { by: Transform::translation([x, 0.0, 0.0]), ..Default::default() };
    let made = r.h.run(&Command::Copy { assembly: r.root, instances: vec![r.arm, r.claw], copies: vec![by(1000.0), by(2000.0)], join: true }).unwrap();
    assert_eq!(made.len(), 4);
    let d = r.h.doc();
    let a = d.assembly(r.root).unwrap();
    assert_eq!(a.joints.len(), 3 + 4);
    let j = a.joints.iter().find(|j| j.child == made[0]).unwrap();
    assert_eq!((j.parent, j.kind, j.value), (r.base, JointKind::Revolute, 30.0));
    // At every position the copy is beside the first one
    for v in [30.0, -80.0] {
        let p = a.poses(&a.joints.iter().filter(|j| j.kind == JointKind::Revolute).map(|j| (j.id, v)).collect());
        for (old, new, x) in [(r.arm, made[0], 1000.0), (r.claw, made[1], 1000.0), (r.claw, made[3], 2000.0)] {
            assert!(length(sub(p[&new].at, [p[&old].at[0] + x, p[&old].at[1], p[&old].at[2]])) < 1e-6);
        }
    }

    // A mirrored arm turns the other way
    r.h.undo();
    let plane = Plane { point: [0.0, 200.0, 0.0], normal: [0.0, 1.0, 0.0] };
    let poses = r.h.doc().assembly(r.root).unwrap().poses(&HashMap::new());
    let inner = Plane { point: [0.0; 3], normal: [1.0, 0.0, 0.0] };
    let places = [r.arm, r.claw].map(|id| (id, plane.around(&poses[&id], &inner))).into_iter().collect();
    let made = r.h.run(&Command::Copy { assembly: r.root, instances: vec![r.arm, r.claw], copies: vec![Copies { mirror: Some(plane), places, ..Default::default() }], join: true }).unwrap();
    let a = r.h.doc().assembly(r.root).unwrap();
    for v in [30.0, -80.0, 0.0] {
        let p = a.poses(&a.joints.iter().filter(|j| j.kind == JointKind::Revolute).map(|j| (j.id, v)).collect());
        for (old, new) in [(r.arm, made[0]), (r.claw, made[1])] {
            assert!(length(sub(p[&new].at, plane.of(p[&old].at))) < 1e-6, "{v}: {:?} {:?}", p[&new].at, plane.of(p[&old].at));
        }
    }
}

#[test]
fn a_mirrored_part_has_mirrored_steps() {
    let sketch = Sketch::polygon(&[[0.0, 0.0], [80.0, 0.0], [80.0, 20.0], [20.0, 60.0], [0.0, 60.0]]);
    let mut p = Part::plate("Bracket", 10.0, 10.0, 3.0);
    p.features[0].kind = FeatureKind::Extrude { frame: Frame::default(), sketch, depth: 4.0, symmetric: false, mode: Default::default() };
    p.features.push(Feature::new("Holes", FeatureKind::Hole { frame: Frame { origin: [0.0, 0.0, 4.0], ..Frame::default() }, points: vec![[70.0, 10.0]], diameter: 5.0, depth: None, counterbore: None }));
    let m = p.mirrored(&Plane { point: [0.0; 3], normal: [1.0, 0.0, 0.0] }).unwrap();
    m.validate().unwrap();
    let FeatureKind::Extrude { frame, sketch, .. } = &m.features[0].kind else { panic!() };
    assert!(sketch.points.iter().any(|q| length(sub(frame.point([q.x, q.y]), [-20.0, 60.0, 0.0])) < 1e-9));
    let FeatureKind::Hole { frame, points, .. } = &m.features[1].kind else { panic!() };
    assert!(length(sub(frame.point(points[0]), [-70.0, 10.0, 4.0])) < 1e-9 && frame.z == [0.0, 0.0, 1.0]);
}
