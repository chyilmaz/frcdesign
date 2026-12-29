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
    /// Channel that is open at +Y, with the hole pattern of FTC parts on its three sides
    #[serde(rename_all = "camelCase")]
    Channel { width: f64, height: f64, wall: f64, length: f64, large_hole: f64, small_hole: f64, pitch: f64, grid: f64 },
    /// Cylinders on one axis, each with its diameter and its length
    Turned { steps: Vec<[f64; 2]> },
    #[serde(rename_all = "camelCase")]
    Nut { across_flats: f64, height: f64, diameter: f64 },
    Swerve {
        footprint: [f64; 2],
        height: f64,
        #[serde(rename = "wheelDiameter")]
        wheel_diameter: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        slot: Option<Slot>,
    },
}

/// Corner of a swerve module whose two L plates hold the ends of the frame tubes between them
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Slot {
    /// From the axis of the wheel to both outer sides
    pub to_edge: f64,
    /// Width of the strip for a tube
    pub flange: f64,
    /// Length of a leg of the L
    pub leg: f64,
    /// Heights of the lower plate and of the upper plate
    pub lower: [f64; 2],
    pub upper: [f64; 2],
    /// From the outer corner to the end of a tube, so that the wheel can turn
    pub tube_from: f64,
    /// From the outer corner to the holes for a tube that are in both plates
    pub holes: Vec<f64>,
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
    /// Where the maker offers the STEP file, alone or in a ZIP file
    #[serde(default, rename = "cadFile", skip_serializing_if = "Option::is_none")]
    pub cad_file: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cad: Option<Cad>,
    #[serde(default)]
    pub description_en: String,
    #[serde(default)]
    pub description_tr: String,
}

/// Threaded or plain holes for the screws that hold a component, from its specs
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Mount {
    pub circle_mm: f64,
    /// From the X axis
    pub angles_deg: Vec<f64>,
    pub thread_diameter_mm: f64,
    /// Not documented for every component
    #[serde(default)]
    pub depth_mm: Option<f64>,
    #[serde(default)]
    pub pilot_mm: Option<f64>,
    /// Height of the side with the holes
    #[serde(default)]
    pub from_mm: f64,
}

/// Depth in the drawing of a hole whose depth is not documented
const SHOWN_DEPTH: f64 = 10.0;

impl Mount {
    pub fn points(&self) -> Vec<[f64; 2]> {
        let at = |a: &f64| [self.circle_mm / 2.0 * a.to_radians().cos(), self.circle_mm / 2.0 * a.to_radians().sin()];
        self.angles_deg.iter().map(at).collect()
    }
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

    pub fn mount(&self) -> Option<Mount> {
        serde_json::from_value(self.specs.get("mount")?.clone()).ok()
    }

    /// Hole of a bearing, a hub or a wheel. A shaft turns in the hexagon of a bearing with its corners, so that hole is round.
    fn bore(&self) -> Bore {
        let bearing = self.category == "bearing";
        let hex = |across_flats: f64| if bearing { Bore::Round { diameter: across_flats / 30f64.to_radians().cos() + 0.01 } } else { Bore::Hex { across_flats } };
        // The makers round a bore to 0.1 mm, but its shaft fits
        let round = |diameter: f64| Bore::Round { diameter: if bearing { diameter + 0.05 } else { diameter } };
        self.number("boreHexMm").map(hex).or(self.number("boreMm").map(round)).unwrap_or_default()
    }

    pub fn is_can_device(&self) -> bool {
        self.specs.get("canDevice").and_then(Value::as_bool).unwrap_or(false)
    }

