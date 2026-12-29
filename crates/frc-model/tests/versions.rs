//! Compare, merge and packs of a project

use frc_model::compare::{self, What};
use frc_model::merge::{Merged, Notice, Reason, Side, merge};
use frc_model::*;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

fn run(doc: &Document, command: Command) -> Document {
    command.apply(doc).unwrap_or_else(|e| panic!("{e}: {command:?}")).0
}

fn box_of(name: &str) -> Source {
    Source::Component { key: name.into(), length: None }
}

fn place(doc: &Document, name: &str, x: f64) -> (Document, Id) {
    let instance = Instance::new(name, box_of("box"), Transform::translation([x, 0.0, 0.0]));
    let id = instance.id;
    (run(doc, Command::PutInstance { assembly: doc.root, instance }), id)
}

fn join(doc: &Document, parent: Id, child: Id) -> Document {
    run(doc, Command::PutJoint { assembly: doc.root, joint: Joint::fixed(parent, child) })
}

fn shift(doc: &Document, id: Id, x: f64) -> Document {
    run(doc, Command::Move { assembly: doc.root, instances: vec![id], by: Transform::translation([x, 0.0, 0.0]), values: HashMap::new() })
}

fn rename(doc: &Document, id: Id, name: &str) -> Document {
    run(doc, Command::Rename { id, name: name.into() })
}

fn delete(doc: &Document, id: Id) -> Document {
    run(doc, Command::Delete { ids: vec![id] })
}

fn three(base: &Document, ours: &Document, theirs: &Document) -> Merged {
    merge(Some(base), ours, theirs, &BTreeMap::new()).unwrap()
}

/// All conflicts to one side
fn all(base: &Document, ours: &Document, theirs: &Document, side: Side) -> Merged {
    let mut choices = BTreeMap::new();
    for _ in 0..20 {
        let m = merge(Some(base), ours, theirs, &choices).unwrap();
        if m.conflicts.iter().all(|c| c.chosen.is_some()) {
            return m;
        }
        choices.extend(m.conflicts.iter().map(|c| (c.key.clone(), side)));
    }
    panic!("the conflicts do not end");
}

#[test]
fn a_pack_has_the_complete_project() {
    let (doc, id) = place(&Document::new("Robot"), "a", 5.0);
    let mut doc = run(&doc, Command::PutPart { part: Part::plate("p", 10.0, 20.0, 3.0), place: Some(Placement { assembly: doc.root, transform: Transform::default() }) });
    doc.extra.insert("future".into(), serde_json::json!({ "x": 1 }));
    let data = pack(&doc).unwrap();
    assert_eq!(unpack(&data).unwrap(), doc);
    assert_eq!(pack(&doc).unwrap(), data, "the same project gives the same pack");
    assert!(unpack(&data[..data.len() / 2]).is_err());
    assert!(unpack(b"no pack").is_err());
    assert!(compare::same(&doc, &unpack(&data).unwrap()) && !compare::same(&doc, &delete(&doc, id)));

    // Assemblies in assemblies without an end would use up the stack
    let mut deep = Document::new("Deep");
    let mut last = deep.root;
    for _ in 0..5000 {
        let a = Assembly::new("a");
        let holder = deep.assemblies.iter_mut().find(|x| x.id == last).unwrap();
        Arc::make_mut(holder).instances.push(Arc::new(Instance::new("i", Source::Assembly { id: a.id }, Transform::default())));
        last = a.id;
        deep.assemblies.push(Arc::new(a));
    }
    assert!(deep.validate().unwrap_err().to_string().contains("too deep"));
}

