//! Rules of a season as the window asks for them, with the real geometry process.

use frc_app::{App, Places, Reply};
use serde_json::{Value, json};
use std::sync::Arc;

fn app() -> Arc<App> {
    let data = std::env::temp_dir().join(format!("frc-rules-{}", frc_model::Id::new()));
    std::fs::create_dir_all(&data).unwrap();
    let geometry = std::env::var_os("FRC_GEOMETRY").expect("FRC_GEOMETRY must be the geometry program");
    Arc::new(App::new(Places { geometry: geometry.into(), data }).unwrap())
}

fn call(app: &Arc<App>, name: &str, args: Value) -> Value {
    match app.invoke(name, &args) {
        Ok(Reply::Json(v)) => v,
        Ok(Reply::Bytes(b)) => panic!("{name} gave {} bytes", b.len()),
        Err(e) => panic!("{name}: {e}"),
    }
}

fn found(app: &Arc<App>, code: &str) -> Value {
    let a = call(app, "analysis", json!({}));
    a["findings"].as_array().unwrap().iter().find(|f| f["code"] == code).cloned().unwrap_or(Value::Null)
}

fn data(app: &Arc<App>, key: &str, value: Value) {
    call(app, "run", json!({ "command": { "do": "set_data", "key": key, "value": value } }));
}

fn chassis(app: &Arc<App>) {
    call(app, "new", json!({ "name": "Rules", "season": 2026 }));
    call(app, "template", json!({ "template": { "template": "swerve_chassis", "length_mm": 700, "width_mm": 600, "module": "sds-mk4i", "motor": "wcp-kraken-x60" } }));
}

fn block(app: &Arc<App>, name: &str, size: [f64; 3], at: [f64; 3]) {
    let root = call(app, "state", json!({}))["document"]["root"].clone();
    call(app, "run", json!({ "command": { "do": "put_part", "part": { "name": name, "material": "aluminium_6061", "features": [{ "name": "Block", "type": "box", "size": size, "mode": "add" }] },
        "place": { "assembly": root, "transform": { "at": at, "rotation": [0, 0, 0, 1] } } } }));
}

#[test]
fn bumpers_are_drawn_around_the_frame_and_checked() {
    let app = app();
    chassis(&app);
    assert_eq!((&found(&app, "no_bumpers")["level"], &found(&app, "no_bumpers")["rule"]), (&json!("unknown"), &json!("R401")));
    let robot = found(&app, "weight")["value"].as_f64();
    call(&app, "fit_bumpers", json!({ "team": "9999" }));
    for (code, rule, value) in [
        ("bumper_out", "R403", 77.2), ("bumper_height", "R402", 114.3), ("bumper_depth", "R402", 57.2), ("bumper_low", "R405", 47.6), ("bumper_high", "R405", 161.9), ("bumper_number", "R412", 96.0),
    ] {
        let f = found(&app, code);
        assert_eq!((&f["level"], &f["rule"]), (&json!("pass"), &json!(rule)), "{code} {f}");
        assert!((f["value"].as_f64().unwrap() - value).abs() < 1.0, "{code} {f}");
    }
    assert!(found(&app, "bumper_side_missing").is_null() && found(&app, "no_bumpers").is_null());
    // Nobody knows the mass of the padding before the person types it
    let f = found(&app, "bumper_weight_unknown");
    assert_eq!((&f["level"], &f["rule"], f["limit"].as_f64().unwrap().round()), (&json!("unknown"), &json!("R408"), 61.0));
    data(&app, "facts", json!({ "bumper_kg": 6.5 }));
    if let Some(robot) = robot {
        let f = found(&app, "weight_bumpers");
        assert!((f["value"].as_f64().unwrap() - robot - 6.5).abs() < 1e-6, "{f}");
    }
    data(&app, "facts", json!({ "bumper_kg": 60 }));
    assert_eq!(found(&app, "weight_bumpers")["level"], "error");

    // A second time changes the same bumpers, also when they stand at a wrong height
    let count = |app: &Arc<App>| call(app, "scene", json!({}))["leaves"].as_array().unwrap().len();
    let (leaves, state) = (count(&app), call(&app, "state", json!({})));
    let d = &state["document"];
    let id = d["assemblies"].as_array().unwrap().iter().find(|a| a["make"]["id"] == "bumper").unwrap()["id"].clone();
    call(&app, "make", json!({ "id": "bumper", "fields": { "l": 700, "w": 600, "low": 100, "h": 90, "pad": 30, "digit": 60, "team": "9999" }, "old": id }));
    for code in ["bumper_height", "bumper_depth", "bumper_low", "bumper_number"] {
        assert_eq!(found(&app, code)["level"], "error", "{code}");
    }
    call(&app, "fit_bumpers", json!({}));
    assert_eq!((found(&app, "bumper_low")["level"].clone(), count(&app)), (json!("pass"), leaves));
}

