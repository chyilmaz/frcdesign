//! Milestone 2.1 document, command, undo and store tests. Everything uses generated data; nothing needs vendor files,
//! a network or an account.

use frc_model::{Command, Document, History, Id, Plate, load, save};
use std::fs;
use std::path::PathBuf;

/// A fresh, empty temporary directory for one test.
fn temp_dir() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("frc-model-{}", Id::new()));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn plate(w: f64, h: f64, t: f64) -> Plate {
    Plate::new(w, h, t)
}

#[test]
fn create_update_rename_delete() {
    let mut doc = Document::new();
    let mut hist = History::new();

    hist.apply(&mut doc, Command::CreatePlate { name: "Gusset".into(), plate: plate(100.0, 50.0, 3.0) }).unwrap();
    assert_eq!(doc.parts.len(), 1);
    let id = doc.parts[0].id;
    assert_eq!(doc.parts[0].name, "Gusset");

    hist.apply(&mut doc, Command::UpdatePlate { id, plate: plate(120.0, 50.0, 3.0) }).unwrap();
    assert_eq!(doc.part(id).unwrap().plate.width_mm, 120.0);

    hist.apply(&mut doc, Command::Rename { id, name: "Side plate".into() }).unwrap();
    assert_eq!(doc.part(id).unwrap().name, "Side plate");

    hist.apply(&mut doc, Command::DeletePart { id }).unwrap();
    assert!(doc.parts.is_empty());
}

#[test]
fn invalid_command_leaves_document_unchanged() {
    let mut doc = Document::new();
    let mut hist = History::new();
    hist.apply(&mut doc, Command::CreatePlate { name: "P".into(), plate: plate(10.0, 10.0, 1.0) }).unwrap();
    let before = doc.clone();

    // Bad dimension.
    assert!(hist.apply(&mut doc, Command::CreatePlate { name: "Bad".into(), plate: plate(0.0, 10.0, 1.0) }).is_err());
    // Empty name.
    assert!(hist.apply(&mut doc, Command::CreatePlate { name: "  ".into(), plate: plate(10.0, 10.0, 1.0) }).is_err());
    // Unknown id.
    assert!(hist.apply(&mut doc, Command::UpdatePlate { id: Id::new(), plate: plate(5.0, 5.0, 1.0) }).is_err());

    assert_eq!(doc, before, "a failed command must not change the document");
    assert!(hist.can_undo());
    hist.undo(&mut doc);
    assert!(!hist.can_undo(), "only the one valid command was recorded");
}

#[test]
fn undo_redo_restores_exact_state_and_keeps_ids() {
    let mut doc = Document::new();
    let mut hist = History::new();

    let s0 = doc.clone();
    hist.apply(&mut doc, Command::CreatePlate { name: "A".into(), plate: plate(10.0, 10.0, 1.0) }).unwrap();
    let id = doc.parts[0].id;
    let s1 = doc.clone();
    hist.apply(&mut doc, Command::UpdatePlate { id, plate: plate(20.0, 10.0, 1.0) }).unwrap();
    let s2 = doc.clone();

    assert!(hist.undo(&mut doc));
    assert_eq!(doc, s1);
    assert!(hist.undo(&mut doc));
    assert_eq!(doc, s0);
    assert!(!hist.undo(&mut doc));

    assert!(hist.redo(&mut doc));
    assert_eq!(doc, s1);
    assert_eq!(doc.parts[0].id, id, "redo keeps the same id");
    assert!(hist.redo(&mut doc));
    assert_eq!(doc, s2);
    assert!(!hist.redo(&mut doc));
}

#[test]
fn repeated_undo_redo_is_stable() {
    let mut doc = Document::new();
    let mut hist = History::new();
    hist.apply(&mut doc, Command::CreatePlate { name: "A".into(), plate: plate(10.0, 10.0, 1.0) }).unwrap();
    let id = doc.parts[0].id;
    hist.apply(&mut doc, Command::UpdatePlate { id, plate: plate(30.0, 10.0, 1.0) }).unwrap();
    let full = doc.clone();

    for _ in 0..20 {
        hist.undo(&mut doc);
        hist.undo(&mut doc);
        hist.redo(&mut doc);
        hist.redo(&mut doc);
    }
    assert_eq!(doc, full);
    assert_eq!(doc.parts[0].id, id);
}

#[test]
fn save_and_reopen_preserve_the_document() {
    let dir = temp_dir();
    let mut doc = Document::new();
    let mut hist = History::new();
    hist.apply(&mut doc, Command::CreatePlate { name: "Base".into(), plate: plate(100.0, 80.0, 6.0) }).unwrap();
    hist.apply(&mut doc, Command::CreatePlate { name: "Rail".into(), plate: plate(300.0, 20.0, 3.0) }).unwrap();

    save(&doc, &dir).unwrap();
    let loaded = load(&dir).unwrap();
    assert!(!loaded.recovered);
    assert_eq!(loaded.document, doc);
}