#[test]
fn a_comparison_names_what_a_person_changed() {
    let (doc, base) = place(&Document::new("Robot"), "Base", 0.0);
    let (doc, arm) = place(&doc, "Arm", 100.0);
    let doc = run(&doc, Command::PutPart { part: Part::plate("Plate", 100.0, 50.0, 3.0), place: None });
    let plate = doc.parts[0].clone();
    let joint = Joint { kind: JointKind::Revolute, limits: Some([0.0, 90.0]), ..Joint::fixed(base, arm) };
    let a = run(&doc, Command::PutJoint { assembly: doc.root, joint: joint.clone() });

    let mut feature = plate.features[0].clone();
    let mut kind = serde_json::to_value(&feature.kind).unwrap();
    let field = kind.as_object().unwrap().iter().find(|(_, v)| v.is_number()).map(|(k, _)| k.clone());
    if let Some(f) = &field {
        kind[f] = 7.5.into();
        feature.kind = serde_json::from_value(kind).unwrap();
    }
    let b = shift(&a, arm, 25.0);
    let b = run(&b, Command::PutJoint { assembly: b.root, joint: Joint { limits: Some([0.0, 120.0]), ..joint.clone() } });
    let b = run(&b, Command::PutFeature { part: plate.id, feature: feature.clone(), at: None });
    let (b, new) = place(&b, "New", 1.0);
    let b = run(&b, Command::PutNote { note: Note { id: Id::new(), name: "Rule".into(), text: "R103".into(), source: String::new(), extra: Default::default() } });

    let changes = compare::compare(&a, &b);
    let of = |name: &str| changes.iter().find(|c| c.name == name).unwrap_or_else(|| panic!("{name} is not in {changes:#?}"));
    let moved = &of("Arm").details[0];
    assert_eq!((moved.field.as_str(), moved.to.as_f64().unwrap().round(), moved.unit), ("moved", 25.0, "mm"));
    assert_eq!((of("New").what, of("New").id), (What::Added, Some(new)));
    let limit = &of("Arm → Base");
    assert_eq!((limit.kind, limit.id, limit.details.len()), ("joint", Some(joint.id), 1));
    assert_eq!((limit.details[0].field.as_str(), limit.details[0].to.as_f64(), limit.details[0].unit), ("highest", Some(120.0), "deg"));
    let step = &of("Plate").details[0];
    assert_eq!((step.step.as_deref(), step.to.as_f64()), (Some(&*feature.name), Some(7.5)));
    assert_eq!(of("Rule").kind, "note");
    assert_eq!(changes.len(), 5, "{changes:#?}");
    assert!(compare::compare(&b, &a).iter().any(|c| c.name == "New" && c.what == What::Removed));

    // Rounding of a calculation is not a change
    let mut back = b.clone();
    let turn = |d: &Document, angle| {
        let by = Transform::turn_about([3.0, 7.0, 0.0], [0.0, 0.6, 0.8], angle);
        run(d, Command::Move { assembly: d.root, instances: vec![base], by, values: HashMap::new() })
    };
    for _ in 0..20 {
        back = turn(&turn(&back, 0.7), -0.7);
    }
    assert_ne!(back, b);
    assert_eq!(compare::compare(&b, &back), []);
}

#[test]
fn changes_of_different_items_go_together() {
    let (doc, a) = place(&Document::new("Robot"), "a", 0.0);
    let (doc, b) = place(&doc, "b", 100.0);
    let ours = shift(&doc, a, 10.0);
    let (theirs, c) = place(&rename(&doc, b, "wheel"), "c", 200.0);
    let m = three(&doc, &ours, &theirs);
    assert!(m.conflicts.is_empty() && m.notices.is_empty());
    assert_eq!(m.theirs.len(), 2);
    assert_eq!(m.document.instance(a).unwrap().1.transform.at, [10.0, 0.0, 0.0]);
    assert_eq!(m.document.instance(b).unwrap().1.name, "wheel");
    assert!(m.document.instance(c).is_some());
}

#[test]
fn the_same_item_is_a_question() {
    let (doc, a) = place(&Document::new("Robot"), "a", 0.0);
    let (ours, theirs) = (shift(&doc, a, 10.0), rename(&doc, a, "wheel"));
    let m = three(&doc, &ours, &theirs);
    assert_eq!((m.conflicts.len(), m.conflicts[0].reason, m.conflicts[0].chosen), (1, Reason::Both, None));
    assert_eq!((m.conflicts[0].ours[0].details[0].field.as_str(), m.conflicts[0].theirs[0].details[0].field.as_str()), ("moved", "name"));
    assert_eq!(all(&doc, &ours, &theirs, Side::Ours).document, ours);
    assert_eq!(all(&doc, &ours, &theirs, Side::Theirs).document, theirs);
    // The same change is no question
    assert!(three(&doc, &ours, &shift(&doc, a, 10.0)).conflicts.is_empty());
}

