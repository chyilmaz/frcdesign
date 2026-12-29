//! The robot as a flat list: every part and component at its place, with the shapes they share.

use crate::Library;
use crate::materials::material_of;
use frc_geometry::{Body, Engine, canonical};
use frc_model::math::Vec3;
use frc_model::{Document, FeatureKind, Id, JointKind, Source, Transform};
use std::collections::HashMap;
use std::sync::Arc;

/// What a shape belongs to
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Origin {
    Part(Id),
    Component(String),
    /// The component is not in the library of this computer
    Missing(String),
}

/// One shape; `steps` is empty when there is nothing to show
#[derive(Clone, Debug)]
pub struct Shape {
    pub origin: Origin,
    pub steps: Vec<FeatureKind>,
    /// The feature of each step
    pub features: Vec<Id>,
}

/// Items that the rules do not count as the robot
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Aside {
    /// Not in the weight without bumpers, the frame perimeter and the extension
    Bumper,
    /// A game piece or an element of the field
    Outside,
}

/// Key in the additional data of a part or an assembly that says it: `bumper` or `outside`
pub const ASIDE: &str = "aside";

fn aside(document: &Document, id: Id) -> Option<Aside> {
    let extra = document.part(id).map(|p| &p.extra).or_else(|| document.assembly(id).map(|a| &a.extra))?;
    let made = extra.get(crate::kit::RECORD).and_then(|r| r["id"].as_str());
    match extra.get(ASIDE).and_then(|v| v.as_str()).or(made)? {
        "bumper" => Some(Aside::Bumper),
        "outside" | "piece" | "field" => Some(Aside::Outside),
        _ => None,
    }
}

#[derive(Clone, Debug)]
pub struct Leaf {
    /// Instances from the root assembly down to this one
    pub path: Vec<Id>,
    pub name: String,
    pub shape: usize,
    /// In the coordinates of the robot
    pub transform: Transform,
    pub color: String,
    pub hidden: bool,
    /// Moves relative to the frame by a joint that is not fixed
    pub moving: bool,
    pub aside: Option<Aside>,
}

#[derive(Clone, Debug, Default)]
pub struct Scene {
    pub shapes: Vec<Shape>,
    pub leaves: Vec<Leaf>,
    /// Mass in kg and middle of the wires with a known one
    pub wires: Vec<(f64, Vec3)>,
    /// Belts, chains and ropes that are not parts of the project
    pub drives: Vec<crate::drives::Drive>,
}

/// Colour of a component when the instance has none
fn category_color(category: &str) -> &'static str {
    match category {
        "motor" => "#3a3f47",
        "motor_controller" | "electronics" | "sensor" => "#23262b",
        "power" => "#b3433a",
        "wheel" => "#3d434b",
        "swerve_module" => "#6d7682",
        "structure" => "#c3c8ce",
        "shaft" | "bearing" | "fastener" => "#9aa1aa",
        "gearbox" | "power_transmission" => "#7f8893",
        "pneumatics" => "#5a7f9e",
        _ => "#a7adb5",
    }
}

struct Walk<'a> {
    document: &'a Document,
    library: &'a Library,
    values: &'a HashMap<Id, f64>,
    scene: Scene,
    known: HashMap<String, usize>,
}

