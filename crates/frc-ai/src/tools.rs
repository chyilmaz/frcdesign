//! What an AI client can do. Every tool works on the draft; a change goes through the commands of `frc-model`, so it is
//! validated like a change of a person.

use frc_engine::library::Component;
use frc_engine::mechanism::Motor;
use frc_engine::templates::Template;
use frc_engine::{Library, Scene, beam, checks, make, mass, mechanism, overlap, season, templates};
use frc_geometry::Engine;
use frc_model::*;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Clone, Debug, Serialize)]
pub struct Tool {
    pub name: &'static str,
    pub description: &'static str,
    /// JSON schema of the input
    pub schema: Value,
}

/// The draft and what is needed to calculate with it
pub struct Bench<'a> {
    pub draft: Document,
    pub library: &'a Library,
    pub engine: &'a Engine,
    /// Name of the model, written into its notes
    pub author: String,
    /// Labels of the changes, in order
    pub changes: Vec<String>,
}

/// Longest answer of a tool, so one large project does not fill the memory of the model
const LONGEST: usize = 24_000;
/// From this number of instances the overview has one line for all items of one name
const MANY: usize = 80;

fn object(properties: Value, required: &[&str]) -> Value {
    json!({ "type": "object", "properties": properties, "required": required })
}

fn number(text: &str) -> Value {
    json!({ "type": "number", "description": text })
}

fn text(text: &str) -> Value {
    json!({ "type": "string", "description": text })
}

/// The tools that change nothing
pub const READ: &[&str] = &["overview", "inspect", "search_library", "list_makers", "check_robot", "find_overlaps", "simulate_mechanism", "beam_strength"];

