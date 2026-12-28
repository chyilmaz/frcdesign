//! Project format versions and the migration between them.
//!
//! | Format | Content |
//! |---|---|
//! | 2 | Plates only |
//! | 3 | Parts from features, assemblies, mechanisms, wires, notes |
//!
//! A project with a greater number is refused. An older one is migrated in memory; the first save keeps a copy of the old
//! files (see `store`).

use crate::{Error, Id, Part, Result};
use serde_json::{Value, json};

/// The format that this application writes
pub const FORMAT: u32 = 3;

/// Oldest format that can be opened
const OLDEST: u32 = 2;

fn check(found: u32) -> Result<()> {
    match found {
        FORMAT.. if found > FORMAT => Err(Error::NewerFormat { found, supported: FORMAT }),
        OLDEST.. => Ok(()),
        _ => Err(Error::Validation(format!("project format {found} is too old and cannot be opened"))),
    }
}

/// Upgrades the content of `project.json`
pub fn migrate_project(found: u32, mut project: Value) -> Result<Value> {
    check(found)?;
    if found == 2 {
        // Format 2 had no assembly. The robot assembly is a new file, which `store` makes for an empty list.
        project["format"] = json!(3);
        project["name"] = json!("Robot");
        project["root"] = json!(Id::new());
    }
    Ok(project)
}

/// Upgrades the content of a part file
pub fn migrate_part(found: u32, mut part: Value) -> Result<Value> {
    if found == 2 {
        let bad = || Error::Parse("a part of format 2 has no usable plate".into());
        let map = part.as_object_mut().ok_or_else(bad)?;
        if map.remove("kind").as_ref().and_then(Value::as_str) != Some("plate") {
            return Err(bad());
        }
        let plate = map.remove("plate").ok_or_else(bad)?;
        let mm = |key: &str| plate[key].as_f64().ok_or_else(bad);
        let new = Part::plate("", mm("width_mm")?, mm("height_mm")?, mm("thickness_mm")?);
        map.insert("features".into(), serde_json::to_value(new.features)?);
        map.insert("material".into(), json!(new.material));
    }
    Ok(part)
}
