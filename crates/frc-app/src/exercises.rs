//! Exercises: each one opens a small robot with one real fault. The checks of the application decide when it is repaired,
//! so a person learns to use the same checks for the own robot.

use crate::{Answer, App, Reply, text};
use frc_engine::templates::{self, Template};
use frc_engine::{Library, overlap};
use frc_model::{
    Command, Document, Electrical, Feature, FeatureKind, Frame, Id, Instance, JointKind, MechanismKind, Part, Placement, Source, Transform, Wire, WireEnd,
};
use serde_json::{Value, json};
use std::collections::{BTreeSet, HashMap};

/// The window has the texts for these names in each language
const ALL: [&str; 8] = ["overlap", "holes", "perimeter", "weight", "reach", "ratio", "can", "wire"];
/// Rules of this season are used; its manual is published
const SEASON: u16 = 2026;
/// Free speed of a robot that is fast and can still accelerate on an FRC field, in m/s. A choice of the exercise, not a rule.
const SPEED: [f64; 2] = [4.0, 5.0];

struct Builder<'a> {
    document: Document,
    library: &'a Library,
}

impl Builder<'_> {
    fn run(&mut self, command: Command) -> Result<(), String> {
        self.document = command.apply(&self.document).map_err(text)?.0;
        Ok(())
    }

    fn template(&mut self, template: Template) -> Result<(), String> {
        self.run(templates::build(&self.document, self.library, &template)?)
    }

    fn chassis(&mut self, length_mm: f64, width_mm: f64) -> Result<(), String> {
        self.template(Template::SwerveChassis { length_mm, width_mm, module: "sds-mk4i".into(), motor: None })
    }

    fn part(&mut self, part: Part, at: [f64; 3]) -> Result<(), String> {
        let place = Some(Placement { assembly: self.document.root, transform: Transform::translation(at) });
        self.run(Command::PutPart { part, place })
    }

    fn device(&mut self, name: &str, key: &str, x: f64, electrical: Electrical) -> Result<Id, String> {
        let source = Source::Component { key: key.into(), length: None };
        let instance = Instance { electrical: Some(electrical), ..Instance::new(name, source, Transform::translation([x, 0.0, 0.0])) };
        let id = instance.id;
        self.run(Command::PutInstance { assembly: self.document.root, instance })?;
        Ok(id)
    }
}

fn build(id: &str, library: &Library) -> Result<Document, String> {
    let mut b = Builder { document: Document { season: Some(SEASON), ..Document::new("Exercise") }, library };
    match id {
        "overlap" => {
            b.part(Part::plate("Base plate", 300.0, 200.0, 6.0), [0.0; 3])?;
            b.part(Part::plate("Side plate", 200.0, 100.0, 6.0), [250.0, 50.0, 0.0])?;
        }
        "holes" => b.part(Part::plate("Mounting plate", 120.0, 80.0, 5.0), [0.0; 3])?,
        "perimeter" => b.chassis(762.0, 762.0)?,
        "weight" => {
            b.chassis(660.0, 660.0)?;
            b.part(Part { material: "steel".into(), ..Part::plate("Cover plate", 500.0, 500.0, 25.0) }, [-250.0, -250.0, 200.0])?;
        }
        "reach" => {
            b.chassis(660.0, 660.0)?;
            b.template(Template::Arm { length_mm: 600.0, pivot_z_mm: 400.0, x_mm: 0.0, min_deg: 0.0, max_deg: 90.0 })?;
        }
        "ratio" => {
            b.chassis(660.0, 660.0)?;
            let mut mechanism = (**b.document.mechanisms.first().ok_or("the chassis has no drivetrain")?).clone();
            mechanism.ratio = 14.0;
            b.run(Command::PutMechanism { mechanism })?;
        }
        "can" => {
            for (i, n) in [1, 2, 2, 4].into_iter().enumerate() {
                b.device(&format!("Motor controller {}", i + 1), "rev-spark-max", 90.0 * i as f64, Electrical { can_id: Some(n), ..Default::default() })?;
            }
        }
        "wire" => {
            let from = b.device("Power distribution", "rev-pdh", 0.0, Electrical::default())?;
            let to = b.device("Motor controller", "rev-spark-max", 250.0, Electrical { can_id: Some(1), ..Default::default() })?;
            let end = |instance| WireEnd { instance, ..Default::default() };
            let wire = Wire { id: Id::new(), name: "Drive motor".into(), from: end(from), to: end(to), awg: Some(18), kind: Default::default(), channel: None, auto: false, breaker_a: Some(40.0), length_mm: None, extra: Default::default() };
            b.run(Command::PutWire { wire })?;
        }
        _ => return Err("this exercise does not exist".into()),
    }
    b.document.extra.insert("exercise".into(), id.into());
    Ok(b.document)
}

