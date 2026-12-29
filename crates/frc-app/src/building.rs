//! Builds a robot with the person, item by item. The window shows the place of the next item, and an item that comes near
//! it goes there exactly. The robot of the lesson is made again for each request, so the project keeps only its name.

use crate::{Answer, App, Reply, lock, matrix, shape_key, text};
use frc_geometry::Body;
use frc_model::{Command, Document, Id, Instance, Joint, MechanismKind, Part, Source, Transform, math};
use serde_json::{Value, json};

const IN: f64 = 25.4;
/// Sizes of the frame, and the height of its lower side above the floor
const LENGTH: f64 = 700.0;
const WIDTH: f64 = 650.0;
const FLOOR: f64 = 60.0;
/// Side of a module, and the distance from the outside of the frame to its wheel
const MODULE: f64 = 190.0;
const EDGE: f64 = IN + 67.2;
/// An item so near to its place goes there. More than the usual step of the handles, less than the size of any item.
const NEAR_MM: f64 = 20.0;
const SEASON: u16 = 2026;

/// Items of one step. The window has the texts for the code in each language.
struct Step {
    code: &'static str,
    items: Vec<Item>,
}

struct Item {
    name: &'static str,
    what: What,
    place: Transform,
    /// From its place to where the lesson puts it down, so the person has something to do
    away: Transform,
}