#[test]
fn nothing_that_is_used_gets_lost() {
    let doc = Document::new("Robot");
    let root = Placement { assembly: doc.root, transform: Transform::default() };
    let doc = run(&doc, Command::PutPart { part: Part::plate("Plate", 100.0, 50.0, 3.0), place: Some(root) });
    let plate = doc.parts[0].id;
    let (doc, motor) = place(&doc, "Motor", 50.0);

    // One deletes the part, the other uses it once more
    let ours = delete(&doc, plate);
    let second = Instance::new("Second", Source::Part { id: plate }, Transform::default());
    let theirs = run(&doc, Command::PutInstance { assembly: doc.root, instance: second.clone() });
    let m = three(&doc, &ours, &theirs);
    assert!(m.conflicts.is_empty() && m.document.part(plate).is_some() && m.document.instance(second.id).is_some());
    assert!(m.notices.iter().any(|n| n.notice == Notice::Kept && n.name == "Plate" && n.kind == "part"), "{:?}", m.notices);

    // One deletes a device, the other gives it a wire
    let (doc, breaker) = place(&doc, "Breaker", 0.0);
    let wire = Wire {
        id: Id::new(), name: "W".into(), from: WireEnd { instance: motor, ..Default::default() }, to: WireEnd { instance: breaker, ..Default::default() }, awg: None,
        breaker_a: None, length_mm: None, kind: Default::default(), channel: None, auto: false, extra: Default::default(),
    };
    let m = three(&doc, &delete(&doc, motor), &run(&doc, Command::PutWire { wire }));
    assert!(m.document.instance(motor).is_some() && m.document.wires.len() == 1);

    // A choice for an item brings back its joint, which was deleted only with it
    let plate_at = doc.assembly(doc.root).unwrap().instances[0].id;
    let doc = join(&doc, plate_at, motor);
    let m = all(&doc, &delete(&doc, motor), &rename(&doc, motor, "Kraken"), Side::Theirs);
    assert_eq!(m.document.assembly(doc.root).unwrap().joints.len(), 1);
    let m = all(&doc, &delete(&doc, motor), &rename(&doc, motor, "Kraken"), Side::Ours);
    assert!(m.document.instance(motor).is_none() && m.document.assembly(doc.root).unwrap().joints.is_empty());
}

#[test]
fn a_circle_of_both_sides_is_one_question() {
    let (doc, a) = place(&Document::new("Robot"), "a", 0.0);
    let (doc, b) = place(&doc, "b", 100.0);
    let (ours, theirs) = (join(&doc, a, b), join(&doc, b, a));
    let m = three(&doc, &ours, &theirs);
    assert_eq!((m.conflicts.len(), m.conflicts[0].reason), (1, Reason::Circle));
    assert_eq!((m.conflicts[0].ours.len(), m.conflicts[0].theirs.len()), (1, 1));
    assert_eq!(all(&doc, &ours, &theirs, Side::Theirs).document.assembly(doc.root).unwrap().joints[0].child, a);

    // Both joined the same item to another one: the question is about its one joint
    let (doc, c) = place(&doc, "c", 200.0);
    let m = three(&doc, &join(&doc, a, c), &join(&doc, b, c));
    assert_eq!((m.conflicts.len(), m.conflicts[0].reason), (1, Reason::Both));

    // Two assemblies, each put into the other one
    let (x, y) = (Assembly::new("x"), Assembly::new("y"));
    let doc = [&x, &y].iter().fold(doc, |d, a| run(&d, Command::PutAssembly { assembly: (*a).clone(), place: None }));
    let into = |owner: &Assembly, inner: &Assembly| run(&doc, Command::PutInstance { assembly: owner.id, instance: Instance::new("i", Source::Assembly { id: inner.id }, Transform::default()) });
    let m = three(&doc, &into(&x, &y), &into(&y, &x));
    assert_eq!((m.conflicts.len(), m.conflicts[0].reason), (1, Reason::Circle));
}

