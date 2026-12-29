//! Every maker with its default values and at the ends of every field: exact solids, one body, nothing in another item.
//!
//! FRC_GEOMETRY is the path of the geometry program; `tools/test.sh` sets it.

use frc_app::{App, Places};
use frc_engine::make::{self, Def, Input};
use frc_engine::{Library, Scene, overlap};
use frc_geometry::Engine;
use frc_model::{Document, FeatureKind, JointKind, Placement, Transform};
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

fn geometry() -> PathBuf {
    std::env::var_os("FRC_GEOMETRY").expect("FRC_GEOMETRY must be the geometry program").into()
}

fn folder() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("frc-makers-{}", frc_model::Id::new()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Builds and looks for problems with the joints at rest and at both ends. `Err` is a refusal with a text for the person.
fn problems(engine: &Engine, library: &Library, def: &Def, fields: &Map<String, Value>) -> Result<Vec<String>, String> {
    let empty = Document::new("Test");
    let made = make::make(&empty, library, def.id, fields, Placement { assembly: empty.root, transform: Transform::default() }, None)?;
    let (document, _) = made.command.apply(&empty).map_err(|e| format!("not valid: {e}"))?;
    let mut out = vec![];
    let joints: Vec<_> = document.assemblies.iter().flat_map(|a| &a.joints).filter(|j| j.kind != JointKind::Fixed && j.follows.is_none()).filter_map(|j| Some((j.id, j.limits?))).collect();
    let ends = if joints.is_empty() { vec![0.0] } else { vec![0.0, 1.0, 0.5] };
    let mut positions: Vec<(String, HashMap<_, _>)> = ends.into_iter().map(|open| (open.to_string(), joints.iter().map(|(id, [low, high])| (*id, low + (high - low) * open)).collect())).collect();
    positions.extend(document.poses().into_iter().map(|p| (p.name, p.values.into_iter().collect())));
    for (open, values) in positions {
        let scene = Scene::of(&document, library, &values);
        let bodies = scene.bodies(engine);
        for (s, b) in scene.shapes.iter().zip(&bodies) {
            match (b, &s.origin) {
                (None, _) => {
                    let n = (1..=s.steps.len()).find(|n| engine.body(&s.steps[..*n]).is_err()).unwrap_or(0);
                    out.push(format!("step {n} of {}: {}", s.steps.len(), engine.body(&s.steps).err().map_or("no shape".into(), |e| e.to_string())));
                }
                (Some(b), frc_engine::scene::Origin::Part(_)) if b.solid.bodies != 1 && !s.steps.iter().any(|s| matches!(s, FeatureKind::Text { .. })) => {
                    let name = document.parts.iter().find(|p| s.origin == frc_engine::scene::Origin::Part(p.id)).map(|p| p.name.clone());
                    out.push(format!("{name:?} has {} bodies", b.solid.bodies));
                }
                _ => {}
            }
        }
        let report = overlap::find(&scene, &bodies, engine);
        out.extend(report.pairs.iter().take(8).map(|p| format!("at {open}: {} in {}: {:.1} mm³", p.names[0], p.names[1], p.volume_mm3)));
        if report.undecided > 0 {
            out.push(format!("{} pairs not decided", report.undecided));
        }
    }
    out.sort();
    out.dedup();
    Ok(out)
}

/// Every field at both ends or with every choice, one after the other
fn variants(def: &Def) -> Vec<Map<String, Value>> {
    let one = |k: &str, v: Value| Map::from_iter([(k.to_owned(), v)]);
    let mut out = vec![Map::new()];
    for f in &def.fields {
        let list: Vec<Value> = match &f.input {
            Input::Number { low, high, .. } => vec![json!(low), json!(high)],
            Input::Choice { options, .. } => options.iter().map(|o| json!(o.key)).collect(),
            Input::Flag { start } => vec![json!(!start)],
            Input::Text { .. } => vec![],
        };
        for v in list {
            let mut m = one(f.key, v);
            // The field that shows this one
            if let Some((key, values)) = &f.when {
                m.insert((*key).into(), values[0].clone());
            }
            out.push(m);
        }
    }
    out.extend(def.presets.iter().filter_map(|p| p.values.as_object().cloned()));
    if def.id == "robot_frc" {
        // Mechanisms that stand together
        let more = [
            json!({ "main": "none", "climber": true }), json!({ "main": "elevator_one", "tool": "none", "climber": true }), json!({ "main": "elevator_cascade", "tool": "none", "intake": "pivot" }),
            json!({ "main": "shooter_two", "intake": "rollers" }), json!({ "main": "shooter_hood", "intake": "pivot", "motor": "rev-neo-v1-1", "drive": "rev-neo-v1-1" }),
            json!({ "main": "none", "intake": "rollers", "base": "kit_tank" }), json!({ "main": "arm_four_bar", "width": 740 }), json!({ "main": "elevator_one", "base": "west_coast", "drive": "rev-neo-v1-1", "control": "limelight-systemcore" }),
            json!({ "main": "arm_single", "tool": "roller" }), json!({ "main": "elevator_cascade", "tool": "roller" }), json!({ "main": "arm_single", "pivot": 600, "tool": "roller", "intake": "rollers" }),
            json!({ "main": "arm_single", "pivot": 600, "tool": "claw", "intake": "pivot" }), json!({ "main": "arm_double", "tool": "roller", "climber": true }), json!({ "main": "arm_telescope", "pivot": 600, "tool": "roller", "intake": "pivot" }),
            json!({ "main": "arm_four_bar", "width": 740, "tool": "roller", "climber": true }), json!({ "main": "elevator_cascade", "tool": "none", "intake": "pivot", "climber": true }),
            json!({ "main": "elevator_one", "tool": "claw", "climber": true }), json!({ "main": "shooter_hood", "intake": "pivot", "climber": true }), json!({ "main": "shooter_turning_hood", "intake": "rollers", "climber": true }),
            json!({ "main": "none", "intake": "pivot", "climber": true }),
        ];
        out.extend(more.iter().filter_map(|v| v.as_object().cloned()));
    }
    out
}

fn sweep(class: &str) {
    let only = std::env::var("ONLY").ok();
    let library = Library::builtin();
    let engine = Engine::new(geometry(), folder(), 4, Duration::from_secs(60));
    let mut jobs = vec![];
    for d in make::defs(&library).into_iter().filter(|d| d.class == class && only.as_ref().is_none_or(|o| o.is_empty() || o.split(',').any(|o| o == d.id))) {
        let d = Arc::new(d);
        jobs.extend(variants(&d).into_iter().map(|v| (d.clone(), v)));
    }
    let (next, bad) = (AtomicUsize::new(0), std::sync::Mutex::new(vec![]));
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| {
                while let Some((d, v)) = jobs.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let label = format!("{} {}", d.id, serde_json::to_string(v).unwrap());
                    match problems(&engine, &library, d, v) {
                        // A refusal names the field, and the default values are never refused
                        Err(e) if v.is_empty() || !d.fields.iter().any(|f| e.starts_with(&format!("{}: ", f.name))) && !e.ends_with('.') => bad.lock().unwrap().push(format!("{label}: refused: {e}")),
                        Err(e) => eprintln!("{label}: refused: {e}"),
                        Ok(p) if p.is_empty() => {}
                        Ok(p) => bad.lock().unwrap().push(format!("{label}:\n    {}", p.join("\n    "))),
                    }
                }
            });
        }
    });
    let mut bad = bad.into_inner().unwrap();
    bad.sort();
    assert!(bad.is_empty(), "{} of {} are not good:\n{}", bad.len(), jobs.len(), bad.join("\n"));
    eprintln!("{} variants of {class}", jobs.len());
}