    /// The file of the maker if the team has it, else a picture inside of the envelope; `None` if no dimension is documented. The mounting side
    /// of a motor is at Z = 0 and its body above it. Wheels, gears and bearings turn about the Z axis and start at Z = 0. A
    /// swerve module stands with its wheel on the origin and is made for the front left corner. Other parts stand on Z = 0, centred on the Z axis.
    pub fn features(&self, length: Option<f64>) -> Option<Vec<Feature>> {
        if let Some(cad) = self.cad.as_ref().filter(|_| !self.has_length()) {
            let kind = FeatureKind::Step { sha256: cad.sha256.clone(), file_name: cad.file_name.clone(), place: Some(cad.place) };
            return Some(vec![Feature::new("Maker file", kind)]);
        }
        if let Some(kinds) = crate::detail::of(self, self.bore(), &self.holes()) {
            return Some(kinds.into_iter().map(|k| Feature::new("Picture", k)).collect());
        }
        self.envelope(length)
    }

    /// The shape from the documented dimensions, also when the team has the file of the maker
    pub fn envelope(&self, length: Option<f64>) -> Option<Vec<Feature>> {
        let at = |x: f64, y: f64, z: f64| Frame { origin: [x, y, z], ..Frame::default() };
        let block = |size: [f64; 3], z: f64| FeatureKind::Box { frame: at(-size[0] / 2.0, -size[1] / 2.0, z), size, mode: Mode::Add };
        let length = length.unwrap_or(STOCK_LENGTH);
        let cylinder = |frame, diameter, length, bore| FeatureKind::Cylinder { frame, diameter, length, bore, mode: Mode::Add };
        let mut kinds = match (&self.shape, self.envelope_mm) {
            (Some(Shape::Box { size }), _) => vec![block(*size, 0.0)],
            (None, Some(size)) => vec![block(size, 0.0)],
            (Some(Shape::Cylinder { diameter, length }), _) => vec![cylinder(at(0.0, 0.0, 0.0), *diameter, *length, self.bore())],
            (Some(Shape::Turned { steps }), _) => {
                let mut z = 0.0;
                steps.iter().map(|[d, l]| { z += l; cylinder(at(0.0, 0.0, z - l), *d, *l, self.bore()) }).collect()
            }
            (Some(Shape::Channel { width: w, height: h, wall, length, large_hole, small_hole, pitch, grid }), _) => {
                let inside = Frame { origin: [wall - w / 2.0, wall - h / 2.0, 0.0], ..Frame::default() };
                let mut out = vec![block([*w, *h, *length], 0.0), FeatureKind::Box { frame: inside, size: [w - 2.0 * wall, *h, *length], mode: Mode::Cut }];
                let rows = (1..).map(|n| n as f64 * pitch).take_while(|z| *z < length - 1.0);
                let small = |c: f64, z: f64| [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]].map(|[a, b]| [c + a * grid, z + b * grid]);
                // Its sides go through both walls at once
                let faces = [
                    Frame { origin: [0.0, wall - h / 2.0, 0.0], z: [0.0, 1.0, 0.0], x: [-1.0, 0.0, 0.0] },
                    Frame { origin: [w / 2.0, 0.0, 0.0], z: [1.0, 0.0, 0.0], x: [0.0, 1.0, 0.0] },
                ];
                for frame in faces.into_iter().take(if *h >= 2.0 * pitch { 2 } else { 1 }) {
                    let hole = |points: Vec<[f64; 2]>, diameter| FeatureKind::Hole { frame, points, diameter, depth: None, counterbore: None };
                    out.push(hole(rows.clone().map(|z| [0.0, z]).collect(), *large_hole));
                    out.push(hole(rows.clone().flat_map(|z| small(0.0, z)).collect(), *small_hole));
                }
                out
            }
            (Some(Shape::Tube { width, height, wall }), _) => {
                vec![FeatureKind::Tube { frame: Frame::default(), width: *width, height: *height, wall: *wall, length }]
            }
            (Some(Shape::HexShaft { across_flats }), _) => {
                vec![FeatureKind::HexShaft { frame: Frame::default(), across_flats: *across_flats, length, bore: Bore::None }]
            }
            (Some(Shape::Wheel { diameter, width, bore }), _) => {
                let round = bore.filter(|b| *b > 0.0 && b < diameter).map_or(Bore::None, |diameter| Bore::Round { diameter });
                let bore = if self.number("boreHexMm").is_some() { self.bore() } else { round };
                vec![cylinder(at(0.0, 0.0, 0.0), *diameter, *width, bore)]
            }
            (Some(Shape::Screw { diameter, length, head_diameter, head_height }), _) => {
                vec![cylinder(at(0.0, 0.0, 0.0), *head_diameter, *head_height, Bore::None), cylinder(at(0.0, 0.0, -length), *diameter, *length, Bore::None)]
            }
            (Some(Shape::Nut { across_flats, height, diameter }), _) => {
                vec![FeatureKind::HexShaft { frame: Frame::default(), across_flats: *across_flats, length: *height, bore: Bore::Round { diameter: *diameter } }]
            }
            (Some(Shape::Swerve { footprint: [x, y], height, wheel_diameter, slot }), _) => {
                // The wheel stands on Z = 0. Its width is not documented for every module, so 38 mm is only for the picture.
                let axle = Frame { origin: [0.0, 19.0, wheel_diameter / 2.0], z: [0.0, -1.0, 0.0], x: [1.0, 0.0, 0.0] };
                let wheel = cylinder(axle, *wheel_diameter, 38.0, Bore::None);
                if let Some(s) = slot {
                    let (e, inner) = (s.to_edge, s.to_edge - s.flange);
                    let from = |[x, y, z]: [f64; 3], size: [f64; 3]| FeatureKind::Box { frame: at(x, y, z), size, mode: Mode::Add };
                    let mut out = vec![from([e - x, e - y, s.lower[0]], [x - s.flange, y - s.flange, height - s.lower[0]]), wheel];
                    let points: Vec<[f64; 2]> = s.holes.iter().flat_map(|h| [[e - h, e - s.flange / 2.0], [e - s.flange / 2.0, e - h]]).collect();
                    for [low, high] in [s.lower, s.upper] {
                        out.push(from([e - s.leg, inner, low], [s.leg, s.flange, high - low]));
                        out.push(from([inner, e - s.leg, low], [s.flange, s.leg, high - low]));
                    }
                    out.push(FeatureKind::Hole { frame: at(0.0, 0.0, s.upper[1]), points, diameter: 4.826, depth: None, counterbore: None });
                    out
                } else {
                    let body = wheel_diameter * 0.6;
                    vec![block([*x, *y, (height - body).max(20.0)], body), wheel]
                }
            }
            _ => return None,
        };
        kinds.extend(self.holes());
        Some(kinds.into_iter().map(|k| Feature::new("Envelope", k)).collect())
    }

    /// Socket and screw holes
    fn holes(&self) -> Vec<FeatureKind> {
        let mut kinds = vec![];
        if let Some((across, depth)) = self.number("boreHexMm").zip(self.number("socketDepthMm")) {
            // The socket turns with its shaft, so it is drawn round
            let frame = Frame { z: [0.0, 0.0, -1.0], ..Frame::default() };
            kinds.push(FeatureKind::Hole { frame, points: vec![[0.0; 2]], diameter: across / 30f64.to_radians().cos() + 0.05, depth: Some(depth), counterbore: None });
        }
        if let Some(m) = self.mount() {
            // Holes go against the normal of their frame
            let frame = Frame { origin: [0.0, 0.0, m.from_mm], z: [0.0, 0.0, -1.0], x: [1.0, 0.0, 0.0] };
            let depth = m.depth_mm.or((self.category != "wheel").then_some(SHOWN_DEPTH));
            let points = m.points().into_iter().map(|[x, y]| [x, -y]).collect();
            kinds.push(FeatureKind::Hole { frame, points, diameter: m.thread_diameter_mm, depth, counterbore: None });
        }
        kinds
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
