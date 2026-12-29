//! Parts and their features.
//!
//! A part is an ordered list of features. The first one makes a solid; the others add, cut or change edges. Every step can
//! be edited later. The list is the authority; the exact solid and the display mesh are derived elsewhere and are never
//! stored here. Unknown fields read from a file are kept and written back unchanged.

use crate::math::{Frame, Transform, Vec3, unit};
use crate::sketch::Sketch;
use crate::{Error, Id, Result};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::HashSet;

/// What a solid does with the solid before it
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    #[default]
    Add,
    Cut,
    Intersect,
}

/// Hole along the axis of a turned part
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(tag = "shape", rename_all = "snake_case")]
pub enum Bore {
    #[default]
    None,
    Round {
        diameter: f64,
    },
    Hex {
        across_flats: f64,
    },
}

/// Teeth of a synchronous belt
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BeltProfile {
    Htd5m,
    Htd3m,
    Gt2_3m,
    Gt2_2m,
}

/// Groove of a pulley in millimetres: a bottom arc on the middle line, a flank arc whose centre is `shift` on the other
/// side of that line, and a round edge
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Groove {
    pub pitch: f64,
    /// From the outside of the pulley to the pitch line of the belt
    pub line: f64,
    pub depth: f64,
    pub bottom: f64,
    pub flank: f64,
    pub edge: f64,
    pub shift: f64,
}

impl BeltProfile {
    /// Sources of the numbers: docs/release/provenance.md
    pub fn groove(self) -> Groove {
        let (pitch, line, depth, bottom, flank, edge, shift) = match self {
            BeltProfile::Htd5m => (5.0, 0.5715, 2.16, 1.6, 1.6, 0.48, 0.0),
            BeltProfile::Htd3m => (3.0, 0.381, 1.21, 0.89, 0.89, 0.26, 0.0),
            BeltProfile::Gt2_3m => (3.0, 0.381, 1.14, 0.85, 1.52, 0.25, 0.61),
            BeltProfile::Gt2_2m => (2.0, 0.254, 0.75, 0.555, 1.0, 0.15, 0.4),
        };
        Groove { pitch, line, depth, bottom, flank, edge, shift }
    }

    /// Outside radius of a pulley
    pub fn outside(self, teeth: u32) -> f64 {
        let g = self.groove();
        g.pitch * teeth as f64 / std::f64::consts::TAU - g.line
    }
}

/// Edges for a fillet or a chamfer. An edge that is not found is an error; another edge is never chosen instead.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum EdgeSet {
    All,
    /// Straight edges in this direction, for example the corners of a plate
    Parallel { direction: Vec3 },
    /// Edges whose middle is at one of these points
    Near { points: Vec<Vec3> },
}