#[test]
fn every_part_maker_is_exact_at_all_limits() {
    sweep("part");
}

#[test]
fn every_template_is_exact_at_all_limits() {
    sweep("template");
}

#[test]
fn a_part_is_made_shown_and_made_again() {
    let dir = folder();
    let app = Arc::new(App::new(Places { geometry: geometry(), data: dir.clone() }).unwrap());
    let call = |name: &str, args: Value| match app.invoke(name, &args) {
        Ok(frc_app::Reply::Json(v)) => v,
        Ok(_) => panic!("{name} gave bytes"),
        Err(e) => panic!("{name}: {e}"),
    };
    assert!(call("makers", json!({})).as_array().unwrap().len() > 20);
    let fields = json!({ "teeth_a": 18, "teeth_b": 36 });
    let shown = call("make_preview", json!({ "id": "belt_set", "fields": fields }));
    assert_eq!(shown["scene"]["leaves"].as_array().unwrap().len(), 3);
    assert_eq!(shown["info"][0]["name"], "Teeth of the belt");
    let facts = call("make_facts", json!({ "id": "belt_set", "fields": fields }));
    assert!(facts["mass_kg"].as_f64().unwrap() > 0.05 && facts["failed"].as_array().unwrap().is_empty(), "{facts}");
    // The preview does not change the project
    assert_eq!(call("state", json!({}))["document"]["parts"].as_array().unwrap().len(), 0);

    let state = call("make", json!({ "id": "belt_set", "fields": fields }))["state"].clone();
    let old = state["document"]["assemblies"][1]["id"].clone();
    let state = call("make", json!({ "id": "belt_set", "fields": { "teeth_a": 18, "teeth_b": 48 }, "old": old }))["state"].clone();
    assert_eq!(state["document"]["parts"].as_array().unwrap().len(), 3);
    assert_eq!(state["document"]["assemblies"][1]["make"]["values"]["teeth_b"], 48);
    let back = call("undo", json!({}));
    assert_eq!(back["document"]["assemblies"][1]["make"]["values"]["teeth_b"], 36);

    let picture = json!({ "columns": 3, "grey": [0, 128, 255, 10, 20, 30], "width_mm": 50, "base_mm": 1, "height_mm": 2 });
    call("relief", json!({ "path": dir.join("relief.stl"), "picture": picture }));
    assert!(std::fs::metadata(dir.join("relief.stl")).unwrap().len() > 84);
}

