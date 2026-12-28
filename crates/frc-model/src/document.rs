//! The document: the authoritative project state.
//!
//! A `Document` holds the parametric parts in display order. It carries no derived geometry and does not depend on the
//! window or the geometry process. Only a [`Command`](crate::Command) changes it. On disk it is the folder format of
//! [D-05](../decisions/0005-project-format.md); `store` maps between the two.

use crate::{Error, Id, Part, Result};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::HashSet;

/// Display units. The core always stores millimetres; this only changes how numbers are shown and entered.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Units {
    #[default]
    Millimetre,
    Inch,
}

/// The authoritative project state.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Document {
    pub units: Units,
    /// Parts in display order. References elsewhere use [`Id`], never a position in this list.
    pub parts: Vec<Part>,
    /// Unknown fields of `project.json`, kept and written back unchanged.
    pub extra: Map<String, Value>,
}

impl Document {
    /// An empty project in millimetres.
    pub fn new() -> Self {
        Document::default()
    }

    /// The position of a part in the list, by ID.
    pub fn index_of(&self, id: Id) -> Option<usize> {
        self.parts.iter().position(|p| p.id == id)
    }

    /// A part by ID.
    pub fn part(&self, id: Id) -> Option<&Part> {
        self.parts.iter().find(|p| p.id == id)
    }

    /// Every part is valid and no two parts share an ID.
    pub fn validate(&self) -> Result<()> {
        let mut seen = HashSet::new();
        for part in &self.parts {
            part.validate()?;
            if !seen.insert(part.id) {
                return Err(Error::Validation(format!("two parts share the id {}", part.id)));
            }
        }
        Ok(())
    }
}
