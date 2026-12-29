//! Commands, undo and the project folder. Everything uses generated data; nothing needs vendor files, a network or an
//! account.

use frc_model::math::{length, sub};
use frc_model::sketch::ConstraintKind;
use frc_model::*;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

fn temp_dir() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("frc-model-{}", Id::new()));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn add_plate(h: &mut History, name: &str, at: [f64; 3]) -> (Id, Id) {
    let place = Some(Placement { assembly: h.doc().root, transform: Transform::translation(at) });
    let ids = h.run(&Command::PutPart { part: Part::plate(name, 100.0, 50.0, 3.0), place }).unwrap();
    (ids[0], ids[1])
}

fn pose(h: &History, id: Id) -> Transform {
    h.doc().instance(id).unwrap().0.poses(&HashMap::new())[&id]
}

/// A document that uses every kind of entity
fn full() -> History {
    let mut h = History::new(Document::new("Test robot"));
    let root = h.doc().root;
    let (_, a) = add_plate(&mut h, "Base", [0.0; 3]);
    let (_, b) = add_plate(&mut h, "Arm", [100.0, 0.0, 3.0]);
    let joint = Joint { kind: JointKind::Revolute, origin: [100.0, 0.0, 0.0], limits: Some([-10.0, 95.0]), value: 45.0, ..Joint::fixed(a, b) };
    let commands: Vec<Command> = serde_json::from_value(json!([
        { "do": "set_project", "season": 2026 },
        { "do": "put_joint", "assembly": root, "joint": joint },
        { "do": "put_mechanism", "mechanism": { "name": "Shoulder", "motor": "neo", "motors": 2, "ratio": 60.0, "type": "arm",
            "cg_distance_mm": 400.0, "load_kg": 3.5, "from_deg": -10.0, "to_deg": 95.0, "joint": joint.id } },
        { "do": "put_wire", "wire": { "name": "Power", "from": { "instance": a }, "to": { "instance": b, "port": "V+" }, "awg": 12 } },
        { "do": "put_note", "note": { "name": "Weight", "text": "Below 50 kg", "source": "Team" } }
    ])).unwrap();
    h.run(&Command::Batch { label: "Setup".into(), commands }).unwrap();
    h
}

#[test]
fn undo_and_redo_restore_the_exact_state() {
    let mut h = full();
    let last = h.doc().clone();
    let steps = h.labels().0.len();
    assert_eq!(steps, 3, "a batch is one step");
    while h.undo().is_some() {}
    assert!(h.doc().parts.is_empty());
    for _ in 0..steps {
        h.redo().unwrap();
    }
    assert_eq!(h.doc(), &last);
    h.undo();
    add_plate(&mut h, "New", [0.0; 3]);
    assert!(h.redo().is_none(), "a new command clears the redo list");
}

#[test]
fn a_failed_command_changes_nothing() {
    let mut h = full();
    let (before, revision) = (h.doc().clone(), h.revision());
    let good = Command::PutNote { note: serde_json::from_value(json!({ "name": "n" })).unwrap() };
    let missing = Command::Rename { id: Id::new(), name: "x".into() };
    assert!(h.run(&Command::Batch { label: "b".into(), commands: vec![good, missing] }).is_err());
    assert!(h.run(&Command::Rename { id: h.doc().parts[0].id, name: " ".into() }).is_err());
    assert!(h.run(&Command::Delete { ids: vec![h.doc().root] }).is_err());
    assert_eq!((h.doc(), h.revision()), (&before, revision));
}

#[test]
fn a_command_that_changes_nothing_is_not_a_step() {
    let mut h = full();
    let steps = h.labels().0.len();
    let part = h.doc().parts[0].clone();
    h.run(&Command::Rename { id: part.id, name: part.name.clone() }).unwrap();
    assert_eq!(h.labels().0.len(), steps);
}

