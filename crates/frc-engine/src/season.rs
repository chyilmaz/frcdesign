//! Limits of the game manuals, each with its rule number. A limit that is not published or not read is missing.

use serde::{Deserialize, Serialize};

/// A number from a manual
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Limit {
    pub value: f64,
    pub unit: String,
    pub rule: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WireRow {
    pub breaker_a: f64,
    /// The thinnest wire
    pub awg: u8,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Season {
    pub year: u16,
    pub game: String,
    /// Page or manual where the numbers were read
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    pub retrieved: Option<String>,
    /// Without battery and bumpers
    #[serde(default)]
    pub weight: Option<Limit>,
    #[serde(default)]
    pub perimeter: Option<Limit>,
    /// Height above the floor where the perimeter is measured, in inches
    #[serde(default)]
    pub bumper_zone_in: Option<[f64; 2]>,
    #[serde(default)]
    pub start_height: Option<Limit>,
    #[serde(default)]
    pub height: Option<Limit>,
    #[serde(default)]
    pub extension: Option<Limit>,
    #[serde(default)]
    pub drive_motors: Option<Limit>,
    #[serde(default)]
    pub breaker: Option<Limit>,
    #[serde(default)]
    pub wires: Vec<WireRow>,
    #[serde(default)]
    pub wire_rule: Option<String>,
    /// Length and width in metres
    #[serde(default)]
    pub field_m: Option<[f64; 2]>,
    /// Official files
    #[serde(default)]
    pub manual: Option<String>,
    #[serde(default)]
    pub manual_html: Option<String>,
    #[serde(default)]
    pub drawings: Option<String>,
    #[serde(default)]
    pub notes: Vec<String>,
    /// False while the manual is not published
    #[serde(default = "yes", rename = "final")]
    pub is_final: bool,
}

fn yes() -> bool {
    true
}

/// Every season that this version knows, newest first
pub fn seasons() -> Vec<Season> {
    let mut all: Vec<Season> = serde_json::from_str(include_str!("../../../data/seasons/seasons.json")).expect("tested by `the_seasons_are_usable`");
    all.sort_by_key(|s| std::cmp::Reverse(s.year));
    all
}

pub fn season(year: u16) -> Option<Season> {
    seasons().into_iter().find(|s| s.year == year)
}

impl Limit {
    /// In millimetres, kilograms or a plain number
    pub fn metric(&self) -> f64 {
        match &*self.unit {
            "in" => self.value * 25.4,
            "lb" => self.value * 0.453_592_37,
            _ => self.value,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_seasons_are_usable() {
        let all = seasons();
        let years: Vec<u16> = all.iter().map(|s| s.year).collect();
        assert_eq!(years, (2010..=2027).rev().collect::<Vec<_>>());
        for s in &all {
            assert!(s.source.as_deref().is_some_and(|u| u.starts_with("https://")), "{}", s.year);
            for l in [&s.weight, &s.perimeter, &s.start_height, &s.height, &s.extension, &s.drive_motors, &s.breaker].into_iter().flatten() {
                assert!(l.value > 0.0 && !l.rule.is_empty() && matches!(&*l.unit, "in" | "lb" | "A" | ""), "{} {l:?}", s.year);
            }
        }
        // Nobody can know the limits before the manual is published
        assert!(!all[0].is_final && all[0].weight.is_none() && all[0].drive_motors.is_none());
        assert_eq!(season(2026).and_then(|s| s.weight).map(|l| l.metric().round()), Some(52.0));
    }
}
