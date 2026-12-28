//! Project format version and the migration chain.
//!
//! `FORMAT` is the version this application writes and is the newest it can open for writing. A project with a greater
//! number is opened read-only (see `store`). `migrate` upgrades an older project one step at a time. Milestone 2.1 ships
//! `FORMAT = 2` and has no older format to migrate yet; the hook and its test exist so phase 3 can add a step safely.

use crate::{Error, Result};
use serde_json::Value;

/// The project format this application reads and writes.
pub const FORMAT: u32 = 2;

/// Upgrades a decoded `project.json` value from `found` to [`FORMAT`]. The caller has already refused a newer format, so
/// `found <= FORMAT` holds here. Milestone 2.1 has no older released format; phase 3 turns this into a one-step-per-version
/// chain (for example `2 => step_2_to_3(project)?`).
pub fn migrate(found: u32, project: Value) -> Result<Value> {
    if found == FORMAT {
        return Ok(project);
    }
    Err(Error::Validation(format!("no migration path from project format {found} to {FORMAT}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn current_format_needs_no_migration() {
        let value = serde_json::json!({ "format": FORMAT });
        assert_eq!(migrate(FORMAT, value.clone()).unwrap(), value);
    }
}