pub fn all() -> Vec<Tool> {
    let place = |mut v: Value| {
        for k in ["x_mm", "y_mm", "z_mm"] {
            v[k] = number("position in the robot, default 0");
        }
        v
    };
    let axis = json!({ "type": "string", "enum": ["x", "y", "z"], "description": "direction of the length; default z" });
    vec![
        Tool { name: "overview", description: "Lists the project: season, parts, instances with positions, joints, mechanisms, notes. Call it before the first change. In a large robot, items with one name are one line with their count; filter gives all of them with their positions.", schema: object(json!({ "filter": text("optional: only parts and instances with this text in their name") }), &[]) },
        Tool { name: "inspect", description: "Complete data of one part, instance, mechanism or library component.", schema: object(json!({ "id": text("ID, name or library key") }), &["id"]) },
        Tool {
            name: "search_library",
            description: "Finds real components with their documented data. Use only keys from here. A missing number is unknown; do not guess it.",
            schema: object(json!({ "query": text("words, for example: neo vortex; empty for all"), "category": text("optional: motor, motor_controller, gearbox, wheel, swerve_module, structure, shaft, bearing, fastener, power_transmission, sensor, electronics, power, pneumatics") }), &["query"]),
        },
        Tool { name: "check_robot", description: "Checks the draft against the rules of the season and the wiring rules, and gives mass and size.", schema: object(json!({}), &[]) },
        Tool { name: "find_overlaps", description: "Finds pairs of items that are in the same place, with the shared volume. Components are simple envelopes, so a pair with a component must be looked at.", schema: object(json!({}), &[]) },
        Tool { name: "simulate_mechanism", description: "Simulates a mechanism of the project in time, also a drivetrain: time for its distance, top speed, currents, hold current, load margin, and the same for other ratios. The program knows the data of the motor, so you need only the ID.", schema: object(json!({ "id": text("ID or name of the mechanism") }), &["id"]) },
        Tool {
            name: "beam_strength",
            description: "Calculates stress, deflection and safety factor of a part that starts as a tube, box, cylinder or hex shaft, for one force across it. The first result is for a force along the taller side. The weight of the part and holes are not included.",
            schema: object(json!({ "part": text("ID or name of the part"), "force_n": number("force in newton; 1 kg is 9.81 N"), "support": { "type": "string", "enum": ["one_end", "both_ends"], "description": "one_end: fixed at one end, force at the other; both_ends: force in the middle" }, "length_mm": number("optional, if it is not the length of the part") }), &["part", "force_n", "support"]),
        },
        Tool {
            name: "create_plate",
            description: "Makes a flat plate with optional round through holes. Its low corner is at the position; width along X, height along Y, thickness along Z.",
            schema: object(place(json!({
                "name": text("name"), "width_mm": number("along X"), "height_mm": number("along Y"), "thickness_mm": number("along Z"),
                "material": text("aluminium_6061 (default), aluminium_5052, polycarbonate, steel, plywood, acetal, pla, petg"),
                "corner_radius_mm": number("optional"),
                "holes": { "type": "array", "items": object(json!({ "x_mm": number("from the low corner"), "y_mm": number("from the low corner"), "diameter_mm": number("diameter") }), &["x_mm", "y_mm", "diameter_mm"]) }
            })), &["name", "width_mm", "height_mm", "thickness_mm"]),
        },
        Tool {
            name: "create_tube",
            description: "Makes a rectangular aluminium tube. It starts at the position, which is the centre of its end, and goes along the axis.",
            schema: object(place(json!({ "name": text("name"), "width_mm": number("outside, 25.4 for 1 inch"), "height_mm": number("outside, 50.8 for 2 inch"), "wall_mm": number("1.5875 for 1/16 inch, 3.175 for 1/8 inch"), "length_mm": number("length"), "axis": axis })), &["name", "width_mm", "height_mm", "wall_mm", "length_mm"]),
        },
        Tool {
            name: "place_component",
            description: "Places a component of the library in the robot.",
            schema: object(place(json!({ "key": text("key from search_library"), "name": text("optional name"), "length_mm": number("only for stock that is cut"), "axis": axis })), &["key"]),
        },
        Tool {
            name: "move_instance",
            description: "Moves an instance and everything joined to it by a distance, and optionally turns it about its own position.",
            schema: object(json!({ "id": text("ID or name of the instance"), "dx_mm": number("default 0"), "dy_mm": number("default 0"), "dz_mm": number("default 0"), "rotate_axis": { "type": "string", "enum": ["x", "y", "z"] }, "rotate_deg": number("default 0") }), &["id"]),
        },
        Tool {
            name: "set_dimension",
            description: "Changes one number of a step of a part. See inspect for the steps. For a sketch the field is the number of the constraint, for example sketch.constraints.5.value.",
            schema: object(json!({ "part": text("ID or name of the part"), "step": text("ID or name of the step"), "field": text("for example depth, diameter, radius, length, size.0"), "value": number("millimetres or degrees") }), &["part", "step", "field", "value"]),
        },
        Tool {
            name: "build_template",
            description: "Builds a simple subassembly without screws and bearings, for a first idea. For one with real structure use make. Fields: swerve_chassis {length_mm, width_mm, module (library key), motor (library key)}; elevator {height_mm, width_mm, travel_mm, base_z_mm, x_mm}; arm {length_mm, pivot_z_mm, x_mm, min_deg, max_deg}; gearbox {width_mm, height_mm, spacing_mm, thickness_mm}.",
            schema: object(json!({
                "template": { "type": "string", "enum": ["swerve_chassis", "elevator", "arm", "gearbox"] }, "length_mm": number(""), "width_mm": number(""), "height_mm": number(""),
                "travel_mm": number(""), "base_z_mm": number(""), "x_mm": number(""), "pivot_z_mm": number(""), "min_deg": number(""), "max_deg": number(""),
                "spacing_mm": number(""), "thickness_mm": number(""), "module": text(""), "motor": text("")
            }), &["template"]),
        },
        Tool {
            name: "list_makers",
            description: "Lists what make can build: parts (gears, pulleys, sprockets, gearbox plates, gussets, boxes, signs), templates with real structure and motors (drive bases, elevators, arms, intakes, shooters, turret, climber, FTC) and whole robots. With an ID it gives the fields with their limits and meaning.",
            schema: object(json!({ "id": text("optional: the maker whose fields you need") }), &[]),
        },
        Tool {
            name: "make",
            description: "Builds a part, a template or a whole robot of list_makers. Fields that you leave out keep their default value. The result keeps its numbers, so it can be made again: give its ID in old.",
            schema: object(place(json!({ "id": text("ID from list_makers"), "fields": { "type": "object", "description": "values by the key of the field" }, "old": text("optional: ID or name of a part or an assembly that make built, to change its numbers") })), &["id"]),
        },
        Tool { name: "delete", description: "Deletes parts, instances, mechanisms or notes, with everything that needs them.", schema: object(json!({ "ids": { "type": "array", "items": { "type": "string" } } }), &["ids"]) },
        Tool {
            name: "run_command",
            description: "Any other change as a command of the document, for example {\"do\":\"rename\",\"id\":\"...\",\"name\":\"...\"}, put_feature, put_joint, mate, duplicate. Use the other tools when they fit.",
            schema: object(json!({ "command": { "type": "object" } }), &["command"]),
        },
        Tool {
            name: "set_mechanism",
            description: "Makes or changes a mechanism for simulation. type drivetrain needs wheel_diameter_mm, robot_mass_kg, friction, wheel_base_mm, track_width_mm, cg_height_mm; elevator needs spool_diameter_mm, load_kg, travel_mm, stages; arm needs cg_distance_mm, load_kg, from_deg, to_deg; flywheel needs inertia_kg_m2, target_rpm.",
            schema: object(json!({
                "id": text("only to change an existing one: ID or name"), "name": text("name"), "type": { "type": "string", "enum": ["drivetrain", "elevator", "arm", "flywheel"] },
                "motor": text("library key of the motor"), "motors": { "type": "integer" }, "ratio": number("motor turns for one output turn"), "current_limit_a": number("supply limit of each motor, default 40"),
                "efficiency": number("0 to 1, default 0.9"), "wheel_diameter_mm": number(""), "robot_mass_kg": number(""), "friction": number(""), "wheel_base_mm": number(""), "track_width_mm": number(""),
                "cg_height_mm": number(""), "spool_diameter_mm": number(""), "load_kg": number(""), "travel_mm": number(""), "stages": { "type": "integer" }, "cg_distance_mm": number(""),
                "from_deg": number(""), "to_deg": number(""), "inertia_kg_m2": number(""), "target_rpm": number("")
            }), &[]),
        },
        Tool {
            name: "set_electrical",
            description: "Sets the CAN ID, the power channel, the breaker and the wire of a device.",
            schema: object(json!({ "id": text("ID or name of the instance"), "can_id": { "type": "integer" }, "can_bus": text(""), "channel": { "type": "integer" }, "breaker_a": number(""), "wire_awg": { "type": "integer" } }), &["id"]),
        },
        Tool { name: "remember", description: "Writes a decision or a requirement into the notes of the project.", schema: object(json!({ "title": text("short title"), "text": text("the fact and its reason") }), &["title", "text"]) },
    ]
}

