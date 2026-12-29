//! Rules of the team: own limits that are stricter than the game manual, for example a weight reserve.

use crate::checks::{Extent, Finding, Level};
use crate::mass::MassReport as Report;
use frc_model::Document;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Measure {
    /// Without the battery, in kg
    Weight,
    /// As drawn, in mm
    Height,
    /// Of the frame, in mm
    Perimeter,
    /// Centre of mass above the floor, in mm
    CenterHeight,
    /// Centre of mass from the middle of the frame, in mm
    CenterOffset,
    Motors,
    /// Sum of all current limits, in A
    Current,
    /// Different parts that the team makes
    OwnParts,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Rule {
    pub name: String,
    pub measure: Measure,
    #[serde(default)]
    pub least: Option<f64>,
    #[serde(default)]
    pub most: Option<f64>,
    /// False gives a warning only
    #[serde(default)]
    pub must: bool,
}

/// `None` when the drawing cannot give the number
fn value(measure: Measure, document: &Document, mass: &Report, e: &Extent) -> Option<f64> {
    let some = |v: f64| (v > 0.0).then_some(v);
    match measure {
        Measure::Weight => some(mass.mass_without_battery_kg),
        Measure::Height => some(e.high[2] - e.low[2]),
        Measure::Perimeter => some(e.frame_perimeter),
        Measure::CenterHeight => some(mass.mass_kg).map(|_| mass.center[2] - e.low[2]),
        Measure::CenterOffset if e.frame.len() > 2 && mass.mass_kg > 0.0 => {
            let middle = |i: usize| {
                let [a, b] = e.frame.iter().fold([f64::MAX, f64::MIN], |[a, b], p| [a.min(p[i]), b.max(p[i])]);
                (a + b) / 2.0
            };
            Some((mass.center[0] - middle(0)).hypot(mass.center[1] - middle(1)))
        }
        Measure::CenterOffset => None,
        Measure::Motors => Some(document.mechanisms.iter().map(|m| m.motors as f64).sum()),
        Measure::Current => Some(document.mechanisms.iter().map(|m| m.motors as f64 * m.current_limit_a).sum()),
        Measure::OwnParts => Some(document.parts.len() as f64),
    }
}

pub fn check(rules: &[Rule], document: &Document, mass: &Report, extent: &Extent) -> Vec<Finding> {
    let one = |r: &Rule| {
        let value = value(r.measure, document, mass, extent);
        let needs_mass = matches!(r.measure, Measure::Weight | Measure::CenterHeight | Measure::CenterOffset);
        let low = value.zip(r.least).is_some_and(|(v, l)| v < l);
        let high = value.zip(r.most).is_some_and(|(v, l)| v > l * (1.0 + 1e-6));
        // More mass can only make a weight larger; everything else is open while a mass is missing
        let open = needs_mass && !mass.unknown.is_empty() && !(high && r.measure == Measure::Weight);
        let level = match value {
            None => Level::Unknown,
            Some(_) if open => Level::Unknown,
            Some(_) if low || high => if r.must { Level::Error } else { Level::Warning },
            Some(_) => Level::Pass,
        };
        let unit = match r.measure {
            Measure::Weight => "kg",
            Measure::Height | Measure::Perimeter | Measure::CenterHeight | Measure::CenterOffset => "mm",
            Measure::Current => "A",
            Measure::Motors | Measure::OwnParts => "",
        };
        let limit = if low { r.least } else { r.most.or(r.least) };
        let items = if open { mass.unknown.clone() } else { vec![] };
        Finding { code: "team_rule", level, rule: None, value, limit, unit, items, detail: r.name.clone() }
    };
    rules.iter().filter(|r| r.least.is_some() || r.most.is_some()).map(one).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rule_of_the_team_fails_warns_or_stays_open() {
        let document = Document::new("R");
        let mass = Report { mass_kg: 50.0, mass_without_battery_kg: 45.0, center: [30.0, 40.0, 250.0], ..Default::default() };
        let extent = Extent { high: [600.0, 600.0, 700.0], frame: vec![[-300.0, -300.0], [300.0, -300.0], [300.0, 300.0], [-300.0, 300.0]], frame_perimeter: 2400.0, ..Default::default() };
        let rule = |measure, least, most, must| Rule { name: "x".into(), measure, least, most, must };
        let rules = [
            rule(Measure::Weight, None, Some(44.0), true), rule(Measure::Weight, None, Some(44.0), false), rule(Measure::CenterHeight, None, Some(300.0), true),
            rule(Measure::CenterOffset, None, Some(49.0), true), rule(Measure::Perimeter, Some(2500.0), None, true), rule(Measure::Height, None, None, true),
        ];
        let levels = |mass: &Report| check(&rules, &document, mass, &extent).iter().map(|f| f.level).collect::<Vec<_>>();
        assert_eq!(levels(&mass), [Level::Error, Level::Warning, Level::Pass, Level::Error, Level::Error]);
        let unknown = Report { unknown: vec![frc_model::Id::new()], ..mass };
        assert_eq!(levels(&unknown), [Level::Error, Level::Warning, Level::Unknown, Level::Unknown, Level::Error]);
    }
}
