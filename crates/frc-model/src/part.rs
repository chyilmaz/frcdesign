//! Part definitions.
//!
//! Milestone 2.1 has one kind of part: a parametric rectangular plate. The parametric definition is the authority; the
//! exact solid and the display mesh are derived elsewhere and are never stored here. Unknown fields read from a file are
//! kept and written back unchanged, so a newer file opened by this version loses no user data.
//!
//! Phase 3 turns the `kind` string and the `plate` field into a `PartKind` enum with one variant per part type.

use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// A parametric rectangular plate. All dimensions are millimetres; the core always works in millimetres.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Plate {
    pub width_mm: f64,
    pub height_mm: f64,
    pub thickness_mm: f64,
    /// Unknown fields from a file, kept and written back unchanged.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Plate {
    /// A plate with the given dimensions and no extra fields.
    pub fn new(width_mm: f64, height_mm: f64, thickness_mm: f64) -> Self {
        Plate { width_mm, height_mm, thickness_mm, extra: Map::new() }
    }

    /// The nominal volume in cubic millimetres. The exact solid from OCCT is the real authority; this is for a quick check.
    pub fn nominal_volume_mm3(&self) -> f64 {
        self.width_mm * self.height_mm * self.thickness_mm
    }

    /// Every dimension must be a positive, finite number.
    pub fn validate(&self) -> Result<()> {
        for (name, value) in [("width", self.width_mm), ("height", self.height_mm), ("thickness", self.thickness_mm)] {
            if !value.is_finite() {
                return Err(Error::Validation(format!("plate {name} must be a finite number")));
            }
            if value <= 0.0 {
                return Err(Error::Validation(format!("plate {name} must be greater than zero, got {value}")));
            }
        }
        Ok(())
    }
}

/// The kind of a part, as a self-describing string in the file. Milestone 2.1 accepts only `"plate"`.
pub const KIND_PLATE: &str = "plate";

/// A part in a document: an ID, a name and its parametric definition.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Part {
    pub id: super::Id,
    pub name: String,
    /// The part type, `"plate"` in milestone 2.1.
    pub kind: String,
    pub plate: Plate,
    /// Unknown fields from a file, kept and written back unchanged.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Part {
    /// A new plate part with a fresh ID.
    pub fn plate(name: impl Into<String>, plate: Plate) -> Self {
        Part { id: super::Id::new(), name: name.into(), kind: KIND_PLATE.to_string(), plate, extra: Map::new() }
    }

    /// The name must not be empty, the kind must be known, and the plate must be valid.
    pub fn validate(&self) -> Result<()> {
        if self.name.trim().is_empty() {
            return Err(Error::Validation("a part name must not be empty".into()));
        }
        if self.kind != KIND_PLATE {
            return Err(Error::Validation(format!("unknown part kind {:?}", self.kind)));
        }
        self.plate.validate()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_bad_dimensions() {
        assert!(Plate::new(0.0, 10.0, 2.0).validate().is_err());
        assert!(Plate::new(-1.0, 10.0, 2.0).validate().is_err());
        assert!(Plate::new(f64::NAN, 10.0, 2.0).validate().is_err());
        assert!(Plate::new(100.0, 50.0, 3.0).validate().is_ok());
    }

    #[test]
    fn keeps_unknown_fields() {
        let json = r#"{"id":"0000000000000000000000000A","name":"P","kind":"plate",
            "plate":{"width_mm":10.0,"height_mm":20.0,"thickness_mm":2.0,"future":"x"},"note":"hi"}"#;
        let part: Part = serde_json::from_str(json).unwrap();
        assert!(part.extra.contains_key("note"));
        assert!(part.plate.extra.contains_key("future"));
        let back = serde_json::to_value(&part).unwrap();
        assert_eq!(back["note"], "hi");
        assert_eq!(back["plate"]["future"], "x");
    }
}