type Answer = std::result::Result<Value, String>;

fn field<'a>(v: &'a Value, key: &str) -> std::result::Result<&'a str, String> {
    v[key].as_str().filter(|s| !s.is_empty()).ok_or_else(|| format!("the field {key} is missing"))
}

fn amount(v: &Value, key: &str) -> std::result::Result<f64, String> {
    // Small models like to write numbers as text
    v[key].as_f64().or_else(|| v[key].as_str()?.trim().parse().ok()).ok_or_else(|| format!("the number {key} is missing"))
}

fn or_zero(v: &Value, key: &str) -> f64 {
    amount(v, key).unwrap_or(0.0)
}

fn round(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

fn direction(axis: &str) -> math::Vec3 {
    match axis {
        "x" => [1.0, 0.0, 0.0],
        "y" => [0.0, 1.0, 0.0],
        _ => [0.0, 0.0, 1.0],
    }
}

/// Position from the fields x_mm, y_mm, z_mm and the direction of the length
fn placement(v: &Value) -> Transform {
    let z = direction(v["axis"].as_str().unwrap_or("z"));
    let x = if z[0] == 1.0 { [0.0, 1.0, 0.0] } else { [1.0, 0.0, 0.0] };
    Transform::from_frame(&Frame { origin: [or_zero(v, "x_mm"), or_zero(v, "y_mm"), or_zero(v, "z_mm")], z, x })
}

fn brief(c: &Component) -> Value {
    json!({
        "key": c.id, "name": c.name, "maker": c.manufacturer, "category": c.category, "mass_kg": c.mass_kg, "size_mm": c.envelope_mm,
        "specs": c.specs, "data": c.status, "has_shape": c.shape.is_some() || c.envelope_mm.is_some(),
    })
}

impl Bench<'_> {
    pub fn run(&mut self, command: Command) -> std::result::Result<Vec<Id>, String> {
        let (next, touched) = command.apply(&self.draft).map_err(|e| e.to_string())?;
        // A part whose solid fails is no use to the person, so the model gets the reason at once
        for id in &touched {
            if let Some(part) = next.part(*id) {
                let (steps, features) = frc_geometry::canonical(&part.features);
                if let Err(e) = self.engine.body(&steps) {
                    let step = match &e {
                        frc_geometry::Failure::Operation(f) => f.step.and_then(|s| features.get(s)).and_then(|id| part.feature(*id)),
                        _ => None,
                    };
                    return Err(format!("the solid cannot be made{}: {e}", step.map_or(String::new(), |s| format!(" at the step {:?}", s.name))));
                }
            }
        }
        self.draft = next;
        self.changes.push(command.label());
        Ok(touched)
    }

    /// Finds an item by ID or by a name that only one item has
    pub fn find(&self, text: &str) -> std::result::Result<Id, String> {
        if let Ok(id) = text.parse() {
            return Ok(id);
        }
        let d = &self.draft;
        let instances = d.assemblies.iter().flat_map(|a| a.instances.iter().map(|i| (i.id, &i.name)));
        let others = d.parts.iter().map(|p| (p.id, &p.name)).chain(d.mechanisms.iter().map(|m| (m.id, &m.name))).chain(d.notes.iter().map(|n| (n.id, &n.name)));
        let pick = |list: Vec<(Id, &String)>| list.into_iter().filter(|(_, n)| n.eq_ignore_ascii_case(text)).map(|(id, _)| id).collect::<Vec<_>>();
        let (a, b) = (pick(instances.collect()), pick(others.collect()));
        match (&a[..], &b[..]) {
            ([id], _) | ([], [id]) => Ok(*id),
            ([], []) => Err(format!("there is no item with the ID or the name {text:?}; see overview")),
            _ => Err(format!("several items have the name {text:?}; use the ID from overview")),
        }
    }

    pub fn part_id(&self, text: &str) -> std::result::Result<Id, String> {
        let named: Vec<Id> = self.draft.parts.iter().filter(|p| p.name.eq_ignore_ascii_case(text)).map(|p| p.id).collect();
        let id = if let [one] = named[..] { one } else { self.find(text)? };
        match self.draft.instance(id).map(|(_, i)| i.source.clone()) {
            Some(Source::Part { id }) => Ok(id),
            None if self.draft.part(id).is_some() => Ok(id),
            _ => Err(format!("{text:?} is not a part that can be edited")),
        }
    }

    pub fn call(&mut self, name: &str, v: &Value) -> (String, bool) {
        let result = if let Some(raw) = v.get("unreadable_arguments") { Err(format!("the arguments are not JSON: {raw}")) } else { self.answer(name, v) };
        match result {
            Ok(v) => {
                let mut text = v.to_string();
                if text.len() > LONGEST {
                    let cut = (0..=LONGEST).rev().find(|i| text.is_char_boundary(*i)).unwrap_or(0);
                    text.truncate(cut);
                    text.push_str(" ... cut; ask for one item with inspect");
                }
                (text, false)
            }
            Err(e) => (e, true),
        }
    }

    fn scene(&self) -> (Scene, Vec<Option<Arc<frc_geometry::Body>>>) {
        let scene = Scene::of(&self.draft, self.library, &HashMap::new());
        let bodies = scene.bodies(self.engine);
        (scene, bodies)
    }

    fn answer(&mut self, name: &str, v: &Value) -> Answer {
        let root = self.draft.root;
        let place = |v: &Value| Some(Placement { assembly: root, transform: placement(v) });
        match name {
            "overview" => Ok(self.overview(v["filter"].as_str().unwrap_or_default())),
            "inspect" => self.inspect(field(v, "id")?),
            "search_library" => {
                let category = v["category"].as_str().filter(|c| !c.is_empty());
                let found: Vec<Value> = self.library.search(v["query"].as_str().unwrap_or_default(), category).take(15).map(brief).collect();
                if found.is_empty() { Err("nothing found; use fewer words".into()) } else { Ok(json!(found)) }
            }
            "check_robot" => Ok(self.check()),
            "find_overlaps" => {
                let (scene, bodies) = self.scene();
                let r = overlap::find(&scene, &bodies, self.engine);
                let pairs: Vec<Value> = r.pairs.iter().take(30).map(|p| json!({ "a": p.names[0], "b": p.names[1], "shared_mm3": round(p.volume_mm3), "has_envelope": p.envelope })).collect();
                Ok(json!({ "count": r.pairs.len(), "largest": pairs, "pairs_not_decided": r.undecided }))
            }
            "simulate_mechanism" => {
                let id = self.find(field(v, "id")?)?;
                let m = self.draft.mechanisms.iter().find(|m| m.id == id).ok_or("this is not a mechanism")?;
                let motor = self.library.get(&m.motor).and_then(Motor::of).ok_or_else(|| format!("the motor {:?} has no complete data", m.motor))?;
                let r = mechanism::run(m, &motor);
                let rows: Vec<Value> = mechanism::ratios(m, &motor)
                    .iter()
                    .step_by(3)
                    .map(|r| json!({ "ratio": round(r.ratio), "time_s": r.time_s.map(round), "hold_a": round(r.hold_a), "load_margin": r.margin.map(round) }))
                    .collect();
                let task = match &m.kind {
                    MechanismKind::Drivetrain { .. } => format!("drives {} m from standstill and stops", mechanism::SPRINT_M),
                    MechanismKind::Elevator { travel_mm, .. } => format!("lifts the load {travel_mm} mm"),
                    MechanismKind::Arm { from_deg, to_deg, .. } => format!("turns from {from_deg} to {to_deg} degrees"),
                    MechanismKind::Flywheel { target_rpm, .. } => format!("speeds up to {target_rpm} rpm"),
                };
                Ok(json!({
                    "task": task, "reached_end": r.reached, "time_for_the_task_s": round(r.time_s), "max_speed": round(r.max_speed), "speed_unit": r.speed_unit,
                    "peak_motor_current_a": round(r.peak_stator_a), "peak_battery_current_a": round(r.peak_supply_a), "lowest_battery_v": round(r.lowest_battery_v),
                    "hold_current_a": round(r.hold_a), "load_margin": r.margin.map(round), "wheels_slip": r.slips, "other_ratios": rows,
                }))
            }
            "beam_strength" => {
                let id = self.part_id(field(v, "part")?)?;
                let part = self.draft.part(id).ok_or("this is not a part")?;
                let material = frc_engine::materials::material_of(&part.material).ok_or("the part has no known material")?;
                let step = part.features.iter().find(|f| f.enabled).ok_or("the part has no active step")?;
                let support = beam::Support::deserialize(&v["support"]).map_err(|e| e.to_string())?;
                let r = beam::bend(&step.kind, material, support, amount(v, "force_n")?, amount(v, "length_mm").ok())?;
                Ok(json!(r.iter().map(|b| json!({ "force_along_the_side_of_mm": round(b.height_mm), "stress_mpa": round(b.stress_mpa), "deflection_mm": round(b.deflection_mm), "safety_factor": round(b.safety) })).collect::<Vec<_>>()))
            }
            "create_plate" => {
                let t = amount(v, "thickness_mm")?;
                let mut part = Part::plate(field(v, "name")?, amount(v, "width_mm")?, amount(v, "height_mm")?, t);
                if let Some(m) = v["material"].as_str().filter(|m| !m.is_empty()) {
                    frc_engine::materials::material_of(m).ok_or_else(|| format!("the material {m:?} is not known"))?;
                    part.material = m.into();
                }
                let mut holes: Vec<(f64, Vec<[f64; 2]>)> = vec![];
                for h in v["holes"].as_array().into_iter().flatten() {
                    let (d, p) = (amount(h, "diameter_mm")?, [amount(h, "x_mm")?, amount(h, "y_mm")?]);
                    match holes.iter_mut().find(|(x, _)| *x == d) {
                        Some((_, list)) => list.push(p),
                        None => holes.push((d, vec![p])),
                    }
                }
                let top = Frame { origin: [0.0, 0.0, t], ..Frame::default() };
                for (diameter, points) in holes {
                    let kind = FeatureKind::Hole { frame: top, points, diameter, depth: None, counterbore: None };
                    part.features.push(Feature::new(format!("Holes {diameter} mm"), kind));
                }
                if let Some(radius) = amount(v, "corner_radius_mm").ok().filter(|r| *r > 0.0) {
                    let edges = EdgeSet::Parallel { direction: [0.0, 0.0, 1.0] };
                    part.features.push(Feature::new("Corners", FeatureKind::Fillet { edges, radius }));
                }
                let ids = self.run(Command::PutPart { part, place: place(v) })?;
                Ok(json!({ "part": ids[0], "instance": ids[1] }))
            }
            "create_tube" => {
                let kind = FeatureKind::Tube {
                    frame: Frame::default(), width: amount(v, "width_mm")?, height: amount(v, "height_mm")?, wall: amount(v, "wall_mm")?, length: amount(v, "length_mm")?,
                };
                let part = Part::new(field(v, "name")?, "aluminium_6061", vec![Feature::new("Tube", kind)]);
                let ids = self.run(Command::PutPart { part, place: place(v) })?;
                Ok(json!({ "part": ids[0], "instance": ids[1] }))
            }
            "place_component" => {
                let key = field(v, "key")?;
                let c = self.library.get(key).ok_or_else(|| format!("{key:?} is not a key of the library; use search_library"))?;
                let length = if c.has_length() { amount(v, "length_mm").ok() } else { None };
                let name = v["name"].as_str().filter(|n| !n.is_empty()).unwrap_or(&c.name).to_owned();
                let instance = Instance::new(name, Source::Component { key: key.into(), length }, placement(v));
                let ids = self.run(Command::PutInstance { assembly: root, instance })?;
                Ok(json!({ "instance": ids[0] }))
            }
            "move_instance" => {
                let id = self.find(field(v, "id")?)?;
                let (assembly, _) = self.draft.instance(id).ok_or("this is not an instance")?;
                let at = assembly.poses(&HashMap::new())[&id].at;
                let turn = Transform::turn_about(at, direction(v["rotate_axis"].as_str().unwrap_or("z")), or_zero(v, "rotate_deg").to_radians());
                let by = Transform::translation([or_zero(v, "dx_mm"), or_zero(v, "dy_mm"), or_zero(v, "dz_mm")]).then_local(&turn);
                let command = Command::Move { assembly: assembly.id, instances: vec![id], by, values: HashMap::new() };
                self.run(command)?;
                let (assembly, _) = self.draft.instance(id).ok_or("lost")?;
                Ok(json!({ "position_mm": assembly.poses(&HashMap::new())[&id].at.map(round) }))
            }
            "set_dimension" => self.set_dimension(v),
            "build_template" => {
                let template = Template::deserialize(v).map_err(|e| format!("the fields do not fit the template: {e}"))?;
                let command = templates::build(&self.draft, self.library, &template)?;
                let before = self.draft.mechanisms.len();
                let ids = self.run(command)?;
                let root = ids.iter().find_map(|id| self.draft.assembly(*id));
                let made: Vec<&str> = self.draft.mechanisms[before..].iter().map(|m| &*m.name).collect();
                Ok(json!({ "assembly": root.map(|a| a.id), "instances": root.map(|a| a.instances.iter().map(|i| &i.name).collect::<Vec<_>>()), "mechanisms": made }))
            }
            "list_makers" => {
                let all = make::defs(self.library);
                match v["id"].as_str().filter(|t| !t.is_empty()) {
                    Some(id) => Ok(json!(all.iter().find(|d| d.id == id).ok_or("there is no maker with this ID")?)),
                    None => Ok(json!(all.iter().map(|d| json!({ "id": d.id, "kind": d.class, "name": d.name, "about": d.about })).collect::<Vec<_>>())),
                }
            }
            "make" => {
                let id = field(v, "id")?;
                let old = v["old"].as_str().filter(|t| !t.is_empty()).map(|t| self.find(t)).transpose()?;
                // The name of an item means the part or the assembly that it shows
                let old = old.map(|id| match self.draft.instance(id).map(|(_, i)| &i.source) {
                    Some(Source::Part { id } | Source::Assembly { id }) => *id,
                    _ => id,
                });
                let into = Placement { assembly: self.draft.root, transform: placement(v) };
                let made = make::make(&self.draft, self.library, id, v["fields"].as_object().unwrap_or(&Default::default()), into, old)?;
                let ids = self.run(made.command)?;
                let root = ids.iter().find_map(|id| self.draft.assembly(*id)).map(|a| a.id);
                let part = ids.iter().find_map(|id| self.draft.part(*id)).map(|p| p.id);
                Ok(json!({ "made": root.or(part), "info": made.info, "notes": made.notes }))
            }
            "delete" => {
                let ids = v["ids"].as_array().ok_or("the field ids is missing")?;
                let ids = ids.iter().filter_map(Value::as_str).map(|t| self.find(t)).collect::<std::result::Result<Vec<_>, _>>()?;
                self.run(Command::Delete { ids })?;
                Ok(json!("deleted"))
            }
            "run_command" => {
                let command = Command::deserialize(&v["command"]).map_err(|e| format!("the command cannot be read: {e}"))?;
                Ok(json!({ "touched": self.run(command)? }))
            }
            "set_mechanism" => self.set_mechanism(v),
            "set_electrical" => {
                let id = self.find(field(v, "id")?)?;
                let (assembly, instance) = self.draft.instance(id).ok_or("this is not an instance")?;
                let mut instance = (**instance).clone();
                let mut e = serde_json::to_value(instance.electrical.clone().unwrap_or_default()).map_err(|e| e.to_string())?;
                for key in ["can_id", "can_bus", "channel", "breaker_a", "wire_awg"] {
                    if let Some(new) = v.get(key).filter(|n| !n.is_null()) {
                        e[key] = new.clone();
                    }
                }
                instance.electrical = Some(serde_json::from_value(e).map_err(|e| e.to_string())?);
                let command = Command::PutInstance { assembly: assembly.id, instance };
                self.run(command)?;
                Ok(json!("set"))
            }
            "remember" => {
                let note = Note { id: Id::new(), name: field(v, "title")?.into(), text: field(v, "text")?.into(), source: self.author.clone(), extra: Default::default() };
                self.run(Command::PutNote { note })?;
                Ok(json!("noted"))
            }
            other => Err(format!("there is no tool {other:?}")),
        }
    }

    fn overview(&self, filter: &str) -> Value {
        let d = &self.draft;
        let filter = filter.trim().to_lowercase();
        let has = |name: &str| filter.is_empty() || name.to_lowercase().contains(&filter);
        let large = filter.is_empty() && d.assemblies.iter().map(|a| a.instances.len()).sum::<usize>() > MANY;
        let assemblies = d.assemblies.iter().map(|a| {
            let poses = a.poses(&HashMap::new());
            let source = |i: &Instance| match &i.source {
                Source::Part { id } => json!({ "part": id }),
                Source::Assembly { id } => json!({ "assembly": id }),
                Source::Component { key, .. } => json!({ "component": key }),
            };
            let mut instances: Vec<Value> = vec![];
            if large {
                let mut lines: Vec<(&str, Vec<&Instance>)> = vec![];
                for i in &a.instances {
                    match lines.iter_mut().find(|(n, _)| *n == i.name) {
                        Some((_, list)) => list.push(i),
                        None => lines.push((&i.name, vec![i])),
                    }
                }
                instances.extend(lines.iter().map(|(name, list)| match list[..] {
                    [one] => json!({ "id": one.id, "name": name, "position_mm": poses[&one.id].at.map(f64::round) }),
                    _ => json!({ "name": name, "count": list.len(), "first_id": list[0].id }),
                }));
            } else {
                instances.extend(a.instances.iter().filter(|i| has(&i.name)).take(120).map(|i| json!({ "id": i.id, "name": i.name, "source": source(i), "position_mm": poses[&i.id].at.map(round) })));
            }
            let mut out = json!({ "id": a.id, "name": a.name, "is_robot": a.id == d.root, "instance_count": a.instances.len(), "instances": instances });
            if filter.is_empty() {
                out["joints"] = json!(a.joints.iter().filter(|j| j.kind != JointKind::Fixed).map(|j| json!({ "id": j.id, "name": j.name, "kind": j.kind, "parent": j.parent, "child": j.child, "limits": j.limits })).collect::<Vec<_>>());
            }
            out
        });
        let part = |p: &Part| if large { json!({ "id": p.id, "name": p.name }) } else { json!({ "id": p.id, "name": p.name, "material": p.material, "steps": p.features.iter().map(|f| &f.name).collect::<Vec<_>>() }) };
        let mut out = json!({
            "project": d.name, "season": d.season, "units": "mm; X forward, Y left, Z up",
            "mechanisms": d.mechanisms.iter().map(|m| json!({ "id": m.id, "name": m.name, "motor": m.motor, "motors": m.motors, "ratio": m.ratio })).collect::<Vec<_>>(),
            "notes": d.notes.iter().map(|n| json!({ "title": n.name, "text": n.text, "source": n.source })).collect::<Vec<_>>(),
            "assemblies": assemblies.collect::<Vec<_>>(), "parts": d.parts.iter().filter(|p| has(&p.name)).take(120).map(|p| part(p)).collect::<Vec<_>>(),
        });
        if !filter.is_empty() {
            out["mechanisms"].take();
            out["notes"].take();
        }
        out
    }

    fn inspect(&self, text: &str) -> Answer {
        if let Some(c) = self.library.get(text) {
            return Ok(json!(c));
        }
        if let Ok(id) = self.part_id(text) {
            let part = self.draft.part(id).ok_or("lost")?;
            let size = self.engine.body(&frc_geometry::canonical(&part.features).0).ok().map(|b| {
                json!({ "low": b.solid.low.map(round), "high": b.solid.high.map(round), "volume_mm3": round(b.solid.volume) })
            });
            return Ok(json!({ "part": **part, "solid": size }));
        }
        let id = self.find(text)?;
        let d = &self.draft;
        d.instance(id).map(|(_, i)| json!(**i))
            .or_else(|| d.mechanisms.iter().find(|m| m.id == id).map(|m| json!(**m)))
            .or_else(|| d.assembly(id).map(|a| json!(**a)))
            .ok_or_else(|| "there is nothing to show".into())
    }

    pub fn check(&self) -> Value {
        let (scene, bodies) = self.scene();
        let m = mass::report(&self.draft, self.library, &scene, &bodies);
        let season = self.draft.season.and_then(season::season);
        let findings = checks::check(&self.draft, self.library, &scene, &bodies, season.as_ref());
        let size = checks::extent(&scene, &bodies, None);
        json!({
            "mass_kg": round(m.mass_kg), "center_of_mass_mm": m.center.map(round), "instances_without_mass": m.unknown.len(),
            "low_mm": size.low.map(round), "high_mm": size.high.map(round),
            "findings": findings.iter().map(|f| json!({ "check": f.code, "result": f.level, "rule": f.rule, "value": f.value.map(round), "limit": f.limit.map(round), "unit": f.unit, "detail": f.detail })).collect::<Vec<_>>(),
        })
    }

    fn set_dimension(&mut self, v: &Value) -> Answer {
        let id = self.part_id(field(v, "part")?)?;
        let (step, path, value) = (field(v, "step")?, field(v, "field")?, amount(v, "value")?);
        let part = self.draft.part(id).ok_or("lost")?;
        let found = part.features.iter().find(|f| f.id.to_string() == step || f.name.eq_ignore_ascii_case(step));
        let feature = found.ok_or_else(|| format!("the part has no step {step:?}; its steps are {:?}", part.features.iter().map(|f| &f.name).collect::<Vec<_>>()))?;
        let mut data = serde_json::to_value(feature).map_err(|e| e.to_string())?;
        let place = data.pointer_mut(&format!("/{}", path.replace('.', "/"))).filter(|p| p.is_number());
        *place.ok_or_else(|| format!("the step has no number {path:?}; see inspect"))? = json!(value);
        let feature: Feature = serde_json::from_value(data).map_err(|e| e.to_string())?;
        self.run(Command::PutFeature { part: id, feature, at: None })?;
        Ok(json!("changed"))
    }

    fn set_mechanism(&mut self, v: &Value) -> Answer {
        let known = v["id"].as_str().filter(|t| !t.is_empty()).map(|t| self.find(t)).transpose()?;
        // The old values stay where the call has none
        let mut data = match known.and_then(|id| self.draft.mechanisms.iter().find(|m| m.id == id)) {
            Some(m) => serde_json::to_value(&**m).map_err(|e| e.to_string())?,
            None => json!({ "id": Id::new(), "motors": 1 }),
        };
        for (key, new) in v.as_object().into_iter().flatten().filter(|(k, n)| *k != "id" && !n.is_null()) {
            data[key] = new.clone();
        }
        let mechanism: Mechanism = serde_json::from_value(data).map_err(|e| format!("a field is missing or wrong: {e}"))?;
        if self.library.get(&mechanism.motor).and_then(Motor::of).is_none() {
            return Err(format!("{:?} is not a motor of the library with complete data; use search_library with the category motor", mechanism.motor));
        }
        let id = self.run(Command::PutMechanism { mechanism })?[0];
        Ok(json!({ "mechanism": id }))
    }
}