#[test]
fn deleting_a_part_deletes_its_uses() {
    let mut h = full();
    let part = h.doc().parts[0].id;
    let arm = h.doc().assemblies[0].instances[1].id;
    let at = pose(&h, arm);
    h.run(&Command::Delete { ids: vec![part] }).unwrap();
    let robot = &h.doc().assemblies[0];
    assert_eq!((robot.instances.len(), robot.joints.len(), h.doc().wires.len()), (1, 0, 0));
    assert_eq!(h.doc().mechanisms[0].joint, None);
    assert!(length(sub(pose(&h, arm).at, at.at)) < 1e-9, "the other part stays where it was");
    h.undo();
    assert_eq!(h.doc().wires.len(), 1);
}

#[test]
fn a_move_takes_joined_parts_along() {
    let mut h = full();
    let root = h.doc().root;
    let (base, arm) = (h.doc().assemblies[0].instances[0].id, h.doc().assemblies[0].instances[1].id);
    let before = (pose(&h, base), pose(&h, arm));
    let by = Transform { at: [5.0, -7.0, 20.0], ..Transform::turn([0.0, 0.0, 1.0], 1.0) };
    // The arm is also in the list; it must not move twice
    h.run(&Command::Move { assembly: root, instances: vec![arm, base], by, values: HashMap::new() }).unwrap();
    for (id, old) in [(base, before.0), (arm, before.1)] {
        assert!(length(sub(pose(&h, id).at, by.then_local(&old).at)) < 1e-9);
    }
    // Only the arm, with its joint at 45 degrees
    let old = pose(&h, arm);
    h.run(&Command::Move { assembly: root, instances: vec![arm], by: Transform::translation([0.0, 0.0, 9.0]), values: HashMap::new() }).unwrap();
    assert!(length(sub(pose(&h, arm).at, [old.at[0], old.at[1], old.at[2] + 9.0])) < 1e-9);
}

#[test]
fn a_mate_puts_faces_together() {
    let mut h = History::new(Document::new("R"));
    let root = h.doc().root;
    let (_, a) = add_plate(&mut h, "A", [10.0, 20.0, 30.0]);
    let (_, b) = add_plate(&mut h, "B", [500.0, 0.0, 0.0]);
    // Bottom of B on the top of A
    let mate = Command::Mate {
        assembly: root, instance: b, frame: Frame::on([0.0; 3], [0.0, 0.0, -1.0]), to: a,
        to_frame: Frame::on([0.0, 0.0, 3.0], [0.0, 0.0, 1.0]), offset: 0.0, turn: 0.0, flip: false, join: true, values: HashMap::new(),
    };
    h.run(&mate).unwrap();
    let t = pose(&h, b);
    assert!(length(sub(t.at, [10.0, 20.0, 33.0])) < 1e-9, "{t:?}");
    assert!(length(sub(t.direction([0.0, 0.0, 1.0]), [0.0, 0.0, 1.0])) < 1e-9);
    assert_eq!(h.doc().assemblies[0].joints.len(), 1);
    // A now carries B, so it cannot be put on B
    let back = Command::Mate {
        assembly: root, instance: a, frame: Frame::default(), to: b, to_frame: Frame::default(), offset: 0.0, turn: 0.0, flip: false, join: false, values: HashMap::new(),
    };
    assert!(h.run(&back).is_err());
}

