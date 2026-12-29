//! Assemblies: instances of parts, library components and other assemblies, and the joints between them.
//!
//! Joints make a tree: each instance has at most one parent. A joint is placed in the coordinates of its parent, so it
//! moves with it. The stored transform of an instance is its rest position; `value` moves the child from there.

use crate::math::{Transform, Vec3, unit};
use crate::part::{check_color, check_name};
use crate::{Error, Id, Loop, Result};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// What an instance shows
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Source {
    Part { id: Id },
    Assembly { id: Id },
    /// Component of the library, by its key
    Component {
        key: String,
        /// For components that are cut to length
        #[serde(default, skip_serializing_if = "Option::is_none")]
        length: Option<f64>,
    },
}

/// Data of an electrical device in the robot
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Electrical {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub can_id: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub can_bus: Option<String>,
    /// Channel of the power distribution
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub breaker_a: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wire_awg: Option<u8>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Instance {
    #[serde(default)]
    pub id: Id,
    pub name: String,
    pub source: Source,
    #[serde(default)]
    pub transform: Transform,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub electrical: Option<Electrical>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Instance {
    pub fn new(name: impl Into<String>, source: Source, transform: Transform) -> Self {
        Instance { id: Id::new(), name: name.into(), source, transform, hidden: false, color: None, electrical: None, extra: Map::new() }
    }

    pub fn validate(&self) -> Result<()> {
        check_name(&self.name)?;
        check_color(&self.color)?;
        self.transform.checked()?;
        match &self.source {
            Source::Component { key, .. } if key.is_empty() => Err(Error::Validation("a component needs a key".into())),
            Source::Component { length: Some(l), .. } if !(crate::MIN_SIZE..=crate::MAX_SIZE).contains(l) => {
                Err(Error::Validation(format!("the length of {:?} is not usable: {l} mm", self.name)))
            }
            _ => Ok(()),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JointKind {
    Fixed,
    /// `value` is an angle in degrees
    Revolute,
    /// `value` is a distance in millimetres
    Slider,
}

/// A gear, a belt or a cascade: the value of the joint is `ratio` times the value of another joint of the assembly
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Follow {
    pub joint: Id,
    pub ratio: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Joint {
    #[serde(default)]
    pub id: Id,
    pub name: String,
    pub kind: JointKind,
    pub parent: Id,
    pub child: Id,
    /// In the coordinates of the parent
    #[serde(default)]
    pub origin: Vec3,
    #[serde(default = "up")]
    pub axis: Vec3,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limits: Option<[f64; 2]>,
    /// Not used while the joint follows another one
    #[serde(default)]
    pub value: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub follows: Option<Follow>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

pub(crate) fn up() -> Vec3 {
    [0.0, 0.0, 1.0]
}

impl Joint {
    pub fn fixed(parent: Id, child: Id) -> Self {
        Joint { id: Id::new(), name: "Fixed".into(), kind: JointKind::Fixed, parent, child, origin: [0.0; 3], axis: up(), limits: None, value: 0.0, follows: None, extra: Map::new() }
    }

    pub fn validate(&self) -> Result<()> {
        let bad = |text: String| Err(Error::Validation(format!("joint {:?}: {text}", self.name)));
        check_name(&self.name)?;
        if self.parent == self.child {
            return bad("an instance cannot be joined to itself".into());
        }
        if unit(self.axis).is_none() || self.origin.iter().any(|v| !v.is_finite()) || !self.value.is_finite() {
            return bad("the axis, the origin or the value is not usable".into());
        }
        if let Some([low, high]) = self.limits {
            if !low.is_finite() || !high.is_finite() || low > high {
                return bad("the lower limit must not be above the upper limit".into());
            }
            if !(low..=high).contains(&self.value) {
                return bad(format!("{} is outside the limits {low} to {high}", self.value));
            }
        }
        Ok(())
    }

    /// Movement of the child in the coordinates of the parent
    pub fn motion(&self, value: f64) -> Transform {
        match self.kind {
            JointKind::Fixed => Transform::default(),
            JointKind::Revolute => Transform::turn_about(self.origin, self.axis, value.to_radians()),
            JointKind::Slider => Transform::translation(crate::math::scale(unit(self.axis).unwrap_or(up()), value)),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Assembly {
    #[serde(default)]
    pub id: Id,
    pub name: String,
    #[serde(default)]
    pub instances: Vec<Arc<Instance>>,
    #[serde(default)]
    pub joints: Vec<Joint>,
    /// Connections that close a chain of joints
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub loops: Vec<Loop>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Assembly {
    pub fn new(name: impl Into<String>) -> Self {
        Assembly { id: Id::new(), name: name.into(), instances: vec![], joints: vec![], loops: vec![], extra: Map::new() }
    }

    pub fn instance(&self, id: Id) -> Option<&Arc<Instance>> {
        self.instances.iter().find(|i| i.id == id)
    }

    /// Position of a joint, also of one that follows or that a closed chain moves. `values` replaces stored values.
    pub fn value(&self, joint: &Joint, values: &HashMap<Id, f64>) -> f64 {
        let (master, ratio) = self.master(joint);
        let found = if self.loops.is_empty() { None } else { self.settled(values).get(&master.id).copied() };
        ratio * found.or(values.get(&master.id).copied()).unwrap_or(master.value)
    }

    /// The instance and everything that is joined below it
    pub fn with_children(&self, id: Id) -> Vec<Id> {
        let mut children: HashMap<Id, Vec<Id>> = HashMap::new();
        for j in &self.joints {
            children.entry(j.parent).or_default().push(j.child);
        }
        let (mut out, mut next) = (vec![], vec![id]);
        while let Some(i) = next.pop() {
            out.push(i);
            next.extend(children.get(&i).into_iter().flatten());
        }
        out
    }

    /// Placement of every instance with the joints at their values. `values` replaces stored values, for example during a
    /// simulation.
    pub fn poses(&self, values: &HashMap<Id, f64>) -> HashMap<Id, Transform> {
        if self.loops.is_empty() { self.raw_poses(values) } else { self.raw_poses(&self.settled(values)) }
    }

    /// The same without the closed chains
    pub(crate) fn raw_poses(&self, values: &HashMap<Id, f64>) -> HashMap<Id, Transform> {
        let rest: HashMap<Id, Transform> = self.instances.iter().map(|i| (i.id, i.transform)).collect();
        let by_child: HashMap<Id, &Joint> = self.joints.iter().map(|j| (j.child, j)).collect();
        let mut done: HashMap<Id, Transform> = HashMap::new();
        for i in &self.instances {
            // Up to the first placed ancestor, then back down
            let (mut path, mut at) = (vec![], i.id);
            while !done.contains_key(&at) && !path.contains(&at) {
                path.push(at);
                match by_child.get(&at) {
                    Some(j) if rest.contains_key(&j.parent) => at = j.parent,
                    _ => break,
                }
            }
            for id in path.into_iter().rev() {
                let pose = match by_child.get(&id) {
                    Some(j) if done.contains_key(&j.parent) => {
                        let local = rest[&j.parent].inverse().then_local(&rest[&id]);
                        let (master, ratio) = self.master(j);
                        let value = ratio * values.get(&master.id).copied().unwrap_or(master.value);
                        done[&j.parent].then_local(&j.motion(value)).then_local(&local)
                    }
                    _ => rest[&id],
                };
                done.insert(id, pose);
            }
        }
        done
    }

    pub fn validate(&self) -> Result<()> {
        check_name(&self.name)?;
        let mut ids = HashSet::new();
        for i in &self.instances {
            i.validate()?;
            if !ids.insert(i.id) {
                return Err(Error::Validation(format!("two instances share the id {}", i.id)));
            }
        }
        let (mut joints, mut parent_of) = (HashSet::new(), HashMap::new());
        for j in &self.joints {
            j.validate()?;
            if !joints.insert(j.id) {
                return Err(Error::Validation(format!("two joints share the id {}", j.id)));
            }
            for end in [j.parent, j.child] {
                if !ids.contains(&end) {
                    return Err(Error::Validation(format!("joint {:?} uses an instance that does not exist", j.name)));
                }
            }
            if parent_of.insert(j.child, j.parent).is_some() {
                let name = self.instance(j.child).map_or("", |i| &i.name);
                return Err(Error::Validation(format!("{name:?} is already joined to another instance")));
            }
        }
        for j in &self.joints {
            let bad = |text: &str| Err(Error::Validation(format!("joint {:?}: {text}", j.name)));
            let (mut at, mut steps) = (j, 0);
            while let Some(f) = at.follows {
                let Some(next) = self.joints.iter().find(|n| n.id == f.joint && n.kind != JointKind::Fixed) else {
                    return bad("it follows a joint that does not move");
                };
                if !f.ratio.is_finite() || f.ratio == 0.0 || f.ratio.abs() > 1e4 || at.kind == JointKind::Fixed {
                    return bad("the ratio is not usable");
                }
                (at, steps) = (next, steps + 1);
                if steps > self.joints.len() {
                    return bad("the joints follow each other in a circle");
                }
            }
        }
        for &start in parent_of.keys() {
            let (mut at, mut steps) = (start, 0);
            while let Some(&p) = parent_of.get(&at) {
                (at, steps) = (p, steps + 1);
                if steps > parent_of.len() {
                    return Err(Error::Validation("the joints make a circle".into()));
                }
            }
        }
        self.validate_loops()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::{length, sub};

    fn at(name: &str, x: f64) -> Arc<Instance> {
        Arc::new(Instance::new(name, Source::Component { key: "box".into(), length: None }, Transform::translation([x, 0.0, 0.0])))
    }

    #[test]
    fn joints_move_everything_below_them() {
        let mut a = Assembly::new("arm");
        a.instances = vec![at("claw", 200.0), at("arm", 100.0), at("base", 0.0)]; // children first, on purpose
        let (claw, arm, base) = (a.instances[0].id, a.instances[1].id, a.instances[2].id);
        a.joints = vec![Joint::fixed(arm, claw), Joint { kind: JointKind::Revolute, origin: [100.0, 0.0, 0.0], value: 90.0, ..Joint::fixed(base, arm) }];
        a.validate().unwrap();
        let p = a.poses(&HashMap::new());
        let near = |id, want| assert!(length(sub(p[&id].at, want)) < 1e-9, "{:?}", p[&id].at);
        near(base, [0.0, 0.0, 0.0]);
        near(arm, [100.0, 0.0, 0.0]);
        near(claw, [100.0, 100.0, 0.0]);
        assert_eq!(a.with_children(arm).len(), 2);
        let p = a.poses(&HashMap::from([(a.joints[1].id, 180.0)]));
        assert!(length(sub(p[&claw].at, [0.0, 0.0, 0.0])) < 1e-9);
    }

    #[test]
    fn a_joint_follows_another_one() {
        let mut a = Assembly::new("a");
        a.instances = (0..4).map(|n| at(&n.to_string(), 0.0)).collect();
        let id: Vec<Id> = a.instances.iter().map(|i| i.id).collect();
        let slider = |child| Joint { kind: JointKind::Slider, axis: [1.0, 0.0, 0.0], ..Joint::fixed(id[0], child) };
        a.joints = vec![slider(id[1]), slider(id[2]), slider(id[3])];
        let joints: Vec<Id> = a.joints.iter().map(|j| j.id).collect();
        a.joints[0].value = 100.0;
        a.joints[1].follows = Some(Follow { joint: joints[0], ratio: 0.5 });
        a.joints[2].follows = Some(Follow { joint: joints[1], ratio: -2.0 });
        a.validate().unwrap();
        let x = |values: &[(Id, f64)]| {
            let p = a.poses(&values.iter().copied().collect());
            [1, 2, 3].map(|n| p[&id[n]].at[0])
        };
        assert_eq!(x(&[]), [100.0, 50.0, -100.0]);
        // Only the first joint has a value of its own
        assert_eq!(x(&[(joints[0], 10.0), (joints[1], 99.0)]), [10.0, 5.0, -10.0]);
        a.joints[0].follows = Some(Follow { joint: joints[2], ratio: 1.0 });
        assert!(a.validate().unwrap_err().to_string().contains("circle"));
        a.joints[0].follows = Some(Follow { joint: Id::new(), ratio: 1.0 });
        assert!(a.validate().is_err());
    }

    #[test]
    fn a_circle_and_two_parents_are_refused() {
        let mut a = Assembly::new("a");
        a.instances = vec![at("1", 0.0), at("2", 1.0), at("3", 2.0)];
        let id: Vec<Id> = a.instances.iter().map(|i| i.id).collect();
        a.joints = vec![Joint::fixed(id[0], id[1]), Joint::fixed(id[1], id[0])];
        assert!(a.validate().unwrap_err().to_string().contains("circle"));
        a.joints = vec![Joint::fixed(id[0], id[2]), Joint::fixed(id[1], id[2])];
        assert!(a.validate().is_err());
    }

    #[test]
    fn a_value_stays_in_its_limits() {
        let j = Joint { kind: JointKind::Slider, limits: Some([0.0, 500.0]), value: 600.0, ..Joint::fixed(Id::new(), Id::new()) };
        assert!(j.validate().is_err());
    }
}