/// Dimensions keep every bit, also when they have no short decimal form
#[test]
fn a_file_keeps_exact_dimensions() {
    for i in 1..=5000 {
        let before = plate(100.0 + i as f64 * 0.01, 7.0 + i as f64 / 3.0, 0.5 + i as f64 * 0.0137);
        let after: Plate = serde_json::from_str(&serde_json::to_string(&before).unwrap()).unwrap();
        assert_eq!(after, before);
    }
}

#[test]
fn a_save_without_a_change_gives_the_same_bytes() {
    let dir = temp_dir();
    let mut doc = Document::new();
    let mut hist = History::new();
    hist.apply(&mut doc, Command::CreatePlate { name: "Base".into(), plate: plate(100.0, 80.0, 6.0) }).unwrap();

    save(&doc, &dir).unwrap();
    let project_a = fs::read(dir.join("project.json")).unwrap();
    let part_file = fs::read_dir(dir.join("parts")).unwrap().next().unwrap().unwrap().path();
    let part_a = fs::read(&part_file).unwrap();

    save(&doc, &dir).unwrap();
    assert_eq!(fs::read(dir.join("project.json")).unwrap(), project_a);
    assert_eq!(fs::read(&part_file).unwrap(), part_a);
}

#[test]
fn a_newer_format_is_refused() {
    let dir = temp_dir();
    fs::create_dir_all(dir.join("parts")).unwrap();
    let newer = serde_json::json!({ "format": frc_model::FORMAT + 1, "units": "millimetre", "parts": [] });
    fs::write(dir.join("project.json"), serde_json::to_vec(&newer).unwrap()).unwrap();

    match load(&dir) {
        Err(frc_model::Error::NewerFormat { found, supported }) => {
            assert_eq!(found, frc_model::FORMAT + 1);
            assert_eq!(supported, frc_model::FORMAT);
        }
        other => panic!("expected NewerFormat, got {other:?}"),
    }
}

/// `load` and `save` both refuse, so an older application cannot damage a newer project.
#[test]
fn a_newer_project_is_not_overwritten() {
    let dir = temp_dir();
    let newer = format!("{{ \"format\": {}, \"future\": true }}", frc_model::FORMAT + 1);
    fs::write(dir.join("project.json"), &newer).unwrap();

    assert!(matches!(save(&Document::new(), &dir), Err(frc_model::Error::NewerFormat { .. })));
    assert_eq!(fs::read_to_string(dir.join("project.json")).unwrap(), newer);
    assert!(!dir.join("parts").exists());
}

#[test]
fn unknown_fields_survive_an_edit_and_a_save() {
    let dir = temp_dir();
    let mut doc = Document::new();
    let mut hist = History::new();
    hist.apply(&mut doc, Command::CreatePlate { name: "Base".into(), plate: plate(10.0, 10.0, 1.0) }).unwrap();
    let id = doc.parts[0].id;
    save(&doc, &dir).unwrap();

    let add = |path: PathBuf, change: fn(&mut serde_json::Value)| {
        let mut value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        change(&mut value);
        fs::write(path, serde_json::to_vec(&value).unwrap()).unwrap();
    };
    add(dir.join("project.json"), |v| v["season"] = 2027.into());
    add(dir.join("parts").join(format!("{id}.json")), |v| {
        v["note"] = "hi".into();
        v["plate"]["finish"] = "anodised".into();
    });

    let mut doc = load(&dir).unwrap().document;
    hist.apply(&mut doc, Command::UpdatePlate { id, plate: plate(20.0, 10.0, 1.0) }).unwrap();
    save(&doc, &dir).unwrap();
    let doc = load(&dir).unwrap().document;
    assert_eq!(doc.extra["season"], 2027);
    assert_eq!(doc.parts[0].extra["note"], "hi");
    assert_eq!(doc.parts[0].plate.extra["finish"], "anodised");
    assert_eq!(doc.parts[0].plate.width_mm, 20.0);
}

#[test]
fn a_save_removes_deleted_parts_and_no_other_files() {
    let dir = temp_dir();
    let mut doc = Document::new();
    let mut hist = History::new();
    hist.apply(&mut doc, Command::CreatePlate { name: "Base".into(), plate: plate(10.0, 10.0, 1.0) }).unwrap();
    let id = doc.parts[0].id;
    save(&doc, &dir).unwrap();
    fs::write(dir.join("parts/notes.json"), "mine").unwrap();

    hist.apply(&mut doc, Command::DeletePart { id }).unwrap();
    save(&doc, &dir).unwrap();
    assert!(!dir.join("parts").join(format!("{id}.json")).exists());
    assert_eq!(fs::read_to_string(dir.join("parts/notes.json")).unwrap(), "mine");
}