#[test]
fn a_link_to_a_deleted_joint_is_released() {
    let (doc, a) = place(&Document::new("Robot"), "a", 0.0);
    let (doc, b) = place(&doc, "b", 0.0);
    let (doc, c) = place(&doc, "c", 0.0);
    let slider = |child| Joint { kind: JointKind::Slider, ..Joint::fixed(a, child) };
    let first = Joint { value: 100.0, ..slider(b) };
    let doc = run(&doc, Command::PutJoint { assembly: doc.root, joint: first.clone() });
    let ours = run(&doc, Command::DeleteJoint { assembly: doc.root, joint: first.id });
    let follower = Joint { follows: Some(Follow { joint: first.id, ratio: 0.5 }), ..slider(c) };
    let theirs = run(&doc, Command::PutJoint { assembly: doc.root, joint: follower });
    let m = three(&doc, &ours, &theirs);
    let joints = &m.document.assembly(doc.root).unwrap().joints;
    assert_eq!((joints.len(), joints[0].follows, joints[0].value), (1, None, 50.0));
    assert!(m.notices.iter().any(|n| n.notice == Notice::JointGone), "{:?}", m.notices);
}

#[test]
fn two_copies_without_a_common_version_keep_everything() {
    let (doc, a) = place(&Document::new("Robot"), "a", 0.0);
    let (ours, x) = place(&doc, "x", 1.0);
    let (theirs, y) = place(&shift(&doc, a, 5.0), "y", 2.0);
    let m = merge(None, &ours, &theirs, &BTreeMap::new()).unwrap();
    assert_eq!(m.conflicts.len(), 1);
    assert!(m.document.instance(x).is_some() && m.document.instance(y).is_some());
    assert!(merge(None, &ours, &Document::new("Other"), &BTreeMap::new()).is_err());
}

struct Random(u64);

impl Random {
    fn next(&mut self, below: usize) -> usize {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.0 >> 33) as usize) % below.max(1)
    }

    fn of<T: Copy>(&mut self, list: &[T]) -> Option<T> {
        (!list.is_empty()).then(|| list[self.next(list.len())])
    }
}

/// One change that a person could make. A change that is refused does nothing.
/// `linked` makes mostly joints and nested assemblies, which can make circles.
fn random_change(doc: &Document, r: &mut Random, linked: bool) -> Document {
    let assembly = doc.assemblies[r.next(doc.assemblies.len())].clone();
    let here: Vec<Id> = assembly.instances.iter().map(|i| i.id).collect();
    let all: Vec<Id> = doc.assemblies.iter().flat_map(|a| a.instances.iter().map(|i| i.id)).collect();
    let joints: Vec<Id> = assembly.joints.iter().map(|j| j.id).collect();
    let parts: Vec<Id> = doc.parts.iter().map(|p| p.id).collect();
    let assemblies: Vec<Id> = doc.assemblies.iter().map(|a| a.id).filter(|a| *a != doc.root).collect();
    let by = Transform::translation([r.next(100) as f64, 0.0, 0.0]);
    let on = Placement { assembly: assembly.id, transform: by };
    let command = (|| {
        Some(match if linked { r.of(&[1, 3, 3, 6, 7, 6, 7, 8, 9, 9, 10])? } else { r.next(17) } {
            0 => Command::PutPart { part: Part::plate("part", 10.0 + r.next(50) as f64, 20.0, 3.0), place: Some(on) },
            1 => Command::PutAssembly { assembly: Assembly::new("group"), place: Some(on) },
            2 => Command::PutInstance { assembly: assembly.id, instance: Instance::new("part", Source::Part { id: r.of(&parts)? }, by) },
            3 => Command::PutInstance { assembly: assembly.id, instance: Instance::new("group", Source::Assembly { id: r.of(&assemblies)? }, by) },
            4 | 5 => Command::Move { assembly: assembly.id, instances: vec![r.of(&here)?], by, values: HashMap::new() },
            6 | 7 => Command::PutJoint { assembly: assembly.id, joint: Joint::fixed(r.of(&here)?, r.of(&here)?) },
            8 => {
                let follows = r.of(&joints).filter(|_| r.next(2) == 0).map(|joint| Follow { joint, ratio: 0.5 });
                let value = r.next(40) as f64;
                Command::PutJoint { assembly: assembly.id, joint: Joint { kind: JointKind::Slider, value, follows, ..Joint::fixed(r.of(&here)?, r.of(&here)?) } }
            }
            9 => {
                let joint = Joint { follows: Some(Follow { joint: r.of(&joints)?, ratio: 2.0 }), ..assembly.joints[r.next(joints.len())].clone() };
                Command::PutJoint { assembly: assembly.id, joint }
            }
            10 => Command::DeleteJoint { assembly: assembly.id, joint: r.of(&joints)? },
            11 => Command::Delete { ids: vec![r.of(&all)?] },
            12 => Command::Delete { ids: vec![r.of(&[parts, assemblies].concat())?] },
            13 => Command::Rename { id: r.of(&[parts, all, assemblies].concat())?, name: format!("name {}", r.next(100)) },
            14 => {
                let end = |r: &mut Random| Some(WireEnd { instance: r.of(&all)?, ..Default::default() });
                Command::PutWire { wire: Wire { id: Id::new(), name: "wire".into(), from: end(r)?, to: end(r)?, awg: Some(12), breaker_a: None, length_mm: None, kind: Default::default(), channel: None, auto: false, extra: Default::default() } }
            }
            15 => Command::PutMechanism {
                mechanism: Mechanism {
                    id: Id::new(), name: "m".into(), motor: "x".into(), motors: 1, ratio: 5.0, efficiency: 0.9, current_limit_a: 40.0, joint: r.of(&joints),
                    kind: MechanismKind::Flywheel { inertia_kg_m2: 0.01, target_rpm: 3000.0 }, extra: Default::default(),
                },
            },
            _ => Command::SetProject { name: Some(format!("Robot {}", r.next(5))), season: Some(Some(2020 + r.next(5) as u16)) },
        })
    })();
    command.and_then(|c| c.apply(doc).ok()).map_or_else(|| doc.clone(), |(d, _)| d)
}

