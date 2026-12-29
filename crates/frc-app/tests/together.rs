//! Versions on this computer: keep, compare, restore, merge

use frc_app::{App, Places, Reply};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn folder() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("frc-together-{}", frc_model::Id::new()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// These tests need no shapes, so the geometry program does not start
fn app_in(data: &Path) -> Arc<App> {
    Arc::new(App::new(Places { geometry: "no-geometry".into(), data: data.into() }).unwrap())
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

fn root(app: &Arc<App>) -> Value {
    call(app, "state", json!({}))["document"]["root"].clone()
}

fn add(app: &Arc<App>, name: &str, x: f64) -> Value {
    let instance = json!({ "name": name, "source": { "type": "component", "key": "test-box" }, "transform": { "at": [x, 0, 0] } });
    call(app, "run", json!({ "command": { "do": "put_instance", "assembly": root(app), "instance": instance } }))["touched"][0].clone()
}

fn rename(app: &Arc<App>, id: &Value, name: &str) {
    call(app, "run", json!({ "command": { "do": "rename", "id": id, "name": name } }));
}

fn names(app: &Arc<App>) -> Vec<String> {
    let d = call(app, "state", json!({}))["document"].clone();
    let mut names: Vec<String> = d["assemblies"][0]["instances"].as_array().unwrap().iter().map(|i| i["name"].as_str().unwrap().into()).collect();
    names.sort();
    names
}

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for f in std::fs::read_dir(from).unwrap().flatten() {
        if f.path().is_dir() { copy(&f.path(), &to.join(f.file_name())) } else { std::fs::copy(f.path(), to.join(f.file_name())).unwrap(); }
    }
}

#[test]
fn versions_are_kept_compared_and_restored() {
    let dir = folder();
    let app = app_in(&dir.join("data"));
    assert_eq!(call(&app, "versions", json!({}))["saved"], false);
    assert!(error(&app, "version_keep", json!({ "note": "x" })).contains("save the project first"));
    let a = add(&app, "a", 0.0);
    let path = dir.join("Robot.frcdesign");
    call(&app, "save", json!({ "path": path }));
    call(&app, "save", json!({ "path": null }));
    let v = call(&app, "versions", json!({}));
    assert_eq!(v["list"].as_array().unwrap().len(), 1, "a save without a change gives no version: {v}");
    assert!(error(&app, "version_keep", json!({ "note": "  " })).contains("note"));
    let v = call(&app, "version_keep", json!({ "note": "Week 1" }));
    assert_eq!((v["list"].as_array().unwrap().len(), &v["list"][0]["note"], &v["list"][0]["auto"]), (1, &json!("Week 1"), &json!(false)));
    let first = v["list"][0]["id"].clone();

    rename(&app, &a, "arm");
    add(&app, "b", 10.0);
    let now = call(&app, "compare", json!({ "a": { "version": first }, "b": "now" }));
    let what: Vec<(&Value, &Value)> = now["changes"].as_array().unwrap().iter().map(|c| (&c["name"], &c["what"])).collect();
    assert_eq!(what, [(&json!("arm"), &json!("changed")), (&json!("b"), &json!("added"))]);
    assert_eq!(now["marks"], json!([null, "added"]), "a new name does not change the picture");
    let back = call(&app, "compare", json!({ "a": "now", "b": { "version": first } }));
    assert_eq!((&back["marks"], back["scene"]["leaves"].as_array().unwrap().len()), (&json!([null, "removed"]), 2));
    assert!(back["scene"]["leaves"][1]["shape"].as_u64().unwrap() < back["scene"]["shapes"].as_array().unwrap().len() as u64);

    call(&app, "save", json!({ "path": null }));
    let restored = call(&app, "version_restore", json!({ "id": first }));
    assert_eq!((names(&app), &restored["dirty"]), (vec!["a".to_owned()], &json!(true)));
    assert_eq!(call(&app, "versions", json!({}))["current"], first);
    call(&app, "undo", json!({}));
    assert_eq!(names(&app), ["arm", "b"]);
    assert!(error(&app, "version_restore", json!({ "id": frc_model::Id::new() })).contains("does not exist"));

    // The project in the folder is the same one, and old automatic versions go away
    for n in 0..60 {
        rename(&app, &a, &format!("arm {n}"));
        call(&app, "save", json!({ "path": null }));
    }
    let v = call(&app, "versions", json!({}));
    assert!((40..=42).contains(&v["list"].as_array().unwrap().len()), "{}", v["list"].as_array().unwrap().len());
    assert!(v["list"].as_array().unwrap().iter().any(|x| x["id"] == first), "a version by hand stays");
    let files = std::fs::read_dir(path.join(".local/versions")).unwrap().count();
    assert_eq!(files, 2 * v["list"].as_array().unwrap().len());
}

#[test]
fn an_older_project_gets_its_old_state_as_a_version() {
    let dir = folder();
    let app = app_in(&dir.join("data"));
    let a = add(&app, "a", 0.0);
    let path = dir.join("Robot.frcdesign");
    call(&app, "save", json!({ "path": path }));
    std::fs::remove_dir_all(path.join(".local/versions")).unwrap();
    rename(&app, &a, "b");
    call(&app, "save", json!({ "path": null }));
    let v = call(&app, "versions", json!({}));
    assert_eq!(v["list"].as_array().unwrap().len(), 2);
    call(&app, "version_restore", json!({ "id": v["list"][1]["id"] }));
    assert_eq!(names(&app), ["a"]);
}

#[test]
fn work_after_a_restored_version_can_be_merged() {
    let dir = folder();
    let app = app_in(&dir.join("data"));
    let a = add(&app, "a", 0.0);
    call(&app, "save", json!({ "path": dir.join("Robot.frcdesign") }));
    let first = call(&app, "versions", json!({}))["current"].clone();
    add(&app, "idea one", 1.0);
    rename(&app, &a, "one");
    call(&app, "save", json!({ "path": null }));
    let one = call(&app, "versions", json!({}))["current"].clone();
    call(&app, "version_restore", json!({ "id": first }));
    add(&app, "idea two", 2.0);
    call(&app, "save", json!({ "path": null }));

    assert!(error(&app, "merge_report", json!({ "choices": {} })).contains("nothing to merge"));
    let r = call(&app, "merge_start", json!({ "version": one }));
    assert_eq!((&r["conflicts"], r["theirs"].as_array().unwrap().len(), &r["common"]), (&json!([]), 2, &json!(true)));
    let picture = call(&app, "compare", json!({ "a": "now", "b": { "merge": {} } }));
    assert_eq!(picture["marks"].as_array().unwrap().iter().filter(|m| **m == "added").count(), 1);
    let state = call(&app, "merge_apply", json!({ "choices": {} }));
    assert_eq!((names(&app), &state["undo"][0]), (vec!["idea one".to_owned(), "idea two".into(), "one".into()], &json!("Merge")));
    assert!(error(&app, "merge_apply", json!({ "choices": {} })).contains("nothing to merge"));
}

#[test]
fn two_copies_of_a_folder_go_together() {
    let dir = folder();
    let (one, two) = (app_in(&dir.join("data1")), app_in(&dir.join("data2")));
    let a = add(&one, "a", 0.0);
    let (path, stick) = (dir.join("Robot.frcdesign"), dir.join("Stick.frcdesign"));
    call(&one, "save", json!({ "path": path }));
    copy(&path, &stick);
    call(&two, "open", json!({ "path": stick }));

    rename(&one, &a, "left");
    add(&one, "b", 1.0);
    rename(&two, &a, "right");
    add(&two, "c", 2.0);
    call(&two, "save", json!({ "path": null }));

    let r = call(&one, "merge_start", json!({ "path": stick }));
    assert_eq!((r["conflicts"].as_array().unwrap().len(), &r["conflicts"][0]["chosen"], &r["label"]), (1, &Value::Null, &json!("Stick.frcdesign")));
    assert!(error(&one, "merge_apply", json!({ "choices": {} })).contains("choose a side"));
    let key = r["conflicts"][0]["key"].as_str().unwrap();
    call(&one, "merge_apply", json!({ "choices": { key: "theirs" } }));
    assert_eq!(names(&one), ["b", "c", "right"]);
    call(&one, "save", json!({ "path": null }));

    // The second merge has no old question
    rename(&two, &a, "again");
    call(&two, "save", json!({ "path": null }));
    let r = call(&one, "merge_start", json!({ "path": stick }));
    assert_eq!((&r["conflicts"], r["theirs"].as_array().unwrap().len()), (&json!([]), 1));
    call(&one, "merge_cancel", json!({}));
    assert!(error(&one, "merge_report", json!({ "choices": {} })).contains("nothing to merge"));

    let other = app_in(&dir.join("data3"));
    call(&other, "save", json!({ "path": dir.join("Other.frcdesign") }));
    assert!(error(&one, "merge_start", json!({ "path": dir.join("Other.frcdesign") })).contains("two different projects"));
}