impl Walk<'_> {
    fn shape(&mut self, key: String, make: impl FnOnce() -> Shape) -> usize {
        *self.known.entry(key).or_insert_with(|| {
            self.scene.shapes.push(make());
            self.scene.shapes.len() - 1
        })
    }

    fn assembly(&mut self, id: Id, at: Transform, path: &[Id], hidden: bool, moving: bool, beside: Option<Aside>) {
        let (document, library) = (self.document, self.library);
        let Some(assembly) = document.assembly(id) else { return };
        let beside = beside.or_else(|| aside(document, id));
        let poses = assembly.poses(self.values);
        let mut moves: std::collections::HashSet<Id> = Default::default();
        for j in assembly.joints.iter().filter(|j| j.kind != JointKind::Fixed) {
            moves.extend(assembly.with_children(j.child));
        }
        for i in &assembly.instances {
            let transform = at.then_local(&poses[&i.id]);
            let path: Vec<Id> = path.iter().copied().chain([i.id]).collect();
            let (hidden, moving) = (hidden || i.hidden, moving || moves.contains(&i.id));
            let (shape, color) = match &i.source {
                Source::Assembly { id } => {
                    self.assembly(*id, transform, &path, hidden, moving, beside);
                    continue;
                }
                Source::Part { id } => {
                    let Some(part) = document.part(*id) else { continue };
                    let shape = self.shape(id.to_string(), || {
                        let (steps, features) = canonical(&part.features);
                        Shape { origin: Origin::Part(*id), steps, features }
                    });
                    let color = part.color.clone().unwrap_or_else(|| material_of(&part.material).map_or("#a7adb5", |m| m.color).into());
                    (shape, color)
                }
                Source::Component { key, length } => {
                    let found = library.get(key);
                    let shape = self.shape(format!("{key} {length:?}"), || {
                        let (steps, features) = found.and_then(|c| c.features(*length)).map(|f| canonical(&f)).unwrap_or_default();
                        let origin = if found.is_some() { Origin::Component(key.clone()) } else { Origin::Missing(key.clone()) };
                        Shape { origin, steps, features }
                    });
                    (shape, found.map_or("#ff5c5c", |c| category_color(&c.category)).to_string())
                }
            };
            let color = i.color.clone().unwrap_or(color);
            let beside = beside.or_else(|| if let Source::Part { id } = &i.source { aside(document, *id) } else { None });
            self.scene.leaves.push(Leaf { path, name: i.name.clone(), shape, transform, color, hidden, moving, aside: beside });
        }
    }
}

/// Places only, in the order of the leaves
fn places(document: &Document, id: Id, at: Transform, values: &HashMap<Id, f64>, out: &mut Vec<Transform>) {
    let Some(assembly) = document.assembly(id) else { return };
    let poses = assembly.poses(values);
    for i in &assembly.instances {
        let here = at.then_local(&poses[&i.id]);
        match &i.source {
            Source::Assembly { id } => places(document, *id, here, values, out),
            Source::Part { id } if document.part(*id).is_none() => {}
            _ => out.push(here),
        }
    }
}

impl Scene {
    /// Places of the leaves for other positions of the joints. Much faster than a new scene.
    pub fn places(document: &Document, values: &HashMap<Id, f64>) -> Vec<Transform> {
        let mut out = vec![];
        places(document, document.root, Transform::default(), values, &mut out);
        out
    }

    /// `values` replaces the stored values of joints
    pub fn of(document: &Document, library: &Library, values: &HashMap<Id, f64>) -> Scene {
        Scene::of_assembly(document, library, document.root, values)
    }

    pub fn of_assembly(document: &Document, library: &Library, assembly: Id, values: &HashMap<Id, f64>) -> Scene {
        let mut walk = Walk { document, library, values, scene: Scene::default(), known: HashMap::new() };
        walk.assembly(assembly, Transform::default(), &[], false, false, None);
        walk.scene
    }

    /// Bodies of all shapes, `None` where there is nothing or the geometry failed. Works on several threads.
    pub fn bodies(&self, engine: &Engine) -> Vec<Option<Arc<Body>>> {
        let next = std::sync::atomic::AtomicUsize::new(0);
        let results = std::sync::Mutex::new(vec![None; self.shapes.len()]);
        std::thread::scope(|s| {
            for _ in 0..self.shapes.len().min(4) {
                s.spawn(|| {
                    loop {
                        let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        let Some(shape) = self.shapes.get(i) else { break };
                        if !shape.steps.is_empty() {
                            let body = engine.body(&shape.steps).ok();
                            results.lock().unwrap()[i] = body;
                        }
                    }
                });
            }
        });
        results.into_inner().unwrap()
    }
}