#[test]
fn nothing_jumps_when_a_joint_comes_or_goes() {
    let mut h = History::new(Document::new("R"));
    let root = h.doc().root;
    let place = |n: f64| [0.0, 200.0 * n, 0.0];
    let ids: Vec<Id> = (0..4).map(|n| add_plate(&mut h, &format!("P{n}"), place(n as f64)).1).collect();
    let slider = |parent, child, value| Joint { kind: JointKind::Slider, axis: [0.0, 0.0, 1.0], value, ..Joint::fixed(parent, child) };
    // The carriage stands at 300 mm, and a second stage follows with one half
    let lift = slider(ids[0], ids[1], 0.0);
    let second = Joint { follows: Some(Follow { joint: lift.id, ratio: 0.5 }), ..slider(ids[0], ids[2], 0.0) };
    for joint in [lift.clone(), second.clone(), Joint { value: 300.0, ..lift.clone() }] {
        h.run(&Command::PutJoint { assembly: root, joint }).unwrap();
    }
    let z = |h: &History, n: usize| pose(h, ids[n]).at[2];
    assert_eq!([z(&h, 1), z(&h, 2), z(&h, 3)], [300.0, 150.0, 0.0]);
    // A joint on the raised carriage, and without it again
    let fixed = Joint::fixed(ids[1], ids[3]);
    h.run(&Command::PutJoint { assembly: root, joint: fixed.clone() }).unwrap();
    assert!(z(&h, 3).abs() < 1e-9);
    h.run(&Command::DeleteJoint { assembly: root, joint: fixed.id }).unwrap();
    assert!(z(&h, 3).abs() < 1e-9);
    // On the top of the carriage, also while the window shows the carriage at another height
    let mate = |values| Command::Mate {
        assembly: root, instance: ids[3], frame: Frame::on([0.0; 3], [0.0, 0.0, -1.0]), to: ids[1],
        to_frame: Frame::on([0.0, 0.0, 3.0], [0.0, 0.0, 1.0]), offset: 0.0, turn: 0.0, flip: false, join: true, values,
    };
    for values in [HashMap::new(), HashMap::from([(lift.id, 120.0)])] {
        h.run(&mate(values)).unwrap();
        assert!((z(&h, 3) - 303.0).abs() < 1e-9, "{}", z(&h, 3));
    }
    // A move at the shown height is a move at every height
    let up = Command::Move { assembly: root, instances: vec![ids[1]], by: Transform::translation([0.0, 0.0, 10.0]), values: HashMap::from([(lift.id, 120.0)]) };
    h.run(&up).unwrap();
    assert!((z(&h, 1) - 310.0).abs() < 1e-9 && (z(&h, 3) - 313.0).abs() < 1e-9);
    // Without its leader the second stage stays where it is
    h.run(&Command::DeleteJoint { assembly: root, joint: lift.id }).unwrap();
    assert!((z(&h, 1) - 310.0).abs() < 1e-9 && (z(&h, 2) - 150.0).abs() < 1e-9);
    // A part that a mechanism moves can be joined to another one
    let mut h = full();
    let robot = h.doc().assemblies[0].clone();
    let (_, extra) = add_plate(&mut h, "Extra", [0.0; 3]);
    let arm = robot.instances[1].id;
    let mate = Command::Mate {
        assembly: robot.id, instance: arm, frame: Frame::default(), to: extra, to_frame: Frame::default(), offset: 0.0, turn: 0.0, flip: false, join: true, values: HashMap::new(),
    };
    h.run(&mate).unwrap();
    assert_eq!(h.doc().mechanisms[0].joint, None);
}

#[test]
fn a_copy_has_its_own_joints_and_no_can_id() {
    let mut h = full();
    let root = h.doc().root;
    let mut arm = (*h.doc().assemblies[0].instances[1]).clone();
    arm.electrical = Some(Electrical { can_id: Some(4), ..Default::default() });
    h.run(&Command::PutInstance { assembly: root, instance: arm.clone() }).unwrap();
    let ids = h.doc().assemblies[0].instances.iter().map(|i| i.id).collect();
    let new = h.run(&Command::Duplicate { assembly: root, instances: ids, by: Transform::translation([0.0, 300.0, 0.0]) }).unwrap();
    assert_eq!(h.doc().assemblies[0].joints.len(), 2);
    let (old, copy) = (pose(&h, arm.id), pose(&h, new[1]));
    assert!(length(sub(copy.at, [old.at[0], old.at[1] + 300.0, old.at[2]])) < 1e-9);
    assert_eq!(h.doc().instance(new[1]).unwrap().1.electrical.as_ref().unwrap().can_id, None);
}

