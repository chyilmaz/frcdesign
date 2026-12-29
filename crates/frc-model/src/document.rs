//! The document: everything that is saved in a project.
//!
//! Entities are behind `Arc`, so a copy of a document is cheap and shares everything that did not change. Undo, recovery
//! and proposals of the assistant all use such copies.

use crate::part::check_name;
use crate::{Assembly, Error, Id, Instance, Mechanism, Note, Part, Result, Source, Wire};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

/// Lengths and angles are always stored in these units; the window can show others
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Units {
    #[default]
    Mm,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Document {
    pub name: String,
    pub units: Units,
    /// Year of the game whose rules apply
    pub season: Option<u16>,
    /// The assembly of the complete robot
    pub root: Id,
    pub parts: Vec<Arc<Part>>,
    pub assemblies: Vec<Arc<Assembly>>,
    pub mechanisms: Vec<Arc<Mechanism>>,
    pub wires: Vec<Arc<Wire>>,
    pub notes: Vec<Arc<Note>>,
    /// Unknown fields from a file, kept and written back unchanged
    pub extra: Map<String, Value>,
}

/// Key of the named positions of the robot in `Document::extra`
pub const POSES: &str = "poses";

/// A named position of the robot, for example "Start" or "Score"
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pose {
    #[serde(default)]
    pub id: Id,
    pub name: String,
    /// Positions of joints. The others stay where they are.
    #[serde(default)]
    pub values: BTreeMap<Id, f64>,
    /// The robot starts the match like this
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub start: bool,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Pose {
    pub fn new(name: impl Into<String>, values: BTreeMap<Id, f64>) -> Pose {
        Pose { id: Id::new(), name: name.into(), values, start: false, extra: Map::new() }
    }
}

impl Default for Document {
    fn default() -> Self {
        Document::new("Robot")
    }
}

impl Document {
    pub fn new(name: impl Into<String>) -> Self {
        let robot = Assembly::new("Robot");
        Document {
            name: name.into(),
            units: Units::Mm,
            season: None,
            root: robot.id,
            parts: vec![],
            assemblies: vec![Arc::new(robot)],
            mechanisms: vec![],
            wires: vec![],
            notes: vec![],
            extra: Map::new(),
        }
    }

    pub fn part(&self, id: Id) -> Option<&Arc<Part>> {
        self.parts.iter().find(|p| p.id == id)
    }

    pub fn assembly(&self, id: Id) -> Option<&Arc<Assembly>> {
        self.assemblies.iter().find(|a| a.id == id)
    }

    /// The named positions of the robot
    pub fn poses(&self) -> Vec<Pose> {
        self.extra.get(POSES).and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default()
    }

    /// Without poses the document has no field for them
    pub fn set_poses(&mut self, poses: Vec<Pose>) {
        if poses.is_empty() {
            self.extra.remove(POSES);
        } else {
            self.extra.insert(POSES.into(), serde_json::to_value(poses).expect("a pose is plain data"));
        }
    }

    /// An instance and the assembly that has it
    pub fn instance(&self, id: Id) -> Option<(&Arc<Assembly>, &Arc<Instance>)> {
        self.assemblies.iter().find_map(|a| a.instances.iter().find(|i| i.id == id).map(|i| (a, i)))
    }

    /// Checks every entity and every reference
    pub fn validate(&self) -> Result<()> {
        check_name(&self.name)?;
        let mut ids = HashSet::new();
        let mut once = |id: Id| if ids.insert(id) { Ok(()) } else { Err(Error::Validation(format!("two items share the id {id}"))) };
        for p in &self.parts {
            once(p.id)?;
            p.validate()?;
        }
        for a in &self.assemblies {
            once(a.id)?;
            a.validate()?;
            a.instances.iter().try_for_each(|i| once(i.id))?;
        }
        for m in &self.mechanisms {
            once(m.id)?;
            m.validate()?;
        }
        for w in &self.wires {
            once(w.id)?;
            w.validate()?;
        }
        for n in &self.notes {
            once(n.id)?;
            n.validate()?;
        }

        let parts: HashSet<Id> = self.parts.iter().map(|p| p.id).collect();
        let assemblies: HashMap<Id, &Assembly> = self.assemblies.iter().map(|a| (a.id, &**a)).collect();
        let instances: HashSet<Id> = self.assemblies.iter().flat_map(|a| a.instances.iter().map(|i| i.id)).collect();
        if !assemblies.contains_key(&self.root) {
            return Err(Error::Validation("the project has no robot assembly".into()));
        }
        for i in self.assemblies.iter().flat_map(|a| &a.instances) {
            let known = match &i.source {
                Source::Part { id } => parts.contains(id),
                Source::Assembly { id } => assemblies.contains_key(id),
                Source::Component { .. } => true,
            };
            if !known {
                return Err(Error::Validation(format!("{:?} uses a part or an assembly that does not exist", i.name)));
            }
        }
        for w in &self.wires {
            if ![&w.from, &w.to].into_iter().all(|e| instances.contains(&e.instance) && e.path.iter().all(|id| instances.contains(id))) {
                return Err(Error::Validation(format!("wire {:?} ends at a device that does not exist", w.name)));
            }
        }
        let joints: HashSet<Id> = self.assemblies.iter().flat_map(|a| a.joints.iter().map(|j| j.id)).collect();
        if let Some(m) = self.mechanisms.iter().find(|m| m.joint.is_some_and(|j| !joints.contains(&j))) {
            return Err(Error::Validation(format!("mechanism {:?} uses a joint that does not exist", m.name)));
        }
        let mut done = HashSet::new();
        assemblies.keys().try_for_each(|id| no_circle(*id, &assemblies, &mut vec![], &mut done))
    }
}

/// An assembly must not contain itself
fn no_circle(id: Id, all: &HashMap<Id, &Assembly>, path: &mut Vec<Id>, done: &mut HashSet<Id>) -> Result<()> {
    if path.contains(&id) {
        return Err(Error::Validation(format!("assembly {:?} contains itself", all[&id].name)));
    }
    if done.contains(&id) {
        return Ok(());
    }
    if path.len() > 200 {
        return Err(Error::Validation("the assemblies are nested too deep".into()));
    }
    path.push(id);
    for i in &all[&id].instances {
        if let Source::Assembly { id } = i.source {
            no_circle(id, all, path, done)?;
        }
    }
    path.pop();
    done.insert(id);
    Ok(())
}
