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

#[test]
fn an_interrupted_save_is_recovered() {
    let dir = temp_dir();
    let mut doc = Document::new();
    let mut hist = History::new();
    hist.apply(&mut doc, Command::CreatePlate { name: "Base".into(), plate: plate(10.0, 10.0, 1.0) }).unwrap();
    save(&doc, &dir).unwrap();

    // Simulate a crash during the next save: the journal marker is present, but the atomic renames left consistent files.
    fs::write(dir.join(".local").join("journal"), b"saving").unwrap();

    let loaded = load(&dir).unwrap();
    assert!(loaded.recovered, "the journal marker must be reported as a recovery");
    assert_eq!(loaded.document, doc, "the document must still be consistent");
    assert!(!dir.join(".local").join("journal").exists(), "the journal is cleared after recovery");
}
