//! Copied items that can go into any project: the instances, the joints between them, and the parts and assemblies they use

use crate::{Assembly, Document, Error, Id, Instance, Joint, Loop, Part, Result, Source, Transform};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Clip {
    pub instances: Vec<Instance>,
    pub joints: Vec<Joint>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub loops: Vec<Loop>,
    pub parts: Vec<Arc<Part>>,
    /// An assembly comes after the assemblies that it uses
    pub assemblies: Vec<Arc<Assembly>>,
}

impl Clip {
    /// The items are at the places where they are now
    pub fn of(doc: &Document, assembly: Id, ids: &[Id]) -> Result<Clip> {
        let a = doc.assembly(assembly).ok_or(Error::NotFound(assembly))?;
        let poses = a.poses(&HashMap::new());
        let mut clip = Clip::default();
        for id in ids {
            let i = a.instance(*id).ok_or(Error::NotFound(*id))?;
            clip.instances.push(Instance { transform: poses[id], ..(**i).clone() });
            clip.collect(doc, &i.source);
        }
        let inside: HashSet<&Id> = ids.iter().collect();
        for j in a.joints.iter().filter(|j| inside.contains(&j.parent) && inside.contains(&j.child)) {
            let limits = j.limits.map(|[low, high]| [low - j.value, high - j.value]);
            clip.joints.push(Joint { value: 0.0, limits, ..j.clone() });
        }
        let known: HashSet<Id> = clip.joints.iter().map(|j| j.id).collect();
        let loops: Vec<Loop> = a.loops.iter().filter(|l| inside.contains(&l.parent) && inside.contains(&l.child) && l.at.keys().all(|j| known.contains(j))).cloned().collect();
        if !loops.is_empty() {
            // Closed again where the items are now
            let ids = loops.iter().map(|l| l.id).collect();
            let mut now = Assembly { instances: clip.instances.iter().cloned().map(Arc::new).collect(), joints: clip.joints.clone(), loops, ..Assembly::new("clip") };
            now.renew(&ids, &HashMap::new())?;
            clip.loops = now.loops;
        }
        Ok(clip)
    }

    fn collect(&mut self, doc: &Document, source: &Source) {
        match source {
            Source::Part { id } if !self.parts.iter().any(|p| p.id == *id) => self.parts.extend(doc.parts.iter().find(|p| p.id == *id).cloned()),
            Source::Assembly { id } if !self.assemblies.iter().any(|a| a.id == *id) => {
                if let Some(a) = doc.assemblies.iter().find(|a| a.id == *id) {
                    a.instances.iter().for_each(|i| self.collect(doc, &i.source));
                    self.assemblies.push(a.clone());
                }
            }
            _ => {}
        }
    }

    /// Adds the items to an assembly. A part or an assembly that the project has already is used again; one that has the
    /// same ID and is different comes as a new one.
    pub(crate) fn paste(&self, doc: &mut Document, assembly: Id, by: &Transform, touched: &mut Vec<Id>) -> Result<()> {
        let mut other = HashMap::new();
        for p in &self.parts {
            match doc.parts.iter().find(|x| x.id == p.id) {
                Some(same) if same == p => {}
                Some(_) => {
                    let new = Part { id: Id::new(), ..(**p).clone() };
                    other.insert(p.id, new.id);
                    doc.parts.push(Arc::new(new));
                }
                None => doc.parts.push(p.clone()),
            }
        }
        for a in &self.assemblies {
            let mut new = (**a).clone();
            new.instances.iter_mut().filter(|i| changed(&i.source, &other)).for_each(|i| Arc::make_mut(i).source = renamed(&i.source, &other));
            match doc.assemblies.iter().find(|x| x.id == a.id) {
                Some(same) if **same == new => {}
                None => doc.assemblies.push(Arc::new(new)),
                Some(_) => {
                    new.id = Id::new();
                    other.insert(a.id, new.id);
                    let ids: HashMap<Id, Id> = new.instances.iter().map(|i| i.id).chain(new.joints.iter().map(|j| j.id)).map(|id| (id, Id::new())).collect();
                    new.instances.iter_mut().for_each(|i| Arc::make_mut(i).id = ids[&i.id]);
                    new.joints.iter_mut().for_each(|j| *j = moved(j, &ids));
                    new.loops = new.loops.iter().filter_map(|l| l.copied(&ids)).collect();
                    doc.assemblies.push(Arc::new(new));
                }
            }
        }
        let target = doc.assemblies.iter_mut().find(|a| a.id == assembly).map(Arc::make_mut).ok_or(Error::NotFound(assembly))?;
        let ids: HashMap<Id, Id> = self.instances.iter().map(|i| i.id).chain(self.joints.iter().map(|j| j.id)).map(|id| (id, Id::new())).collect();
        for i in &self.instances {
            let mut new = Instance { id: ids[&i.id], transform: by.then_local(&i.transform.checked()?), source: renamed(&i.source, &other), ..i.clone() };
            // Two devices with one CAN ID are always a fault
            if let Some(e) = &mut new.electrical {
                (e.can_id, e.channel) = (None, None);
            }
            touched.push(new.id);
            target.instances.push(Arc::new(new));
        }
        target.joints.extend(self.joints.iter().map(|j| moved(j, &ids)));
        target.loops.extend(self.loops.iter().filter_map(|l| l.copied(&ids)));
        Ok(())
    }
}

fn renamed(source: &Source, other: &HashMap<Id, Id>) -> Source {
    match source {
        Source::Part { id } => Source::Part { id: *other.get(id).unwrap_or(id) },
        Source::Assembly { id } => Source::Assembly { id: *other.get(id).unwrap_or(id) },
        s => s.clone(),
    }
}

fn changed(source: &Source, other: &HashMap<Id, Id>) -> bool {
    matches!(source, Source::Part { id } | Source::Assembly { id } if other.contains_key(id))
}

/// The same joint between the new items
fn moved(j: &Joint, ids: &HashMap<Id, Id>) -> Joint {
    let of = |id: Id| *ids.get(&id).unwrap_or(&id);
    let follows = j.follows.as_ref().and_then(|f| Some(crate::Follow { joint: *ids.get(&f.joint)?, ..f.clone() }));
    Joint { id: of(j.id), parent: of(j.parent), child: of(j.child), follows, ..j.clone() }
}
