//! Groups, locks and copies of placed items. Nothing moves when a group is made or dissolved: the joints get the
//! coordinates of their new parent, and the rest positions follow from the places that the person sees.

use crate::math::Transform;
use crate::{Assembly, Document, Error, Follow, Id, Instance, Joint, JointKind, Result, Source};
use crate::mirror::Plane;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// One copy of the chosen items
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Copies {
    /// Moves the items from their places
    #[serde(default)]
    pub by: Transform,
    /// Mirrors the joints; the items need their own `places` then
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mirror: Option<Plane>,
    /// Places of single items, in the coordinates of the assembly
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub places: HashMap<Id, Transform>,
    /// Items that become something else, for example a mirrored part
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub sources: HashMap<Id, Source>,
}

/// Fields of a joint that ends at a group: the item in the group that it was joined to
const PARENT_IN: &str = "parent_in";
const CHILD_IN: &str = "child_in";

fn no(text: impl Into<String>) -> Error {
    Error::Validation(text.into())
}

fn assembly_mut(doc: &mut Document, id: Id) -> Result<&mut Assembly> {
    doc.assemblies.iter_mut().find(|a| a.id == id).map(Arc::make_mut).ok_or(Error::NotFound(id))
}

fn remembered(j: &Joint, key: &str) -> Option<Id> {
    serde_json::from_value(j.extra.get(key)?.clone()).ok()
}

/// Gives every instance the rest position with which it is at its wanted place and the joints have their values
fn settle(a: &mut Assembly, wanted: &HashMap<Id, Transform>) {
    let on: HashMap<Id, (Id, Transform)> = a.joints.iter().map(|j| (j.child, (j.parent, j.motion(a.value(j, &HashMap::new()))))).collect();
    let mut rest: HashMap<Id, Transform> = HashMap::new();
    for i in &a.instances {
        let (mut path, mut at) = (vec![], i.id);
        while !rest.contains_key(&at) && !path.contains(&at) {
            path.push(at);
            let Some((parent, _)) = on.get(&at) else { break };
            at = *parent;
        }
        for id in path.into_iter().rev() {
            let own = wanted[&id];
            let place = match on.get(&id).and_then(|(p, motion)| Some((rest.get(p)?, wanted.get(p)?, motion))) {
                // place = parent now * motion * parent at rest^-1 * rest
                Some((parent, now, motion)) => parent.then_local(&motion.inverse()).then_local(&now.inverse()).then_local(&own),
                None => own,
            };
            rest.insert(id, place);
        }
    }
    for i in &mut a.instances {
        let new = rest[&i.id];
        // The last digits of an item that stays are not a change
        let same = i.transform.at.iter().zip(&new.at).all(|(a, b)| (a - b).abs() < 1e-9) && i.transform.rotation.iter().zip(&new.rotation).all(|(a, b)| (a - b).abs() < 1e-12);
        if !same {
            Arc::make_mut(i).transform = new;
        }
    }
}

/// Changes every list of instance IDs from the robot down to an item: ends of wires and own numbers of the checks
fn each_path(doc: &mut Document, change: &dyn Fn(&mut Vec<Id>)) {
    for w in &mut doc.wires {
        let mut new = (**w).clone();
        for end in [&mut new.from, &mut new.to] {
            // A short end has only the instance, and it stays right as long as the instance has its ID
            let short = end.path.is_empty();
            let mut path = std::mem::take(&mut end.path);
            path.push(end.instance);
            change(&mut path);
            end.instance = path.pop().unwrap_or(end.instance);
            end.path = if short { vec![] } else { path };
        }
        if new != **w {
            *w = Arc::new(new);
        }
    }
    fn data(v: &mut Value, change: &dyn Fn(&mut Vec<Id>)) {
        match v {
            Value::Object(o) => o.values_mut().for_each(|v| data(v, change)),
            Value::Array(list) if !list.is_empty() && list.iter().all(Value::is_string) => {
                if let Ok(mut path) = serde_json::from_value::<Vec<Id>>(Value::Array(list.clone())) {
                    change(&mut path);
                    *list = path.iter().map(|id| serde_json::json!(id)).collect();
                }
            }
            Value::Array(list) => list.iter_mut().for_each(|v| data(v, change)),
            _ => {}
        }
    }
    doc.extra.values_mut().for_each(|v| data(v, change));
}

/// Items that never move relative to `from`, over fixed joints in both directions
fn rigid_with(joints: &[Joint], from: Id) -> HashSet<Id> {
    let (mut out, mut next) = (HashSet::from([from]), vec![from]);
    while let Some(at) = next.pop() {
        for j in joints.iter().filter(|j| j.kind == JointKind::Fixed) {
            for (a, b) in [(j.parent, j.child), (j.child, j.parent)] {
                if a == at && out.insert(b) {
                    next.push(b);
                }
            }
        }
    }
    out
}

