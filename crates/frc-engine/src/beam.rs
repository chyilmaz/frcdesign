//! Bending of a straight tube, bar or shaft with one force. Linear theory for a slender beam: the weight of the beam,
//! holes, walls that are pushed in, and screws are not in it.

use crate::materials::Material;
use frc_model::{Bore, FeatureKind};
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Support {
    /// One end is fixed, the force is at the other one
    OneEnd,
    /// Both ends rest on something, the force is in the middle
    BothEnds,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Bend {
    /// Side of the section along the force, in mm
    pub height_mm: f64,
    pub stress_mpa: f64,
    pub deflection_mm: f64,
    /// Yield strength divided by the stress
    pub safety: f64,
}

/// Second moment of area in mm⁴ and height in mm, for a force along each side of the section
fn section(kind: &FeatureKind) -> Option<(f64, Vec<(f64, f64)>)> {
    let bored = |bore: &Bore| match bore {
        Bore::None => Some((0.0, 0.0)),
        Bore::Round { diameter: d } => Some((PI * d.powi(4) / 64.0, 0.0)),
        _ => None,
    };
    match kind {
        FeatureKind::Tube { width: w, height: h, wall: t, length, .. } => {
            let (a, b) = (w - 2.0 * t, h - 2.0 * t);
            Some((*length, vec![((w * h.powi(3) - a * b.powi(3)) / 12.0, *h), ((h * w.powi(3) - b * a.powi(3)) / 12.0, *w)]))
        }
        FeatureKind::Box { size, .. } => {
            // The longest side is the length
            let mut s = *size;
            s.sort_by(f64::total_cmp);
            Some((s[2], vec![(s[0] * s[1].powi(3) / 12.0, s[1]), (s[1] * s[0].powi(3) / 12.0, s[0])]))
        }
        FeatureKind::Cylinder { diameter: d, length, bore, .. } => Some((*length, vec![(PI * d.powi(4) / 64.0 - bored(bore)?.0, *d)])),
        // The same in every direction; the corners are the farthest from the middle
        FeatureKind::HexShaft { across_flats: f, length, bore, .. } => {
            Some((*length, vec![(5.0 * 3f64.sqrt() / 144.0 * f.powi(4) - bored(bore)?.0, f * 2.0 / 3f64.sqrt())]))
        }
        _ => None,
    }
}

/// Results for a force along each side of the section. `length` replaces the one of the step.
pub fn bend(kind: &FeatureKind, material: &Material, support: Support, force_n: f64, length: Option<f64>) -> Result<Vec<Bend>, String> {
    let (own, sides) = section(kind).ok_or("the strength is only calculated for a tube, a box, a cylinder or a hex shaft")?;
    let (stiffness, strength) = material.stiffness_gpa.zip(material.yield_mpa).ok_or("the strength of this material is not known here")?;
    let l = length.unwrap_or(own);
    if !(force_n > 0.0 && force_n.is_finite() && l > 0.0 && l.is_finite()) {
        return Err("the force and the length must be larger than zero".into());
    }
    let (moment, divisor) = match support {
        Support::OneEnd => (force_n * l, 3.0),
        Support::BothEnds => (force_n * l / 4.0, 48.0),
    };
    let result = |(i, h): (f64, f64)| {
        let stress = moment * h / 2.0 / i;
        Bend { height_mm: h, stress_mpa: stress, deflection_mm: force_n * l.powi(3) / (divisor * stiffness * 1e3 * i), safety: strength / stress }
    };
    Ok(sides.into_iter().map(result).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::materials::material_of;
    use frc_model::Frame;

    #[test]
    fn a_tube_bends_as_calculated_by_hand() {
        let tube = FeatureKind::Tube { frame: Frame::default(), width: 25.4, height: 50.8, wall: 3.175, length: 500.0 };
        let material = material_of("aluminium_6061").unwrap();
        let r = bend(&tube, material, Support::OneEnd, 100.0, None).unwrap();
        // I = (25.4 * 50.8³ - 19.05 * 44.45³) / 12 = 138 066 mm⁴; stress = 50 000 * 25.4 / I; deflection = 100 * 500³ / (3 * 68 900 * I)
        let i = (25.4 * 50.8f64.powi(3) - 19.05 * 44.45f64.powi(3)) / 12.0;
        assert!((i - 138_066.0).abs() < 5.0, "{i}");
        assert!((r[0].stress_mpa - 9.198).abs() < 0.01 && (r[0].deflection_mm - 0.438).abs() < 0.001 && (r[0].safety - 30.0).abs() < 0.1, "{r:?}");
        // The flat side is weaker
        assert!(r[1].height_mm == 25.4 && r[1].stress_mpa > r[0].stress_mpa && r[1].deflection_mm > r[0].deflection_mm);
        // On two supports: one fourth of the moment, one sixteenth of the deflection
        let two = bend(&tube, material, Support::BothEnds, 100.0, None).unwrap();
        assert!((r[0].stress_mpa / two[0].stress_mpa - 4.0).abs() < 1e-9 && (r[0].deflection_mm / two[0].deflection_mm - 16.0).abs() < 1e-9);
        assert!(bend(&tube, material_of("pla").unwrap(), Support::OneEnd, 1.0, None).is_err());
        assert!(bend(&tube, material, Support::OneEnd, 0.0, None).is_err());
    }

    #[test]
    fn a_hexagon_is_between_its_two_circles() {
        let material = material_of("steel").unwrap();
        let i = |kind: FeatureKind| section(&kind).unwrap().1[0].0;
        let round = |d: f64| FeatureKind::Cylinder { frame: Frame::default(), diameter: d, length: 100.0, bore: Bore::None, mode: Default::default() };
        let hex = FeatureKind::HexShaft { frame: Frame::default(), across_flats: 12.7, length: 100.0, bore: Bore::None };
        assert!(i(round(12.7)) < i(hex.clone()) && i(hex.clone()) < i(round(12.7 * 2.0 / 3f64.sqrt())));
        assert_eq!(bend(&hex, material, Support::BothEnds, 50.0, Some(200.0)).unwrap().len(), 1);
    }
}
