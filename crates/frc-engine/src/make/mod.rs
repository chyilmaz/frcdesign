//! Makers: parts and groups of parts from a few numbers. The window makes its form from the list of fields, so a maker is
//! described only here. A result keeps its record and can be made again with other numbers.

mod arms;
mod calc;
mod chassis;
mod draw;
mod drive;
mod ftc;
mod game;
mod hold;
mod intake;
mod lift;
mod mech;
mod robot;
mod shoot;
mod shop;
mod structure;

use crate::Library;
use crate::kit::{Done, Info, Kit, RECORD};
use draw::*;
use frc_model::*;
use serde::Serialize;
use serde_json::{Map, Value, json};

#[derive(Clone, Debug, Serialize)]
pub struct Choice {
    pub key: String,
    pub name: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Input {
    Number {
        /// mm, °, or nothing
        unit: &'static str,
        low: f64,
        high: f64,
        start: f64,
        whole: bool,
    },
    Choice { options: Vec<Choice>, start: String },
    Text { start: &'static str, longest: usize },
    Flag { start: bool },
}

#[derive(Clone, Debug, Serialize)]
pub struct Field {
    pub key: &'static str,
    pub name: &'static str,
    pub help: &'static str,
    #[serde(flatten)]
    pub input: Input,
    /// Only used when another field has one of these values
    #[serde(skip_serializing_if = "Option::is_none")]
    pub when: Option<(&'static str, Vec<Value>)>,
}

impl Field {
    fn when(mut self, key: &'static str, values: &[&str]) -> Field {
        self.when = Some((key, values.iter().map(|v| json!(v)).collect()));
        self
    }

    /// The same field with another key
    fn named(mut self, key: &'static str) -> Field {
        self.key = key;
        self
    }

    fn start(&self) -> Value {
        match &self.input {
            Input::Number { start, .. } => json!(start),
            Input::Choice { start, .. } => json!(start),
            Input::Text { start, .. } => json!(start),
            Input::Flag { start } => json!(start),
        }
    }
}

fn number(key: &'static str, name: &'static str, unit: &'static str, [low, high]: [f64; 2], start: f64, help: &'static str) -> Field {
    Field { key, name, help, input: Input::Number { unit, low, high, start, whole: false }, when: None }
}

fn mm(key: &'static str, name: &'static str, range: [f64; 2], start: f64, help: &'static str) -> Field {
    number(key, name, "mm", range, start, help)
}

fn deg(key: &'static str, name: &'static str, range: [f64; 2], start: f64, help: &'static str) -> Field {
    number(key, name, "°", range, start, help)
}

fn count(key: &'static str, name: &'static str, [low, high]: [u32; 2], start: u32, help: &'static str) -> Field {
    Field { key, name, help, input: Input::Number { unit: "", low: low as f64, high: high as f64, start: start as f64, whole: true }, when: None }
}

fn choice(key: &'static str, name: &'static str, options: &[(&str, &str)], start: &str, help: &'static str) -> Field {
    let options = options.iter().map(|(k, n)| Choice { key: (*k).into(), name: (*n).into() }).collect();
    Field { key, name, help, input: Input::Choice { options, start: start.into() }, when: None }
}

fn words(key: &'static str, name: &'static str, start: &'static str, longest: usize, help: &'static str) -> Field {
    Field { key, name, help, input: Input::Text { start, longest }, when: None }
}

fn flag(key: &'static str, name: &'static str, start: bool, help: &'static str) -> Field {
    Field { key, name, help, input: Input::Flag { start }, when: None }
}

#[derive(Clone, Debug, Serialize)]
pub struct Preset {
    pub name: &'static str,
    pub about: &'static str,
    pub values: Value,
}

#[derive(Clone, Serialize)]
pub struct Def {
    pub id: &'static str,
    /// `part`, `template`, `robot`, or `calc` that gives only numbers
    pub class: &'static str,
    pub group: &'static str,
    pub name: &'static str,
    pub about: &'static str,
    pub fields: Vec<Field>,
    /// One part and not a group of parts
    pub single: bool,
    /// Examples: values for some of the fields
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub presets: Vec<Preset>,
    #[serde(skip)]
    build: fn(&mut Kit, &Values) -> Done,
}

/// Checked values of all fields
pub struct Values {
    def: Vec<Field>,
    map: Map<String, Value>,
}

impl Values {
    pub fn of(def: &Def, given: &Map<String, Value>) -> Done<Values> {
        let mut map = Map::new();
        for f in &def.fields {
            let v = given.get(f.key).filter(|v| !v.is_null()).cloned().unwrap_or_else(|| f.start());
            map.insert(f.key.into(), v);
        }
        let values = Values { def: def.fields.clone(), map };
        for f in &def.fields {
            values.check(f)?;
        }
        Ok(values)
    }

    fn used(&self, f: &Field) -> bool {
        f.when.as_ref().is_none_or(|(key, list)| list.contains(&self.map[*key]) && self.def.iter().find(|o| o.key == *key).is_none_or(|o| self.used(o)))
    }

    fn check(&self, f: &Field) -> Done {
        if !self.used(f) {
            return Ok(());
        }
        let v = &self.map[f.key];
        match &f.input {
            Input::Number { unit, low, high, whole, .. } => {
                let n = v.as_f64().filter(|n| n.is_finite()).ok_or(format!("{}: a number is needed", f.name))?;
                if *whole && n.fract() != 0.0 {
                    return Err(format!("{}: a whole number is needed", f.name));
                }
                let unit = if unit.is_empty() || *unit == "°" { (*unit).to_owned() } else { format!(" {unit}") };
                if (*low..=*high).contains(&n) { Ok(()) } else { Err(format!("{}: it must be from {low} to {high}{unit}", f.name)) }
            }
            Input::Choice { options, .. } => {
                if options.iter().any(|o| v == &json!(o.key)) { Ok(()) } else { Err(format!("{}: choose one of the list", f.name)) }
            }
            Input::Text { longest, .. } => {
                let text = v.as_str().ok_or(format!("{}: a text is needed", f.name))?;
                if text.chars().count() <= *longest { Ok(()) } else { Err(format!("{}: at most {longest} characters", f.name)) }
            }
            Input::Flag { .. } => v.as_bool().map(|_| ()).ok_or(format!("{}: yes or no is needed", f.name)),
        }
    }

    fn get(&self, key: &str) -> &Value {
        self.map.get(key).unwrap_or_else(|| panic!("the maker has no field {key:?}"))
    }

    fn mm(&self, key: &str) -> f64 {
        self.get(key).as_f64().unwrap_or_default()
    }

    fn count(&self, key: &str) -> u32 {
        self.mm(key) as u32
    }

    fn text(&self, key: &str) -> &str {
        self.get(key).as_str().unwrap_or_default()
    }

    fn on(&self, key: &str) -> bool {
        self.get(key).as_bool().unwrap_or_default()
    }

    pub fn all(&self) -> &Map<String, Value> {
        &self.map
    }
}

/// Everything that can be made, in the order of the window
pub fn defs(library: &Library) -> Vec<Def> {
    let mut all = vec![];
    all.extend(drive::defs());
    all.extend(structure::defs());
    all.extend(hold::defs());
    all.extend(game::defs());
    all.extend(chassis::defs(library));
    all.extend(lift::defs());
    all.extend(arms::defs());
    all.extend(intake::defs());
    all.extend(shoot::defs());
    all.extend(ftc::defs());
    all.extend(robot::defs(library));
    all.extend(ftc::robots());
    all.extend(calc::defs(library));
    all
}

pub fn def(library: &Library, id: &str) -> Done<Def> {
    defs(library).into_iter().find(|d| d.id == id).ok_or_else(|| format!("there is no maker {id:?}"))
}

pub struct Made {
    pub command: Command,
    pub info: Vec<Info>,
    pub notes: Vec<&'static str>,
    /// The robot needs the automatic wiring
    pub wired: bool,
}

/// Only the results of a maker or a calculator
pub fn numbers(library: &Library, id: &str, given: &Map<String, Value>) -> Done<(Vec<Info>, Vec<&'static str>)> {
    let def = def(library, id)?;
    let mut kit = Kit::new(library, Id::default(), def.name);
    (def.build)(&mut kit, &Values::of(&def, given)?)?;
    Ok((kit.info, kit.notes))
}

/// The command that makes `id` in the assembly of `into`, or makes `old` again
pub fn make(document: &Document, library: &Library, id: &str, given: &Map<String, Value>, into: Placement, old: Option<Id>) -> Done<Made> {
    let def = def(library, id)?;
    if def.class == "calc" {
        return Err("a calculator gives only numbers".into());
    }
    let values = Values::of(&def, given)?;
    let record = old.map(|o| record_of(document, o).ok_or("this item was not made from numbers")).transpose()?;
    let base = record.and_then(|r| serde_json::from_value(r["base"].clone()).ok()).unwrap_or_default();
    let mut kit = Kit::new(library, base, def.name);
    (def.build)(&mut kit, &values)?;
    let (info, notes) = (std::mem::take(&mut kit.info), std::mem::take(&mut kit.notes));
    let label = if old.is_some() { format!("Change {}", def.name.to_lowercase()) } else { format!("Make {}", def.name.to_lowercase()) };
    let command = kit.finish(document, json!({ "id": id, "name": def.name, "values": values.all() }), def.single, label, into, old)?;
    Ok(Made { command, info, notes, wired: def.id == "robot_frc" && values.text("control") != "none" })
}

/// Of a part or an assembly
pub fn record_of(document: &Document, id: Id) -> Option<&Value> {
    let extra = document.part(id).map(|p| &p.extra).or_else(|| document.assembly(id).map(|a| &a.extra))?;
    extra.get(RECORD)
}

/// Picture of a closed belt that is not on pulleys yet: around two equal circles, with its true length
pub(crate) fn loose_belt(teeth: u32, profile: BeltProfile, width: f64) -> Vec<FeatureKind> {
    let back = drive::BELTS.iter().find(|b| b.2 == profile).map_or(1.0, |b| b.3);
    let end = (teeth / 5).clamp(6, 24);
    let half = f64::from(teeth - end) / 2.0 * profile.groove().pitch;
    drive::belt_steps(profile, [end; 2], half, back, width).into_iter().map(|s| s.1).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every text that the window shows has a Turkish one
    #[test]
    fn every_text_is_translated() {
        let turkish: Map<String, Value> = serde_json::from_str(include_str!("../../../../app/ui/src/tr.json")).unwrap();
        let library = Library::builtin();
        let mut missing = std::collections::BTreeSet::new();
        for d in defs(&library) {
            let mut texts = vec![d.group.to_owned(), d.name.into(), d.about.into()];
            texts.extend(d.presets.iter().flat_map(|p| [p.name, p.about]).map(str::to_owned));
            for f in &d.fields {
                texts.extend([f.name.to_owned(), f.help.into()]);
                if let (Input::Choice { options, .. }, false) = (&f.input, ["module", "motor", "drive", "other"].contains(&f.key)) {
                    texts.extend(options.iter().map(|o| o.name.clone()));
                }
            }
            let (info, notes) = numbers(&library, d.id, &Map::new()).unwrap();
            texts.extend(info.iter().flat_map(|i| [i.name, i.unit]).chain(notes).map(str::to_owned));
            missing.extend(texts.into_iter().filter(|t| t.chars().filter(|c| c.is_alphabetic()).count() > 2 && !turkish.contains_key(t)));
        }
        assert!(missing.is_empty(), "{} texts without a Turkish one:\n{}", missing.len(), serde_json::to_string_pretty(&missing).unwrap());
    }

    #[test]
    fn the_limits_are_checked_with_the_name_of_the_field() {
        let library = Library::builtin();
        let document = Document::new("T");
        let root = Placement { assembly: document.root, transform: Transform::default() };
        let run = |id: &str, v: Value| make(&document, &library, id, v.as_object().unwrap(), root, None).err().unwrap_or_default();
        assert_eq!(run("gear", json!({ "teeth": 5 })), "Number of teeth: it must be from 8 to 300");
        assert_eq!(run("gear", json!({ "teeth": 20.5 })), "Number of teeth: a whole number is needed");
        assert_eq!(run("gear", json!({ "width": "x" })), "Width: a number is needed");
        assert_eq!(run("gear", json!({ "tooth": "x" })), "Tooth size: choose one of the list");
        assert_eq!(run("gear", json!({})), "");
        // A field that is not used is not checked
        assert_eq!(run("gear", json!({ "bore_mm": -5 })), "");
        assert!(run("nothing", json!({})).contains("no maker"));
    }

    /// A team with the files of the makers gets the same robot: only the pictures of the parts are different
    #[test]
    fn the_files_of_the_makers_do_not_move_a_part() {
        fn numbers_of(v: &Value, out: &mut Vec<f64>) {
            match v {
                Value::Number(n) => out.extend(n.as_f64()),
                Value::Array(a) => a.iter().for_each(|v| numbers_of(v, out)),
                Value::Object(m) => m.values().for_each(|v| numbers_of(v, out)),
                _ => {}
            }
        }
        let plain = Library::builtin();
        let mut with = Library::builtin();
        for c in plain.all() {
            with.put(crate::Component { cad: Some(crate::library::Cad { sha256: "0".repeat(64), file_name: "a.step".into(), place: Transform::default() }), ..c.clone() });
        }
        for id in ["swerve_chassis", "robot_frc", "robot_ftc"] {
            let [a, b] = [&plain, &with].map(|library| {
                let document = Document::new("T");
                let made = make(&document, library, id, &Map::new(), Placement { assembly: document.root, transform: Transform::default() }, None).unwrap();
                let mut out = vec![];
                numbers_of(&serde_json::to_value(&made.command).unwrap(), &mut out);
                out.sort_by(f64::total_cmp);
                out
            });
            assert!(a.len() > 1000 && a == b, "{id}");
        }
    }

    #[test]
    fn the_calculators_give_known_numbers() {
        let library = Library::builtin();
        let run = |id: &str, v: Value| numbers(&library, id, v.as_object().unwrap()).unwrap().0;
        let of = |info: &[Info], name: &str| info.iter().find(|i| i.name == name).unwrap_or_else(|| panic!("{name}: {info:?}")).value;
        let near = |a: f64, b: f64| assert!((a - b).abs() < 1e-3 * b.abs().max(1.0), "{a} is not {b}");
        let r = run("calc_ratio", json!({ "pairs": "12:60, 18:48", "loss": 100 }));
        near(of(&r, "Ratio"), 40.0 / 3.0);
        near(of(&run("calc_gears", json!({ "teeth_a": 14, "teeth_b": 50, "extra": 0 })), "Distance of the shafts"), 40.64);
        // Equal pulleys: the belt is twice the distance and one pulley around
        let r = run("calc_belt", json!({ "teeth_a": 24, "teeth_b": 24, "distance": 201, "step": 5 }));
        near(of(&r, "Distance of the shafts"), (of(&r, "Teeth of the belt") - 24.0) * 2.5);
        let r = run("calc_chain", json!({ "teeth_a": 16, "teeth_b": 16, "distance": 250 }));
        assert_eq!(of(&r, "Links of the chain") % 2.0, 0.0);
        near(of(&r, "Pitch diameter of the first"), 6.35 / (std::f64::consts::PI / 16.0).sin());
        // 45° from the floor: the way is v²/g
        let r = run("calc_path", json!({ "speed": 9.80665, "angle": 45, "from": 0, "away": 9806.65, "target": 0 }));
        near(of(&r, "Above the target"), 0.0);
        near(of(&r, "Speed that hits the target"), 9.80665);
        near(of(&r, "Angle at the target"), -45.0);
        // Very heavy wheels lose nothing, and a hood gives half
        let heavy = |kind: &str| run("calc_exit", json!({ "d": 100, "rpm": 6000, "mass": 0.001, "inertia": 1000, "kind": kind }));
        near(of(&heavy("both"), "Speed of the game piece"), 31.4159);
        near(of(&heavy("hood"), "Speed of the game piece"), 15.708);
        near(of(&run("calc_intake", json!({ "ratio": 1, "load": 100, "robot": 0 })), "Speed of its outside"), of(&run("calc_intake", json!({ "ratio": 1, "load": 100 })), "Speed of the roller") / 60.0 * 0.0508 * std::f64::consts::PI);
        near(of(&run("calc_current", json!({ "drive": 4, "drive_a": 40, "other": 0, "rest": 0, "mohm": 20, "volt": 12.6 })), "Voltage that is left"), 9.4);
        // 1 in bore at 60 psi: 47.1 pounds
        near(of(&run("calc_air", json!({ "bore": 25.4, "rod": 6 })), "Force out, each"), 47.1239 * 4.448222);
        for (v, unit, sign, result) in [(1.0, "in", "mm", 25.4), (1.0, "lb", "oz", 16.0), (1.0, "hp", "W", 745.6999), (1.0, "bar", "psi", 14.50377), (60.0, "rpm", "rad/s", 6.283185), (36.0, "kmh", "m/s", 10.0), (1.0, "lbfin", "Nm", 0.112985)] {
            let r = run("calc_units", json!({ "value": v, "unit": unit }));
            near(r.iter().find(|i| i.unit == sign).unwrap().value, result);
        }
        assert_eq!(run("calc_motors", json!({})).len(), 12);
        for d in defs(&library).iter().filter(|d| d.class == "calc") {
            for f in &d.fields {
                if let Input::Number { low, high, .. } = f.input {
                    for v in [low, high] {
                        if let Ok((info, _)) = numbers(&library, d.id, json!({ f.key: v }).as_object().unwrap()) {
                            assert!(info.iter().all(|i| i.value.is_finite()), "{} {} {v}: {info:?}", d.id, f.key);
                        }
                    }
                }
            }
            let (document, into) = (Document::new("T"), Placement { assembly: Id::new(), transform: Transform::default() });
            assert!(make(&document, &library, d.id, &Map::new(), into, None).is_err());
        }
    }

    #[test]
    fn a_maker_keeps_its_ids_and_the_work_of_the_person() {
        let library = Library::builtin();
        let document = Document::new("T");
        let root = Placement { assembly: document.root, transform: Transform::default() };
        let first = make(&document, &library, "gear", json!({ "teeth": 40 }).as_object().unwrap(), root, None).unwrap();
        let (mut d, touched) = first.command.apply(&document).unwrap();
        let part = d.part(touched[0]).unwrap().clone();
        let own = Feature::new("My hole", holes(up(0.0, 0.0, 12.7), vec![[15.0, 0.0]], 4.0));
        d = Command::PutFeature { part: part.id, feature: own.clone(), at: None }.apply(&d).unwrap().0;
        d = Command::Rename { id: part.id, name: "Drive gear".into() }.apply(&d).unwrap().0;
        let again = make(&d, &library, "gear", json!({ "teeth": 60, "hub_d": 25, "hub_l": 6 }).as_object().unwrap(), root, Some(part.id)).unwrap();
        let (d, _) = again.command.apply(&d).unwrap();
        let new = d.part(part.id).unwrap();
        assert_eq!((d.parts.len(), &*new.name, d.assembly(d.root).unwrap().instances.len()), (1, "Drive gear", 1));
        assert_eq!(new.features.iter().map(|f| &*f.name).collect::<Vec<_>>(), ["Teeth", "Hub", "My hole"]);
        assert_eq!((new.features[0].id, new.features[2].id), (part.features[0].id, own.id));
        assert!(matches!(new.features[0].kind, FeatureKind::Gear { teeth: 60, .. }));
        assert_eq!(record_of(&d, part.id).unwrap()["values"]["teeth"], 60);

        // A group: the joint keeps its place, an own instance stays, parts that are not used any more go
        let first = make(&d, &library, "cylinder", &Map::new(), root, None).unwrap();
        let (mut d, _) = first.command.apply(&d).unwrap();
        let a = d.assemblies.last().unwrap().clone();
        let mut j = a.joints[0].clone();
        j.value = 90.0;
        d = Command::PutJoint { assembly: a.id, joint: j }.apply(&d).unwrap().0;
        let own = Instance::new("Mine", Source::Part { id: part.id }, Transform::default());
        d = Command::PutInstance { assembly: a.id, instance: own.clone() }.apply(&d).unwrap().0;
        let again = make(&d, &library, "cylinder", json!({ "stroke": 50 }).as_object().unwrap(), root, Some(a.id)).unwrap();
        let (d, _) = again.command.apply(&d).unwrap();
        let b = d.assembly(a.id).unwrap();
        assert_eq!((b.joints[0].id, b.joints[0].value, b.instances.len(), d.parts.len()), (a.joints[0].id, 50.0, 3, 3));
        assert!(b.instance(own.id).is_some());
    }
}
