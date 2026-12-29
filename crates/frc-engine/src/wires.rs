//! Length of the wires, from their ways or as an estimate, and the voltage that they lose.

use crate::wiring::{Routes, list};
use crate::{Library, Scene};
use frc_model::math::sub;
use frc_model::{Document, Id, JointKind, Wire, WireKind};
use serde::Serialize;
use std::collections::HashMap;

/// Copper at 20 °C, in Ω mm²/m
const COPPER: f64 = 0.017_24;
/// For bends and the ends, on the way along the directions of the frame
const MORE: f64 = 1.1;
/// Added to a way: percent of it because a wire is never tight, if the wire has no value of its own, and some for each end to strip and
/// to make a new end once
pub const SLACK: f64 = 5.0;
const END: f64 = 50.0;

/// Outside of one conductor, or of a finished cable, in mm: copper with 7 strands and the insulation of UL style 1015 (30, 45 or
/// 60 mil). A real wire can be thinner or thicker; the picture in the window has the same sizes.
pub fn diameter(w: &Wire) -> f64 {
    let awg = match (w.kind, w.awg) {
        (WireKind::Network, _) => return 5.5,
        (WireKind::Signal, _) => return 4.0,
        (_, awg) => awg.unwrap_or(18),
    };
    copper(awg) * 1.155 + 2.0 * 0.0254 * if awg >= 9 { 30.0 } else if awg >= 7 { 45.0 } else { 60.0 }
}

/// Diameter of the solid copper in mm
pub fn copper(awg: u8) -> f64 {
    0.127 * 92f64.powf((36.0 - awg as f64) / 39.0)
}

/// mm² of a solid round wire
pub fn area(awg: u8) -> f64 {
    std::f64::consts::PI * copper(awg) * copper(awg) / 4.0
}

/// Of one metre of solid copper, in Ω
pub fn resistance(awg: u8) -> f64 {
    COPPER / area(awg)
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Length {
    pub wire: Id,
    /// Of one conductor
    pub length_mm: f64,
    /// True if the person measured it
    pub given: bool,
    /// From the way through the robot; false for an estimate
    pub routed: bool,
    /// The place of an end is only the nearest face of the device
    pub estimated_end: bool,
    /// A joint changes the distance, so the wire needs a loop or a chain
    pub moves: bool,
    /// In both conductors at the current of the breaker
    pub loss_v: Option<f64>,
    pub copper_kg: Option<f64>,
}

impl Length {
    pub fn how(&self) -> &'static str {
        if self.given { "measured" } else if self.routed { "route" } else { "estimate" }
    }
}

/// The length to cut. A wire without a way has an estimate: the longest distance with the joints at their values, at both limits, and with each joint at its limits
pub fn lengths(document: &Document, library: &Library, routes: &Routes) -> Vec<Length> {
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
        let cable = routes.cable(w.id);
        let loose = 1.0 + w.slack_percent.unwrap_or(SLACK) / 100.0;
        let cut = cable.map(|c| ((c.length * loose + 2.0 * END) / 10.0).ceil() * 10.0);
        let length_mm = w.length_mm.or(cut).or(range.map(|r| r[1] * MORE * w.slack_percent.map_or(1.0, |_| loose)))?;
        let ways = if matches!(w.kind, WireKind::Positive | WireKind::Negative) { 1.0 } else { 2.0 };
        let loss_v = w.awg.zip(w.breaker_a).map(|(awg, a)| ways * length_mm / 1000.0 * resistance(awg) * a);
        let moves = range.is_some_and(|r| r[1] - r[0] > 1.0);
        Some(Length { wire: w.id, length_mm, given: w.length_mm.is_some(), routed: cable.is_some(), estimated_end: cable.is_some_and(|c| c.estimated.contains(&true)), moves, loss_v, copper_kg: list::copper_kg(w, length_mm) })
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
