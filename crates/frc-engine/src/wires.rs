//! Estimated length of the power wires, and the voltage that they lose.

use crate::{Library, Scene};
use frc_model::math::sub;
use frc_model::{Document, Id, JointKind};
use serde::Serialize;
use std::collections::HashMap;

/// Copper at 20 °C, in Ω mm²/m
const COPPER: f64 = 0.017_24;
/// For bends and the ends, on the way along the directions of the frame
const MORE: f64 = 1.1;

/// Of one metre of solid copper, in Ω
pub fn resistance(awg: u8) -> f64 {
    let diameter = 0.127 * 92f64.powf((36.0 - awg as f64) / 39.0);
    COPPER / (std::f64::consts::PI * diameter * diameter / 4.0)
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Length {
    pub wire: Id,
    /// Of one conductor
    pub length_mm: f64,
    /// True if the person measured it
    pub given: bool,
    /// A joint changes the distance, so the wire needs a loop or a chain
    pub moves: bool,
    /// In both conductors at the current of the breaker
    pub loss_v: Option<f64>,
}

/// The longest way of every wire with the joints at their values, at both limits, and with each joint at its limits
pub fn lengths(document: &Document, library: &Library) -> Vec<Length> {
    if document.wires.is_empty() {
        return vec![];
    }
    let joints = document.assemblies.iter().flat_map(|a| &a.joints).filter(|j| j.kind != JointKind::Fixed && j.follows.is_none());
    let limits: Vec<(Id, [f64; 2])> = joints.filter_map(|j| Some((j.id, j.limits?))).take(50).collect();
    let mut positions: Vec<HashMap<Id, f64>> = vec![HashMap::new()];
    for end in [0, 1] {
        positions.push(limits.iter().map(|(id, l)| (*id, l[end])).collect());
        positions.extend(limits.iter().map(|(id, l)| HashMap::from([(*id, l[end])])));
    }
    let mut range: Vec<Option<[f64; 2]>> = vec![None; document.wires.len()];
    for values in &positions {
        let scene = Scene::of(document, library, values);
        // An assembly that is used twice gives the first place
        let mut places = HashMap::new();
        for l in &scene.leaves {
            for id in &l.path {
                places.entry(*id).or_insert(l.transform.at);
            }
        }
        for (w, range) in document.wires.iter().zip(&mut range) {
            let (Some(a), Some(b)) = (places.get(&w.from.instance), places.get(&w.to.instance)) else { continue };
            let way: f64 = sub(*a, *b).iter().map(|v| v.abs()).sum();
            let [low, high] = range.unwrap_or([way, way]);
            *range = Some([low.min(way), high.max(way)]);
        }
    }
    let of = |(w, range): (&std::sync::Arc<frc_model::Wire>, Option<[f64; 2]>)| {
        let length_mm = w.length_mm.or(range.map(|r| r[1] * MORE))?;
        let loss_v = w.awg.zip(w.breaker_a).map(|(awg, a)| 2.0 * length_mm / 1000.0 * resistance(awg) * a);
        Some(Length { wire: w.id, length_mm, given: w.length_mm.is_some(), moves: range.is_some_and(|r| r[1] - r[0] > 1.0), loss_v })
    };
    document.wires.iter().zip(range).filter_map(of).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_resistance_agrees_with_tables() {
        // Published values for AWG 1 and AWG 20 in Ω/km
        for (awg, want) in [(1, 0.4056), (20, 33.23)] {
            assert!((resistance(awg) * 1000.0 / want - 1.0).abs() < 0.005, "{awg}: {}", resistance(awg) * 1000.0);
        }
    }
}