#[test]
fn copied_items_go_into_another_project() {
    let mut h = full();
    let root = h.doc().root;
    let ids: Vec<Id> = h.doc().assemblies[0].instances.iter().map(|i| i.id).collect();
    let (arm, arm_pose) = (ids[1], pose(&h, ids[1]));
    // A group with the base in it is copied together with the group
    let group = Assembly { instances: vec![h.doc().assemblies[0].instances[0].clone()], ..Assembly::new("Group") };
    let mut group = group;
    std::sync::Arc::make_mut(&mut group.instances[0]).id = Id::new();
    let placed = h.run(&Command::PutAssembly { assembly: group, place: Some(Placement { assembly: root, transform: Transform::default() }) }).unwrap();
    let clip = Clip::of(h.doc(), root, &[ids[0], arm, placed[1]]).unwrap();
    let clip: Clip = serde_json::from_str(&serde_json::to_string(&clip).unwrap()).unwrap();

    // In the same project the parts are used again
    let paste = |h: &mut History| {
        let assembly = h.doc().root;
        h.run(&Command::Paste { assembly, clip: clip.clone(), by: Transform::translation([0.0, 200.0, 0.0]) }).unwrap()
    };
    let new = paste(&mut h);
    assert_eq!((h.doc().parts.len(), h.doc().assemblies.len(), h.doc().assemblies[0].joints.len()), (2, 2, 2));
    let copy = pose(&h, new[1]);
    assert!(length(sub(copy.at, [arm_pose.at[0], arm_pose.at[1] + 200.0, arm_pose.at[2]])) < 1e-9);

    // Another project gets them; the second time nothing is there twice
    let mut other = History::new(Document::new("Other"));
    paste(&mut other);
    paste(&mut other);
    assert_eq!((other.doc().parts.len(), other.doc().assemblies.len(), other.doc().assemblies[0].instances.len()), (2, 2, 6));
    // A part that was changed there stays as it is, and the copy brings its own
    let mut part = (**other.doc().parts.iter().find(|p| p.name == "Base").unwrap()).clone();
    part.name = "Our base".into();
    other.run(&Command::PutPart { part, place: None }).unwrap();
    paste(&mut other);
    assert_eq!((other.doc().parts.len(), other.doc().assemblies.len()), (3, 3));
    assert!(other.doc().parts.iter().any(|p| p.name == "Our base") && other.doc().parts.iter().any(|p| p.name == "Base"));
}

#[test]
fn many_items_are_hidden_in_one_step() {
    let mut h = full();
    let ids: Vec<Id> = h.doc().assemblies[0].instances.iter().map(|i| i.id).collect();
    let steps = h.labels().0.len();
    h.run(&Command::Hide { ids, hidden: true }).unwrap();
    assert!(h.doc().assemblies[0].instances.iter().all(|i| i.hidden));
    assert_eq!(h.labels().0.len(), steps + 1);
    h.undo();
    assert!(h.doc().assemblies[0].instances.iter().all(|i| !i.hidden));
}

#[test]
fn a_changed_dimension_is_solved() {
    let mut h = History::new(Document::new("R"));
    let (part, _) = add_plate(&mut h, "A", [0.0; 3]);
    let mut feature = h.doc().part(part).unwrap().features[0].clone();
    let sketch = feature.kind.sketch_mut().unwrap();
    let ConstraintKind::Length { value, .. } = &mut sketch.constraints.iter_mut().find(|c| matches!(c.kind, ConstraintKind::Length { .. })).unwrap().kind
    else { unreachable!() };
    *value = 240.0;
    h.run(&Command::PutFeature { part, feature, at: None }).unwrap();
    let mut saved = h.doc().part(part).unwrap().features[0].clone();
    let xs: Vec<f64> = saved.kind.sketch_mut().unwrap().points.iter().map(|p| p.x).collect();
    assert_eq!(xs, [0.0, 240.0, 240.0, 0.0]);
}

#[test]
fn an_assembly_cannot_contain_itself() {
    let mut h = History::new(Document::new("R"));
    let root = h.doc().root;
    let arm = Assembly::new("Arm");
    let place = Some(Placement { assembly: root, transform: Transform::default() });
    h.run(&Command::PutAssembly { assembly: arm.clone(), place }).unwrap();
    let loop_back = Instance::new("loop", Source::Assembly { id: root }, Transform::default());
    let e = h.run(&Command::PutInstance { assembly: arm.id, instance: loop_back }).unwrap_err();
    assert!(e.to_string().contains("contains itself"));
}

