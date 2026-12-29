//! Settings, the list of projects, and the information page.

use frc_app::{App, Places, Reply};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn folder() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("frc-settings-{}", frc_model::Id::new()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn app_in(data: &Path) -> Arc<App> {
    let geometry = std::env::var_os("FRC_GEOMETRY").expect("FRC_GEOMETRY must be the geometry program");
    std::fs::create_dir_all(data).unwrap();
    Arc::new(App::new(Places { geometry: geometry.into(), data: data.into() }).unwrap())
}

fn ask(app: &Arc<App>, name: &str, args: Value) -> Result<Value, String> {
    app.invoke(name, &args).map(|r| if let Reply::Json(v) = r { v } else { panic!("{name} gave bytes") })
}

fn call(app: &Arc<App>, name: &str, args: Value) -> Value {
    ask(app, name, args).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn put(app: &Arc<App>, change: Value) {
    let mut s = call(app, "settings", json!({}))["settings"].clone();
    for (k, v) in change.as_object().unwrap() {
        s[k] = v.clone();
    }
    call(app, "set_settings", json!({ "settings": s }));
}

fn project(app: &Arc<App>, dir: &Path, name: &str) -> PathBuf {
    call(app, "new", json!({ "name": name, "season": null }));
    call(app, "save", json!({ "path": dir.join(name) }))["path"].as_str().unwrap().into()
}

#[test]
fn settings_go_to_another_computer_without_private_data() {
    let dir = folder();
    let app = app_in(&dir.join("a"));
    project(&app, &dir, "Secret robot");
    put(&app, json!({ "memory": "private words", "turn_speed": 99, "decimals": 1, "theme": "dark", "mcp_ask": true, "keys": { "measure": "q" } }));
    let file = dir.join("mine.json");
    call(&app, "settings_export", json!({ "path": file }));
    let written = std::fs::read_to_string(&file).unwrap();
    for private in ["Secret", "private words", "providers", "mcp"] {
        assert!(!written.contains(private), "{private}");
    }
    let other = app_in(&dir.join("b"));
    put(&other, json!({ "memory": "own words", "welcomed": true }));
    let new = call(&other, "settings_import", json!({ "path": file }));
    // A number outside of its range came back into it
    assert_eq!((&new["turn_speed"], &new["decimals"], &new["theme"], &new["keys"]["measure"]), (&json!(2.0), &json!(1), &json!("dark"), &json!("q")));
    assert_eq!((&new["memory"], &new["welcomed"]), (&json!("own words"), &json!(true)));
    // A file of another kind, or one that tries to change a provider
    std::fs::write(&file, "{\"settings\":{}}").unwrap();
    assert_eq!(ask(&other, "settings_import", json!({ "path": file })).unwrap_err(), "this is not a file with settings");
    let evil = json!({ "kind": "settings of FRCDesign", "settings": { "providers": [], "mcp": true, "decimals": 2 } });
    std::fs::write(&file, evil.to_string()).unwrap();
    let new = call(&other, "settings_import", json!({ "path": file }));
    assert!(!new["providers"].as_array().unwrap().is_empty() && new["mcp"] == false && new["decimals"] == 2);
    // The next start has them too
    assert_eq!(call(&app_in(&dir.join("b")), "settings", json!({}))["settings"]["decimals"], 2);
}

#[test]
fn the_report_has_no_private_data() {
    let dir = folder();
    let app = app_in(&dir.join("data"));
    project(&app, &dir, "Secret robot");
    put(&app, json!({ "memory": "private words", "decimals": 1, "look": { "accent": "blue" }, "rules": [{ "name": "Secret rule", "measure": "weight", "most": 50, "must": false }] }));
    let _ = ask(&app, "open", json!({ "path": dir.join("Secret nothing") }));
    let r = call(&app, "computer", json!({}));
    let words = r.to_string();
    assert!(!words.contains("Secret") && !words.contains("private") && !words.contains(dir.to_str().unwrap()), "{words}");
    assert!(r["memory"].as_u64().unwrap() > 1 << 30 && r["cores"].as_u64().unwrap() > 0 && r["errors"] == 1, "{words}");
    let other: Vec<&str> = r["settings"].as_array().unwrap().iter().map(|v| v.as_str().unwrap()).collect();
    assert_eq!(other, ["decimals = 1", "look.accent", "rules"]);
}

#[test]
fn processes_and_memory_change_at_once() {
    let dir = folder();
    let app = app_in(&dir);
    put(&app, json!({ "processes": 3 }));
    let work = |n: usize| {
        std::thread::scope(|s| {
            for i in 0..4 {
                let app = &app;
                // Gears take some time, and each one is another shape
                s.spawn(move || call(app, "make_facts", json!({ "id": "gear", "fields": { "teeth": 100 + n * 10 + i } })));
            }
        });
        call(&app, "computer", json!({}))
    };
    let r = work(0);
    assert!((2..=3).contains(&r["processes"].as_u64().unwrap()), "{r}");
    assert!(r["shapes_bytes"].as_u64().unwrap() > 0);
    put(&app, json!({ "low_power": true }));
    let r = call(&app, "computer", json!({}));
    assert_eq!((&r["processes"], &r["most_processes"]), (&json!(1), &json!(1)));
    // It still works, with one process
    assert_eq!(work(1)["processes"], 1);
    put(&app, json!({ "low_power": false }));
    let r = work(2);
    assert!((2..=3).contains(&r["processes"].as_u64().unwrap()), "{r}");
}

#[test]
fn the_list_of_projects() {
    let dir = folder();
    let app = app_in(&dir.join("data"));
    let (a, b) = (project(&app, &dir, "Alpha"), project(&app, &dir, "Beta"));
    let png = "iVBORw0KGgo=";
    call(&app, "project_picture", json!({ "png": png }));
    let list = |v: &Value| v["projects"].as_array().unwrap().iter().map(|p| p["name"].as_str().unwrap().to_owned()).collect::<Vec<_>>();
    let all = call(&app, "projects", json!({}));
    assert_eq!(list(&all), ["Beta", "Alpha"]);
    assert_eq!((&all["projects"][0]["picture"], &all["projects"][0]["open"], &all["projects"][1]["open"]), (&json!(png), &json!(true), &json!(false)));

    // A new name is the name of the folder too, also for the open project, and its unsaved work stays unsaved
    call(&app, "run", json!({ "command": { "do": "set_project", "season": 2026 } }));
    let all = call(&app, "project_rename", json!({ "path": b, "name": "Gamma: 2" }));
    assert_eq!(list(&all), ["Gamma: 2", "Alpha"]);
    let state = call(&app, "state", json!({}));
    assert_eq!((&state["path"], &state["document"]["name"], &state["dirty"]), (&json!(dir.join("Gamma_ 2.frcdesign")), &json!("Gamma: 2"), &json!(true)));
    assert!(!b.exists());
    call(&app, "save_auto", json!({}));
    assert_eq!(call(&app, "state", json!({}))["dirty"], false);
    assert_eq!(ask(&app, "project_rename", json!({ "path": a, "name": " " })).unwrap_err(), "write a name first");

    // A copy, and the second one
    call(&app, "project_copy", json!({ "path": a, "word": "copy" }));
    let all = call(&app, "project_copy", json!({ "path": a, "word": "copy" }));
    assert_eq!(list(&all), ["Gamma: 2", "Alpha", "Alpha copy", "Alpha copy"]);
    assert!(dir.join("Alpha copy 2.frcdesign/project.json").exists());

    // To the trash and back; the open one stays
    assert!(ask(&app, "project_trash", json!({ "path": state["path"] })).unwrap_err().contains("is open"));
    let all = call(&app, "project_trash", json!({ "path": a }));
    assert_eq!((list(&all).len(), &all["trash"][0]["name"], a.exists()), (3, &json!("Alpha"), false));
    let id = all["trash"][0]["id"].clone();
    // Another project is at its old place now
    let again = project(&app, &dir, "Alpha");
    assert_eq!(again, a);
    let all = call(&app, "trash_restore", json!({ "id": id }));
    assert_eq!((&all["projects"][0]["path"], all["trash"].as_array().unwrap().len()), (&json!(dir.join("Alpha 2.frcdesign")), 0));
    call(&app, "open", json!({ "path": dir.join("Alpha 2.frcdesign") }));

    // For ever, only from the trash
    let all = call(&app, "project_trash", json!({ "path": again }));
    let all = call(&app, "trash_delete", json!({ "id": all["trash"][0]["id"] }));
    assert_eq!(all["trash"], json!([]));

    // A path outside of the list is refused, so the window cannot move any folder
    assert!(ask(&app, "project_trash", json!({ "path": dir })).is_err());
    assert!(ask(&app, "trash_delete", json!({ "id": "../../x" })).is_err());

    // Only out of the list
    let copy = dir.join("Alpha copy.frcdesign");
    call(&app, "project_forget", json!({ "path": copy }));
    assert!(copy.exists());
    let all = call(&app, "projects_forget", json!({}));
    assert_eq!(all["projects"], json!([]));
    assert_eq!(call(&app, "settings", json!({}))["settings"]["recent"], json!([]));
    put(&app, json!({ "remember": false }));
    project(&app, &dir, "Delta");
    assert_eq!(call(&app, "projects", json!({}))["projects"], json!([]));
}

#[test]
fn saves_by_themselves_make_few_versions() {
    let dir = folder();
    let app = app_in(&dir.join("data"));
    assert!(ask(&app, "save_auto", json!({})).is_err());
    let path = project(&app, &dir, "Robot");
    for i in 0..4 {
        call(&app, "run", json!({ "command": { "do": "set_project", "name": format!("Robot {i}") } }));
        assert_eq!(call(&app, "save_auto", json!({}))["dirty"], false);
    }
    assert_eq!(call(&app, "versions", json!({}))["list"].as_array().unwrap().len(), 1);
    assert_eq!(frc_model::load(&path).unwrap().document.name, "Robot 3");
    // The person decides how many versions stay
    put(&app, json!({ "versions": 5 }));
    for i in 0..9 {
        call(&app, "run", json!({ "command": { "do": "set_project", "name": format!("Again {i}") } }));
        call(&app, "save", json!({ "path": null }));
    }
    assert_eq!(call(&app, "versions", json!({}))["list"].as_array().unwrap().len(), 5);
}
