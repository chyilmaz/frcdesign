//! Builds parts and assemblies from the rules of a maker or a template.
//!
//! Every item gets its ID from the ID of the whole and from its own name. When the person changes a number, the same rules
//! run again and the items keep their IDs, so joints, wires and steps that the person added stay in place.

use crate::Library;
use crate::library::Component;
use frc_model::math::Vec3;
use frc_model::*;
use serde::Serialize;
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

pub type Done<T = ()> = std::result::Result<T, String>;

/// A result that the window shows below the fields
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Info {
    pub name: &'static str,
    pub value: f64,
    pub unit: &'static str,
}

pub struct Kit<'a> {
    pub library: &'a Library,
    base: Id,
    used: HashMap<String, u32>,
    parts: Vec<Part>,
    /// Assemblies inside this one
    inner: Vec<Assembly>,
    pub assembly: Assembly,
    /// Mechanisms, wires and notes
    more: Vec<Command>,
    poses: Vec<Pose>,
    pub info: Vec<Info>,
    pub notes: Vec<&'static str>,
}

/// FNV-1a with 128 bits
fn hash(parts: &[&str]) -> u128 {
    let mut h: u128 = 0x6c62272e07bb014262b821756295c58d;
    for b in parts.iter().flat_map(|p| p.bytes().chain([0])) {
        h = (h ^ b as u128).wrapping_mul(0x0000000001000000000000000000013b);
    }
    h
}

/// Name of the record in a part or an assembly from which it can be made again
pub const RECORD: &str = "make";
const MADE: &str = "made";

impl<'a> Kit<'a> {
    pub fn new(library: &'a Library, base: Id, name: &str) -> Kit<'a> {
        let mut kit = Kit {
            library, base, used: HashMap::new(), parts: vec![], inner: vec![], assembly: Assembly::new(name), more: vec![], poses: vec![], info: vec![], notes: vec![],
        };
        kit.assembly.id = kit.id("assembly", "");
        kit
    }

    fn id(&mut self, kind: &str, name: &str) -> Id {
        let n = self.used.entry(format!("{kind}:{name}")).or_default();
        *n += 1;
        Id::from_number(hash(&[&self.base.to_string(), kind, name, &n.to_string()]))
    }

    /// Two parts that are equal are one part with two instances
    pub fn part(&mut self, name: &str, material: &str, steps: Vec<(&str, FeatureKind)>) -> Id {
        let same = |p: &&Part| p.name == name && p.material == material && p.features.len() == steps.len() && p.features.iter().zip(&steps).all(|(f, s)| f.name == s.0 && f.kind == s.1);
        if let Some(p) = self.parts.iter().find(same) {
            return p.id;
        }
        let id = self.id("part", name);
        let features: Vec<Feature> = steps.into_iter().enumerate()
            .map(|(i, (n, kind))| Feature { id: Id::from_number(hash(&[&id.to_string(), n, &i.to_string()])), name: n.into(), enabled: true, kind })
            .collect();
        let ids: Vec<Id> = features.iter().map(|f| f.id).collect();
        let mut part = Part { id, ..Part::new(name, material, features) };
        part.extra.insert(MADE.into(), json!({ "name": name, "material": material, "steps": ids }));
        self.parts.push(part);
        id
    }

    pub fn color(&mut self, part: Id, color: &str) {
        if let Some(p) = self.parts.iter_mut().find(|p| p.id == part) {
            p.color = Some(color.into());
        }
    }

    pub fn mass(&mut self, part: Id, kg: f64) {
        if let Some(p) = self.parts.iter_mut().find(|p| p.id == part) {
            p.mass_kg = Some(kg);
        }
    }

    fn place(&mut self, name: &str, source: Source, transform: Transform) -> Id {
        let id = self.id("instance", name);
        self.assembly.instances.push(Arc::new(Instance { id, ..Instance::new(name, source, transform) }));
        id
    }

    pub fn put(&mut self, name: &str, part: Id, at: Transform) -> Id {
        self.place(name, Source::Part { id: part }, at)
    }

    /// Makes a part and places it once
    pub fn one(&mut self, name: &str, material: &str, steps: Vec<(&str, FeatureKind)>, at: Transform) -> Id {
        let part = self.part(name, material, steps);
        self.put(name, part, at)
    }

    pub fn component(&mut self, name: &str, key: &str, at: Transform) -> Id {
        self.place(name, Source::Component { key: key.into(), length: None }, at)
    }

    pub fn stock(&mut self, name: &str, key: &str, length: f64, at: Transform) -> Id {
        self.place(name, Source::Component { key: key.into(), length: Some(length) }, at)
    }

    pub fn of(&self, key: &str) -> Done<&'a Component> {
        self.library.get(key).ok_or_else(|| format!("the component {key:?} is not in the library"))
    }