/// Four holes of 5 mm to 5.5 mm that are at least 8 mm from the edge of the plate
fn four_holes(document: &Document) -> bool {
    let Some(part) = document.parts.first() else { return false };
    let on_plate = |frame: &Frame, p: &[f64; 2]| {
        let p = frame.point(*p);
        (8.0..=112.0).contains(&p[0]) && (8.0..=72.0).contains(&p[1])
    };
    let good = |f: &&Feature| f.enabled;
    let mut places = BTreeSet::new();
    for f in part.features.iter().filter(good) {
        if let FeatureKind::Hole { frame, points, diameter, .. } = &f.kind
            && (5.0..=5.5).contains(diameter)
        {
            places.extend(points.iter().filter(|p| on_plate(frame, p)).map(|p| frame.point(*p).map(|v| (v * 100.0).round() as i64)).map(|p| [p[0], p[1]]));
        }
    }
    places.len() == 4
}

impl App {
    fn learned(&self) -> BTreeSet<String> {
        std::fs::read(self.places.data.join("exercises.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    pub(crate) fn exercises(&self) -> Answer {
        let learned = self.learned();
        Ok(Reply::Json(json!(ALL.map(|id| json!({ "id": id, "done": learned.contains(id) })))))
    }

    pub(crate) fn exercise_start(&self, id: &str) -> Answer {
        let document = build(id, &self.library())?;
        self.open_document(document, None, 0);
        Ok(Reply::Json(self.state()))
    }

    /// The goals of the exercise that is open, or null
    pub(crate) fn exercise_state(&self) -> Answer {
        let document = self.document();
        let Some(id) = document.extra.get("exercise").and_then(Value::as_str).filter(|id| ALL.contains(id)) else { return Ok(Reply::Json(Value::Null)) };
        let analysis = self.analysis(&document);
        let findings = analysis["findings"].as_array().cloned().unwrap_or_default();
        let level = |code: &str| findings.iter().find(|f| f["code"] == code).and_then(|f| f["level"].as_str()).unwrap_or("");
        let holds = |code: &str| matches!(level(code), "pass" | "warning");
        let has = |name: &str| document.assemblies.iter().flat_map(|a| &a.instances).any(|i| i.name.contains(name));
        // Of the robot only: a deleted chassis can stay in the project as an unused assembly
        let scene = frc_engine::Scene::of(&document, &self.library(), &HashMap::new());
        let is_module = |i: &Instance| matches!(&i.source, Source::Component { key, .. } if self.library().get(key).is_some_and(|c| c.category == "swerve_module"));
        let modules = scene.leaves.iter().filter_map(|l| document.instance(*l.path.last()?)).filter(|(_, i)| is_module(i)).count();
        let goals: Vec<(&str, bool)> = match id {
            "overlap" => {
                let report = overlap::find(&scene, &scene.bodies(&self.engine), &self.engine);
                vec![("both_plates", scene.leaves.len() >= 2), ("no_overlap", report.pairs.is_empty() && report.undecided == 0)]
            }
            "holes" => vec![("four_holes", four_holes(&document))],
            "perimeter" => vec![("four_modules", modules == 4), ("perimeter", holds("perimeter"))],
            // The maker does not publish every mass, so the known sum decides here
            "weight" => {
                let limit = frc_engine::season::season(SEASON).and_then(|s| s.weight).map_or(0.0, |l| l.metric());
                vec![("cover", has("Cover plate")), ("weight", analysis["mass"]["mass_without_battery_kg"].as_f64().is_some_and(|m| m <= limit))]
            }
            "reach" => {
                let turns = document.assemblies.iter().flat_map(|a| &a.joints).any(|j| j.kind == JointKind::Revolute && j.limits.is_some_and(|l| l[1] - l[0] >= 20.0));
                vec![("arm_moves", turns), ("reach_height", level("reach_height") == "pass" || turns && level("reach_height").is_empty())]
            }
            "ratio" => {
                let speed = document.mechanisms.iter().find_map(|m| match m.kind {
                    MechanismKind::Drivetrain { wheel_diameter_mm, .. } => Some(self.motor_of(m).ok()?.free_speed / m.ratio * wheel_diameter_mm / 2000.0),
                    _ => None,
                });
                vec![("speed", speed.is_some_and(|v| (SPEED[0]..=SPEED[1]).contains(&v)))]
            }
            "can" => {
                let devices = document.assemblies.iter().flat_map(|a| &a.instances).filter(|i| matches!(i.source, Source::Component { .. })).count();
                vec![("four_devices", devices == 4), ("can_ok", level("can_ok") == "pass")]
            }
            _ => vec![("breaker_40", document.wires.iter().any(|w| w.breaker_a == Some(40.0))), ("wires_ok", level("wires_ok") == "pass" && level("wire_too_thin").is_empty())],
        };
        let done = goals.iter().all(|g| g.1);
        if done {
            let mut learned = self.learned();
            if learned.insert(id.to_owned()) {
                crate::write_whole(&self.places.data.join("exercises.json"), json!(learned).to_string().as_bytes()).map_err(text)?;
            }
        }
        Ok(Reply::Json(json!({ "id": id, "done": done, "goals": goals.iter().map(|(code, done)| json!({ "code": code, "done": done })).collect::<Vec<_>>() })))
    }
}
