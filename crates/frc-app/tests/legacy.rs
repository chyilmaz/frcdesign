//! Projects of the older application "FRC Tasarım" with the real geometry process. The file is an own project with one part of each
//! kind, and `solids` has the volume and the box that the older application gives for them.

use frc_app::{App, Places, Reply};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::Arc;

const KINDS: &str = include_str!("legacy-kinds.json");

fn app() -> (Arc<App>, PathBuf) {
    let dir = std::env::temp_dir().join(format!("frc-legacy-{}", frc_model::Id::new()));
    std::fs::create_dir_all(dir.join("old")).unwrap();
    std::fs::write(dir.join("old/proje.json"), KINDS).unwrap();
    let geometry = std::env::var_os("FRC_GEOMETRY").expect("FRC_GEOMETRY must be the geometry program");
    (Arc::new(App::new(Places { geometry: geometry.into(), data: dir.join("data") }).unwrap()), dir)
}

fn call(app: &Arc<App>, name: &str, args: Value) -> Value {
    match app.invoke(name, &args) {
        Ok(Reply::Json(v)) => v,
        Ok(Reply::Bytes(b)) => serde_json::from_slice(&b[4..4 + u32::from_le_bytes(b[..4].try_into().unwrap()) as usize]).unwrap(),
        Err(e) => panic!("{name}: {e}"),
    }
}

/// Difference to the volume there, as a part of it, and why
fn allowed(part: &Value) -> f64 {
    match part["maker"].as_str() {
        // The root of a tooth has another curve: here it is the exact path of the cutter
        Some("disli") => 0.007,
        Some("silindir") => 0.002,
        // The teeth are not drawn, and the window says so
        Some("kasnak") => 0.14,
        // The older application leaves the inside of the lip of the lid solid
        Some("kutu") if part["values"]["parca"] == 1 => 0.4,
        _ => 0.0002,
    }
}

#[test]
fn every_kind_of_part_has_the_same_size_and_volume() {
    let (app, dir) = app();
    let old: Value = serde_json::from_str(KINDS).unwrap();
    // The folder is as good as the file
    let opened = call(&app, "open", json!({ "path": dir.join("old") }));
    let places = &opened["legacy"]["places"];
    let scene = call(&app, "scene", json!({}));
    let parts = old["project"]["parts"].as_array().unwrap();
    let kinds: std::collections::HashSet<&str> = parts.iter().map(|p| p["maker"].as_str().or(p["kind"].as_str()).unwrap()).collect();
    assert_eq!(kinds.len(), 23, "{kinds:?}");
    for (part, solid) in parts.iter().zip(old["solids"].as_array().unwrap()) {
        let path = &places[solid["id"].as_str().unwrap()];
        let leaf = scene["leaves"].as_array().unwrap().iter().find(|l| l["path"] == *path).unwrap();
        let body = call(&app, "body", json!({ "key": scene["shapes"][leaf["shape"].as_u64().unwrap() as usize]["key"] }));
        let name = &part["name"];
        assert!(body["error"].is_null(), "{name}: {}", body["error"]);
        let body = &body["solid"];
        let number = |v: &Value| v.as_f64().unwrap();
        let by = (number(&body["volume"]) / number(&solid["volume"]) - 1.0).abs();
        assert!(by <= allowed(part), "{name}: the volume differs by {:.3} %", by * 100.0);
        if part["orient"].is_array() {
            continue;
        }
        let m: Vec<f64> = leaf["matrix"].as_array().unwrap().iter().map(number).collect();
        // The front of the old robots is at -Y and here at +X
        let [min, max] = ["min", "max"].map(|e| [0, 1, 2].map(|k| number(&solid[e][k])));
        let (min, max) = ([-max[1], min[0], min[2]], [-min[1], max[0], max[2]]);
        for k in 0..3 {
            let ends = [0, 1, 2].map(|c| [number(&body["low"][c]) * m[4 * c + k], number(&body["high"][c]) * m[4 * c + k]]);
            let low: f64 = m[12 + k] + ends.iter().map(|e| e[0].min(e[1])).sum::<f64>();
            let high: f64 = m[12 + k] + ends.iter().map(|e| e[0].max(e[1])).sum::<f64>();
            assert!((low - min[k]).abs() < 0.02 && (high - max[k]).abs() < 0.02, "{name}: axis {k} is {low} to {high}, not {solid}");
        }
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn the_old_file_stays_and_the_project_has_no_place() {
    let (app, dir) = app();
    let file = dir.join("old/proje.json");
    let opened = call(&app, "open", json!({ "path": file }));
    let notes = opened["legacy"]["notes"].as_array().unwrap();
    assert!(notes.iter().any(|n| n["what"] == "pulley" && n["count"] == 3), "{notes:?}");
    // The window gets the notes once
    assert_eq!(call(&app, "import_notes", json!({})), json!(notes));
    assert_eq!(call(&app, "import_notes", json!({})), Value::Null);
    let state = &opened["state"];
    assert_eq!((&state["path"], &state["dirty"]), (&Value::Null, &json!(true)));

    let new = dir.join("New.frcdesign");
    let state = call(&app, "save", json!({ "path": new }));
    assert_eq!(state["dirty"], false);
    let again = call(&app, "open", json!({ "path": new }));
    assert!(again.get("legacy").is_none());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), KINDS);
    assert_eq!(std::fs::read_dir(dir.join("old")).unwrap().count(), 1);

    // A wrong file does not touch the open project
    std::fs::write(dir.join("other.json"), "{}").unwrap();
    let Err(e) = app.invoke("open", &json!({ "path": dir.join("other.json") })) else { panic!() };
    assert!(e.starts_with("this is not a project of FRC Tasarım"), "{e}");
    assert_eq!(call(&app, "state", json!({}))["path"], json!(new));
    std::fs::remove_dir_all(dir).unwrap();
}