/// One step. Lengths are millimetres, angles are degrees. `frame` places the step: its origin, its normal and its X axis.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum FeatureKind {
    /// Rectangular block from the frame origin along +X, +Y and the normal
    Box {
        #[serde(default)]
        frame: Frame,
        size: Vec3,
        #[serde(default)]
        mode: Mode,
    },
    /// Rectangular tube along the normal; the frame origin is the centre of its end
    Tube {
        #[serde(default)]
        frame: Frame,
        width: f64,
        height: f64,
        wall: f64,
        length: f64,
    },
    /// Cylinder along the normal; the frame origin is the centre of its end
    Cylinder {
        #[serde(default)]
        frame: Frame,
        diameter: f64,
        length: f64,
        #[serde(default)]
        bore: Bore,
        #[serde(default)]
        mode: Mode,
    },
    /// Hexagonal shaft along the normal
    HexShaft {
        #[serde(default)]
        frame: Frame,
        across_flats: f64,
        length: f64,
        #[serde(default)]
        bore: Bore,
    },
    Extrude {
        #[serde(default)]
        frame: Frame,
        sketch: Sketch,
        depth: f64,
        /// Start below the frame, so the solid is on both sides
        #[serde(default)]
        symmetric: bool,
        #[serde(default)]
        mode: Mode,
    },
    /// Turns the sketch about the Y axis of the frame
    Revolve {
        #[serde(default)]
        frame: Frame,
        sketch: Sketch,
        #[serde(default = "full_turn")]
        angle: f64,
        #[serde(default)]
        mode: Mode,
    },
    /// Round holes that start in the frame and go against its normal
    Hole {
        frame: Frame,
        points: Vec<[f64; 2]>,
        diameter: f64,
        /// `None` goes through the whole part
        #[serde(default)]
        depth: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        counterbore: Option<Counterbore>,
    },
    Fillet {
        edges: EdgeSet,
        radius: f64,
    },
    Chamfer {
        edges: EdgeSet,
        distance: f64,
    },
    /// Repeats an earlier step along one or two directions; `count` includes the first one
    LinearPattern {
        feature: Id,
        direction: Vec3,
        spacing: f64,
        count: u32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        second: Option<Repeat>,
    },
    /// Repeats an earlier step about an axis; `count` includes the first one
    CircularPattern {
        feature: Id,
        #[serde(default)]
        center: Vec3,
        axis: Vec3,
        count: u32,
        #[serde(default = "full_turn")]
        angle: f64,
    },
    /// Repeats an earlier step on the other side of a plane
    Mirror {
        feature: Id,
        #[serde(default)]
        center: Vec3,
        normal: Vec3,
    },
    /// Spur gear with involute teeth, centred on the frame origin
    Gear {
        #[serde(default)]
        frame: Frame,
        teeth: u32,
        module_mm: f64,
        width: f64,
        #[serde(default = "pressure_angle")]
        pressure_angle: f64,
        /// Every tooth is thinner by this, so two gears turn freely at their exact distance
        #[serde(default, skip_serializing_if = "no_play")]
        backlash: f64,
        #[serde(default)]
        bore: Bore,
    },
    /// Pulley of a synchronous belt without flanges, centred on the frame origin
    Pulley {
        #[serde(default)]
        frame: Frame,
        teeth: u32,
        profile: BeltProfile,
        width: f64,
        /// Makes every groove wider and deeper, for printed pulleys
        #[serde(default, skip_serializing_if = "no_play")]
        clearance: f64,
        #[serde(default)]
        bore: Bore,
    },
    /// Letters from the frame along its normal. The middle of the text is at the origin.
    Text {
        #[serde(default)]
        frame: Frame,
        text: String,
        /// Of a capital letter
        height: f64,
        depth: f64,
        #[serde(default)]
        mode: Mode,
    },
    /// Roller chain sprocket, centred on the frame origin
    Sprocket {
        #[serde(default)]
        frame: Frame,
        teeth: u32,
        pitch: f64,
        roller: f64,
        width: f64,
        #[serde(default)]
        bore: Bore,
    },
    /// Solid of a STEP file. The file is in the asset store of this computer under its SHA-256; the project has only the
    /// reference.
    Step {
        sha256: String,
        file_name: String,
        /// Only for files of bought components: from the coordinates of the file to the ones of the component. Such a file
        /// is only shown and measured, so it may have surfaces that OCCT does not accept as a solid.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        place: Option<Transform>,
    },
    /// Several solids that are not joined, each with its own steps and colour. They do not share a volume.
    Bodies { bodies: Vec<Body> },
}

