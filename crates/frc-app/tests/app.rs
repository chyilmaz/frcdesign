//! The application as the window uses it, with the real geometry process.
//!
//! FRC_GEOMETRY is the path of the geometry program; `tools/test.sh` sets it.

use frc_app::{App, Places, Reply};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn folder() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("frc-app-{}", frc_model::Id::new()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn app_in(data: &Path) -> Arc<App> {
    let geometry = std::env::var_os("FRC_GEOMETRY").expect("FRC_GEOMETRY must be the geometry program");
    Arc::new(App::new(Places { geometry: geometry.into(), data: data.into() }).unwrap())
}

fn call(app: &Arc<App>, name: &str, args: Value) -> Value {
    match app.invoke(name, &args) {
        Ok(Reply::Json(v)) => v,
        Ok(Reply::Bytes(b)) => panic!("{name} gave {} bytes", b.len()),
        Err(e) => panic!("{name}: {e}"),
    }
}

fn error(app: &Arc<App>, name: &str, args: Value) -> String {
    match app.invoke(name, &args) {
        Err(e) => e,
        Ok(_) => panic!("{name} must fail"),
    }
}

fn bytes(app: &Arc<App>, name: &str, args: Value) -> Vec<u8> {
    match app.invoke(name, &args) {
        Ok(Reply::Bytes(b)) => b,
        Ok(Reply::Json(v)) => panic!("{name} gave {v}"),
        Err(e) => panic!("{name}: {e}"),
    }
}

/// Head and mesh of a body
fn body(app: &Arc<App>, key: &Value) -> (Value, usize) {
    let b = bytes(app, "body", json!({ "key": key }));
    let n = u32::from_le_bytes(b[..4].try_into().unwrap()) as usize;
    (serde_json::from_slice(&b[4..4 + n]).unwrap(), b.len() - 4 - n)
}

fn chassis() -> Value {
    json!({ "template": { "template": "swerve_chassis", "length_mm": 700, "width_mm": 650, "module": "sds-mk4i", "motor": "wcp-kraken-x60" } })
}

#[test]
fn a_complete_project() {
    let dir = folder();
    let app = app_in(&dir.join("data"));
    call(&app, "new", json!({ "name": "Şahin", "season": 2026 }));

    // Build
    call(&app, "template", chassis());
    call(&app, "template", json!({ "template": { "template": "elevator", "height_mm": 700, "width_mm": 400, "travel_mm": 500, "base_z_mm": 60, "x_mm": 0 } }));
    call(&app, "template", json!({ "template": { "template": "arm", "length_mm": 500, "pivot_z_mm": 500, "x_mm": 150, "min_deg": -30, "max_deg": 90 } }));
    call(&app, "template", json!({ "template": { "template": "gearbox", "width_mm": 180, "height_mm": 100, "spacing_mm": 50, "thickness_mm": 6 } }));

    // Nothing of one template stands in another item of it
    for p in call(&app, "overlaps", json!({}))["pairs"].as_array().unwrap() {
        assert_ne!(p["paths"][0][0], p["paths"][1][0], "{p}");
    }

    // Every shape is real
    let scene = call(&app, "scene", json!({}));
    let leaves = scene["leaves"].as_array().unwrap();
    assert_eq!(leaves.len(), 9 + 5 + 3 + 6);
    for s in scene["shapes"].as_array().unwrap() {
        let (head, mesh) = body(&app, &s["key"]);
        assert!(head["solid"]["volume"].as_f64().unwrap() > 1.0 && mesh > 100, "{s} {head}");
    }

    // The joints move what they should
    let state = call(&app, "state", json!({}));
    let joint = |name: &str| {
        let all = state["document"]["assemblies"].as_array().unwrap().iter().flat_map(|a| a["joints"].as_array().unwrap());
        all.into_iter().find(|j| j["name"] == name).unwrap()["id"].as_str().unwrap().to_owned()
    };
    let still = bytes(&app, "poses", json!({}));
    let moved = bytes(&app, "poses", json!({ "values": { joint("Elevator"): 300.0 } }));
    assert_eq!(still.len(), leaves.len() * 64);
    let z = |b: &[u8], i: usize| f32::from_le_bytes(b[i * 64 + 56..i * 64 + 60].try_into().unwrap());
    let changed: Vec<usize> = (0..leaves.len()).filter(|i| z(&still, *i) != z(&moved, *i)).collect();
    assert_eq!(changed.len(), 1);
    assert_eq!((&leaves[changed[0]]["name"], z(&moved, changed[0]) - z(&still, changed[0])), (&json!("Carriage"), 300.0));

    // Analysis
    let a = call(&app, "analysis", json!({}));
    let mass = a["mass"]["mass_kg"].as_f64().unwrap();
    assert!((15.0..40.0).contains(&mass), "{mass}");
    let weight = a["findings"].as_array().unwrap().iter().find(|f| f["rule"] == "R103").unwrap();
    assert!((weight["value"].as_f64().unwrap() - mass).abs() < 0.01, "{weight}");
    let modules = a["bom"].as_array().unwrap().iter().find(|l| l["name"].as_str().unwrap().contains("MK4i")).unwrap();
    assert_eq!(modules["count"], 4);

    // Simulation of the drivetrain that the template made
    let m = &state["document"]["mechanisms"][0];
    let run = call(&app, "mechanism_run", json!({ "mechanism": m }));
    assert_eq!(run["run"]["reached"], true);
    assert!((0.8..3.0).contains(&run["run"]["time_s"].as_f64().unwrap()), "{}", run["run"]["time_s"]);
    simulation(&app);

    // Save, open in another run of the application, compare
    let path = dir.join("Robot");
    let saved = call(&app, "save", json!({ "path": path }));
    assert_eq!((&saved["dirty"], saved["path"].as_str().unwrap().ends_with("Robot.frcdesign")), (&json!(false), true));
    let other = app_in(&dir.join("other"));
    let opened = call(&other, "open", json!({ "path": saved["path"] }));
    assert_eq!(opened["state"]["document"], saved["document"]);
    assert_eq!(call(&other, "settings", json!({}))["settings"]["recent"][0], saved["path"]);
}

#[test]
fn undo_redo_and_wrong_requests() {
    let app = app_in(&folder());
    let empty = call(&app, "state", json!({}))["document"].clone();
    let after = call(&app, "template", chassis())["state"]["document"].clone();
    let back = call(&app, "undo", json!({}));
    assert_eq!((&back["document"], back["redo"].as_array().unwrap().len()), (&empty, 1));
    assert_eq!(call(&app, "redo", json!({}))["document"], after);
    for (name, args) in [
        ("nothing", json!({})), ("run", json!({})), ("run", json!({ "command": { "do": "delete", "ids": ["x"] } })), ("open", json!({ "path": "/does/not/exist" })),
        ("body", json!({ "key": "x" })), ("save", json!({})), ("template", json!({ "template": { "template": "swerve_chassis", "length_mm": 1, "width_mm": 1, "module": "x" } })),
        ("export", json!({ "format": "exe", "path": "/tmp/x" })), ("recover", json!({ "id": "../../x" })), ("accept", Value::Null), ("ask", json!({})),
    ] {
        error(&app, name, args);
    }
    assert_eq!(call(&app, "state", json!({}))["document"], after);
    assert!(call(&app, "log", json!({})).as_array().unwrap().len() >= 11);
}

#[test]
fn a_broken_feature_is_shown_and_the_project_stays_usable() {
    let app = app_in(&folder());
    let mut part = serde_json::to_value(frc_model::Part::plate("Plate", 100.0, 60.0, 6.0)).unwrap();
    let fillet = frc_model::Feature::new("Too round", frc_model::FeatureKind::Fillet { edges: frc_model::EdgeSet::Parallel { direction: [0.0, 0.0, 1.0] }, radius: 45.0 });
    part["features"].as_array_mut().unwrap().push(json!(fillet));
    let root = call(&app, "state", json!({}))["document"]["root"].clone();
    call(&app, "run", json!({ "command": { "do": "put_part", "part": part, "place": { "assembly": root, "transform": { "at": [0, 0, 0], "rotation": [0, 0, 0, 1] } } } }));
    let scene = call(&app, "scene", json!({}));
    let shape = &scene["shapes"][0];
    let (head, mesh) = body(&app, &shape["key"]);
    assert_eq!((head["step"].as_u64(), mesh), (Some(1), 0), "{head}");
    assert_eq!(shape["features"][1], json!(fillet.id));
    call(&app, "analysis", json!({}));
    call(&app, "undo", json!({}));
}

#[test]
fn a_crash_loses_nothing() {
    let data = folder();
    let app = app_in(&data);
    let before = call(&app, "template", chassis())["state"]["document"].clone();
    app.autosave();
    // No clean end: the next start finds the copy
    drop(app);
    let app = app_in(&data);
    let list = call(&app, "recovery", json!({}));
    assert_eq!((list.as_array().unwrap().len(), &list[0]["name"]), (1, &json!("Robot")));
    let state = call(&app, "recover", json!({ "id": list[0]["id"] }));
    assert_eq!((&state["document"], &state["dirty"]), (&before, &json!(true)));
    assert!(error(&app, "forget_recovery", json!({ "id": list[0]["id"] })).contains("does not exist"));
    // After a save there is nothing to recover
    app.autosave();
    call(&app, "save", json!({ "path": data.join("Saved.frcdesign") }));
    drop(app);
    assert_eq!(call(&app_in(&data), "recovery", json!({})), json!([]));
}

#[test]
fn files_go_out_and_come_back() {
    let dir = folder();
    let app = app_in(&dir.join("data"));
    call(&app, "template", chassis());
    let volume = |scene: &Value| -> f64 {
        let each: Vec<f64> = scene["shapes"].as_array().unwrap().iter().map(|s| body(&app, &s["key"]).0["solid"]["volume"].as_f64().unwrap()).collect();
        scene["leaves"].as_array().unwrap().iter().map(|l| each[l["shape"].as_u64().unwrap() as usize]).sum()
    };
    let scene = call(&app, "scene", json!({}));
    let expected = volume(&scene);
    for (format, start) in [("step", &b"ISO-10303-21"[..]), ("stl", b""), ("obj", b""), ("3mf", b"PK"), ("csv", b"")] {
        let path = dir.join(format!("robot.{format}"));
        call(&app, "export", json!({ "format": format, "path": path }));
        let data = std::fs::read(&path).unwrap();
        assert!(data.len() > 300 && data.starts_with(start), "{format}");
    }
    // A drawing needs one part
    error(&app, "export", json!({ "format": "dxf", "path": dir.join("x.dxf") }));
    let plate = scene["shapes"].as_array().unwrap().iter().find_map(|s| s["origin"]["part"].as_str()).unwrap();
    for format in ["dxf", "svg", "step"] {
        call(&app, "export", json!({ "format": format, "part": plate, "path": dir.join(format!("plate.{format}")) }));
    }
    // The exported robot has the same volume after an import
    call(&app, "new", json!({ "name": "Back" }));
    call(&app, "import_step", json!({ "path": dir.join("robot.step") }));
    let back = volume(&call(&app, "scene", json!({})));
    assert!((back / expected - 1.0).abs() < 1e-6, "{back} and {expected}");
    std::fs::write(dir.join("wrong.step"), "hello").unwrap();
    assert!(error(&app, "import_step", json!({ "path": dir.join("wrong.step") })).contains("not a STEP"));
}

#[test]
fn a_step_assembly_keeps_its_tree() {
    let dir = folder();
    let app = app_in(&dir.join("data"));
    call(&app, "template", chassis());
    let count = |state: &Value, what: &str| state["document"][what].as_array().unwrap().len();
    let (before, robot) = (call(&app, "scene", json!({})), dir.join("robot.step"));
    call(&app, "export", json!({ "format": "step", "path": robot }));
    let back = || {
        call(&app, "new", json!({ "name": "Back" }));
        call(&app, "import_step", json!({ "path": robot }));
        (call(&app, "state", json!({})), call(&app, "scene", json!({})))
    };
    let (state, scene) = back();
    let places = |scene: &Value| {
        let mut all: Vec<(String, [i64; 3])> = scene["leaves"].as_array().unwrap().iter()
            .map(|l| (l["name"].as_str().unwrap().to_owned(), std::array::from_fn(|i| (l["matrix"][12 + i].as_f64().unwrap() * 10.0).round() as i64))).collect();
        all.sort();
        all
    };
    assert_eq!(places(&scene), places(&before), "every item is at its place with its name");
    assert_eq!(scene["shapes"].as_array().unwrap().len(), before["shapes"].as_array().unwrap().len());
    assert!(count(&state, "parts") > 1 && count(&state, "assemblies") > 1, "{state}");
    // One undo removes it, and a second import finds the files of the first one
    let keys = |scene: &Value| scene["shapes"].as_array().unwrap().iter().map(|s| s["key"].to_string()).collect::<std::collections::BTreeSet<_>>();
    let files = || std::fs::read_dir(dir.join("data/assets")).unwrap().flatten().filter(|e| e.path().extension().is_some_and(|x| x == "step")).count();
    let first = files();
    assert_eq!((keys(&back().1), files()), (keys(&scene), first));
    call(&app, "undo", json!({}));
    assert_eq!(call(&app, "scene", json!({}))["leaves"].as_array().unwrap().len(), 0);
}

#[test]
fn a_missing_step_file_can_be_imported_again() {
    let dir = folder();
    let app = app_in(&dir.join("data"));
    call(&app, "template", chassis());
    let part = call(&app, "state", json!({}))["document"]["parts"][0]["id"].clone();
    let step = dir.join("bracket.step");
    call(&app, "export", json!({ "format": "step", "part": part, "path": step }));
    call(&app, "new", json!({}));
    call(&app, "import_step", json!({ "path": step }));
    call(&app, "save", json!({ "path": dir.join("A.frcdesign") }));
    // Another computer has the project without the file
    let app = app_in(&dir.join("other"));
    call(&app, "open", json!({ "path": dir.join("A.frcdesign") }));
    let key = call(&app, "scene", json!({}))["shapes"][0]["key"].clone();
    assert!(body(&app, &key).0["error"].as_str().unwrap().contains("import it again"));
    call(&app, "import_step", json!({ "path": step }));
    assert!(body(&app, &key).0["solid"].is_object());
}

/// Waits until the folder is read
fn read_folder(app: &Arc<App>, folder: &Path) -> Value {
    call(app, "connect_parts", json!({ "path": folder }));
    loop {
        let state = call(app, "parts_state", json!({}));
        if state["running"] == false {
            return state;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

#[test]
fn a_folder_of_makers_gives_the_real_shapes() {
    let dir = folder();
    let app = app_in(&dir.join("data"));
    // A stand-in for the file of a motor: a round body with a thin shaft that points along Y, far from the origin
    let cylinder = |name: &str, y: f64, d: f64, l: f64| json!({ "name": name, "type": "cylinder", "frame": { "origin": [30, y, 7], "z": [0, 1, 0], "x": [1, 0, 0] },
        "diameter": d, "length": l, "bore": { "shape": "none" }, "mode": "add" });
    let part = json!({ "name": "Motor", "material": "steel", "color": "#20c040", "features": [cylinder("Body", 0.0, 60.0, 80.0), cylinder("Shaft", 80.0, 8.0, 20.0)] });
    let id = call(&app, "run", json!({ "command": { "do": "put_part", "part": part } }))["touched"][0].clone();
    let files = dir.join("files");
    std::fs::create_dir_all(files.join("motors")).unwrap();
    call(&app, "export", json!({ "format": "step", "part": id, "path": files.join("motors/WCP-0940 Kraken X60.STEP") }));
    std::fs::copy(files.join("motors/WCP-0940 Kraken X60.STEP"), files.join("Our plate.stp")).unwrap();
    std::fs::write(files.join("damaged.step"), "ISO-10303-21; nothing").unwrap();
    let number = call(&app, "library", json!({ "text": "wcp-kraken-x60" }))[0]["partNumber"].as_str().unwrap().to_owned();
    std::fs::rename(files.join("motors/WCP-0940 Kraken X60.STEP"), files.join(format!("motors/{number} Kraken X60.STEP"))).unwrap();

    let state = read_folder(&app, &files);
    assert_eq!((state["done"].as_u64(), state["failed"].as_array().unwrap().len()), (Some(3), 1), "{state}");
    assert_eq!(state["failed"][0][0], "damaged");
    // The same folder again: the finished files are not translated again, so the time of their bodies stays
    let bodies = || {
        let all = std::fs::read_dir(dir.join("data/assets")).unwrap().flatten().filter(|e| e.path().extension().is_some_and(|x| x == "body"));
        all.map(|e| (e.path(), e.metadata().unwrap().modified().unwrap())).collect::<std::collections::BTreeMap<_, _>>()
    };
    let before = bodies();
    assert_eq!(read_folder(&app, &files)["done"], 3);
    assert_eq!((bodies(), before.len()), (before, 2), "one place for the motor and one for the plate");
    // The index is there after a new start
    drop(app);
    let app = app_in(&dir.join("data"));
    let of = |id: &str| call(&app, "library", json!({ "text": "" })).as_array().unwrap().iter().find(|c| c["id"] == id).cloned().unwrap();
    assert!(of("wcp-kraken-x60")["cad"]["fileName"].as_str().unwrap().contains("Kraken"));
    assert_eq!(of("team-ourplate")["status"], "local");

    // The motor stands on its seat with the shaft down, and it has the colour of the file
    call(&app, "new", json!({ "name": "R" }));
    let root = call(&app, "state", json!({}))["document"]["root"].clone();
    let put = |at: [f64; 3]| call(&app, "run", json!({ "command": { "do": "put_instance", "assembly": root,
        "instance": { "name": "M", "source": { "type": "component", "key": "wcp-kraken-x60" }, "transform": { "at": at, "rotation": [0, 0, 0, 1] } } } }));
    put([0.0; 3]);
    let motor = |scene: &Value| body(&app, &scene["shapes"][0]["key"]).0["solid"].clone();
    let solid = motor(&call(&app, "scene", json!({})));
    let near = |v: &Value, to: f64| assert!((v.as_f64().unwrap() - to).abs() < 0.01, "{v} is not {to}");
    for (i, (low, high)) in [(-30.0, 30.0), (-30.0, 30.0), (-20.0, 80.0)].into_iter().enumerate() {
        near(&solid["low"][i], low);
        near(&solid["high"][i], high);
    }
    assert_eq!(solid["faces"][0]["color"], 0x120c040, "{}", solid["faces"][0]);

    // Two of them share half of a body; the lines through the meshes find it
    put([0.0, 0.0, 40.0]);
    let pairs = call(&app, "overlaps", json!({}))["pairs"].clone();
    let ring = std::f64::consts::PI * 900.0 * 40.0;
    assert!((pairs[0]["volume_mm3"].as_f64().unwrap() / ring - 1.0).abs() < 0.02, "{pairs} is not {ring}");

    // The robot file has the file of the maker twice, at the correct places
    call(&app, "export", json!({ "format": "step", "path": dir.join("robot.step") }));
    let volume = solid["volume"].as_f64().unwrap();
    call(&app, "new", json!({ "name": "Back" }));
    call(&app, "import_step", json!({ "path": dir.join("robot.step") }));
    let scene = call(&app, "scene", json!({}));
    let back = motor(&scene);
    near(&json!(back["volume"].as_f64().unwrap() / volume), 1.0);
    assert_eq!((scene["shapes"].as_array().unwrap().len(), scene["leaves"].as_array().unwrap().len()), (1, 2), "one part that is used twice");
    near(&json!(scene["leaves"][1]["matrix"][14].as_f64().unwrap() - scene["leaves"][0]["matrix"][14].as_f64().unwrap()), 40.0);
    assert_eq!(back["faces"][0]["color"], 0x120c040);

    // Back to the simple shape
    call(&app, "component_file", json!({ "component": "wcp-kraken-x60" }));
    assert!(of("wcp-kraken-x60")["cad"].is_null());
    call(&app, "component_file", json!({ "component": "wcp-kraken-x60", "path": files.join("Our plate.stp") }));
    assert_eq!(of("wcp-kraken-x60")["cad"]["fileName"], "Our plate.stp");
}

#[test]
fn copied_items_come_back_after_a_new_start() {
    let dir = folder();
    let app = app_in(&dir);
    let part = json!({ "name": "Block", "material": "aluminium_6061", "features": [{ "name": "Body", "type": "cylinder", "frame": { "origin": [0, 0, 0], "z": [0, 0, 1], "x": [1, 0, 0] },
        "diameter": 20, "length": 10, "bore": { "shape": "none" }, "mode": "add" }] });
    let root = |app: &std::sync::Arc<App>| call(app, "state", json!({}))["document"]["root"].clone();
    let ids = call(&app, "run", json!({ "command": { "do": "put_part", "part": part, "place": { "assembly": root(&app) } } }))["touched"].clone();
    assert_eq!(call(&app, "copy", json!({ "assembly": root(&app), "ids": [ids[1]] })), 1);
    drop(app);
    let app = app_in(&dir);
    let done = call(&app, "paste", json!({ "assembly": root(&app) }));
    assert_eq!(done["state"]["document"]["parts"][0]["name"], "Block");
    assert!(call(&app, "storage", json!({}))["processes"].as_u64().unwrap() >= 2);
}

#[test]
fn a_team_adds_its_own_components() {
    let dir = folder();
    let app = app_in(&dir);
    let own = json!([{ "id": "our-bracket", "name": "Our bracket", "category": "structure", "status": "verified", "massKg": 0.05, "envelopeMm": [40, 40, 3] }]);
    std::fs::write(dir.join("own.json"), own.to_string()).unwrap();
    call(&app, "import_library", json!({ "path": dir.join("own.json") }));
    drop(app);
    let found = call(&app_in(&dir), "library", json!({ "text": "our bracket" }));
    // The application did not check these numbers
    assert_eq!((found.as_array().unwrap().len(), &found[0]["status"]), (1, &json!("local")));
}

#[test]
fn moves_and_mates_work_through_assemblies() {
    let app = app_in(&folder());
    call(&app, "template", chassis());
    let root = call(&app, "state", json!({}))["document"]["root"].clone();
    // The chassis stands turned and moved, so its coordinates are not the ones of the robot
    let half = std::f64::consts::FRAC_1_SQRT_2;
    let find = |name: &str| {
        let scene = call(&app, "scene", json!({}));
        scene["leaves"].as_array().unwrap().iter().find(|l| l["name"] == name).unwrap().clone()
    };
    let at = |name: &str| [12, 13, 14].map(|i| find(name)["matrix"][i].as_f64().unwrap());
    let chassis_path = json!([find("Left rail")["path"][0]]);
    call(&app, "move", json!({ "paths": [chassis_path], "by": { "at": [500, 0, 0], "rotation": [0, 0, half, half] } }));
    let before = at("Belly pan");
    call(&app, "move", json!({ "paths": [find("Belly pan")["path"]], "by": { "at": [10, 20, 30], "rotation": [0, 0, 0, 1] } }));
    let after = at("Belly pan");
    for (i, d) in [10.0, 20.0, 30.0].into_iter().enumerate() {
        assert!((after[i] - before[i] - d).abs() < 1e-9, "{before:?} {after:?}");
    }
    // A free plate goes onto the pan, which is inside the chassis
    let part = frc_model::Part::plate("Cover", 100.0, 60.0, 6.0);
    call(&app, "run", json!({ "command": { "do": "put_part", "part": part, "place": { "assembly": root } } }));
    let (bottom, top) = (json!({ "origin": [0, 0, 0], "z": [0, 0, -1], "x": [1, 0, 0] }), json!({ "origin": [50, 40, 2], "z": [0, 0, 1], "x": [1, 0, 0] }));
    call(&app, "mate", json!({ "path": find("Cover")["path"], "frame": bottom, "to_path": find("Belly pan")["path"], "to_frame": top }));
    let (cover, pan) = (at("Cover"), at("Belly pan"));
    assert!((cover[2] - pan[2] - 2.0).abs() < 1e-9, "{cover:?} {pan:?}");
    // Joined: the cover follows the chassis
    call(&app, "move", json!({ "paths": [chassis_path], "by": { "at": [0, 0, 7], "rotation": [0, 0, 0, 1] } }));
    assert!((at("Cover")[2] - cover[2] - 7.0).abs() < 1e-9);
    let same = find("Belly pan")["path"].clone();
    assert!(error(&app, "mate", json!({ "path": same, "frame": bottom, "to_path": same, "to_frame": top })).contains("two different parts"));
}

#[test]
fn items_in_the_same_place_are_found() {
    let app = app_in(&folder());
    let root = call(&app, "state", json!({}))["document"]["root"].clone();
    // Turned by 90 degrees about Z: the plate goes from x -50 to 0 and from y 0 to 100
    let half = std::f64::consts::FRAC_1_SQRT_2;
    let turned = json!([0, 0, half, half]);
    let straight = json!([0, 0, 0, 1]);
    for (name, at, rotation) in [("A", [0, 0, 0], &straight), ("B", [90, 0, 0], &straight), ("On top", [0, 0, 5], &straight), ("Turned", [-10, 0, 0], &turned), ("Turned in", [60, 40, 0], &turned)] {
        let part = frc_model::Part::plate(name, 100.0, 50.0, 5.0);
        call(&app, "run", json!({ "command": { "do": "put_part", "part": part, "place": { "assembly": root, "transform": { "at": at, "rotation": rotation } } } }));
    }
    let r = call(&app, "overlaps", json!({}));
    let found: Vec<(String, String, f64)> = r["pairs"].as_array().unwrap().iter()
        .map(|p| (p["names"][0].as_str().unwrap().into(), p["names"][1].as_str().unwrap().into(), p["volume_mm3"].as_f64().unwrap().round()))
        .collect();
    // A and B share 10 x 50 x 5; A and "Turned in" share 50 x 10 x 5
    let pair = |a: &str, b: &str| (a.to_owned(), b.to_owned(), 2500.0);
    assert_eq!((found.len(), found.contains(&pair("A", "B")), found.contains(&pair("A", "Turned in"))), (2, true, true), "{r}");
    assert_eq!((&r["undecided"], &r["pairs"][0]["envelope"]), (&json!(0), &json!(false)));
}

/// A plate with holes, turned about Z and placed
fn drilled(app: &Arc<App>, name: &str, size: [f64; 3], holes: Vec<[f64; 2]>, at: [f64; 3], degrees: f64) {
    use frc_model::*;
    let root = call(app, "state", json!({}))["document"]["root"].clone();
    let mut part = Part::plate(name, size[0], size[1], size[2]);
    let frame = math::Frame { origin: [0.0, 0.0, size[2]], ..Default::default() };
    part.features.push(Feature::new("Holes", FeatureKind::Hole { frame, points: holes, diameter: 5.1, depth: None, counterbore: None }));
    let turn = Transform { at, ..Transform::turn([0.0, 0.0, 1.0], degrees.to_radians()) };
    call(app, "run", json!({ "command": { "do": "put_part", "part": part, "place": { "assembly": root, "transform": turn } } }));
}

#[test]
fn a_long_elevator_has_two_stages_that_move_together() {
    let app = app_in(&folder());
    call(&app, "template", json!({ "template": { "template": "elevator", "height_mm": 700, "width_mm": 400, "travel_mm": 1200, "base_z_mm": 60, "x_mm": 0 } }));
    assert_eq!(call(&app, "overlaps", json!({}))["pairs"], json!([]));
    let state = call(&app, "state", json!({}));
    let joints = state["document"]["assemblies"].as_array().unwrap().iter().flat_map(|a| a["joints"].as_array().unwrap());
    let lift = joints.into_iter().find(|j| j["name"] == "Elevator").unwrap()["id"].as_str().unwrap().to_owned();
    let height = |name: &str, value: f64| {
        let scene = call(&app, "scene", json!({ "values": { &lift: value } }));
        scene["leaves"].as_array().unwrap().iter().find(|l| l["name"] == name).unwrap()["matrix"][14].as_f64().unwrap()
    };
    for (name, by) in [("Left rail", 0.0), ("Moving left rail", 600.0), ("Moving top bar", 600.0), ("Carriage", 1200.0)] {
        assert!((height(name, 1200.0) - height(name, 0.0) - by).abs() < 1e-9, "{name}");
    }
}

#[test]
fn the_reach_is_found_over_all_joint_positions() {
    let app = app_in(&folder());
    call(&app, "new", json!({ "name": "Reach", "season": 2026 }));
    call(&app, "template", chassis());
    // The axis is 500 mm up in the middle; the tube is 25.4 x 50.8 mm and starts 25.4 mm behind the axis
    call(&app, "template", json!({ "template": { "template": "arm", "length_mm": 900, "pivot_z_mm": 500, "x_mm": 0, "min_deg": -30, "max_deg": 120 } }));
    let found = |code: &str| {
        let a = call(&app, "analysis", json!({}));
        a["findings"].as_array().unwrap().iter().find(|f| f["code"] == code).cloned().unwrap_or(Value::Null)
    };
    let (up, out) = (found("reach_height"), found("reach_extension"));
    // The corner of the tube is highest when it stands over the axis; half of the tube is 25.4 mm
    let corner = (900.0f64 - 25.4).hypot(25.4);
    let floor = found("height")["value"].as_f64().unwrap();
    assert!((up["value"].as_f64().unwrap() - 500.0 - corner).abs() < 3.0 && floor < 600.0, "{up} {floor}");
    assert!((out["value"].as_f64().unwrap() - (corner - 350.0)).abs() < 3.0, "{out}");
    assert_eq!((&up["level"], &up["rule"]), (&json!("warning"), &json!("R107")));
    assert!(up["detail"].as_str().unwrap().starts_with("Shoulder 8") || up["detail"].as_str().unwrap().starts_with("Shoulder 9"), "{up}");
}

#[test]
fn the_reach_does_not_depend_on_other_joints() {
    let app = app_in(&folder());
    call(&app, "new", json!({ "name": "Reach", "season": 2026 }));
    call(&app, "template", chassis());
    let arm = |length: f64, z: f64, x: f64| json!({ "template": { "template": "arm", "length_mm": length, "pivot_z_mm": z, "x_mm": x, "min_deg": 0, "max_deg": 180 } });
    for (length, z, x) in [(200.0, 200.0, -200.0), (1000.0, 500.0, 0.0), (250.0, 200.0, 200.0), (150.0, 200.0, 300.0), (150.0, 200.0, -300.0)] {
        call(&app, "template", arm(length, z, x));
    }
    let a = call(&app, "analysis", json!({}));
    let up = a["findings"].as_array().unwrap().iter().find(|f| f["code"] == "reach_height").unwrap()["value"].as_f64().unwrap();
    let corner = (1000.0f64 - 25.4).hypot(25.4);
    assert!((up - 500.0 - corner).abs() < 3.0, "{up}");
}

#[test]
fn a_drill_sheet_has_every_hole() {
    let dir = folder();
    let app = app_in(&dir);
    // Low left corner at 0; the sizes are in the page as text
    drilled(&app, "Side <plate>", [300.0, 120.0, 6.0], vec![[10.0, 10.0], [290.0, 10.0], [150.0, 60.5]], [5.0, 6.0, 7.0], 30.0);
    let part = call(&app, "state", json!({}))["document"]["parts"][0]["id"].clone();
    let path = dir.join("sheet.html");
    for (turkish, texts) in [
        (false, vec!["<td>A1</td><td>10.00</td><td>10.00</td><td>5.10</td><td>through</td>", "<td>150.00</td><td>60.50</td>", "300.00 × 120.00 × 6.00 mm", "1:2", "Side &lt;plate&gt;", "Aluminium 6061"]),
        (true, vec!["<td>290,00</td><td>10,00</td><td>5,10</td><td>boydan boya</td>", "Adet"]),
    ] {
        call(&app, "export", json!({ "format": "html", "part": part, "path": path, "turkish": turkish }));
        let page = std::fs::read_to_string(&path).unwrap();
        for text in texts {
            assert!(page.contains(text), "{text} is not in {page}");
        }
        assert_eq!((page.matches("<tr><td>").count(), page.contains("Attention")), (3, false));
    }
    // A hole that is not through is on the side that is shown, or the page warns
    let step = json!({ "name": "Blind", "type": "hole", "frame": { "origin": [0, 0, 6], "z": [0, 0, 1], "x": [1, 0, 0] }, "points": [[100, 60]], "diameter": 12.0, "depth": 2.5 });
    call(&app, "run", json!({ "command": { "do": "put_feature", "part": part, "feature": step } }));
    let scene = call(&app, "scene", json!({}));
    let (head, _) = body(&app, &scene["shapes"][0]["key"]);
    let bottom = head["solid"]["faces"].as_array().unwrap().iter().position(|f| f["normal"][2].as_f64().is_some_and(|z| z < -0.9)).unwrap();
    for (face, row, warning) in [(Value::Null, true, false), (json!(bottom), false, true)] {
        call(&app, "export", json!({ "format": "html", "part": part, "path": path, "face": face }));
        let page = std::fs::read_to_string(&path).unwrap();
        assert_eq!((page.contains("<td>100.00</td><td>60.00</td><td>12.00</td><td>2.50</td>"), page.contains("Attention: 1 holes")), (row, warning), "{page}");
    }
}

#[test]
fn holes_snap_together_and_get_screws() {
    let app = app_in(&folder());
    // The same pattern of four holes; the second plate is turned by 100 degrees and far away
    let four = vec![[10.0, 10.0], [40.0, 10.0], [40.0, 30.0], [10.0, 30.0]];
    drilled(&app, "Base", [100.0, 50.0, 6.0], four.iter().map(|p| [p[0] + 30.0, p[1]]).collect(), [0.0; 3], 0.0);
    drilled(&app, "Cover", [50.0, 40.0, 3.0], four, [300.0, 200.0, 50.0], 100.0);
    let leaf = |name: &str| {
        let scene = call(&app, "scene", json!({}));
        scene["leaves"].as_array().unwrap().iter().find(|l| l["name"] == name).unwrap().clone()
    };
    let world = |name: &str, p: [f64; 3]| {
        let m: Vec<f64> = leaf(name)["matrix"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
        [0, 1, 2].map(|i| m[i] * p[0] + m[i + 4] * p[1] + m[i + 8] * p[2] + m[i + 12])
    };
    // On the walls of the holes; the camera is below the cover and above the base
    let args = json!({ "path": leaf("Cover")["path"], "point": world("Cover", [12.55, 10.0, 0.2]), "to_path": leaf("Base")["path"], "to_point": world("Base", [42.55, 10.0, 1.0]), "eye": world("Cover", [30.0, 0.0, -300.0]), "to_eye": [0, 0, 500] });
    assert_eq!(call(&app, "mate_holes", args)["holes"], json!(4));
    let p = world("Cover", [10.0, 10.0, 0.0]);
    assert!((p[0] - 40.0).abs() < 1e-6 && (p[1] - 10.0).abs() < 1e-6 && (p[2] - 6.0).abs() < 1e-6, "{p:?}");
    // A turn by 80 degrees more is smaller than one by -100
    let q = world("Cover", [40.0, 10.0, 0.0]);
    assert!([[70.0, 10.0], [10.0, 10.0]].iter().any(|e| (q[0] - e[0]).abs() < 1e-6 && (q[1] - e[1]).abs() < 1e-6), "{q:?}");
    let r = call(&app, "add_screws", json!({}));
    assert_eq!((&r["screws"]["added"], &r["screws"]["failed"]), (&json!(4), &json!({})), "{}", r["screws"]);
    // One step for undo, nothing is in the same place, and a second run adds nothing
    assert_eq!(call(&app, "scene", json!({}))["leaves"].as_array().unwrap().len(), 2 + 8);
    assert_eq!(call(&app, "overlaps", json!({}))["pairs"], json!([]));
    assert_eq!(call(&app, "add_screws", json!({}))["screws"], json!({ "added": 0, "already": 4, "failed": {} }));
    call(&app, "undo", json!({}));
    assert_eq!(call(&app, "scene", json!({}))["leaves"].as_array().unwrap().len(), 2);
    let off = leaf("Base")["path"].clone();
    assert!(error(&app, "mate_holes", json!({ "path": off, "point": [0, 0, 0], "to_path": off, "to_point": [0, 0, 0], "eye": [0, 0, 9], "to_eye": [0, 0, 9] })).contains("round hole"));
}

#[test]
fn a_blind_hole_gets_no_screw() {
    let app = app_in(&folder());
    drilled(&app, "Cover", [40.0, 40.0, 6.0], vec![[10.0, 10.0], [30.0, 10.0]], [0.0; 3], 0.0);
    let block = |depth: Value| {
        let up = json!({ "origin": [0, 0, 0], "z": [0, 0, 1], "x": [1, 0, 0] });
        json!({ "name": "Block", "material": "aluminium_6061", "features": [
            { "name": "Box", "type": "box", "frame": up, "size": [40, 40, 20] },
            { "name": "Blind", "type": "hole", "frame": { "origin": [0, 0, 20], "z": [0, 0, 1], "x": [1, 0, 0] }, "points": [[10, 10]], "diameter": 5.1, "depth": depth },
            { "name": "Through", "type": "hole", "frame": { "origin": [0, 0, 20], "z": [0, 0, 1], "x": [1, 0, 0] }, "points": [[30, 10]], "diameter": 5.1 }] })
    };
    let root = call(&app, "state", json!({}))["document"]["root"].clone();
    let put = json!({ "do": "put_part", "part": block(json!(10)), "place": { "assembly": root, "transform": { "at": [0, 0, -20], "rotation": [0, 0, 0, 1] } } });
    call(&app, "run", json!({ "command": put }));
    let r = call(&app, "add_screws", json!({}))["screws"].clone();
    assert_eq!((&r["added"], r["failed"].as_object().unwrap().keys().any(|k| k.contains("closed end"))), (&json!(1), true), "{r}");
}

#[test]
fn a_recovered_copy_is_offered_only_once() {
    let dir = folder();
    let app = app_in(&dir);
    for (name, times) in [("First", 1), ("Second", 1)] {
        // Two projects with the same number of changes are two states
        call(&app, "new", json!({ "name": name }));
        for _ in 0..times {
            call(&app, "template", chassis());
        }
        app.autosave();
    }
    let app = app_in(&dir);
    let list = call(&app, "recovery", json!({}));
    assert_eq!((list.as_array().unwrap().len(), &list[0]["name"]), (1, &json!("Second")));
    call(&app, "recover", json!({ "id": list[0]["id"] }));
    assert_eq!(call(&app, "recovery", json!({})), json!([]));
    // The work has a copy all the time: another crash before the save
    let app = app_in(&dir);
    let list = call(&app, "recovery", json!({}));
    assert_eq!(list[0]["name"], "Second");
    call(&app, "recover", json!({ "id": list[0]["id"] }));
    call(&app, "save", json!({ "path": dir.join("Second.frcdesign") }));
    assert_eq!(call(&app_in(&dir), "recovery", json!({})), json!([]));
}

#[test]
fn many_saves_at_the_same_time_leave_the_last_state() {
    let dir = folder();
    let app = app_in(&dir.join("data"));
    call(&app, "template", chassis());
    let path = dir.join("Robot.frcdesign");
    call(&app, "save", json!({ "path": path }));
    std::thread::scope(|s| {
        for n in 0..12 {
            let (app, path) = (&app, &path);
            s.spawn(move || {
                call(app, "run", json!({ "command": { "do": "set_project", "name": format!("Name {n}") } }));
                call(app, "save", json!({ "path": path }));
            });
        }
    });
    let state = call(&app, "state", json!({}));
    assert_eq!(state["dirty"], json!(false));
    let other = app_in(&dir.join("other"));
    assert_eq!(call(&other, "open", json!({ "path": path }))["state"]["document"], state["document"]);
}

#[test]
fn damaged_files_of_the_application_are_kept() {
    let dir = folder();
    for name in ["library.json", "settings.json"] {
        std::fs::write(dir.join(name), "[{ \"id\": \"cut").unwrap();
    }
    let app = app_in(&dir);
    let mut settings = call(&app, "settings", json!({}))["settings"].clone();
    // The window has an old list of projects
    let path = dir.join("A.frcdesign");
    call(&app, "save", json!({ "path": path }));
    settings["theme"] = json!("dark");
    call(&app, "set_settings", json!({ "settings": settings }));
    let now = call(&app, "settings", json!({}))["settings"].clone();
    assert_eq!((&now["recent"], &now["theme"]), (&json!([path]), &json!("dark")));
    let kept = std::fs::read_dir(&dir).unwrap().filter(|f| f.as_ref().unwrap().file_name().to_string_lossy().contains("damaged")).count();
    assert_eq!(kept, 2);
}

#[test]
fn wires_strength_and_the_guide() {
    let dir = folder();
    let app = app_in(&dir);
    call(&app, "template", json!({ "template": { "template": "elevator", "height_mm": 700, "width_mm": 400, "travel_mm": 500, "base_z_mm": 60, "x_mm": 0 } }));
    let document = call(&app, "state", json!({}))["document"].clone();
    let find = |name: &str| {
        let all = document["assemblies"].as_array().unwrap().iter().flat_map(|a| a["instances"].as_array().unwrap());
        all.into_iter().find(|i| i["name"] == name).unwrap()["id"].clone()
    };
    let wire = |name: &str, to: Value| json!({ "do": "put_wire", "wire": { "name": name, "from": { "instance": find("Left rail") }, "to": { "instance": to }, "awg": 12, "breaker_a": 40 } });
    call(&app, "run", json!({ "command": wire("Up", find("Carriage")) }));
    call(&app, "run", json!({ "command": wire("Across", find("Right rail")) }));
    let a = call(&app, "analysis", json!({}));
    let (up, across) = (&a["wires"][0], &a["wires"][1]);
    // From the middle of one rail along it to a bar, 374.6 mm across, and back: about 325 + 375 + 325 mm, 5 % and 100 mm more
    let length = across["length_mm"].as_f64().unwrap();
    assert!((length - 1176.0).abs() < 40.0 && across["routed"] == true, "{length}");
    let loss = 2.0 * length / 1000.0 * 5.21e-3 * 40.0;
    assert!((across["loss_v"].as_f64().unwrap() / loss - 1.0).abs() < 0.01);
    assert_eq!((&across["moves"], &up["moves"]), (&json!(false), &json!(true)));
    // The rail holds the wire half way up, so half of the travel of 500 mm hangs free
    assert!(up["length_mm"].as_f64().unwrap() > 250.0 * 1.05 + 100.0, "{up}");

    let rail = document["parts"].as_array().unwrap().iter().find(|p| p["name"] == "Elevator rail 2x1").unwrap()["id"].clone();
    let r = call(&app, "strength", json!({ "part": rail, "force_n": 100, "support": "one_end" }));
    assert!((r[0]["height_mm"].as_f64().unwrap() - 25.4).abs() < 1e-9 && (r[1]["height_mm"].as_f64().unwrap() - 50.8).abs() < 1e-9, "{r}");
    assert!(error(&app, "strength", json!({ "part": rail, "force_n": -1, "support": "one_end" })).contains("larger than zero"));

    let path = dir.join("guide.html");
    call(&app, "export", json!({ "format": "guide", "path": path, "turkish": false }));
    let html = std::fs::read_to_string(&path).unwrap();
    // Assemblies come before the robot, and every instance is in one line
    let robot = html.find(". Robot").unwrap();
    assert!(html.find(". Elevator").unwrap() < robot && html.find("slides").unwrap() < robot, "{html}");
    let counted: usize = html.split("<b>").skip(1).filter_map(|s| s.split('×').next()?.parse::<usize>().ok()).sum();
    let all: usize = document["assemblies"].as_array().unwrap().iter().map(|a| a["instances"].as_array().unwrap().len()).sum();
    assert_eq!(counted, all);
}

#[test]
fn a_plate_gets_pockets_that_keep_away_from_its_edges() {
    let dir = folder();
    let app = app_in(&dir);
    let part = json!({ "name": "Side", "material": "aluminium_6061", "features": [
        { "name": "Body", "type": "box", "size": [300, 200, 6] },
        { "name": "Holes", "type": "hole", "frame": { "origin": [0, 0, 6], "z": [0, 0, 1], "x": [1, 0, 0] }, "points": [[60, 100], [150, 100]], "diameter": 28.6 },
        { "name": "Blind", "type": "hole", "frame": { "origin": [0, 0, 0], "z": [0, 0, -1], "x": [1, 0, 0] }, "points": [[240, -100]], "diameter": 20, "depth": 3 }] });
    call(&app, "run", json!({ "command": { "do": "put_part", "part": part } }));
    let document = call(&app, "state", json!({}))["document"].clone();
    let id = document["parts"][0]["id"].clone();
    let pattern = |side: f64| json!({ "margin": 8, "rib": 5, "side": side, "radius": 3.2 });
    let r = call(&app, "lighten", json!({ "part": id, "pattern": pattern(50.0) }));
    let count = r["count"].as_u64().unwrap();
    assert!(count >= 15, "{r}");
    // One pocket: a triangle without its corners, which are arcs. Side of the inner triangle, then a border of the radius
    let inner = 50.0 - 2.0 * 3f64.sqrt() * (2.5 + 3.2);
    let area = 3f64.sqrt() / 4.0 * inner * inner + 3.0 * inner * 3.2 + std::f64::consts::PI * 3.2 * 3.2;
    let removed = r["volume"][0].as_f64().unwrap() - r["volume"][1].as_f64().unwrap();
    assert!((removed / (count as f64 * area * 6.0) - 1.0).abs() < 1e-6, "{r}");

    let after = call(&app, "state", json!({}))["document"].clone();
    let step = &after["parts"][0]["features"][3];
    let (frame, sketch) = (&step["frame"], &step["sketch"]);
    let v = |a: &Value| -> [f64; 3] { std::array::from_fn(|i| a[i].as_f64().unwrap()) };
    let (o, z, x) = (v(&frame["origin"]), v(&frame["z"]), v(&frame["x"]));
    let y = [z[1] * x[2] - z[2] * x[1], z[2] * x[0] - z[0] * x[2], z[0] * x[1] - z[1] * x[0]];
    let points: std::collections::HashMap<u64, [f64; 2]> = sketch["points"].as_array().unwrap().iter()
        .map(|p| (p["id"].as_u64().unwrap(), std::array::from_fn(|i| o[i] + x[i] * p["x"].as_f64().unwrap() + y[i] * p["y"].as_f64().unwrap()))).collect();
    let low = v(&json!([0, 0, 0]));
    for c in sketch["curves"].as_array().unwrap() {
        // Points along the lines; an arc is measured from its center
        let at = |k: &str| points[&c[k].as_u64().unwrap()];
        let samples: Vec<([f64; 2], f64)> = if c["type"] == "arc" { vec![(at("center"), 3.2)] } else {
            (0..=20).map(|i| (std::array::from_fn(|k| at("a")[k] + (at("b")[k] - at("a")[k]) * i as f64 / 20.0), 0.0)).collect()
        };
        for (p, r) in samples {
            let edge = (p[0] - low[0]).min(300.0 - p[0]).min(p[1] - low[1]).min(200.0 - p[1]) - r;
            let hole = [(60.0, 14.3), (150.0, 14.3), (240.0, 10.0)].map(|(hx, hr)| (p[0] - hx).hypot(p[1] - 100.0) - hr - r).into_iter().fold(f64::MAX, f64::min);
            assert!(edge > 8.0 - 1e-6 && hole > 8.0 - 1e-6, "{p:?}: {edge} {hole}");
        }
    }
    assert!(error(&app, "lighten", json!({ "part": id, "pattern": pattern(12.0) })).contains("too small"));
    assert!(error(&app, "lighten", json!({ "part": id, "pattern": pattern(400.0) })).contains("no pocket"));
    call(&app, "undo", json!({}));
    assert_eq!(call(&app, "state", json!({}))["document"]["parts"], document["parts"]);
}

#[test]
fn ribs_go_from_hole_to_hole_and_follow_the_part() {
    let app = app_in(&folder());
    let hole = |name: &str, x: f64, y: f64, d: f64| json!({ "name": name, "type": "hole", "frame": { "origin": [0, 0, 6], "z": [0, 0, 1], "x": [1, 0, 0] }, "points": [[x, y]], "diameter": d });
    let holes = [(40.0, 50.0, 28.58), (150.0, 60.0, 28.58), (150.0, 150.0, 5.1), (250.0, 40.0, 5.1), (30.0, 170.0, 5.1)];
    let mut features = vec![json!({ "name": "Plate", "type": "box", "size": [300, 200, 6] })];
    features.extend(holes.iter().map(|(x, y, d)| hole("Hole", *x, *y, *d)));
    call(&app, "run", json!({ "command": { "do": "put_part", "part": { "name": "Side plate", "material": "aluminium_6061", "features": features } } }));
    let part = || call(&app, "state", json!({}))["document"]["parts"][0].clone();
    let id = part()["id"].clone();
    let pattern = json!({ "ribs": "holes", "side": 60, "rib": 6, "margin": 8, "pad": 5, "radius": 3.2 });
    let r = call(&app, "lighten", json!({ "part": id, "pattern": pattern }));
    let saved = |r: &Value| 1.0 - r["volume"][1].as_f64().unwrap() / r["volume"][0].as_f64().unwrap();
    assert!((0.3..0.8).contains(&saved(&r)), "{r}");
    // Each corner has an arc; its middle is at least the wall and the radius away from holes and sides
    let clear = |holes: &[(f64, f64, f64)]| {
        let p = part();
        let step = p["features"].as_array().unwrap().iter().find(|f| f["type"] == "extrude").unwrap().clone();
        let v = |a: &Value| -> [f64; 3] { std::array::from_fn(|i| a[i].as_f64().unwrap()) };
        let (o, z, x) = (v(&step["frame"]["origin"]), v(&step["frame"]["z"]), v(&step["frame"]["x"]));
        let y = [z[1] * x[2] - z[2] * x[1], z[2] * x[0] - z[0] * x[2]];
        let points: std::collections::HashMap<u64, [f64; 2]> = step["sketch"]["points"].as_array().unwrap().iter()
            .map(|p| (p["id"].as_u64().unwrap(), std::array::from_fn(|i| o[i] + x[i] * p["x"].as_f64().unwrap() + y[i] * p["y"].as_f64().unwrap()))).collect();
        for c in step["sketch"]["curves"].as_array().unwrap().iter().filter(|c| c["type"] == "line") {
            let [a, b] = ["a", "b"].map(|k| points[&c[k].as_u64().unwrap()]);
            for i in 0..=20 {
                let p: [f64; 2] = std::array::from_fn(|k| a[k] + (b[k] - a[k]) * i as f64 / 20.0);
                assert!(p[0].min(300.0 - p[0]).min(p[1]).min(200.0 - p[1]) > 8.0 - 1e-6, "{p:?}");
                assert!(holes.iter().all(|(hx, hy, d)| (p[0] - hx).hypot(p[1] - hy) - d / 2.0 > 5.0 - 1e-6), "{p:?}");
            }
        }
    };
    clear(&holes);
    let list = || call(&app, "pockets", json!({ "part": id }));
    assert_eq!((list().as_array().unwrap().len(), &list()[0]["old"]), (1, &json!(false)));
    assert!((list()[0]["saved"].as_f64().unwrap() - saved(&r)).abs() < 1e-9);

    // A new hole in the middle of a pocket: the pockets are old, and then they go around it
    call(&app, "run", json!({ "command": { "do": "put_feature", "part": id, "feature": hole("New", 200.0, 100.0, 10.0) } }));
    assert_eq!(list()[0]["old"], true);
    let steps = part()["features"].as_array().unwrap().len();
    call(&app, "lighten", json!({ "part": id, "feature": r["feature"], "pattern": null }));
    clear(&[&holes[..], &[(200.0, 100.0, 10.0)]].concat());
    assert_eq!((part()["features"].as_array().unwrap().len(), &list()[0]["old"]), (steps, &json!(false)));
    let strong = json!({ "ribs": "holes", "side": 45, "rib": 9, "margin": 10, "radius": 3.2 });
    let r2 = call(&app, "lighten", json!({ "part": id, "feature": r["feature"], "pattern": strong }));
    assert!(saved(&r2) < saved(&r));
    // They stay in the file, and without the step nothing is left of them
    call(&app, "run", json!({ "command": { "do": "delete_feature", "part": id, "feature": r["feature"] } }));
    assert!(list().as_array().unwrap().is_empty());

    // Two sides of a tube
    let tube = json!({ "name": "Tube", "material": "aluminium_6061", "features": [{ "name": "Tube", "type": "tube", "width": 25.4, "height": 50.8, "wall": 3.175, "length": 500 }] });
    call(&app, "run", json!({ "command": { "do": "put_part", "part": tube } }));
    let id = call(&app, "state", json!({}))["document"]["parts"][1]["id"].clone();
    let r = call(&app, "lighten", json!({ "part": id, "pattern": { "ribs": "holes", "side": 45, "rib": 5, "margin": 6, "radius": 3.2 } }));
    assert!(r["count"].as_u64().unwrap() > 8 && saved(&r) > 0.1, "{r}");
}

#[test]
fn a_drawing_has_every_distance() {
    let dir = folder();
    let app = app_in(&dir);
    // An angle with a hole in each side
    let part = json!({ "name": "Angle", "material": "aluminium_6061", "features": [
        { "name": "Foot", "type": "box", "size": [80, 50, 6] },
        { "name": "Back", "type": "box", "frame": { "origin": [0, 44, 0], "z": [0, 0, 1], "x": [1, 0, 0] }, "size": [80, 6, 40] },
        { "name": "Foot holes", "type": "hole", "frame": { "origin": [0, 0, 6], "z": [0, 0, 1], "x": [1, 0, 0] }, "points": [[12.5, 20], [67.5, 20]], "diameter": 5.1 },
        { "name": "Back hole", "type": "hole", "frame": { "origin": [0, 44, 0], "z": [0, -1, 0], "x": [1, 0, 0] }, "points": [[40, 25]], "diameter": 28.58 }] });
    call(&app, "run", json!({ "command": { "do": "put_part", "part": part } }));
    let id = call(&app, "state", json!({}))["document"]["parts"][0]["id"].clone();
    let path = dir.join("drawing.html");
    call(&app, "export", json!({ "format": "drawing", "part": id, "path": path, "turkish": false }));
    let html = std::fs::read_to_string(&path).unwrap();
    let numbers: Vec<&str> = html.split("class=\"end\"").skip(1).filter_map(|s| s.split('>').nth(1)?.split('<').next()).collect();
    let expected = [
        // Front: across and up, with the hole of the back
        "0", "40", "80", "0", "6", "25", "40",
        // Top: the two holes of the foot, and the back
        "0", "12.5", "67.5", "80", "0", "20", "44", "50",
        // Right side
        "0", "44", "50", "0", "6", "40",
    ];
    assert_eq!(numbers, expected);
    assert!(html.contains(">2× Ø5.1<") && html.contains(">Ø28.58<") && html.contains("80.00 × 50.00 × 40.00 mm") && html.contains("class=\"hidden\""));
}

/// Every exercise starts with its fault, and the repair that the text describes ends it
#[test]
fn each_exercise_can_be_solved() {
    let app = app_in(&folder());
    let ids: Vec<String> = call(&app, "exercises", json!({})).as_array().unwrap().iter().map(|e| e["id"].as_str().unwrap().to_owned()).collect();
    assert_eq!(ids.len(), 8);
    assert!(call(&app, "exercise_state", json!({})).is_null());
    for id in &ids {
        call(&app, "exercise_start", json!({ "id": id }));
        let before = call(&app, "exercise_state", json!({}));
        assert_eq!((&before["id"], &before["done"]), (&json!(id), &json!(false)), "{before}");
        let state = call(&app, "state", json!({}));
        let doc = &state["document"];
        let run = |command: Value| call(&app, "run", json!({ "command": command }));
        let instance = |name: &str| {
            let all = doc["assemblies"].as_array().unwrap().iter().flat_map(|a| a["instances"].as_array().unwrap().iter().map(move |i| (a, i)));
            let (a, i) = all.into_iter().find(|(_, i)| i["name"].as_str().unwrap().contains(name)).unwrap();
            (a["id"].clone(), i.clone())
        };
        match &**id {
            "overlap" => {
                let (a, i) = instance("Side plate");
                run(json!({ "do": "move", "assembly": a, "instances": [i["id"]], "by": { "at": [0, 0, 6] } }));
            }
            "holes" => {
                let feature = json!({ "name": "Holes", "type": "hole", "frame": { "origin": [0, 0, 5], "z": [0, 0, 1], "x": [1, 0, 0] }, "points": [[10, 10], [110, 10], [110, 70], [10, 70]], "diameter": 5.1 });
                run(json!({ "do": "put_feature", "part": doc["parts"][0]["id"], "feature": feature }));
            }
            "perimeter" => {
                let (_, chassis) = instance("Chassis");
                run(json!({ "do": "delete", "ids": [chassis["id"]] }));
                call(&app, "template", json!({ "template": { "template": "swerve_chassis", "length_mm": 660, "width_mm": 660, "module": "sds-mk4i" } }));
            }
            "weight" => {
                let mut part = doc["parts"].as_array().unwrap().iter().find(|p| p["name"] == "Cover plate").unwrap().clone();
                part["material"] = json!("aluminium_6061");
                run(json!({ "do": "put_part", "part": part }));
            }
            "reach" => {
                let (a, mut j) = doc["assemblies"].as_array().unwrap().iter().flat_map(|a| a["joints"].as_array().unwrap().iter().map(move |j| (a["id"].clone(), j.clone()))).find(|(_, j)| j["kind"] == "revolute").unwrap();
                j["limits"] = json!([0, 25]);
                run(json!({ "do": "put_joint", "assembly": a, "joint": j }));
            }
            "ratio" => {
                let mut m = doc["mechanisms"][0].clone();
                m["ratio"] = json!(6.75);
                run(json!({ "do": "put_mechanism", "mechanism": m }));
            }
            "can" => {
                let (a, mut i) = instance("Motor controller 3");
                i["electrical"]["can_id"] = json!(3);
                run(json!({ "do": "put_instance", "assembly": a, "instance": i }));
            }
            _ => {
                let mut w = doc["wires"][0].clone();
                w["awg"] = json!(12);
                run(json!({ "do": "put_wire", "wire": w }));
            }
        }
        let after = call(&app, "exercise_state", json!({}));
        assert_eq!(after["done"], true, "{after}");
        // The program remembers it, also when the repair is taken back
        call(&app, "undo", json!({}));
        assert_eq!(call(&app, "exercise_state", json!({}))["done"], false, "{id}");
    }
    assert!(call(&app, "exercises", json!({})).as_array().unwrap().iter().all(|e| e["done"] == true));
}

#[test]
fn rules_of_the_team_are_checked_with_the_rules_of_the_season() {
    let app = app_in(&folder());
    let mut settings = call(&app, "settings", json!({}))["settings"].clone();
    settings["rules"] = json!([{ "name": "Weight reserve", "measure": "weight", "most": 5, "must": true }, { "name": "Low robot", "measure": "height", "most": 700 }]);
    call(&app, "set_settings", json!({ "settings": settings }));
    assert!(call(&app, "analysis", json!({}))["findings"].as_array().unwrap().iter().all(|f| f["code"] != "team_rule"), "an empty project has nothing to check");
    call(&app, "template", json!({ "template": { "template": "swerve_chassis", "length_mm": 660, "width_mm": 660, "module": "sds-mk4i" } }));
    let all = call(&app, "analysis", json!({}))["findings"].clone();
    let of = |name: &str| all.as_array().unwrap().iter().find(|f| f["detail"] == name).unwrap()["level"].clone();
    assert_eq!((of("Weight reserve"), of("Low robot")), (json!("error"), json!("pass")));
}

/// Head and places of the pieces
fn picture(app: &Arc<App>, name: &str, args: Value) -> (Value, usize) {
    let b = bytes(app, name, args);
    let n = u32::from_le_bytes(b[..4].try_into().unwrap()) as usize;
    (serde_json::from_slice(&b[4..4 + n]).unwrap(), (b.len() - 4 - n) / 12)
}

fn simulation(app: &Arc<App>) {
    let fields = call(app, "sim_fields", json!({}));
    assert_eq!(fields.as_array().unwrap().iter().map(|f| f["id"].as_str().unwrap()).collect::<Vec<_>>(), ["rebuilt-2026", "practice"]);
    let own = call(app, "sim_robot", json!({ "field": "rebuilt-2026" }));
    assert_eq!((&own["lent"], &own["robot"]["intake"]), (&json!([]), &Value::Null), "{own}");
    let robot = call(app, "sim_robot", json!({ "field": "rebuilt-2026", "borrow": true }));
    assert!((robot["robot"]["frame"][0].as_f64().unwrap() - 0.7).abs() < 0.001, "{robot}");
    assert!(robot["range"][1].as_f64().unwrap() > 3.0 && robot["lent"].as_array().unwrap().len() >= 4, "{robot}");
    assert!((3.0..6.0).contains(&robot["top_speed"].as_f64().unwrap()));

    let start = call(app, "sim_start", json!({ "field": "rebuilt-2026", "start": 1, "borrow": true }));
    assert_eq!((start["state"]["held"].as_u64(), start["field"]["tags"].as_array().unwrap().len()), (Some(8), 32));
    let from = start["state"]["robots"][0]["at"][0].as_f64().unwrap();
    let mut state = Value::Null;
    for _ in 0..60 {
        let (s, pieces) = picture(app, "sim_step", json!({ "input": { "forward": -0.5, "field_relative": true }, "seconds": 1.0 / 60.0 }));
        assert_eq!(pieces, 408 + 48 + 8);
        state = s;
    }
    assert!(state["robots"][0]["at"][0].as_f64().unwrap() < from - 0.8, "{state}");
    // The lent shooter hits the hub with everything that the robot holds
    for _ in 0..300 {
        state = picture(app, "sim_step", json!({ "input": { "aim": true, "shoot": true }, "seconds": 1.0 / 60.0 })).0;
    }
    assert!(state["counts"]["scored"].as_u64().unwrap() >= 7, "{state}");
    let (old, _) = picture(app, "sim_replay", json!({ "t": 0.1 }));
    assert!((old["t"].as_f64().unwrap() - 0.1).abs() < 0.03);
    let series = call(app, "sim_series", json!({ "points": 20 }));
    assert_eq!(series["series"]["lines"][0].as_array().unwrap().len(), series["series"]["lines"][3].as_array().unwrap().len());
    let dir = folder();
    for (format, start) in [("csv", &b"Time (s)"[..]), ("wpilog", b"WPILOG")] {
        let path = dir.join(format!("run.{format}"));
        call(app, "sim_export", json!({ "path": path, "format": format }));
        assert!(std::fs::read(&path).unwrap().starts_with(start));
    }
    assert!(error(app, "sim_export", json!({ "path": dir.join("a"), "format": "xls" })).contains("format"));
    call(app, "sim_start", json!({ "field": "practice" }));
    program(app);
    call(app, "sim_stop", json!({}));
    assert!(error(app, "sim_step", json!({ "input": {}, "seconds": 0.01 })).contains("not running"));
}

/// SolidWorks has Y up and gives numbers instead of names
#[test]
fn a_robot_from_solidworks_stands_on_its_wheels() {
    let dir = folder();
    let app = app_in(&dir.join("data"));
    call(&app, "template", chassis());
    let robot = dir.join("robot.step");
    call(&app, "export", json!({ "format": "step", "path": robot }));
    let name = std::fs::read_to_string(&robot).unwrap().replacen("DATA;", "/* SwSTEP 2.0 */\nDATA;", 1);
    std::fs::write(&robot, name).unwrap();
    call(&app, "new", json!({ "name": "Back" }));
    call(&app, "import_step", json!({ "path": robot }));
    let matrix = |at: usize| call(&app, "scene", json!({}))["leaves"][at]["matrix"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect::<Vec<_>>();
    let turned = matrix(0);
    // In a project with other items the file stays as it is
    call(&app, "undo", json!({}));
    call(&app, "template", chassis());
    let before = call(&app, "scene", json!({}))["leaves"].as_array().unwrap().len();
    call(&app, "import_step", json!({ "path": robot }));
    let plain = matrix(before);
    // X becomes Y, Y becomes Z and Z becomes X
    for c in 0..4 {
        for k in 0..3 {
            assert!((turned[c * 4 + (k + 1) % 3] - plain[c * 4 + k]).abs() < 1e-6, "{turned:?} {plain:?}");
        }
    }
}

/// The motors of the sample are read from its joints, and it hits without lent mechanisms
#[test]
fn the_sample_robot_drives_turns_and_shoots() {
    let app = app_in(&folder());
    let state = call(&app, "example", json!({}));
    let roles: Vec<&str> = state["document"]["mechanisms"].as_array().unwrap().iter().map(|m| m["type"].as_str().unwrap()).collect();
    assert_eq!(roles.iter().filter(|r| **r == "drivetrain").count(), 1, "{roles:?}");
    let start = call(&app, "sim_start", json!({}));
    assert_eq!((start["lent"].as_array().unwrap().len(), start["field"]["id"].as_str()), (0, Some("rebuilt-2026")));
    let groups = start["groups"].as_array().unwrap().iter().map(|g| g.as_i64().unwrap()).max().unwrap() + 1;
    assert!(groups >= roles.len() as i64 - 1, "each mechanism moves something: {groups}");
    let mut state = Value::Null;
    for i in 0..420 {
        // It drives sideways during the shots
        let left = 0.25 * (i as f64 / 40.0).sin();
        state = picture(&app, "sim_step", json!({ "input": { "aim": true, "shoot": true, "left": left, "field_relative": true }, "seconds": 1.0 / 60.0 })).0;
    }
    assert!(state["counts"]["scored"].as_u64().unwrap() >= 6, "{state}");
}

/// One motor turns the launcher and the intake of the KitBot, and the direction of the feeder decides
#[test]
fn the_kitbot_shoots_backwards_and_takes_pieces_at_the_front() {
    let app = app_in(&folder());
    let state = call(&app, "example", json!({ "which": "kitbot" }));
    assert_eq!((state["document"]["season"].as_u64(), state["document"]["mechanisms"].as_array().unwrap().len()), (Some(2026), 3));
    let start = call(&app, "sim_start", json!({ "borrow": true }));
    let robot = &start["robot"];
    assert_eq!((start["lent"].as_array().unwrap().len(), robot["capacity"].as_u64(), &robot["steer"]), (0, Some(15), &Value::Null));
    let bumper = robot["bumper"].as_f64().unwrap();
    assert!((0.08..0.09).contains(&bumper) && robot["height"].as_f64().unwrap() < 0.56, "{robot}");
    let mut state = Value::Null;
    for _ in 0..600 {
        state = picture(&app, "sim_step", json!({ "input": { "aim": true, "shoot": true }, "seconds": 1.0 / 60.0 })).0;
    }
    assert!(state["counts"]["scored"].as_u64().unwrap() >= 7, "{state}");
    // It drives with its front to the nearest piece on the floor
    let mut input = json!({ "intake": 1 });
    for _ in 0..900 {
        let b = bytes(&app, "sim_step", json!({ "input": input, "seconds": 1.0 / 60.0 }));
        let n = u32::from_le_bytes(b[..4].try_into().unwrap()) as usize;
        state = serde_json::from_slice(&b[4..4 + n]).unwrap();
        if state["counts"]["taken"].as_u64().unwrap() >= 3 {
            break;
        }
        let number = |v: &Value| v.as_f64().unwrap();
        let (at, q) = (&state["robots"][0]["at"], &state["robots"][0]["rotation"]);
        let heading = 2.0 * number(&q[2]).atan2(number(&q[3]));
        let pieces = b[4 + n..].chunks_exact(12).map(|p| [0, 4, 8].map(|i| f32::from_le_bytes(p[i..i + 4].try_into().unwrap()) as f64));
        let ways = pieces.filter(|p| p[2] < 0.12).map(|p| [p[0] - number(&at[0]), p[1] - number(&at[1])]);
        let to = ways.min_by(|a, b| a[0].hypot(a[1]).total_cmp(&b[0].hypot(b[1]))).unwrap();
        let error = (to[1].atan2(to[0]) - heading).sin().atan2((to[1].atan2(to[0]) - heading).cos());
        input = json!({ "intake": 1, "turn": (1.5 * error).clamp(-0.6, 0.6), "forward": if error.abs() < 0.3 { 0.4 } else { 0.0 } });
    }
    assert!(state["counts"]["taken"].as_u64().unwrap() >= 3 && state["held"].as_u64().unwrap() >= 3, "{state}");
    let speeds: Vec<f64> = state["mechanisms"].as_array().unwrap().iter().map(|m| m["speed"].as_f64().unwrap()).collect();
    assert!(speeds[0] > 100.0 && speeds[1] < -10.0, "{speeds:?}");
    // Backwards it gives them back
    for _ in 0..240 {
        state = picture(&app, "sim_step", json!({ "input": { "intake": -1 }, "seconds": 1.0 / 60.0 })).0;
    }
    assert_eq!(state["held"], 0, "{state}");
}

/// An empty field has no goal, so nothing could be aimed there
#[test]
fn a_project_without_a_season_has_a_goal_too() {
    let app = app_in(&folder());
    call(&app, "new", json!({ "name": "Own" }));
    let start = call(&app, "sim_start", json!({ "borrow": true }));
    assert_eq!(start["field"]["id"], "rebuilt-2026");
    let mut state = Value::Null;
    for _ in 0..600 {
        state = picture(&app, "sim_step", json!({ "input": { "aim": true, "shoot": true }, "seconds": 1.0 / 60.0 })).0;
    }
    assert!(state["counts"]["scored"].as_u64().unwrap() >= 7, "{state}");
}

/// A server that speaks the documented protocol like a robot program of 2026: it drives with half of the voltage and reads
/// its encoders. The test with a real WPILib program is `tests/wpilib`.
fn program(app: &Arc<App>) {
    use std::io::{Read, Write};
    let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = server.local_addr().unwrap().to_string();
    let robot = std::thread::spawn(move || {
        let (mut s, _) = server.accept().unwrap();
        let mut head = vec![0u8; 0];
        let mut one = [0u8; 1];
        while !head.ends_with(b"\r\n\r\n") {
            s.read_exact(&mut one).unwrap();
            head.push(one[0]);
        }
        assert!(head.starts_with(b"GET /wpilibws HTTP/1.1"));
        s.write_all(b"HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\r\n").unwrap();
        let mut send = |v: Value| {
            let t = v.to_string();
            assert!(t.len() < 126);
            let mut f = vec![0x81, t.len() as u8];
            f.extend(t.as_bytes());
            s.write_all(&f).unwrap();
        };
        for n in 1..=8 {
            send(json!({ "type": "PWM", "device": n.to_string(), "data": { "<init": true, "<speed": if n % 2 == 1 { 0.5 } else { 0.0 } } }));
        }
        for n in 0..8 {
            send(json!({ "type": "Encoder", "device": n.to_string(), "data": { "<init": true } }));
        }
        // Reads frames of the client, which are masked and short
        let (mut count, mut enabled, mut volts, mut axis) = (0, false, 0.0, 0.0);
        while count < 4096 {
            let mut h = [0u8; 2];
            s.read_exact(&mut h).unwrap();
            assert!(h[1] & 0x80 != 0, "a client masks its frames");
            let size = match h[1] & 0x7f {
                126 => {
                    let mut l = [0u8; 2];
                    s.read_exact(&mut l).unwrap();
                    u16::from_be_bytes(l) as usize
                }
                n => n as usize,
            };
            let mut mask = [0u8; 4];
            s.read_exact(&mut mask).unwrap();
            let mut data = vec![0u8; size];
            s.read_exact(&mut data).unwrap();
            data.iter_mut().enumerate().for_each(|(i, b)| *b ^= mask[i % 4]);
            let v: Value = serde_json::from_slice(&data).unwrap();
            match (v["type"].as_str().unwrap(), v["device"].as_str().unwrap()) {
                ("Encoder", "0") => count = v["data"][">count"].as_i64().unwrap(),
                ("DriverStation", _) => enabled = v["data"][">enabled"] == true,
                ("RoboRIO", _) => volts = v["data"][">vin_voltage"].as_f64().unwrap(),
                ("Joystick", "0") => axis = v["data"][">axes"][1].as_f64().unwrap_or(0.0),
                _ => {}
            }
        }
        (enabled, volts, axis)
    });
    call(app, "sim_connect", json!({ "address": address }));
    let mut state = Value::Null;
    let begin = std::time::Instant::now();
    while !robot.is_finished() && begin.elapsed().as_secs() < 20 {
        state = picture(app, "sim_step", json!({ "input": {}, "seconds": 0.02, "pad": { "axes": [0.0, -1.0], "buttons": [true], "pov": -1 } })).0;
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(state["speed"].as_f64().unwrap() > 0.5, "the program drives the robot: {state}");
    let (enabled, volts, axis) = robot.join().unwrap();
    assert!(enabled && (8.0..=12.0).contains(&volts) && axis == -1.0, "{enabled} {volts} {axis}");
    std::thread::sleep(std::time::Duration::from_millis(100));
    let link = call(app, "sim_link", json!({}));
    assert_eq!((&link["status"], link["devices"].as_object().unwrap().len()), (&json!("off"), 16), "the program ended: {link}");
    assert!(link["error"].as_str().unwrap().contains("ended"));
}