/// Makes an assembly of some items of an assembly. The answer has the new instance and the new assembly.
pub(crate) fn group(doc: &mut Document, owner: Id, chosen: &[Id], name: &str) -> Result<[Id; 2]> {
    let a = assembly_mut(doc, owner)?;
    let members: HashSet<Id> = chosen.iter().copied().collect();
    if members.len() < 2 {
        return Err(no("a group needs two items"));
    }
    if let Some(gone) = members.iter().find(|id| a.instance(**id).is_none()) {
        return Err(Error::NotFound(*gone));
    }
    let title = |a: &Assembly, id: Id| a.instance(id).map_or(String::new(), |i| i.name.clone());
    let mut wanted = a.poses(&HashMap::new());
    let first = a.instances.iter().position(|i| members.contains(&i.id)).expect("it was found");
    let base = Transform::translation(wanted[&a.instances[first].id].at);
    let (inside, joints): (Vec<Joint>, Vec<Joint>) = a.joints.drain(..).partition(|j| members.contains(&j.parent) && members.contains(&j.child));
    let (inner, outer): (HashSet<Id>, HashSet<Id>) = (inside.iter().map(|j| j.id).collect(), joints.iter().map(|j| j.id).collect());
    for j in inside.iter().chain(&joints) {
        if let Some(f) = j.follows.filter(|f| inner.contains(&j.id) != inner.contains(&f.joint) && (inner.contains(&f.joint) || outer.contains(&f.joint))) {
            let other = inside.iter().chain(&joints).find(|o| o.id == f.joint).expect("it is one of them");
            return Err(no(format!("{:?} and {:?} move together; choose both or none", title(a, j.child), title(a, other.child))));
        }
    }

    let new = Instance::new(name, Source::Assembly { id: Id::new() }, base);
    let Source::Assembly { id: made } = new.source else { unreachable!() };
    // What stands still in the new group
    let roots: Vec<Id> = a.instances.iter().map(|i| i.id).filter(|id| members.contains(id) && !inside.iter().any(|j| j.child == *id)).collect();
    let still: HashSet<Id> = roots.iter().flat_map(|r| rigid_with(&inside, *r)).collect();
    let all: Vec<Joint> = joints.clone();
    let mut carried: Option<Joint> = None;
    for mut j in joints {
        match (members.contains(&j.parent), members.contains(&j.child)) {
            (true, _) => {
                if !still.contains(&j.parent) {
                    return Err(no(format!("{:?} moves with {:?}; choose both or none", title(a, j.child), title(a, j.parent))));
                }
                let k = base.inverse().then_local(&wanted[&j.parent]);
                (j.origin, j.axis) = (k.point(j.origin), k.direction(j.axis));
                j.extra.insert(PARENT_IN.into(), serde_json::json!(j.parent));
                j.parent = new.id;
                a.joints.push(j);
            }
            (_, true) => {
                j.extra.insert(CHILD_IN.into(), serde_json::json!(j.child));
                let root = std::mem::replace(&mut j.child, new.id);
                // The whole group moves with this joint now
                if j.kind != JointKind::Fixed && roots.iter().any(|r| *r != root) {
                    let other = roots.iter().find(|r| **r != root).expect("there is one");
                    return Err(no(format!("{:?} moves and {:?} does not; join them first", title(a, root), title(a, *other))));
                }
                if let Some(old) = &carried {
                    // The first joint holds the whole group. That is the same only if both parents move in the same way.
                    if moves(&all, old.parent) != moves(&all, j.parent) {
                        return Err(no(format!("the items are on {:?} and on {:?}, which move differently", title(a, old.parent), title(a, j.parent))));
                    }
                    continue;
                }
                carried = Some(j);
            }
            _ => a.joints.push(j),
        }
    }
    a.joints.extend(carried);

    let mut next = Assembly::new(name);
    (next.id, next.joints) = (made, inside);
    let mut places = HashMap::new();
    for i in a.instances.iter().filter(|i| members.contains(&i.id)) {
        places.insert(i.id, base.inverse().then_local(&wanted[&i.id]));
        next.instances.push(i.clone());
    }
    settle(&mut next, &places);
    a.instances.retain(|i| !members.contains(&i.id));
    let at = first.min(a.instances.len());
    wanted.insert(new.id, base);
    let ids = [new.id, made];
    a.instances.insert(at, Arc::new(new));
    settle(a, &wanted);
    if let Err(e) = a.validate() {
        // A joint goes out of the group and another one comes back
        return Err(if e.text().contains("circle") { no("an item between the chosen ones is missing; choose it too") } else { e });
    }
    doc.assemblies.push(Arc::new(next));
    each_path(doc, &|path| {
        if let Some(at) = path.iter().position(|id| members.contains(id)) {
            path.insert(at, ids[0]);
        }
    });
    Ok(ids)
}