#[test]
fn every_robot_is_exact_at_all_limits() {
    sweep("robot");
}

/// The example robots keep the rules of the season that they are made for, and weigh what such a robot weighs
#[test]
fn the_example_robots_pass_their_season() {
    let app = Arc::new(App::new(Places { geometry: geometry(), data: folder() }).unwrap());
    let call = |name: &str, args: Value| match app.invoke(name, &args) {
        Ok(frc_app::Reply::Json(v)) => v,
        Ok(_) => panic!("{name} gave bytes"),
        Err(e) => panic!("{name}: {e}"),
    };
    let library = Library::builtin();
    let robots = [("robot_frc", 0, Some(2026), 25.0..52.0), ("robot_frc", 1, Some(2025), 25.0..52.0), ("robot_frc", 2, None, 25.0..52.0), ("robot_ftc", 0, None, 5.0..19.0), ("robot_ftc", 1, None, 4.0..19.0), ("robot_ftc", 2, None, 5.0..19.0)];
    for (id, n, season, weight) in robots {
        let preset = make::def(&library, id).unwrap().presets[n].clone();
        call("new", json!({ "name": preset.name, "season": season }));
        call("make", json!({ "id": id, "fields": preset.values }));
        let a = call("analysis", json!({}));
        let bad: Vec<&Value> = a["findings"].as_array().unwrap().iter().filter(|f| {
            // Near a limit, or an intake that goes out while it works: this is as it should be
            // The wire to a claw on an elevator is long and moves; the program gives advice for it
            let known = ["perimeter", "extension", "reach", "wire_loss", "wire_pinched"].iter().any(|c| f["code"].as_str().unwrap().starts_with(c));
            f["level"] == "error" || f["level"] == "warning" && !known
        }).collect();
        eprintln!("{}: {} kg, {} items, size {} {}", preset.name, a["mass"]["mass_kg"], a["parts"], a["extent"]["low"], a["extent"]["high"]);
        assert!(bad.is_empty(), "{}: {bad:#?}", preset.name);
        // All devices have their wires, from the battery to the last motor
        let wires = call("state", json!({}))["document"]["wires"].as_array().unwrap().iter().filter(|w| w["auto"] == true).map(|w| w["name"].as_str().unwrap().to_owned()).collect::<Vec<_>>();
        if id == "robot_frc" {
            assert!(wires.iter().any(|w| w == "Battery plus") && wires.iter().any(|w| w.starts_with("CAN 1")) && wires.len() > 15, "{wires:?}");
            call("undo", json!({}));
            assert_eq!(call("state", json!({}))["document"]["wires"], json!([]), "one step back takes the robot and its wires");
        }
        let mass = a["mass"]["mass_kg"].as_f64().unwrap();
        assert!(weight.contains(&mass), "{}: {mass} kg", preset.name);
        if id == "robot_ftc" {
            let size = |i: usize| a["extent"]["high"][i].as_f64().unwrap() - a["extent"]["low"][i].as_f64().unwrap();
            assert!((0..3).all(|i| size(i) <= 457.2), "{}: {} {} {}", preset.name, size(0), size(1), size(2));
        }
    }
}