/// One solid of [`FeatureKind::Bodies`]. A step that repeats another one has the number of that step as its ID.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Body {
    /// `#rrggbb`
    pub color: String,
    pub steps: Vec<FeatureKind>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Counterbore {
    pub diameter: f64,
    pub depth: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Repeat {
    pub direction: Vec3,
    pub spacing: f64,
    pub count: u32,
}

fn full_turn() -> f64 {
    360.0
}

fn pressure_angle() -> f64 {
    20.0
}

fn no_play(v: &f64) -> bool {
    *v == 0.0
}

fn yes() -> bool {
    true
}

/// Largest dimension that a part may have. The geometry process has the same limit.
pub const MAX_SIZE: f64 = 100_000.0;
/// Smallest dimension, far above the tolerance of the geometry kernel
pub const MIN_SIZE: f64 = 0.001;

fn size(name: &str, value: f64) -> Result<()> {
    if (MIN_SIZE..=MAX_SIZE).contains(&value) {
        return Ok(());
    }
    Err(Error::Validation(format!("{name} must be from {MIN_SIZE} to {MAX_SIZE} mm, got {value}")))
}

fn count(name: &str, value: u32, low: u32, high: u32) -> Result<()> {
    if (low..=high).contains(&value) { Ok(()) } else { Err(Error::Validation(format!("{name} must be from {low} to {high}, got {value}"))) }
}

fn direction(v: Vec3) -> Result<()> {
    unit(v).map(|_| ()).ok_or_else(|| Error::Validation("a direction must not be zero".into()))
}

fn place(v: Vec3) -> Result<()> {
    if v.iter().all(|v| v.abs() <= MAX_SIZE) { Ok(()) } else { Err(Error::Validation(format!("a position must be within {MAX_SIZE} mm"))) }
}

fn turn(angle: f64) -> Result<()> {
    if angle.is_finite() && angle > 0.0 && angle <= 360.0 {
        return Ok(());
    }
    Err(Error::Validation(format!("an angle must be above 0 and at most 360 degrees, got {angle}")))
}

impl Bore {
    fn validate(&self, inside: f64) -> Result<()> {
        let widest = match *self {
            Bore::None => return Ok(()),
            Bore::Round { diameter } => {
                size("bore", diameter)?;
                diameter
            }
            Bore::Hex { across_flats } => {
                size("bore", across_flats)?;
                across_flats / 30f64.to_radians().cos()
            }
        };
        if widest < inside { Ok(()) } else { Err(Error::Validation(format!("the bore ({widest:.2} mm) must be smaller than the part ({inside:.2} mm)"))) }
    }
}

impl FeatureKind {
    /// True for a step that can be the first one
    pub fn makes_solid(&self) -> bool {
        use FeatureKind::*;
        match self {
            Box { mode, .. } | Cylinder { mode, .. } | Extrude { mode, .. } | Revolve { mode, .. } | Text { mode, .. } => *mode == Mode::Add,
            Tube { .. } | HexShaft { .. } | Gear { .. } | Pulley { .. } | Sprocket { .. } | Step { .. } | Bodies { .. } => true,
            _ => false,
        }
    }

    /// The earlier step that this one repeats
    pub fn repeats(&self) -> Option<Id> {
        match self {
            FeatureKind::LinearPattern { feature, .. } | FeatureKind::CircularPattern { feature, .. } | FeatureKind::Mirror { feature, .. } => Some(*feature),
            _ => None,
        }
    }

    /// True for a step that a pattern can repeat
    fn is_tool(&self) -> bool {
        !matches!(self, FeatureKind::Fillet { .. } | FeatureKind::Chamfer { .. } | FeatureKind::Bodies { .. }) && self.repeats().is_none()
    }

    pub fn sketch_mut(&mut self) -> Option<&mut Sketch> {
        match self {
            FeatureKind::Extrude { sketch, .. } | FeatureKind::Revolve { sketch, .. } => Some(sketch),
            _ => None,
        }
    }

    pub fn frame(&self) -> Option<&Frame> {
        use FeatureKind::*;
        match self {
            Box { frame, .. } | Tube { frame, .. } | Cylinder { frame, .. } | HexShaft { frame, .. } | Extrude { frame, .. }
            | Revolve { frame, .. } | Hole { frame, .. } | Gear { frame, .. } | Sprocket { frame, .. } | Pulley { frame, .. } | Text { frame, .. } => Some(frame),
            _ => None,
        }
    }

    pub fn validate(&self) -> Result<()> {
        use FeatureKind::*;
        if let Some(frame) = self.frame() {
            frame.validate()?;
            place(frame.origin)?;
        }
        match self {
            Box { size: [w, h, t], .. } => {
                size("width", *w)?;
                size("height", *h)?;
                size("thickness", *t)
            }
            Tube { width, height, wall, length, .. } => {
                size("width", *width)?;
                size("height", *height)?;
                size("wall", *wall)?;
                size("length", *length)?;
                if 2.0 * wall < width.min(*height) { Ok(()) } else { Err(Error::Validation("the wall is too thick for the tube".into())) }
            }
            Cylinder { diameter, length, bore, .. } => {
                size("diameter", *diameter)?;
                size("length", *length)?;
                bore.validate(*diameter)
            }
            HexShaft { across_flats, length, bore, .. } => {
                size("width across flats", *across_flats)?;
                size("length", *length)?;
                // A hex in a hex has its corners in the same directions
                bore.validate(if matches!(bore, Bore::Hex { .. }) { across_flats / 30f64.to_radians().cos() } else { *across_flats })
            }
            Extrude { sketch, depth, .. } => {
                size("depth", *depth)?;
                sketch.regions().map(|_| ())
            }
            Revolve { sketch, angle, .. } => {
                turn(*angle)?;
                let regions = sketch.regions()?;
                let left = regions.iter().flat_map(|r| crate::sketch::flatten(&r.outer)).any(|p| p[0] < -1e-6);
                if left { Err(Error::Validation("the outline must be on the +X side of the axis".into())) } else { Ok(()) }
            }
            Hole { points, diameter, depth, counterbore, .. } => {
                size("diameter", *diameter)?;
                depth.map_or(Ok(()), |d| size("depth", d))?;
                if let Some(c) = counterbore {
                    size("counterbore diameter", c.diameter)?;
                    size("counterbore depth", c.depth)?;
                    if c.diameter <= *diameter {
                        return Err(Error::Validation("the counterbore must be wider than the hole".into()));
                    }
                }
                if points.is_empty() || points.len() > 2000 {
                    return Err(Error::Validation("a hole step needs 1 to 2000 points".into()));
                }
                points.iter().try_for_each(|p| place([p[0], p[1], 0.0]))
            }
            Fillet { edges, radius: value } | Chamfer { edges, distance: value } => {
                size("radius", *value)?;
                match edges {
                    EdgeSet::All => Ok(()),
                    EdgeSet::Parallel { direction: d } => direction(*d),
                    EdgeSet::Near { points } if points.is_empty() => Err(Error::Validation("no edge is chosen".into())),
                    EdgeSet::Near { points } => points.iter().try_for_each(|p| place(*p)),
                }
            }
            LinearPattern { direction: d, spacing, count: n, second, .. } => {
                direction(*d)?;
                size("spacing", *spacing)?;
                count("count", *n, 1, 500)?;
                if let Some(s) = second {
                    direction(s.direction)?;
                    size("spacing", s.spacing)?;
                    count("count", s.count, 1, 500)?;
                }
                count("number of copies", n.saturating_mul(second.map_or(1, |s| s.count)), 1, 2000)
            }
            CircularPattern { center, axis, count: n, angle, .. } => {
                place(*center)?;
                direction(*axis)?;
                turn(*angle)?;
                count("count", *n, 1, 500)
            }
            Mirror { center, normal, .. } => {
                place(*center)?;
                direction(*normal)
            }
            Gear { teeth, module_mm, width, pressure_angle, backlash, bore, .. } => {
                count("teeth", *teeth, 8, 400)?;
                size("module", *module_mm)?;
                size("width", *width)?;
                if !(10.0..=30.0).contains(pressure_angle) {
                    return Err(Error::Validation(format!("the pressure angle must be from 10 to 30 degrees, got {pressure_angle}")));
                }
                if !(0.0..=0.5 * module_mm).contains(backlash) {
                    return Err(Error::Validation("the play of the teeth must be from 0 to half of the module".into()));
                }
                bore.validate(module_mm * (*teeth as f64 - 2.5))
            }
            Pulley { teeth, profile, width, clearance, bore, .. } => {
                count("teeth", *teeth, 10, 200)?;
                size("width", *width)?;
                let g = profile.groove();
                if !(0.0..=0.1 * g.pitch).contains(clearance) {
                    return Err(Error::Validation("the clearance is too large for this belt".into()));
                }
                bore.validate(2.0 * (profile.outside(*teeth) - g.depth - clearance))
            }
            Text { text, height, depth, .. } => {
                size("height", *height)?;
                size("depth", *depth)?;
                crate::text::check(text)
            }
            Sprocket { teeth, pitch, roller, width, bore, .. } => {
                count("teeth", *teeth, 8, 200)?;
                size("pitch", *pitch)?;
                size("roller diameter", *roller)?;
                size("width", *width)?;
                if roller >= pitch {
                    return Err(Error::Validation("the roller must be smaller than the pitch".into()));
                }
                bore.validate(pitch / (std::f64::consts::PI / *teeth as f64).sin() - roller)
            }
            Step { sha256, .. } if sha256.len() == 64 && sha256.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) => Ok(()),
            Step { .. } => Err(Error::Validation("the reference to the STEP file is damaged".into())),
            Bodies { bodies } => {
                if bodies.is_empty() || bodies.len() > 200 {
                    return Err(Error::Validation("a step can have 1 to 200 solids".into()));
                }
                for b in bodies {
                    check_color(&Some(b.color.clone()))?;
                    if !b.steps.first().is_some_and(FeatureKind::makes_solid) || b.steps.iter().any(|s| matches!(s, Bodies { .. } | Step { .. })) {
                        return Err(Error::Validation("a solid needs a first step that makes it, and it cannot have other solids".into()));
                    }
                    b.steps.iter().try_for_each(FeatureKind::validate)?;
                }
                Ok(())
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Feature {
    #[serde(default)]
    pub id: Id,
    pub name: String,
    #[serde(default = "yes", skip_serializing_if = "Clone::clone")]
    pub enabled: bool,
    #[serde(flatten)]
    pub kind: FeatureKind,
}

impl Feature {
    pub fn new(name: impl Into<String>, kind: FeatureKind) -> Self {
        Feature { id: Id::new(), name: name.into(), enabled: true, kind }
    }
}

/// A part in a document
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Part {
    #[serde(default)]
    pub id: Id,
    pub name: String,
    /// Key of a material in the engineering data; a mass is unknown for an unknown material
    #[serde(default)]
    pub material: String,
    /// `#rrggbb`
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    /// Weighed mass; it replaces the calculated one
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mass_kg: Option<f64>,
    pub features: Vec<Feature>,
    /// Unknown fields from a file, kept and written back unchanged
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

pub(crate) fn check_name(name: &str) -> Result<()> {
    if name.trim().is_empty() {
        return Err(Error::Validation("a name must not be empty".into()));
    }
    if name.chars().count() > 200 { Err(Error::Validation("a name can have at most 200 characters".into())) } else { Ok(()) }
}

pub(crate) fn check_color(color: &Option<String>) -> Result<()> {
    match color {
        Some(c) if c.len() != 7 || !c.starts_with('#') || !c[1..].bytes().all(|b| b.is_ascii_hexdigit()) => {
            Err(Error::Validation(format!("a colour must look like #a0b1c2, got {c:?}")))
        }
        _ => Ok(()),
    }
}

impl Part {
    pub fn new(name: impl Into<String>, material: impl Into<String>, features: Vec<Feature>) -> Self {
        Part { id: Id::new(), name: name.into(), material: material.into(), color: None, mass_kg: None, features, extra: Map::new() }
    }

    /// Plate from the origin along +X, +Y and +Z
    pub fn plate(name: impl Into<String>, width: f64, height: f64, thickness: f64) -> Self {
        let sketch = Sketch::rectangle([0.0, 0.0], width, height);
        let base = FeatureKind::Extrude { frame: Frame::default(), sketch, depth: thickness, symmetric: false, mode: Mode::Add };
        Part::new(name, "aluminium_6061", vec![Feature::new("Plate", base)])
    }

    pub fn feature(&self, id: Id) -> Option<&Feature> {
        self.features.iter().find(|f| f.id == id)
    }

    pub fn validate(&self) -> Result<()> {
        check_name(&self.name)?;
        check_color(&self.color)?;
        if self.mass_kg.is_some_and(|m| !m.is_finite() || m < 0.0) {
            return Err(Error::Validation("a mass must not be negative".into()));
        }
        let mut earlier: HashSet<Id> = HashSet::new();
        for f in &self.features {
            let named = |e: Error| Error::Validation(format!("{:?} in part {:?}: {}", f.name, self.name, e.text()));
            check_name(&f.name).map_err(named)?;
            f.kind.validate().map_err(named)?;
            if let Some(source) = f.kind.repeats() {
                let tool = self.feature(source).is_some_and(|s| s.kind.is_tool());
                if !tool || !earlier.contains(&source) {
                    return Err(named(Error::Validation("it repeats a step that does not exist before it".into())));
                }
            }
            if !earlier.insert(f.id) {
                return Err(named(Error::Validation(format!("two steps share the id {}", f.id))));
            }
        }
        match self.features.iter().find(|f| f.enabled) {
            Some(f) if !f.kind.makes_solid() => Err(Error::Validation(format!("part {:?}: the first step must make a solid", self.name))),
            Some(_) => Ok(()),
            None => Err(Error::Validation(format!("part {:?} has no active step", self.name))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_bad_dimensions() {
        for bad in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            let kind = FeatureKind::Box { frame: Frame::default(), size: [10.0, bad, 2.0], mode: Mode::Add };
            assert!(kind.validate().is_err(), "{bad}");
        }
        assert!(Part::plate("P", 100.0, 50.0, 3.0).validate().is_ok());
    }

    #[test]
    fn keeps_unknown_fields() {
        let mut json = serde_json::to_value(Part::plate("P", 10.0, 20.0, 2.0)).unwrap();
        json["note"] = "hi".into();
        let part: Part = serde_json::from_value(json.clone()).unwrap();
        assert_eq!(serde_json::to_value(&part).unwrap(), json);
    }

    #[test]
    fn the_first_step_makes_a_solid() {
        let mut p = Part::plate("P", 10.0, 20.0, 2.0);
        let hole = FeatureKind::Hole { frame: Frame::default(), points: vec![[5.0, 5.0]], diameter: 3.0, depth: None, counterbore: None };
        p.features.push(Feature::new("Hole", hole));
        assert!(p.validate().is_ok());
        p.features[0].enabled = false;
        assert!(p.validate().is_err());
    }

    #[test]
    fn a_pattern_needs_an_earlier_step() {
        let mut p = Part::plate("P", 10.0, 20.0, 2.0);
        let pattern = |feature| FeatureKind::LinearPattern { feature, direction: [1.0, 0.0, 0.0], spacing: 5.0, count: 2, second: None };
        p.features.push(Feature::new("Pattern", pattern(Id::new())));
        assert!(p.validate().is_err());
        p.features[1].kind = pattern(p.features[0].id);
        assert!(p.validate().is_ok());
        p.features.swap(0, 1);
        assert!(p.validate().is_err());
    }

    #[test]
    fn a_bore_must_fit() {
        let gear = |bore| FeatureKind::Gear { frame: Frame::default(), teeth: 20, module_mm: 1.27, width: 12.7, pressure_angle: 14.5, backlash: 0.0, bore };
        assert!(gear(Bore::Hex { across_flats: 12.7 }).validate().is_ok());
        assert!(gear(Bore::Round { diameter: 24.0 }).validate().is_err());
    }
}