/// The moving joints above an instance
fn moves(joints: &[Joint], id: Id) -> Vec<Id> {
    let (mut out, mut at) = (vec![], id);
    while let Some(j) = joints.iter().find(|j| j.child == at) {
        if j.kind != JointKind::Fixed {
            out.push(j.id);
        }
        at = j.parent;
        if out.len() > joints.len() {
            break;
        }
    }
    out
}

/// Puts the items of a group in its place. The answer has these items.
pub(crate) fn ungroup(doc: &mut Document, owner: Id, instance: Id) -> Result<Vec<Id>> {
    let a = doc.assembly(owner).ok_or(Error::NotFound(owner))?;
    let group = a.instance(instance).ok_or(Error::NotFound(instance))?.clone();
    if group.locked {
        return Err(no(format!("{:?} is locked", group.name)));
    }
    let Source::Assembly { id: inner } = group.source else { return Err(no("this is not a group")) };
    let mut inside = (**doc.assembly(inner).ok_or(Error::NotFound(inner))?).clone();
    if inside.instances.is_empty() {
        return Err(no("the group is empty"));
    }
    let used = doc.assemblies.iter().flat_map(|a| &a.instances).filter(|i| i.source == group.source).count();
    let mut ids: HashMap<Id, Id> = inside.instances.iter().map(|i| i.id).chain(inside.joints.iter().map(|j| j.id)).map(|id| (id, id)).collect();
    if used > 1 {
        // The other groups keep the items, so this place gets new ones
        ids.values_mut().for_each(|id| *id = Id::new());
        inside.instances.iter_mut().for_each(|i| Arc::make_mut(i).id = ids[&i.id]);
        for j in &mut inside.joints {
            (j.id, j.parent, j.child) = (ids[&j.id], ids[&j.parent], ids[&j.child]);
            j.follows = j.follows.map(|f| Follow { joint: ids[&f.joint], ..f });
        }
    }
    let poses = inside.poses(&HashMap::new());
    let roots: Vec<Id> = inside.instances.iter().map(|i| i.id).filter(|id| !inside.joints.iter().any(|j| j.child == *id)).collect();
    let still: HashSet<Id> = roots.iter().flat_map(|r| rigid_with(&inside.joints, *r)).collect();
    let a = assembly_mut(doc, owner)?;
    let mut wanted = a.poses(&HashMap::new());
    let base = wanted[&instance];
    wanted.extend(poses.iter().map(|(id, t)| (*id, base.then_local(t))));
    let at = a.instances.iter().position(|i| i.id == instance).expect("it was found");
    let mut holds: Option<(Id, bool, Id)> = None;
    for j in &mut a.joints {
        let found = |key: &str| remembered(j, key).and_then(|id| ids.get(&id).copied());
        if j.parent == instance {
            let to = found(PARENT_IN).filter(|id| still.contains(id)).unwrap_or(roots[0]);
            let k = poses[&to].inverse();
            (j.origin, j.axis) = (k.point(j.origin), k.direction(j.axis));
            j.parent = to;
            j.extra.remove(PARENT_IN);
        } else if j.child == instance {
            j.child = found(CHILD_IN).filter(|id| roots.contains(id)).unwrap_or(roots[0]);
            j.extra.remove(CHILD_IN);
            holds = Some((j.parent, j.kind == JointKind::Fixed, j.child));
        }
    }
    // The other loose items of the group moved with it
    if let Some((parent, fixed, root)) = holds {
        a.joints.extend(roots.iter().filter(|r| **r != root).map(|r| Joint::fixed(if fixed { parent } else { root }, *r)));
    }
    a.joints.append(&mut inside.joints);
    let items: Vec<Arc<Instance>> = inside.instances.drain(..).map(|mut i| {
        // The group could be hidden or have a colour
        if (group.hidden && !i.hidden) || (group.color.is_some() && i.color.is_none()) {
            let i = Arc::make_mut(&mut i);
            (i.hidden, i.color) = (i.hidden || group.hidden, i.color.take().or_else(|| group.color.clone()));
        }
        i
    }).collect();
    let made: Vec<Id> = items.iter().map(|i| i.id).collect();
    a.instances.splice(at..=at, items);
    settle(a, &wanted);
    if used == 1 {
        doc.assemblies.retain(|a| a.id != inner);
    }
    each_path(doc, &|path| {
        if let Some(at) = path.iter().position(|id| *id == instance) {
            path.remove(at);
            if let Some(next) = path.get_mut(at) {
                *next = *ids.get(next).unwrap_or(next);
            }
        }
    });
    Ok(made)
}