#[test]
fn every_saved_pose_and_the_start_pose_are_checked() {
    let app = app();
    chassis(&app);
    for (x, name) in [(100.0, "Front"), (-100.0, "Back")] {
        call(&app, "template", json!({ "template": { "template": "arm", "length_mm": 420, "pivot_z_mm": 300, "x_mm": x, "min_deg": 0, "max_deg": 180 } }));
        let state = call(&app, "state", json!({}));
        let root = &state["document"]["assemblies"][0];
        assert!(root["instances"].as_array().is_some(), "{name}");
    }
    let state = call(&app, "state", json!({}));
    let joints: Vec<Value> = state["document"]["assemblies"].as_array().unwrap().iter().flat_map(|a| a["joints"].as_array().unwrap()).filter(|j| j["kind"] == "revolute").map(|j| j["id"].clone()).collect();
    assert_eq!(joints.len(), 2);
    let pose = |name: &str, a: f64, b: f64, start: bool| json!({ "id": name, "name": name, "values": { joints[0].as_str().unwrap(): a, joints[1].as_str().unwrap(): b }, "start": start });
    let poses = |list: Value| {
        // The command for poses belongs to another part of the program, so the test uses a file
        let dir = std::env::temp_dir().join(format!("frc-poses-{}.frcdesign", frc_model::Id::new()));
        call(&app, "save", json!({ "path": dir }));
        let file = dir.join("project.json");
        let mut p: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        p["poses"] = list;
        std::fs::write(&file, serde_json::to_string_pretty(&p).unwrap()).unwrap();
        call(&app, "open", json!({ "path": dir }));
    };
    // One arm to the front and one to the back at the same time
    poses(json!([pose("Closed", 90.0, 90.0, true), pose("Both", 0.0, 180.0, false), pose("Front", 0.0, 90.0, false)]));
    let f = found(&app, "directions");
    assert_eq!((&f["level"], &f["rule"], &f["detail"], &f["value"]), (&json!("error"), &json!("R106"), &json!("Both"), &json!(2.0)), "{f}");
    let f = found(&app, "start_height_pose");
    assert!((f["value"].as_f64().unwrap() - 700.0).abs() < 30.0 && f["detail"] == "Closed", "{f}");
    assert_eq!(found(&app, "start_overhang_pose")["level"], "pass");
    let f = found(&app, "extension");
    assert!(f["detail"].as_str().unwrap().contains("Both") || f["detail"].as_str().unwrap().contains("Front"), "{f}");
    // Alone it is legal, but the joints allow both
    poses(json!([pose("Front", 0.0, 90.0, true)]));
    assert_eq!((found(&app, "directions_possible")["level"].clone(), found(&app, "start_overhang_pose")["level"].clone()), (json!("warning"), json!("error")));
}

#[test]
fn ftc_has_its_own_boxes_motors_and_numbers() {
    let app = app();
    call(&app, "new", json!({ "name": "Small", "season": 2026, "program": "ftc" }));
    block(&app, "Base", [446.0, 430.0, 60.0], [0.0, 0.0, 0.0]);
    let level = |code: &str| found(&app, code)["level"].clone();
    assert_eq!((level("start_box"), level("match_box"), level("no_weight_limit")), (json!("warning"), json!("pass"), json!("pass")));
    assert!(found(&app, "no_frame").is_null() && found(&app, "no_bumpers").is_null() && found(&app, "weight_not_published").is_null());
    block(&app, "Mast", [20.0, 20.0, 800.0], [0.0, 0.0, 60.0]);
    let f = found(&app, "match_box");
    assert_eq!((&f["level"], &f["value"], &f["rule"]), (&json!("error"), &json!(860.0), &json!("R105")));
    let root = call(&app, "state", json!({}))["document"]["root"].clone();
    let motor = |key: &str| {
        call(&app, "run", json!({ "command": { "do": "put_instance", "assembly": root, "instance": { "name": key, "source": { "type": "component", "key": key }, "transform": { "at": [100, 100, 60], "rotation": [0, 0, 0, 1] } } } }));
    };
    motor("gobilda-5203-312");
    assert_eq!((level("motors_listed"), found(&app, "motors_most")["value"].clone()), (json!("pass"), json!(1.0)));
    motor("wcp-kraken-x60");
    motor("gobilda-servo-2000-torque");
    let f = found(&app, "motor_illegal");
    assert!(f["level"] == "error" && f["detail"].as_str().unwrap().contains("Kraken X60"), "{f}");
    assert_eq!(found(&app, "servos_most")["value"], 1.0);
    data(&app, "facts", json!({ "motors": 9 }));
    assert_eq!(level("motors_most"), "error");
    // The same robot in FRC
    call(&app, "run", json!({ "command": { "do": "set_data", "key": "program", "value": null } }));
    assert_eq!((level("motor_not_listed"), level("motor_illegal")), (json!("warning"), Value::Null));
}

#[test]
fn limits_can_be_typed_before_the_manual() {
    let app = app();
    chassis(&app);
    call(&app, "run", json!({ "command": { "do": "set_project", "season": 2027 } }));
    assert_eq!(found(&app, "weight_not_published")["level"], "unknown");
    data(&app, "season_limits", json!({ "perimeter": 2500, "zone_low": 63.5, "zone_high": 146, "start_height": 700, "weight": 5 }));
    let f = found(&app, "perimeter");
    assert_eq!((&f["level"], &f["limit"], &f["rule"]), (&json!("error"), &json!(2500.0), &json!("typed")), "{f}");
    assert_eq!((found(&app, "start_height")["level"].clone(), found(&app, "weight")["level"].clone()), (json!("pass"), json!("error")));
}
