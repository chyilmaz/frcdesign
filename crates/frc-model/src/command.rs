//! Commands: the changes that a person or the assistant can make.
//!
//! A command works on a copy of the document. The copy replaces the document only when the command is complete and the
//! whole result is valid, so there is no partial change. An item without an ID gets a new one.

use crate::math::{Frame, Transform};
use crate::{Assembly, Clip, Document, Error, Feature, Id, Instance, Joint, Loop, Mechanism, Note, POSES, Part, Pose, Result, Source, Wire};
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// `put` commands add an item, or replace the item that has the same ID
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum Command {
    SetProject {
        #[serde(default)]
        name: Option<String>,
        /// `null` removes the season; no field keeps it
        #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
        season: Option<Option<u16>>,
    },
    PutPart {
        part: Part,
        /// Also places a new part in this assembly
        #[serde(default)]
        place: Option<Placement>,
    },
    /// Adds a step at the end or before the position `at`, or replaces it
    PutFeature {
        part: Id,
        feature: Feature,
        #[serde(default)]
        at: Option<usize>,
    },
    DeleteFeature {
        part: Id,
        feature: Id,
    },
    PutAssembly {
        assembly: Assembly,
        #[serde(default)]
        place: Option<Placement>,
    },
    PutInstance {
        assembly: Id,
        instance: Instance,
    },
    /// Moves instances and everything joined below them by a transform in the coordinates of the assembly
    Move {
        assembly: Id,
        instances: Vec<Id>,
        by: Transform,
        /// Positions of joints that the person sees now, if they are not the stored ones
        #[serde(default)]
        values: HashMap<Id, f64>,
    },
    /// Puts a plane of one instance on a plane of another one, face to face
    Mate {
        assembly: Id,
        instance: Id,
        /// In the coordinates of `instance`
        frame: Frame,
        to: Id,
        /// In the coordinates of `to`
        to_frame: Frame,
        #[serde(default)]
        offset: f64,
        /// About the normal, in degrees
        #[serde(default)]
        turn: f64,
        /// Both normals in the same direction
        #[serde(default)]
        flip: bool,
        /// Keeps them together with a fixed joint
        #[serde(default)]
        join: bool,
        /// As in `Move`
        #[serde(default)]
        values: HashMap<Id, f64>,
    },
    PutJoint {
        assembly: Id,
        joint: Joint,
    },
    DeleteJoint {
        assembly: Id,
        joint: Id,
    },
    /// Closes a chain of joints with one more connection, where the parts are now, or changes the connection
    PutLoop {
        assembly: Id,
        chain: Loop,
        /// Joint of the chain that a person moves; the others go with it
        #[serde(default)]
        drive: Option<Id>,
    },
    DeleteLoop {
        assembly: Id,
        chain: Id,
    },
    PutMechanism {
        mechanism: Mechanism,
    },
    PutWire {
        wire: Wire,
    },
    PutNote {
        note: Note,
    },
    /// Numbers of a team for the checks, and the poses of the robot. `null` removes them.
    SetData {
        key: String,
        value: serde_json::Value,
    },
    Rename {
        id: Id,
        name: String,
    },
    /// Deletes items with everything that needs them: a part with its instances, an instance with its joints and wires
    Delete {
        ids: Vec<Id>,
    },
    /// Copies instances with the joints between them
    Duplicate {
        assembly: Id,
        instances: Vec<Id>,
        by: Transform,
    },
    /// Adds copied items, also from another project
    Paste {
        assembly: Id,
        clip: Clip,
        #[serde(default)]
        by: Transform,
    },
    /// Hides or shows instances of any assembly
    Hide {
        ids: Vec<Id>,
        hidden: bool,
    },
    /// Several commands as one step of the history
    Batch {
        label: String,
        commands: Vec<Command>,
    },
}

/// Keys of `SetData`: limits of the checks, points to reach, forces on the frame, and named positions of the robot
const DATA: [&str; 4] = ["check_limits", "targets", "loads", POSES];