/// Copies items with their joints. With `join`, a copy whose parent is not copied is joined to the same parent.
pub(crate) fn copy(a: &mut Assembly, chosen: &[Id], copies: &[Copies], join: bool) -> Result<Vec<Id>> {
    let mut wanted = a.poses(&HashMap::new());
    let chosen: Vec<Id> = a.instances.iter().map(|i| i.id).filter(|id| chosen.contains(id)).collect();
    let (mut made, old) = (vec![], a.joints.clone());
    for c in copies {
        let (by, plane) = (c.by.checked()?, c.mirror.map(Plane::checked).transpose()?);
        let mut ids: HashMap<Id, Id> = HashMap::new();
        for id in &chosen {
            let i = a.instance(*id).ok_or(Error::NotFound(*id))?;
            let place = c.places.get(id).map(|t| t.checked()).transpose()?.unwrap_or_else(|| by.then_local(&wanted[id]));
            let mut new = Instance { id: Id::new(), transform: place, source: c.sources.get(id).unwrap_or(&i.source).clone(), locked: false, ..(**i).clone() };
            // Two devices with one CAN ID are always a fault
            if let Some(e) = &mut new.electrical {
                (e.can_id, e.channel) = (None, None);
            }
            ids.insert(*id, new.id);
            wanted.insert(new.id, place);
            made.push(new.id);
            a.instances.push(Arc::new(new));
        }
        let (mut joints, mut new_joints): (Vec<Joint>, HashMap<Id, Id>) = (vec![], HashMap::new());
        for j in old.iter().filter(|j| ids.contains_key(&j.child) && (ids.contains_key(&j.parent) || join)) {
            let parent = *ids.get(&j.parent).unwrap_or(&j.parent);
            let from = wanted[&j.parent];
            let (point, axis) = (from.point(j.origin), from.direction(j.axis));
            // A mirrored turn goes the other way round
            let (point, axis) = match &plane {
                Some(p) => (p.of(point), crate::math::scale(p.direction(axis), if j.kind == JointKind::Revolute { -1.0 } else { 1.0 })),
                None => (by.point(point), by.direction(axis)),
            };
            let back = wanted[&parent].inverse();
            let new = Joint { id: Id::new(), parent, child: ids[&j.child], origin: back.point(point), axis: back.direction(axis), ..j.clone() };
            new_joints.insert(j.id, new.id);
            joints.push(new);
        }
        for j in &mut joints {
            j.follows = j.follows.map(|f| Follow { joint: *new_joints.get(&f.joint).unwrap_or(&f.joint), ..f });
        }
        a.joints.extend(joints);
    }
    settle(a, &wanted);
    Ok(made)
}

/// The locked items, with their assemblies
fn locked(doc: &Document) -> Vec<(&Assembly, &Arc<Instance>)> {
    doc.assemblies.iter().flat_map(|a| a.instances.iter().filter(|i| i.locked).map(move |i| (&**a, i))).collect()
}

pub(crate) fn has_locked(doc: &Document) -> bool {
    doc.assemblies.iter().any(|a| a.instances.iter().any(|i| i.locked))
}

/// A locked item keeps its place and its shape, and so does everything in a locked group
pub(crate) fn keep_locked(before: &Document, after: &Document) -> Result<()> {
    let mut poses: HashMap<Id, [HashMap<Id, Transform>; 2]> = HashMap::new();
    let mut next: Vec<(Id, Id, String)> = locked(before).into_iter().map(|(a, i)| (a.id, i.id, i.name.clone())).collect();
    let mut done = HashSet::new();
    while let Some((owner, id, name)) = next.pop() {
        if !done.insert(id) {
            continue;
        }
        let refuse = || Err(no(format!("{name:?} is locked")));
        let (Some(a), Some(b)) = (before.assembly(owner), after.assembly(owner)) else { return refuse() };
        let (Some(x), Some(y)) = (a.instance(id), b.instance(id)) else { return refuse() };
        if x.source != y.source {
            return refuse();
        }
        if !Arc::ptr_eq(a, b) {
            let [p, q] = poses.entry(owner).or_insert_with(|| [a.poses(&HashMap::new()), b.poses(&HashMap::new())]);
            let (p, q) = (p[&id], q[&id]);
            let far = p.at.iter().zip(&q.at).any(|(a, b)| (a - b).abs() > 1e-6);
            // q and -q are the same turn
            let turned = 1.0 - p.rotation.iter().zip(&q.rotation).map(|(a, b)| a * b).sum::<f64>().abs() > 1e-10;
            if far || turned {
                return refuse();
            }
        }
        if let Source::Assembly { id } = x.source {
            next.extend(before.assembly(id).iter().flat_map(|a| a.instances.iter().map(|i| (a.id, i.id, name.clone()))));
        }
    }
    Ok(())
}