#[test]
fn save_and_load_give_the_same_document() {
    let h = full();
    let dir = temp_dir().join("robot.frcdesign");
    save(h.doc(), &dir).unwrap();
    let loaded = load(&dir).unwrap();
    assert_eq!(&loaded.document, h.doc());
    assert_eq!((loaded.recovered, loaded.migrated_from), (false, None));
    // The same document gives the same bytes
    let text = fs::read_to_string(dir.join("project.json")).unwrap();
    save(&loaded.document, &dir).unwrap();
    assert_eq!(fs::read_to_string(dir.join("project.json")).unwrap(), text);
}

fn change_json(path: &Path, f: impl Fn(&mut Value)) {
    let mut v: Value = serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap();
    f(&mut v);
    fs::write(path, v.to_string()).unwrap();
}

#[test]
fn unknown_fields_survive() {
    let h = full();
    let dir = temp_dir();
    save(h.doc(), &dir).unwrap();
    change_json(&dir.join("project.json"), |v| v["future"] = json!({ "a": 1 }));
    let robot = dir.join(format!("assemblies/{}.json", h.doc().root));
    change_json(&robot, |v| v["instances"][0]["future"] = json!("x"));
    let loaded = load(&dir).unwrap().document;
    save(&loaded, &dir).unwrap();
    for (path, pointer) in [(dir.join("project.json"), "/future/a"), (robot, "/instances/0/future")] {
        let v: Value = serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap();
        assert!(v.pointer(pointer).is_some(), "{pointer}");
    }
}

#[test]
fn a_newer_format_is_not_touched() {
    let dir = temp_dir();
    save(full().doc(), &dir).unwrap();
    change_json(&dir.join("project.json"), |v| v["format"] = json!(FORMAT + 1));
    let text = fs::read_to_string(dir.join("project.json")).unwrap();
    assert!(matches!(load(&dir), Err(Error::NewerFormat { .. })));
    assert!(matches!(save(&Document::new("x"), &dir), Err(Error::NewerFormat { .. })));
    assert_eq!(fs::read_to_string(dir.join("project.json")).unwrap(), text);
}

#[test]
fn format_2_is_migrated_and_backed_up() {
    let dir = temp_dir();
    let id = Id::new();
    fs::create_dir_all(dir.join("parts")).unwrap();
    let project = json!({ "format": 2, "units": "mm", "parts": [id], "team": 1 }).to_string();
    let part = json!({ "id": id, "name": "Gusset", "kind": "plate", "plate": { "width_mm": 80.0, "height_mm": 40.0, "thickness_mm": 6.35 }, "color": "#112233" });
    fs::write(dir.join("project.json"), &project).unwrap();
    fs::write(dir.join(format!("parts/{id}.json")), part.to_string()).unwrap();

    let loaded = load(&dir).unwrap();
    assert_eq!(loaded.migrated_from, Some(2));
    assert_eq!(fs::read_to_string(dir.join("project.json")).unwrap(), project, "opening does not write");
    let doc = loaded.document;
    assert_eq!((&*doc.parts[0].name, doc.assemblies[0].instances.len()), ("Gusset", 1));
    assert!(matches!(&doc.parts[0].features[0].kind, FeatureKind::Extrude { depth, .. } if *depth == 6.35));

    save(&doc, &dir).unwrap();
    assert_eq!(load(&dir).unwrap().document, doc);
    assert_eq!(fs::read_to_string(dir.join(".local/backup-format-2/project.json")).unwrap(), project);
    assert!(dir.join(format!(".local/backup-format-2/parts/{id}.json")).exists());
}

#[test]
fn damaged_files_are_errors() {
    let dir = temp_dir();
    let h = full();
    save(h.doc(), &dir).unwrap();
    let part = dir.join(format!("parts/{}.json", h.doc().parts[0].id));
    let good = fs::read_to_string(&part).unwrap();
    for bad in ["", "{", "{}", "[]", &good.replace("100.0", "\"x\"")] {
        fs::write(&part, bad).unwrap();
        assert!(load(&dir).is_err(), "{bad:.20}");
    }
    fs::remove_file(&part).unwrap();
    assert!(load(&dir).is_err());
}
