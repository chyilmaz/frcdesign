//! Backups in a folder

use frc_app::{App, Places, Reply};
use frc_model::Id;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

fn call(app: &Arc<App>, name: &str, args: Value) -> Value {
    match app.invoke(name, &args) {
        Ok(Reply::Json(v)) => v,
        Ok(Reply::Bytes(_)) => panic!("{name} gave bytes"),
        Err(e) => panic!("{name}: {e}"),
    }
}

fn error(app: &Arc<App>, name: &str, args: Value) -> String {
    match app.invoke(name, &args) {
        Err(e) => e,
        Ok(_) => panic!("{name} must fail"),
    }
}

fn add(app: &Arc<App>, name: &str) {
    let root = call(app, "state", json!({}))["document"]["root"].clone();
    let instance = json!({ "name": name, "source": { "type": "component", "key": "test-box" }, "transform": { "at": [0, 0, 0] } });
    call(app, "run", json!({ "command": { "do": "put_instance", "assembly": root, "instance": instance } }));
}

fn until(what: &str, test: impl Fn() -> bool) {
    let end = Instant::now() + Duration::from_secs(20);
    while !test() {
        assert!(Instant::now() < end, "not in time: {what}");
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn start() -> (Arc<App>, PathBuf) {
    frc_app::keep_secrets_in_memory();
    let dir = std::env::temp_dir().join(format!("frc-backups-{}", Id::new()));
    std::fs::create_dir_all(dir.join("cloud")).unwrap();
    let app = Arc::new(App::new(Places { geometry: "no-geometry".into(), data: dir.join("data") }).unwrap());
    (app, dir)
}

#[test]
fn a_save_makes_a_copy_and_a_copy_is_restored() {
    let (app, dir) = start();
    assert!(error(&app, "backup_now", json!({})).contains("choose a folder first"));
    let mut config = call(&app, "backup", json!({}))["config"].clone();
    config["folder"] = json!(dir.join("nothing"));
    assert!(error(&app, "backup_set", json!({ "config": config })).contains("not there"));
    config["folder"] = json!(dir.join("cloud"));
    call(&app, "backup_set", json!({ "config": config }));
    config["keep"] = json!(0);
    assert!(error(&app, "backup_set", json!({ "config": config })).contains("not possible"));

    app.start();
    add(&app, "arm");
    call(&app, "save", json!({ "path": dir.join("Robot.frcdesign") }));
    let list = || call(&app, "backup_list", json!({}))["folder"].clone();
    until("the copy after a save", || list()[0]["copies"].as_array().is_some_and(|c| !c.is_empty()));
    // The time of the copy is written after the copy
    until("the time of the copy", || call(&app, "backup", json!({}))["folder"]["last"].is_u64());
    assert_eq!(call(&app, "backup", json!({}))["warn"], Value::Null);
    let one = list()[0].clone();
    assert_eq!(one["name"], "Robot");

    // The same content is not copied again
    call(&app, "save", json!({ "path": null }));
    std::thread::sleep(Duration::from_secs(5));
    assert_eq!(list()[0]["copies"].as_array().unwrap().len(), 1);

    add(&app, "claw");
    let copy = json!({ "dir": one["dir"], "at": one["copies"][0]["at"] });
    let state = call(&app, "backup_restore", copy.clone());
    assert_eq!(state["document"]["assemblies"][0]["instances"].as_array().unwrap().len(), 1);
    assert_eq!((&state["path"], &state["dirty"]), (&Value::Null, &json!(true)), "the saved project is not replaced");
    for bad in [json!({ "dir": "../..", "at": copy["at"] }), json!({ "dir": copy["dir"], "at": 5 })] {
        assert!(error(&app, "backup_restore", bad).contains("does not exist"));
    }

    // A folder that disappears is a warning, and the save itself works
    std::fs::rename(dir.join("cloud"), dir.join("away")).unwrap();
    add(&app, "light");
    call(&app, "save", json!({ "path": dir.join("Second.frcdesign") }));
    until("the warning", || call(&app, "backup", json!({}))["warn"] == "failed");
    assert!(error(&app, "backup_now", json!({})).contains("not there"));
    std::fs::rename(dir.join("away"), dir.join("cloud")).unwrap();
    call(&app, "backup_now", json!({}));
    assert_eq!(call(&app, "backup", json!({}))["warn"], Value::Null);
}