/// The picture of a component stays inside of its documented envelope, and its solids do not share a volume
#[test]
fn pictures_of_components_are_exact() {
    let engine = Engine::new(geometry(), folder(), 4, Duration::from_secs(120));
    let library = Library::builtin();
    let all: Vec<_> = library.all().collect();
    let (next, wrong) = (AtomicUsize::new(0), std::sync::Mutex::new(vec![]));
    let look = |c: &frc_engine::Component| -> Result<(), String> {
        let steps = |f: Option<Vec<frc_model::Feature>>| f.map(|f| frc_geometry::canonical(&f).0);
        let (Some(picture), Some(envelope)) = (steps(c.features(None)), steps(c.envelope(None))) else { return Ok(()) };
        let body = engine.body(&picture).map_err(|e| e.to_string())?;
        let space = engine.body(&envelope).map_err(|e| e.to_string())?;
        let outside = (0..3).any(|i| body.solid.low[i] < space.solid.low[i] - 0.01 || body.solid.high[i] > space.solid.high[i] + 0.01);
        if outside {
            return Err(format!("{:?} {:?} is outside of {:?} {:?}", body.solid.low, body.solid.high, space.solid.low, space.solid.high));
        }
        let [FeatureKind::Bodies { bodies }] = &picture[..] else { return Ok(()) };
        let one: Vec<_> = bodies.iter().map(|b| vec![FeatureKind::Bodies { bodies: vec![b.clone()] }]).collect();
        let solids = one.iter().map(|s| engine.body(s).map_err(|e| e.to_string())).collect::<Result<Vec<_>, _>>()?;
        for (i, a) in solids.iter().enumerate() {
            for (j, b) in solids.iter().enumerate().skip(i + 1) {
                if (0..3).all(|k| a.solid.low[k] < b.solid.high[k] - 0.01 && b.solid.low[k] < a.solid.high[k] - 0.01) {
                    let v = engine.overlap(&one[i], &one[j], Transform::default()).map_err(|e| e.to_string())?;
                    if v > 0.5 {
                        return Err(format!("solids {} and {} of {} share {v:.1} mm³", i + 1, j + 1, solids.len()));
                    }
                }
            }
        }
        Ok(())
    };
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| while let Some(c) = all.get(next.fetch_add(1, Ordering::Relaxed)) {
                if let Err(e) = look(c) {
                    wrong.lock().unwrap().push(format!("{}: {e}", c.id));
                }
            });
        }
    });
    let wrong = wrong.into_inner().unwrap();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
