//! Components that can be bought. Each one has the source of its numbers; an unknown number is missing, never guessed.
//!
//! The shapes are simple envelopes made from the documented dimensions. Files of manufacturers are not part of this
//! project; a team can connect the STEP files that it downloaded itself, and then a component shows the real part.

use frc_model::{Bore, Feature, FeatureKind, Frame, Mode, Transform};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Shape {
    Box { size: [f64; 3] },
    Cylinder { diameter: f64, length: f64 },
    Tube { width: f64, height: f64, wall: f64 },
    HexShaft {
        #[serde(rename = "acrossFlats")]
        across_flats: f64,
    },
    Wheel { diameter: f64, width: f64, #[serde(default)] bore: Option<f64> },
    /// The lower side of the head is at Z = 0
    #[serde(rename_all = "camelCase")]
    Screw { diameter: f64, length: f64, head_diameter: f64, head_height: f64 },
    #[serde(rename_all = "camelCase")]
    Nut { across_flats: f64, height: f64, diameter: f64 },
    Swerve {
        footprint: [f64; 2],
        height: f64,
        #[serde(rename = "wheelDiameter")]
        wheel_diameter: f64,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SourceLink {
    pub url: String,
    #[serde(default)]
    pub what: String,
    #[serde(default)]
    pub retrieved: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    /// Every number was read on a page of the manufacturer
    Verified,
    /// From another collection, for example ReCalc
    Reference,
    /// Some important numbers are missing
    Partial,
    /// Added by the team
    Local,
}

/// STEP file of the maker on this computer
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Cad {
    pub sha256: String,
    pub file_name: String,
    /// From the coordinates of the file to the ones of the component, see [`Component::features`]
    pub place: Transform,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Component {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub manufacturer: String,
    #[serde(default, rename = "partNumber")]
    pub part_number: Option<String>,
    pub category: String,
    #[serde(default, rename = "massKg")]
    pub mass_kg: Option<f64>,
    #[serde(default, rename = "envelopeMm")]
    pub envelope_mm: Option<[f64; 3]>,
    #[serde(default)]
    pub shape: Option<Shape>,
    #[serde(default)]
    pub specs: Map<String, Value>,
    #[serde(default)]
    pub ports: Vec<Value>,
    #[serde(default)]
    pub sources: Vec<SourceLink>,
    #[serde(default)]
    pub verified: Option<String>,
    pub status: Status,
    #[serde(default, rename = "dataLicence")]
    pub data_licence: String,
    #[serde(default, rename = "cadUrl")]
    pub cad_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cad: Option<Cad>,
    #[serde(default)]
    pub description_en: String,
    #[serde(default)]
    pub description_tr: String,
}

/// Length of stock when an instance has none
pub const STOCK_LENGTH: f64 = 300.0;

impl Component {
    pub fn number(&self, key: &str) -> Option<f64> {
        self.specs.get(key).and_then(Value::as_f64)
    }

    /// Stock that is cut to a length
    pub fn has_length(&self) -> bool {
        matches!(self.shape, Some(Shape::Tube { .. } | Shape::HexShaft { .. }))
    }

    pub fn is_can_device(&self) -> bool {
        self.specs.get("canDevice").and_then(Value::as_bool).unwrap_or(false)
    }

    /// The file of the maker if the team has it, else the envelope; `None` if no dimension is documented. The mounting side
    /// of a motor is at Z = 0 and its body above it. Wheels, gears and bearings turn about the Z axis and start at Z = 0. A
    /// swerve module stands with its wheel on the origin and is made for the front left corner. Other parts stand on Z = 0, centred on the Z axis.
    pub fn features(&self, length: Option<f64>) -> Option<Vec<Feature>> {
        if let Some(cad) = self.cad.as_ref().filter(|_| !self.has_length()) {
            let kind = FeatureKind::Step { sha256: cad.sha256.clone(), file_name: cad.file_name.clone(), place: Some(cad.place) };
            return Some(vec![Feature::new("Maker file", kind)]);
        }
        let at = |x: f64, y: f64, z: f64| Frame { origin: [x, y, z], ..Frame::default() };
        let block = |size: [f64; 3], z: f64| FeatureKind::Box { frame: at(-size[0] / 2.0, -size[1] / 2.0, z), size, mode: Mode::Add };
        let length = length.unwrap_or(STOCK_LENGTH);
        let cylinder = |frame, diameter, length, bore| FeatureKind::Cylinder { frame, diameter, length, bore, mode: Mode::Add };
        let kinds = match (&self.shape, self.envelope_mm) {
            (Some(Shape::Box { size }), _) => vec![block(*size, 0.0)],
            (None, Some(size)) => vec![block(size, 0.0)],
            (Some(Shape::Cylinder { diameter, length }), _) => vec![cylinder(at(0.0, 0.0, 0.0), *diameter, *length, Bore::None)],
            (Some(Shape::Tube { width, height, wall }), _) => {
                vec![FeatureKind::Tube { frame: Frame::default(), width: *width, height: *height, wall: *wall, length }]
            }
            (Some(Shape::HexShaft { across_flats }), _) => {
                vec![FeatureKind::HexShaft { frame: Frame::default(), across_flats: *across_flats, length, bore: Bore::None }]
            }
            (Some(Shape::Wheel { diameter, width, bore }), _) => {
                let bore = bore.filter(|b| *b > 0.0 && b < diameter).map_or(Bore::None, |diameter| Bore::Round { diameter });
                vec![cylinder(at(0.0, 0.0, 0.0), *diameter, *width, bore)]
            }
            (Some(Shape::Screw { diameter, length, head_diameter, head_height }), _) => {
                vec![cylinder(at(0.0, 0.0, 0.0), *head_diameter, *head_height, Bore::None), cylinder(at(0.0, 0.0, -length), *diameter, *length, Bore::None)]
            }
            (Some(Shape::Nut { across_flats, height, diameter }), _) => {
                vec![FeatureKind::HexShaft { frame: Frame::default(), across_flats: *across_flats, length: *height, bore: Bore::Round { diameter: *diameter } }]
            }
            (Some(Shape::Swerve { footprint: [x, y], height, wheel_diameter }), _) => {
                // The wheel stands on Z = 0. Its width is not documented for every module, so 38 mm is only for the picture.
                let axle = Frame { origin: [0.0, 19.0, wheel_diameter / 2.0], z: [0.0, -1.0, 0.0], x: [1.0, 0.0, 0.0] };
                let body = wheel_diameter * 0.6;
                vec![block([*x, *y, (height - body).max(20.0)], body), cylinder(axle, *wheel_diameter, 38.0, Bore::None)]
            }
            _ => return None,
        };
        Some(kinds.into_iter().map(|k| Feature::new("Envelope", k)).collect())
    }
}

#[derive(Clone)]
pub struct Library {
    components: BTreeMap<String, Component>,
}

impl Library {
    /// The components that come with the application
    pub fn builtin() -> Library {
        let list: Vec<Component> = serde_json::from_str(include_str!("../../../data/library/components.json")).expect("tested by `the_library_is_usable`");
        Library { components: list.into_iter().map(|c| (c.id.clone(), c)).collect() }
    }

    /// Adds components of the team; an equal ID replaces the older one
    pub fn add(&mut self, text: &str) -> Result<usize, String> {
        let list: Vec<Component> = serde_json::from_str(text).map_err(|e| format!("the library file cannot be read: {e}"))?;
        let count = list.len();
        self.components.extend(list.into_iter().map(|c| (c.id.clone(), Component { status: Status::Local, ..c })));
        Ok(count)
    }

    pub fn put(&mut self, c: Component) {
        self.components.insert(c.id.clone(), c);
    }

    pub fn get(&self, key: &str) -> Option<&Component> {
        self.components.get(key)
    }

    pub fn all(&self) -> impl Iterator<Item = &Component> {
        self.components.values()
    }

    /// Components that have every word in the name, the number, the maker or the category
    pub fn search<'a>(&'a self, text: &str, category: Option<&'a str>) -> impl Iterator<Item = &'a Component> {
        let words: Vec<String> = text.split_whitespace().map(str::to_lowercase).collect();
        self.all().filter(move |c| {
            let all = format!("{} {} {} {} {}", c.id, c.name, c.manufacturer, c.part_number.as_deref().unwrap_or(""), c.category).to_lowercase();
            category.is_none_or(|k| k == c.category) && words.iter().all(|w| all.contains(w))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mechanism::Motor;

    const CATEGORIES: &[&str] = &[
        "motor", "motor_controller", "gearbox", "wheel", "swerve_module", "structure", "shaft", "bearing", "fastener", "power_transmission", "sensor",
        "electronics", "power", "pneumatics",
    ];

    #[test]
    fn the_library_is_usable() {
        let library = Library::builtin();
        assert!(library.all().count() > 100);
        for c in library.all() {
            assert!(CATEGORIES.contains(&&*c.category), "{}: {}", c.id, c.category);
            assert!(!c.sources.is_empty() && c.sources.iter().all(|s| s.url.starts_with("https://")), "{} has no source", c.id);
            assert!((c.verified.is_some() || c.status != Status::Verified) && c.status != Status::Local, "{}", c.id);
            assert!(!c.description_en.is_empty() && !c.description_tr.is_empty(), "{}", c.id);
            assert!(c.mass_kg.is_none_or(|m| m > 0.0 && m < 20.0), "{}: {:?} kg", c.id, c.mass_kg);
            // The features must be valid in a part
            if let Some(features) = c.features(None) {
                frc_model::Part::new("Test", "", features).validate().unwrap_or_else(|e| panic!("{}: {e}", c.id));
            }
            if c.category == "motor" {
                let m = Motor::of(c).unwrap_or_else(|| panic!("{} has no motor data", c.id));
                // The power of a DC motor at half the free speed agrees with the documented peak power
                if let Some(watt) = c.number("peakPowerW") {
                    let ours = m.stall_torque * m.free_speed / 4.0;
                    assert!((ours / watt - 1.0).abs() < 0.12, "{}: {ours} W, documented {watt} W", c.id);
                }
            }
        }
    }
}