    pub fn electrical(&mut self, instance: Id, electrical: Electrical) {
        if let Some(i) = self.assembly.instances.iter_mut().find(|i| i.id == instance) {
            Arc::make_mut(i).electrical = Some(electrical);
        }
    }

    pub fn at(&self, instance: Id) -> Transform {
        self.assembly.instance(instance).map(|i| i.transform).unwrap_or_default()
    }

    pub fn fix(&mut self, parent: Id, children: &[Id]) {
        for c in children {
            let id = self.id("joint", &format!("{parent} {c}"));
            self.assembly.joints.push(Joint { id, ..Joint::fixed(parent, *c) });
        }
    }

    /// Everything that has no parent yet becomes a child
    pub fn fix_rest(&mut self, parent: Id) {
        let joined: HashSet<Id> = self.assembly.joints.iter().map(|j| j.child).collect();
        let rest: Vec<Id> = self.assembly.instances.iter().map(|i| i.id).filter(|i| *i != parent && !joined.contains(i)).collect();
        self.fix(parent, &rest);
    }

    /// `origin` and `axis` are in the coordinates of the assembly
    pub fn joint(&mut self, name: &str, kind: JointKind, parent: Id, child: Id, origin: Vec3, axis: Vec3, limits: Option<[f64; 2]>) -> Id {
        let back = self.at(parent).inverse();
        let id = self.id("joint", name);
        let j = Joint { id, name: name.into(), kind, origin: back.point(origin), axis: back.direction(axis), limits, ..Joint::fixed(parent, child) };
        self.assembly.joints.push(j);
        id
    }

    /// Position of a joint in a new project
    pub fn start(&mut self, joint: Id, value: f64) {
        if let Some(j) = self.assembly.joints.iter_mut().find(|j| j.id == joint) {
            j.value = value;
        }
    }

    pub fn follow(&mut self, joint: Id, other: Id, ratio: f64) {
        if let Some(j) = self.assembly.joints.iter_mut().find(|j| j.id == joint) {
            j.follows = Some(Follow { joint: other, ratio });
        }
    }

    pub fn mechanism(&mut self, name: &str, motor: &str, motors: u32, ratio: f64, limit: f64, joint: Option<Id>, kind: MechanismKind) -> Id {
        let id = self.id("mechanism", name);
        let mechanism = Mechanism { id, name: name.into(), motor: motor.into(), motors, ratio, efficiency: 0.9, current_limit_a: limit, joint, kind, extra: Map::new() };
        self.more.push(Command::PutMechanism { mechanism });
        id
    }

    pub fn wire(&mut self, name: &str, kind: WireKind, from: (Id, &str), to: (Id, &str)) {
        let id = self.id("wire", name);
        let end = |(instance, port): (Id, &str)| WireEnd { instance, port: port.into(), path: vec![] };
        self.more.push(Command::PutWire { wire: Wire { id, name: name.into(), kind, from: end(from), to: end(to), channel: None, auto: false, awg: None, breaker_a: None, length_mm: None, extra: Map::new() } });
    }

    /// A named position of the robot
    pub fn pose(&mut self, name: &str, values: BTreeMap<Id, f64>, start: bool) {
        let id = self.id("pose", name);
        let extra = Map::from_iter([(MADE.to_owned(), json!(values))]);
        self.poses.push(Pose { id, start, extra, ..Pose::new(name, values) });
    }

    pub fn tell(&mut self, name: &'static str, value: f64, unit: &'static str) {
        self.info.push(Info { name, value, unit });
    }