fn present<'de, D: Deserializer<'de>>(d: D) -> std::result::Result<Option<Option<u16>>, D::Error> {
    Option::<u16>::deserialize(d).map(Some)
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Placement {
    pub assembly: Id,
    #[serde(default)]
    pub transform: Transform,
}

/// Adds an item or replaces the one with the same ID
fn put<T>(list: &mut Vec<Arc<T>>, item: T, id: impl Fn(&T) -> Id) {
    match list.iter().position(|x| id(x) == id(&item)) {
        Some(i) => list[i] = Arc::new(item),
        None => list.push(Arc::new(item)),
    }
}

fn assembly_mut(doc: &mut Document, id: Id) -> Result<&mut Assembly> {
    doc.assemblies.iter_mut().find(|a| a.id == id).map(Arc::make_mut).ok_or(Error::NotFound(id))
}

fn part_mut(doc: &mut Document, id: Id) -> Result<&mut Part> {
    doc.parts.iter_mut().find(|p| p.id == id).map(Arc::make_mut).ok_or(Error::NotFound(id))
}

/// Moves one instance so that it is at `pose` with the joints at their values, and takes its children with it
fn place(assembly: &mut Assembly, id: Id, pose: Transform, values: &HashMap<Id, f64>) -> Result<()> {
    let now = *assembly.poses(values).get(&id).ok_or(Error::NotFound(id))?;
    let rest = assembly.instance(id).ok_or(Error::NotFound(id))?.transform;
    // pose = joints * rest, and only the rest position can change
    let joints = now.then_local(&rest.inverse());
    let by = joints.inverse().then_local(&pose).then_local(&rest.inverse());
    let group: HashSet<Id> = assembly.with_children(id).into_iter().collect();
    for i in assembly.instances.iter_mut().filter(|i| group.contains(&i.id)) {
        Arc::make_mut(i).transform = if i.id == id { by.then_local(&rest) } else { by.then_local(&i.transform) };
    }
    Ok(())
}

impl Command {
    /// The new document and the items that the command made or changed. `doc` does not change.
    pub fn apply(&self, doc: &Document) -> Result<(Document, Vec<Id>)> {
        let (mut next, mut touched) = (doc.clone(), vec![]);
        self.run(&mut next, &mut touched)?;
        crate::chain::mend(&mut next.assemblies, &doc.assemblies)?;
        next.validate()?;
        Ok((next, touched))
    }

    fn run(&self, doc: &mut Document, touched: &mut Vec<Id>) -> Result<()> {
        match self {
            Command::SetProject { name, season } => {
                if let Some(n) = name {
                    doc.name = n.clone();
                }
                if let Some(s) = season {
                    doc.season = *s;
                }
            }
            Command::PutPart { part, place } => {
                let mut part = part.clone();
                part.features.iter_mut().try_for_each(solve)?;
                let (id, name) = (part.id, part.name.clone());
                put(&mut doc.parts, part, |p| p.id);
                touched.push(id);
                if let Some(p) = place {
                    let i = Instance::new(name, Source::Part { id }, p.transform);
                    touched.push(i.id);
                    assembly_mut(doc, p.assembly)?.instances.push(Arc::new(i));
                }
            }
            Command::PutFeature { part, feature, at } => {
                let mut feature = feature.clone();
                solve(&mut feature)?;
                touched.extend([*part, feature.id]);
                let list = &mut part_mut(doc, *part)?.features;
                match (list.iter().position(|f| f.id == feature.id), at) {
                    (Some(i), None) => list[i] = feature,
                    (old, at) => {
                        if let Some(i) = old {
                            list.remove(i);
                        }
                        list.insert(at.unwrap_or(list.len()).min(list.len()), feature);
                    }
                }
            }
            Command::DeleteFeature { part, feature } => {
                let list = &mut part_mut(doc, *part)?.features;
                let at = list.iter().position(|f| f.id == *feature).ok_or(Error::NotFound(*feature))?;
                list.remove(at);
                touched.push(*part);
            }
            Command::PutAssembly { assembly, place } => {
                let (id, name) = (assembly.id, assembly.name.clone());
                put(&mut doc.assemblies, assembly.clone(), |a| a.id);
                touched.push(id);
                if let Some(p) = place {
                    let i = Instance::new(name, Source::Assembly { id }, p.transform);
                    touched.push(i.id);
                    assembly_mut(doc, p.assembly)?.instances.push(Arc::new(i));
                }
            }
            Command::PutInstance { assembly, instance } => {
                let mut instance = instance.clone();
                instance.transform = instance.transform.checked()?;
                touched.push(instance.id);
                put(&mut assembly_mut(doc, *assembly)?.instances, instance, |i| i.id);
            }
            Command::Move { assembly, instances, by, values } => {
                let by = by.checked()?;
                let a = assembly_mut(doc, *assembly)?;
                let poses = a.poses(values);
                // An instance below another chosen one already moves with it
                let below: HashSet<Id> = instances.iter().flat_map(|i| a.with_children(*i).into_iter().skip(1)).collect();
                for id in instances.iter().filter(|i| !below.contains(i)) {
                    let pose = poses.get(id).ok_or(Error::NotFound(*id))?;
                    place(a, *id, by.then_local(pose), values)?;
                }
                touched.extend(instances);
            }
            Command::Mate { assembly, instance, frame, to, to_frame, offset, turn, flip, join, values } => {
                frame.validate()?;
                to_frame.validate()?;
                let before = doc.clone();
                let a = assembly_mut(doc, *assembly)?;
                if a.with_children(*instance).contains(to) {
                    return Err(Error::Validation("the target moves with the chosen part; choose the other one first".into()));
                }
                let poses = a.poses(values);
                let target = poses.get(to).ok_or(Error::NotFound(*to))?.then_local(&Transform::from_frame(to_frame));
                let mut face = Transform::translation([0.0, 0.0, *offset]).then_local(&Transform::turn([0.0, 0.0, 1.0], turn.to_radians()));
                if !flip {
                    face = face.then_local(&Transform::turn([1.0, 0.0, 0.0], std::f64::consts::PI));
                }
                let pose = target.then_local(&face).then_local(&Transform::from_frame(frame).inverse());
                if *join {
                    a.joints.retain(|j| j.child != *instance);
                    a.joints.push(Joint::fixed(*to, *instance));
                }
                place(a, *instance, pose.checked()?, values)?;
                release_joints(doc, &before);
                touched.push(*instance);
            }
            Command::PutJoint { assembly, joint } => {
                let a = assembly_mut(doc, *assembly)?;
                match a.joints.iter_mut().find(|j| j.id == joint.id) {
                    Some(j) if (j.parent, j.child) == (joint.parent, joint.child) => *j = joint.clone(),
                    _ => {
                        // The place in the drawing is the position zero of the new joint
                        let zero = Joint { value: 0.0, follows: None, ..joint.clone() };
                        let pose = *a.poses(&HashMap::new()).get(&joint.child).ok_or(Error::NotFound(joint.child))?;
                        a.joints.retain(|j| j.id != joint.id);
                        zero.validate()?;
                        if a.with_children(joint.child).contains(&joint.parent) {
                            return Err(Error::Validation("the joints make a circle".into()));
                        }
                        a.joints.push(zero);
                        place(a, joint.child, pose, &HashMap::new())?;
                        *a.joints.last_mut().expect("it was added") = joint.clone();
                    }
                }
                touched.push(joint.id);
            }
            Command::DeleteJoint { assembly, joint } => {
                let before = doc.clone();
                let a = assembly_mut(doc, *assembly)?;
                let child = a.joints.iter().find(|j| j.id == *joint).ok_or(Error::NotFound(*joint))?.child;
                let pose = a.poses(&HashMap::new())[&child];
                a.joints.retain(|j| j.id != *joint);
                place(a, child, pose, &HashMap::new())?;
                release_joints(doc, &before);
            }
            Command::PutLoop { assembly, chain, drive } => {
                assembly_mut(doc, *assembly)?.close(chain.clone(), *drive)?;
                touched.push(chain.id);
            }
            Command::DeleteLoop { assembly, chain } => {
                let a = assembly_mut(doc, *assembly)?;
                let before = a.loops.len();
                a.loops.retain(|l| l.id != *chain);
                if a.loops.len() == before {
                    return Err(Error::NotFound(*chain));
                }
            }
            Command::PutMechanism { mechanism } => {
                touched.push(mechanism.id);
                put(&mut doc.mechanisms, mechanism.clone(), |m| m.id);
            }
            Command::PutWire { wire } => {
                touched.push(wire.id);
                put(&mut doc.wires, wire.clone(), |w| w.id);
            }
            Command::PutNote { note } => {
                touched.push(note.id);
                put(&mut doc.notes, note.clone(), |n| n.id);
            }
            Command::SetData { key, value } => {
                if !DATA.contains(&key.as_str()) {
                    return Err(Error::Validation(format!("{key} is not data of a project")));
                }
                if key == POSES && !value.is_null() {
                    check_poses(doc, value)?;
                }
                if value.is_null() { doc.extra.remove(key) } else { doc.extra.insert(key.clone(), value.clone()) };
            }
            Command::Rename { id, name } => {
                rename(doc, *id, name)?;
                touched.push(*id);
            }
            Command::Delete { ids } => delete(doc, ids)?,
            Command::Duplicate { assembly, instances, by } => {
                let by = by.checked()?;
                let a = assembly_mut(doc, *assembly)?;
                let poses = a.poses(&HashMap::new());
                let mut copies = HashMap::new();
                for id in instances {
                    let old = a.instance(*id).ok_or(Error::NotFound(*id))?;
                    let mut new = Instance { id: Id::new(), transform: by.then_local(&poses[id]), ..(**old).clone() };
                    // Two devices with one CAN ID are always a fault
                    if let Some(e) = &mut new.electrical {
                        (e.can_id, e.channel) = (None, None);
                    }
                    touched.push(new.id);
                    copies.insert(*id, new.id);
                    a.instances.push(Arc::new(new));
                }
                // The copies are at the current position, so their joints start at zero
                let mut new_ids = HashMap::new();
                let mut joints: Vec<Joint> = a.joints.iter().filter_map(|j| {
                    let (parent, child) = (*copies.get(&j.parent)?, *copies.get(&j.child)?);
                    let limits = j.limits.map(|[low, high]| [low - j.value, high - j.value]);
                    let new = Joint { id: Id::new(), parent, child, value: 0.0, limits, ..j.clone() };
                    new_ids.insert(j.id, new.id);
                    Some(new)
                }).collect();
                for j in &mut joints {
                    j.follows = j.follows.and_then(|f| Some(crate::Follow { joint: *new_ids.get(&f.joint)?, ..f }));
                }
                a.joints.extend(joints);
                new_ids.extend(copies);
                let loops: Vec<Loop> = a.loops.iter().filter_map(|l| l.copied(&new_ids)).collect();
                a.loops.extend(loops.iter().cloned());
                a.renew(&loops.iter().map(|l| l.id).collect(), &HashMap::new())?;
            }
            Command::Paste { assembly, clip, by } => clip.paste(doc, *assembly, &by.checked()?, touched)?,
            Command::Hide { ids, hidden } => {
                let wanted: HashSet<&Id> = ids.iter().collect();
                for a in &mut doc.assemblies {
                    if a.instances.iter().any(|i| wanted.contains(&i.id) && i.hidden != *hidden) {
                        let all = Arc::make_mut(a).instances.iter_mut().filter(|i| wanted.contains(&i.id) && i.hidden != *hidden);
                        all.for_each(|i| Arc::make_mut(i).hidden = *hidden);
                    }
                }
                touched.extend(ids);
            }
            Command::Batch { commands, .. } => commands.iter().try_for_each(|c| c.run(doc, touched))?,
        }
        Ok(())
    }

    /// Text for the history
    pub fn label(&self) -> String {
        match self {
            Command::SetProject { .. } => "Change project".into(),
            Command::PutPart { part, place: Some(_) } => format!("Add {}", part.name),
            Command::PutPart { part, .. } => format!("Change {}", part.name),
            Command::PutFeature { feature, .. } => format!("Set {}", feature.name),
            Command::DeleteFeature { .. } => "Delete step".into(),
            Command::PutAssembly { assembly, .. } => format!("Set {}", assembly.name),
            Command::PutInstance { instance, .. } => format!("Set {}", instance.name),
            Command::Move { .. } => "Move".into(),
            Command::Mate { .. } => "Mate".into(),
            Command::PutJoint { joint, .. } => format!("Set joint {}", joint.name),
            Command::DeleteJoint { .. } => "Delete joint".into(),
            Command::PutLoop { chain, .. } => format!("Close chain {}", chain.name),
            Command::DeleteLoop { .. } => "Open chain".into(),
            Command::PutMechanism { mechanism } => format!("Set {}", mechanism.name),
            Command::PutWire { wire } => format!("Set {}", wire.name),
            Command::PutNote { note } => format!("Note {}", note.name),
            Command::SetData { .. } => "Change numbers of a check".into(),
            Command::Rename { name, .. } => format!("Rename to {name}"),
            Command::Delete { ids } => format!("Delete {}", ids.len()),
            Command::Duplicate { instances, .. } => format!("Duplicate {}", instances.len()),
            Command::Paste { clip, .. } => format!("Paste {}", clip.instances.len()),
            Command::Hide { ids, hidden } => format!("{} {}", if *hidden { "Hide" } else { "Show" }, ids.len()),
            Command::Batch { label, .. } => label.clone(),
        }
    }
}

fn check_poses(doc: &Document, value: &serde_json::Value) -> Result<()> {
    let bad = |text: String| Err(Error::Validation(text));
    let poses: Vec<Pose> = serde_json::from_value(value.clone())?;
    let mut ids = HashSet::new();
    for p in &poses {
        crate::part::check_name(&p.name)?;
        if !ids.insert(p.id) {
            return bad(format!("pose {:?}: two poses share its id", p.name));
        }
        for (id, v) in &p.values {
            let Some(j) = doc.assemblies.iter().find_map(|a| j_of(a, *id)) else { return bad(format!("pose {:?} uses a joint that does not exist", p.name)) };
            if !v.is_finite() || j.limits.is_some_and(|[low, high]| !(low - 1e-6..=high + 1e-6).contains(v)) {
                return bad(format!("pose {:?}: {v} is outside the limits of {:?}", p.name, j.name));
            }
        }
    }
    if poses.iter().filter(|p| p.start).count() > 1 { bad("only one pose can be the start".into()) } else { Ok(()) }
}

fn solve(feature: &mut Feature) -> Result<()> {
    feature.kind.sketch_mut().map_or(Ok(()), |s| s.solve().map(|_| ()))
}

fn rename(doc: &mut Document, id: Id, name: &str) -> Result<()> {
    if let Some(p) = doc.parts.iter_mut().find(|p| p.id == id) {
        Arc::make_mut(p).name = name.into();
    } else if let Some(a) = doc.assemblies.iter_mut().find(|a| a.id == id) {
        Arc::make_mut(a).name = name.into();
    } else if let Some(m) = doc.mechanisms.iter_mut().find(|m| m.id == id) {
        Arc::make_mut(m).name = name.into();
    } else if let Some(n) = doc.notes.iter_mut().find(|n| n.id == id) {
        Arc::make_mut(n).name = name.into();
    } else if let Some(w) = doc.wires.iter_mut().find(|w| w.id == id) {
        Arc::make_mut(w).name = name.into();
    } else {
        let owner = doc.instance(id).map(|(a, _)| a.id).ok_or(Error::NotFound(id))?;
        let i = assembly_mut(doc, owner)?.instances.iter_mut().find(|i| i.id == id).expect("the owner has it");
        Arc::make_mut(i).name = name.into();
    }
    Ok(())
}

/// A mechanism and a joint that follows stay when their joint is deleted; only the link goes. The joint keeps its present
/// position, which `before` still has.
fn release_joints(doc: &mut Document, before: &Document) {
    let joints: HashSet<Id> = doc.assemblies.iter().flat_map(|a| a.joints.iter().map(|j| j.id)).collect();
    for a in &mut doc.assemblies {
        if a.joints.iter().any(|j| j.follows.is_some_and(|f| !joints.contains(&f.joint))) {
            let old = before.assemblies.iter().find(|b| b.id == a.id);
            for j in Arc::make_mut(a).joints.iter_mut().filter(|j| j.follows.is_some_and(|f| !joints.contains(&f.joint))) {
                j.follows = None;
                let value = old.map_or(0.0, |b| b.value(j_of(b, j.id).unwrap_or(j), &HashMap::new()));
                j.value = j.limits.map_or(value, |[low, high]| value.clamp(low, high));
            }
        }
    }
    for m in doc.mechanisms.iter_mut().filter(|m| m.joint.is_some_and(|j| !joints.contains(&j))) {
        Arc::make_mut(m).joint = None;
    }
    if doc.poses().iter().any(|p| p.values.keys().any(|j| !joints.contains(j))) {
        let kept = |p: Pose| Pose { values: p.values.into_iter().filter(|(j, _)| joints.contains(j)).collect(), ..p };
        doc.set_poses(doc.poses().into_iter().map(kept).collect());
    }
}

fn j_of(assembly: &Assembly, id: Id) -> Option<&Joint> {
    assembly.joints.iter().find(|j| j.id == id)
}

fn delete(doc: &mut Document, ids: &[Id]) -> Result<()> {
    let before = doc.clone();
    if ids.contains(&doc.root) {
        return Err(Error::Validation("the robot assembly cannot be deleted".into()));
    }
    let gone: HashSet<Id> = ids.iter().copied().collect();
    let known: HashSet<Id> = doc
        .parts.iter().map(|x| x.id)
        .chain(doc.assemblies.iter().flat_map(|a| a.instances.iter().map(|i| i.id).chain([a.id])))
        .chain(doc.mechanisms.iter().map(|x| x.id))
        .chain(doc.wires.iter().map(|x| x.id))
        .chain(doc.notes.iter().map(|x| x.id))
        .collect();
    if let Some(missing) = gone.iter().find(|id| !known.contains(id)) {
        return Err(Error::NotFound(*missing));
    }
    doc.parts.retain(|p| !gone.contains(&p.id));
    doc.assemblies.retain(|a| !gone.contains(&a.id));
    doc.mechanisms.retain(|m| !gone.contains(&m.id));
    doc.notes.retain(|n| !gone.contains(&n.id));
    let lost = |i: &Instance| {
        gone.contains(&i.id) || matches!(i.source, Source::Part { id } | Source::Assembly { id } if gone.contains(&id))
    };
    for a in &mut doc.assemblies {
        if a.instances.iter().any(|i| lost(i)) {
            let poses = a.poses(&HashMap::new());
            let a = Arc::make_mut(a);
            a.instances.retain(|i| !lost(i));
            let left: HashSet<Id> = a.instances.iter().map(|i| i.id).collect();
            // What was joined to a deleted instance stays where it is
            let loose: Vec<Id> = a.joints.iter().filter(|j| !left.contains(&j.parent) && left.contains(&j.child)).map(|j| j.child).collect();
            a.joints.retain(|j| left.contains(&j.parent) && left.contains(&j.child));
            for id in loose {
                place(a, id, poses[&id], &HashMap::new())?;
            }
        }
    }
    let left: HashSet<Id> = doc.assemblies.iter().flat_map(|a| a.instances.iter().map(|i| i.id)).collect();
    doc.wires.retain(|w| !gone.contains(&w.id) && [&w.from, &w.to].into_iter().all(|e| left.contains(&e.instance) && e.path.iter().all(|id| left.contains(id))));
    release_joints(doc, &before);
    Ok(())
}