#[test]
fn random_work_of_two_people_always_gives_a_valid_project() {
    let (mut conflicts, mut circles, mut kept) = (0, 0, 0);
    for seed in 0..3000 {
        let (mut r, linked) = (Random(seed * 7919 + 1), seed % 3 == 0);
        let work = |doc: &Document, steps: usize, r: &mut Random| (0..steps).fold(doc.clone(), |d, _| random_change(&d, r, linked));
        let base = work(&Document::new("Robot"), if linked { 12 } else { 30 }, &mut r);
        let steps = 1 + r.next(12);
        let (ours, theirs) = (work(&base, steps, &mut r), work(&base, steps, &mut r));

        assert!(compare::same(&three(&base, &ours, &base).document, &ours), "seed {seed}: only our work");
        assert!(compare::same(&three(&base, &base, &theirs).document, &theirs), "seed {seed}: only their work");
        assert!(three(&base, &ours, &ours).conflicts.is_empty());

        let (mut choices, mut opposite) = (BTreeMap::new(), BTreeMap::new());
        let m = loop {
            // `merge` validates the document
            let m = merge(Some(&base), &ours, &theirs, &choices).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
            let open: Vec<_> = m.conflicts.iter().filter(|c| c.chosen.is_none()).collect();
            if open.is_empty() {
                break m;
            }
            for c in open {
                let side = if r.next(2) == 0 { Side::Ours } else { Side::Theirs };
                choices.insert(c.key.clone(), side);
                opposite.insert(c.key.clone(), if side == Side::Ours { Side::Theirs } else { Side::Ours });
            }
        };
        conflicts += m.conflicts.len();
        let circle = m.conflicts.iter().any(|c| c.reason == Reason::Circle);
        circles += circle as usize;
        kept += m.notices.len();

        // New work of both is there if there was no question about it
        let asked: Vec<Id> = m.conflicts.iter().flat_map(|c| c.ours.iter().chain(&c.theirs)).filter_map(|c| c.id).collect();
        let has = |id: Id| m.document.part(id).is_some() || m.document.instance(id).is_some() || m.document.wires.iter().any(|w| w.id == id);
        for side in [&ours, &theirs] {
            for c in compare::compare(&base, side).iter().filter(|c| c.what == What::Added && ["part", "instance", "wire"].contains(&c.kind)) {
                assert!(asked.contains(&c.id.unwrap()) || has(c.id.unwrap()), "seed {seed}: {c:?} is lost");
            }
        }
        // The other person gets the same project with the same decisions
        if let Ok(other) = merge(Some(&base), &theirs, &ours, &opposite) && other.conflicts.iter().all(|c| c.chosen.is_some()) && !circle {
            assert!(compare::same(&other.document, &m.document), "seed {seed}: {:#?}", compare::compare(&other.document, &m.document));
        }
    }
    assert!(conflicts > 500 && circles >= 20 && kept > 50, "the test is too easy: {conflicts} conflicts, {circles} circles, {kept} notices");
}