    /// An assembly in this one that can be made again alone. The answer has what `build` gives.
    pub fn group<T>(&mut self, name: &str, record: Value, at: Transform, build: impl FnOnce(&mut Kit<'a>) -> Done<T>) -> Done<(Id, T)> {
        let base = self.id("group", name);
        let mut kit = Kit::new(self.library, base, name);
        kit.parts = std::mem::take(&mut self.parts);
        let result = build(&mut kit);
        self.parts = std::mem::take(&mut kit.parts);
        let value = result?;
        self.inner.append(&mut kit.inner);
        self.more.append(&mut kit.more);
        self.poses.append(&mut kit.poses);
        self.inner.push(kit.marked(record));
        let id = self.inner.last().map(|a| a.id).unwrap_or_default();
        Ok((self.place(name, Source::Assembly { id }, at), value))
    }

    /// The assembly with the record and the list of its items
    fn marked(&mut self, mut record: Value) -> Assembly {
        let mut a = std::mem::replace(&mut self.assembly, Assembly::new("empty"));
        if !record.is_null() {
            record["base"] = json!(self.base);
            a.extra.insert(RECORD.into(), record);
        }
        let more: Vec<Id> = self.more.iter().filter_map(|c| match c {
            Command::PutMechanism { mechanism } => Some(mechanism.id),
            Command::PutWire { wire } => Some(wire.id),
            _ => None,
        }).collect();
        let (items, joints): (Vec<Id>, Vec<Id>) = (a.instances.iter().map(|i| i.id).collect(), a.joints.iter().map(|j| j.id).collect());
        a.extra.insert(MADE.into(), json!({ "items": items, "joints": joints, "more": more }));
        a
    }

    /// The command that adds the result to `into`, or replaces `old` (a part or an assembly that was made before)
    pub fn finish(mut self, document: &Document, record: Value, single: bool, label: String, into: Placement, old: Option<Id>) -> Done<Command> {
        let mut commands = vec![];
        if single {
            let mut part = self.parts.pop().ok_or("the maker made no part")?;
            let mut record = record;
            record["base"] = json!(self.base);
            part.extra.insert(RECORD.into(), record);
            if let Some(id) = old {
                part.id = id;
            }
            let place = old.is_none().then_some(into);
            return Ok(Command::Batch { label, commands: vec![Command::PutPart { part: merge_part(document, part), place }] });
        }
        let mut assembly = self.marked(record);
        if let Some(id) = old {
            assembly.id = id;
        }
        commands.extend(self.parts.into_iter().map(|p| Command::PutPart { part: merge_part(document, p), place: None }));
        let before = old.and_then(|id| document.assembly(id));
        let mut old_items: Vec<&Arc<Instance>> = before.iter().flat_map(|b| &b.instances).collect();
        for mut a in self.inner {
            if let Some(o) = document.assembly(a.id) {
                merge_assembly(o, &mut a);
                old_items.extend(&o.instances);
            }
            commands.push(Command::PutAssembly { assembly: a, place: None });
        }
        if let Some(b) = before {
            merge_assembly(b, &mut assembly);
        }
        commands.push(Command::PutAssembly { assembly, place: old.is_none().then_some(into) });
        let made: HashSet<Id> = self.more.iter().filter_map(|c| match c {
            Command::PutMechanism { mechanism } => Some(mechanism.id),
            Command::PutWire { wire } => Some(wire.id),
            _ => None,
        }).collect();
        commands.extend(self.more);
        let poses = self.poses;
        let mut all = Command::Batch { label, commands };
        if let Some(b) = before {
            // Parts that nothing uses any more, and mechanisms and wires that are not there any more
            let (draft, _) = all.apply(document).map_err(|e| e.to_string())?;
            let used: HashSet<Id> = draft.assemblies.iter().flat_map(|a| &a.instances).filter_map(|i| if let Source::Part { id } = i.source { Some(id) } else { None }).collect();
            let old_parts = old_items.iter().filter_map(|i| if let Source::Part { id } = i.source { Some(id) } else { None });
            let mut gone: Vec<Id> = old_parts.filter(|p| !used.contains(p) && draft.part(*p).is_some_and(|p| p.extra.contains_key(MADE))).collect();
            gone.extend(ids(&b.extra, "more").into_iter().filter(|m| !made.contains(m) && (draft.mechanisms.iter().any(|x| x.id == *m) || draft.wires.iter().any(|x| x.id == *m))));
            gone.sort();
            gone.dedup();
            if let (false, Command::Batch { commands, .. }) = (gone.is_empty(), &mut all) {
                commands.push(Command::Delete { ids: gone });
            }
        }
        if !poses.is_empty() {
            let (draft, _) = all.apply(document).map_err(|e| e.to_string())?;
            let value = json!(merge_poses(&draft, poses, before.is_none()));
            if let Command::Batch { commands, .. } = &mut all {
                commands.push(Command::SetData { key: POSES.into(), value });
            }
        }
        Ok(all)
    }
}

fn ids(extra: &Map<String, Value>, key: &str) -> Vec<Id> {
    extra.get(MADE).and_then(|m| serde_json::from_value(m[key].clone()).ok()).unwrap_or_default()
}

/// Keeps the poses that the person made, changed or deleted, inside the limits that are now there
fn merge_poses(draft: &Document, made: Vec<Pose>, new: bool) -> Vec<Pose> {
    let mut out = draft.poses();
    let started = out.iter().any(|p| p.start);
    for p in made {
        match out.iter_mut().find(|o| o.id == p.id) {
            Some(o) if o.extra.get(MADE) == Some(&json!(o.values)) => (o.values, o.extra) = (p.values, p.extra),
            None if new => out.push(Pose { start: p.start && !started, ..p }),
            _ => {}
        }
    }
    let limits: HashMap<Id, [f64; 2]> = draft.assemblies.iter().flat_map(|a| &a.joints).filter_map(|j| Some((j.id, j.limits?))).collect();
    out.iter_mut().flat_map(|p| &mut p.values).for_each(|(j, v)| if let Some([low, high]) = limits.get(j) { *v = v.clamp(*low, *high) });
    out
}

/// Keeps the name, the material, the colour and the steps of the person
fn merge_part(document: &Document, mut new: Part) -> Part {
    let Some(old) = document.part(new.id) else { return new };
    let made = |key: &str| old.extra.get(MADE).and_then(|m| m[key].as_str());
    if made("name") != Some(&old.name) {
        new.name = old.name.clone();
    }
    if made("material") != Some(&old.material) {
        new.material = old.material.clone();
    }
    new.color = old.color.clone().or(new.color);
    new.mass_kg = new.mass_kg.or(old.mass_kg);
    let steps = ids(&old.extra, "steps");
    new.features.extend(old.features.iter().filter(|f| !steps.contains(&f.id)).cloned());
    new
}

/// Keeps the instances and joints of the person, the wiring data, and the positions of the joints
fn merge_assembly(old: &Assembly, new: &mut Assembly) {
    if old.extra.get(RECORD).is_some_and(|r| r["name"] != json!(old.name)) {
        new.name = old.name.clone();
    }
    for i in &mut new.instances {
        if let Some(o) = old.instance(i.id) {
            let i = Arc::make_mut(i);
            i.electrical = o.electrical.clone().or(i.electrical.take());
            (i.color, i.hidden) = (o.color.clone(), o.hidden);
        }
    }
    for j in &mut new.joints {
        if let Some(o) = old.joints.iter().find(|o| o.id == j.id) {
            j.value = j.limits.map_or(o.value, |[low, high]| o.value.clamp(low, high));
        }
    }
    let (items, joints) = (ids(&old.extra, "items"), ids(&old.extra, "joints"));
    new.instances.extend(old.instances.iter().filter(|i| !items.contains(&i.id)).cloned());
    let there: HashSet<Id> = new.instances.iter().map(|i| i.id).collect();
    let mut child: HashSet<Id> = new.joints.iter().map(|j| j.child).collect();
    for j in old.joints.iter().filter(|j| !joints.contains(&j.id) && there.contains(&j.parent) && there.contains(&j.child)) {
        if child.insert(j.child) {
            new.joints.push(j.clone());
        }
    }
    // Chains that the person closed
    let moving: HashSet<Id> = new.joints.iter().map(|j| j.id).collect();
    new.loops.extend(old.loops.iter().filter(|l| there.contains(&l.parent) && there.contains(&l.child) && l.sets.iter().all(|j| moving.contains(j))).cloned());
}