#[derive(Clone, Copy, PartialEq)]
enum What {
    /// Name of a part of the lesson
    Part(&'static str),
    Component(&'static str),
}

fn tube(name: &str, length: f64) -> Part {
    let kind = frc_model::FeatureKind::Tube { frame: Default::default(), width: IN, height: 2.0 * IN, wall: IN / 16.0, length };
    Part::new(name, "aluminium_6061", vec![frc_model::Feature::new("Tube", kind)])
}

fn parts() -> Vec<Part> {
    let mut pan = Part { material: "aluminium_5052".into(), ..Part::plate("Belly pan", LENGTH, WIDTH, 2.0) };
    // Open corners for the wheels
    let cut = IN + MODULE + 1.0;
    for (n, [x, y]) in [[0.0, 0.0], [LENGTH - cut, 0.0], [0.0, WIDTH - cut], [LENGTH - cut, WIDTH - cut]].into_iter().enumerate() {
        let kind = frc_model::FeatureKind::Box { frame: frc_model::Frame { origin: [x, y, 0.0], ..Default::default() }, size: [cut, cut, 2.0], mode: frc_model::Mode::Cut };
        pan.features.push(frc_model::Feature::new(format!("Corner {}", n + 1), kind));
    }
    vec![tube("Side rail 2x1", LENGTH), tube("Cross rail 2x1", WIDTH - 2.0 * IN), pan]
}

/// The Z axis of a tube to `z`, with its wide side up
fn lay(z: [f64; 3], at: [f64; 3]) -> Transform {
    Transform::from_frame(&frc_model::Frame { origin: at, z, x: [z[1], z[0], 0.0] })
}

fn steps() -> Vec<Step> {
    use What::*;
    let at = Transform::translation;
    let item = |name, what, place: Transform, away: Transform| Item { name, what, place, away };
    let one = |code, i| Step { code, items: vec![i] };
    let z = FLOOR + IN;
    let (x, y) = (LENGTH / 2.0, WIDTH / 2.0);
    let side = |y| lay([1.0, 0.0, 0.0], [-x, y, z]);
    let cross = |x| lay([0.0, 1.0, 0.0], [x, IN - y, z]);
    let device = |x, y| at([x, y, FLOOR]);
    // The library shows the module of the front left corner; the others are turned
    let turned = |sx: f64, sy: f64| match (sx > 0.0, sy > 0.0) { (true, true) => 0.0, (false, true) => 90.0, (false, false) => 180.0, (true, false) => 270.0 };
    let module = |name, sx: f64, sy: f64| {
        let place = at([sx * (x - EDGE), sy * (y - EDGE), 0.0]).then_local(&Transform::turn([0.0, 0.0, 1.0], f64::to_radians(turned(sx, sy))));
        item(name, Component("sds-mk4i"), place, at([sx * 300.0, sy * 60.0, 0.0]))
    };
    vec![
        one("first_rail", item("Left rail", Part("Side rail 2x1"), side(y - IN / 2.0), at([0.0; 3]))),
        one("second_rail", item("Right rail", Part("Side rail 2x1"), side(IN / 2.0 - y), at([0.0, -200.0, 0.0]))),
        one("front_rail", item("Front rail", Part("Cross rail 2x1"), cross(x - IN / 2.0), at([200.0, 0.0, 0.0]))),
        one("back_rail", item("Back rail", Part("Cross rail 2x1"), cross(IN / 2.0 - x), Transform::turn_about([-x, 0.0, z], [0.0, 0.0, 1.0], 90f64.to_radians()))),
        one("belly_pan", item("Belly pan", Part("Belly pan"), at([-x, -y, FLOOR - 2.0]), at([0.0, 0.0, 250.0]))),
        one("first_module", module("Front left module", 1.0, 1.0)),
        Step { code: "modules", items: vec![module("Front right module", 1.0, -1.0), module("Back left module", -1.0, 1.0), module("Back right module", -1.0, -1.0)] },
        one("battery", item("Battery", Component("mk-es17-12"), device(0.0, 0.0), at([0.0, 0.0, 250.0]))),
        one("power", item("Power distribution", Component("rev-pdh"), device(0.0, 180.0), at([0.0, 0.0, 250.0]))),
        one("computer", item("Robot computer", Component("ni-roborio-2"), device(0.0, -180.0), at([0.0, 0.0, 250.0]))),
    ]
}

/// Corners of the box of a body at a place
fn corners(body: &Body, place: &Transform) -> [[f64; 3]; 2] {
    let s = &body.solid;
    let all = (0..8).map(|i| place.point(std::array::from_fn(|k| if i >> k & 1 == 0 { s.low[k] } else { s.high[k] })));
    all.fold([[f64::MAX; 3], [f64::MIN; 3]], |[l, h], p| [std::array::from_fn(|k| l[k].min(p[k])), std::array::from_fn(|k| h[k].max(p[k]))])
}

/// How far two boxes are from each other. A turned item with an equal shape on each side counts as right.
fn distance(a: [[f64; 3]; 2], b: [[f64; 3]; 2]) -> f64 {
    (0..2).map(|i| math::length(math::sub(a[i], b[i]))).fold(0.0, f64::max)
}

struct Found {
    step: usize,
    /// Items of this step that are in their places
    ready: usize,
    /// The next item, the instance that is meant for it, and how far it is from its place
    next: Option<(Item, Option<(Id, f64)>)>,
    code: &'static str,
    of: usize,
}

impl App {
    fn source(document: &Document, what: What) -> Option<Source> {
        match what {
            What::Part(name) => document.parts.iter().find(|p| p.name == name).map(|p| Source::Part { id: p.id }),
            What::Component(key) => Some(Source::Component { key: key.into(), length: None }),
        }
    }

    /// Steps of the item without its place
    fn lesson_shape(&self, document: &Document, what: What) -> Result<Vec<frc_model::FeatureKind>, String> {
        let features = match what {
            What::Part(name) => document.parts.iter().find(|p| p.name == name).map(|p| p.features.clone()),
            What::Component(key) => self.library().get(key).and_then(|c| c.features(None)),
        };
        Ok(frc_geometry::canonical(&features.ok_or("an item of the lesson was deleted")?).0)
    }

    fn find_step(&self, document: &Document) -> Result<Found, String> {
        let root = document.assembly(document.root).ok_or("the project has no robot")?;
        let mut free: Vec<_> = root.instances.iter().collect();
        let list = steps();
        let of = list.len();
        for (n, step) in list.into_iter().enumerate() {
            let mut open = vec![];
            let mut ready = 0;
            for item in step.items {
                let source = Self::source(document, item.what);
                let body = self.engine.body(&self.lesson_shape(document, item.what)?).map_err(text)?;
                let goal = corners(&body, &item.place);
                let near = free
                    .iter()
                    .enumerate()
                    .filter(|(_, i)| Some(&i.source) == source.as_ref())
                    .map(|(k, i)| (k, i.id, distance(corners(&body, &i.transform), goal)))
                    .min_by(|a, b| a.2.total_cmp(&b.2));
                match near {
                    Some((k, _, d)) if d < 0.5 => {
                        free.remove(k);
                        ready += 1;
                    }
                    other => open.push((item, other.map(|o| (o.1, o.2)))),
                }
            }
            // An instance that is nearly there comes before the order of the list
            let best = open.iter().enumerate().min_by(|a, b| a.1.1.map_or(f64::MAX, |x| x.1).total_cmp(&b.1.1.map_or(f64::MAX, |x| x.1))).map(|(i, _)| i);
            if let Some(i) = best {
                return Ok(Found { step: n, ready, next: Some(open.swap_remove(i)), code: step.code, of });
            }
        }
        Ok(Found { step: of, ready: 0, next: None, code: "ready", of })
    }

    fn building(document: &Document) -> bool {
        document.extra.get("building").is_some()
    }

    pub(crate) fn building_start(&self) -> Answer {
        let mut document = Document { season: Some(SEASON), ..Document::new("My first robot") };
        for part in parts() {
            document = Command::PutPart { part, place: None }.apply(&document).map_err(text)?.0;
        }
        document.extra.insert("building".into(), "swerve_base".into());
        self.open_document(document, None, 0);
        Ok(Reply::Json(self.state()))
    }

    /// The step that is next, or null in a project that is not from this lesson
    pub(crate) fn building_state(&self) -> Answer {
        let document = self.document();
        if !Self::building(&document) {
            return Ok(Reply::Json(Value::Null));
        }
        let found = self.find_step(&document)?;
        let Some((item, near)) = found.next else {
            let analysis = self.analysis(&document);
            let good = |code: &str| analysis["findings"].as_array().is_some_and(|f| f.iter().any(|f| f["code"] == code && f["level"] == "pass"));
            return Ok(Reply::Json(json!({ "step": found.step, "of": found.of, "code": found.code, "perimeter": good("perimeter"), "mass": analysis["mass"]["mass_kg"] })));
        };
        let steps = self.lesson_shape(&document, item.what)?;
        let key = shape_key(&steps);
        lock(&self.shapes).entry(key.clone()).or_insert(steps);
        Ok(Reply::Json(json!({
            "step": found.step, "of": found.of, "code": found.code, "ready": found.ready, "name": item.name,
            "component": if let What::Component(key) = item.what { Some(key) } else { None },
            "ghost": { "key": key, "matrix": matrix(&item.place) },
            "instance": near.map(|n| n.0), "distance": near.map(|n| n.1), "near": near.is_some_and(|n| n.1 <= NEAR_MM),
        })))
    }

    /// Puts the next item down beside its place, or in its place if `exact`
    pub(crate) fn building_put(&self, exact: bool) -> Answer {
        let document = self.document();
        if !Self::building(&document) {
            return Err("this project is not from the lesson".into());
        }
        let Some((item, near)) = self.find_step(&document)?.next else { return Err("the robot of the lesson is ready".into()) };
        let root = document.assembly(document.root).ok_or("the project has no robot")?;
        let first = root.instances.iter().find(|i| i.name == "Left rail").map(|i| i.id);
        let place = if exact || first.is_none() { item.place } else { item.away.then_local(&item.place) };
        let old = near.and_then(|(id, _)| root.instance(id));
        let instance = match old {
            Some(i) => Instance { transform: place, name: item.name.into(), ..(**i).clone() },
            None => Instance::new(item.name, Self::source(&document, item.what).ok_or("an item of the lesson was deleted")?, place),
        };
        let id = instance.id;
        let mut commands = vec![];
        // A joint keeps the place of its child, so the old one goes first
        commands.extend(root.joints.iter().filter(|j| j.child == id).map(|j| Command::DeleteJoint { assembly: root.id, joint: j.id }));
        commands.push(Command::PutInstance { assembly: root.id, instance });
        if let Some(first) = first.filter(|f| exact && *f != id) {
            commands.push(Command::PutJoint { assembly: root.id, joint: Joint::fixed(first, id) });
        }
        self.run(&Command::Batch { label: format!("Place {}", item.name), commands })
    }

    /// Drivetrain of the finished robot, so the person can drive it
    pub(crate) fn building_drive(&self) -> Answer {
        let document = self.document();
        if document.mechanisms.iter().any(|m| matches!(m.kind, MechanismKind::Drivetrain { .. })) {
            return Ok(Reply::Json(json!({ "state": self.state() })));
        }
        let library = self.library();
        let module = library.get("sds-mk4i").ok_or("the module is not in the library")?;
        let ratio = module.specs.get("driveRatios").and_then(|r| r[0]["ratio"].as_f64()).ok_or("the module has no ratio")?;
        let Some(frc_engine::library::Shape::Swerve { wheel_diameter, .. }) = module.shape else { return Err("the module has no wheel size".into()) };
        let mechanism = frc_model::Mechanism {
            id: Id::new(), name: "Drivetrain".into(), motor: library.get("rev-neo-v1-1").map(|c| c.id.clone()).ok_or("the motor is not in the library")?,
            motors: 4, ratio, efficiency: 0.9, current_limit_a: 60.0, joint: None,
            kind: MechanismKind::Drivetrain {
                wheel_diameter_mm: wheel_diameter, robot_mass_kg: 45.0, friction: 1.0, wheel_base_mm: LENGTH - 2.0 * EDGE, track_width_mm: WIDTH - 2.0 * EDGE, cg_height_mm: 150.0,
            },
            extra: Default::default(),
        };
        self.run(&Command::PutMechanism { mechanism })
    }
}
