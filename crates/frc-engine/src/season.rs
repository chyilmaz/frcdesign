//! Limits of the game manuals, each with its rule number. A limit that is not published or not read is missing.

use frc_model::Document;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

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

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Program {
    #[default]
    Frc,
    Ftc,
}

/// Length, width and height that the robot must fit in
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Volume {
    pub size_in: [f64; 3],
    pub rule: String,
}

/// A motor of the list in the manual
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Listed {
    pub name: String,
    /// Part numbers, or their beginnings
    pub numbers: Vec<String>,
    /// Names that a part of a team can have
    #[serde(default)]
    pub words: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Season {
    #[serde(default)]
    pub program: Program,
    /// Of an FTC season, the year in which it starts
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
    /// Rule that says that there is none
    #[serde(default)]
    pub no_weight_limit: Option<String>,
    #[serde(default)]
    pub weight_with_bumpers: Option<Limit>,
    #[serde(default)]
    pub perimeter: Option<Limit>,
    /// Height above the floor where the perimeter is measured, in inches
    #[serde(default)]
    pub bumper_zone_in: Option<[f64; 2]>,
    #[serde(default)]
    pub start_height: Option<Limit>,
    /// What may stand out of the perimeter at the start
    #[serde(default)]
    pub start_overhang: Option<Limit>,
    #[serde(default)]
    pub start_box: Option<Volume>,
    #[serde(default)]
    pub match_box: Option<Volume>,
    #[serde(default)]
    pub height: Option<Limit>,
    #[serde(default)]
    pub extension: Option<Limit>,
    /// Rule that allows one side at a time
    #[serde(default)]
    pub one_direction: Option<String>,
    /// Least thickness of the padding, least height, and farthest place from the perimeter
    #[serde(default)]
    pub bumper_depth: Option<Limit>,
    #[serde(default)]
    pub bumper_height: Option<Limit>,
    #[serde(default)]
    pub bumper_out: Option<Limit>,
    #[serde(default)]
    pub bumper_zone_rule: Option<String>,
    /// Rule that asks for bumpers on every side
    #[serde(default)]
    pub bumper_sides: Option<String>,
    #[serde(default)]
    pub number_height: Option<Limit>,
    #[serde(default)]
    pub drive_motors: Option<Limit>,
    #[serde(default)]
    pub motors_most: Option<Limit>,
    #[serde(default)]
    pub servos_most: Option<Limit>,
    #[serde(default)]
    pub motors: Vec<Listed>,
    #[serde(default)]
    pub motor_rule: Option<String>,
    /// Other motors can be legal too, for example behind a small breaker
    #[serde(default)]
    pub motors_open: bool,
    #[serde(default)]
    pub pressure_stored: Option<Limit>,
    #[serde(default)]
    pub pressure_working: Option<Limit>,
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
    /// Text of a rule, shortened to the words that the checks use
    #[serde(default)]
    pub texts: BTreeMap<String, String>,
    /// False while the manual is not published
    #[serde(default = "yes", rename = "final")]
    pub is_final: bool,
}

fn yes() -> bool {
    true
}

/// Every season that this version knows, FRC before FTC, newest first
pub fn seasons() -> Vec<Season> {
    let mut all: Vec<Season> = serde_json::from_str(include_str!("../../../data/seasons/seasons.json")).expect("tested by `the_seasons_are_usable`");
    all.sort_by_key(|s| (s.program == Program::Ftc, std::cmp::Reverse(s.year)));
    all
}

/// A season of FRC
pub fn season(year: u16) -> Option<Season> {
    seasons().into_iter().find(|s| s.year == year)
}

/// Keys in the additional data of the project: `ftc` for the program, and limits that a person typed in mm, kg or a plain number
pub const PROGRAM: &str = "program";
pub const TYPED: &str = "season_limits";
/// Stands where a rule has its number
pub const BY_HAND: &str = "typed";

pub fn program(document: &Document) -> Program {
    if document.extra.get(PROGRAM).is_some_and(|p| p == "ftc") { Program::Ftc } else { Program::Frc }
}

/// The FRC season of the project, for things that only FRC has, for example the field
pub fn frc_year(document: &Document) -> Option<u16> {
    document.season.filter(|_| program(document) == Program::Frc)
}

/// The season of the project. Limits that the person typed count only while the manual is not published.
pub fn chosen(document: &Document) -> Option<Season> {
    let year = document.season?;
    let kind = program(document);
    let mut s = seasons().into_iter().find(|s| s.program == kind && s.year == year)?;
    let Some(own) = document.extra.get(TYPED).filter(|_| !s.is_final) else { return Some(s) };
    let number = |key: &str| own[key].as_f64().filter(|v| v.is_finite() && *v > 0.0);
    let limit = |key: &str, unit: &str| number(key).map(|value| Limit { value, unit: unit.into(), rule: BY_HAND.into() });
    s.weight = limit("weight", "kg");
    s.weight_with_bumpers = limit("weight_with_bumpers", "kg");
    s.perimeter = limit("perimeter", "mm");
    s.start_height = limit("start_height", "mm");
    s.start_overhang = limit("start_overhang", "mm");
    s.extension = limit("extension", "mm");
    s.height = limit("height", "mm");
    s.drive_motors = limit("drive_motors", "");
    s.bumper_out = limit("bumper_out", "mm");
    s.one_direction = own["one_direction"].as_bool().unwrap_or(false).then(|| BY_HAND.into());
    s.bumper_zone_in = number("zone_low").zip(number("zone_high")).filter(|(low, high)| low < high).map(|(low, high)| [low / 25.4, high / 25.4]);
    s.bumper_zone_rule = s.bumper_zone_in.map(|_| BY_HAND.into());
    Some(s)
}

impl Season {
    #[cfg(test)]
    fn all_limits(&self) -> [&Option<Limit>; 17] {
        [
            &self.weight, &self.weight_with_bumpers, &self.perimeter, &self.start_height, &self.start_overhang, &self.height, &self.extension, &self.drive_motors, &self.breaker,
            &self.bumper_depth, &self.bumper_height, &self.bumper_out, &self.number_height, &self.motors_most, &self.servos_most, &self.pressure_stored, &self.pressure_working,
        ]
    }

    /// The bumper zone in millimetres above the floor
    pub fn zone(&self) -> Option<[f64; 2]> {
        self.bumper_zone_in.map(|z| z.map(|v| v * 25.4))
    }

    /// The entry of the list of motors for a part number or a name
    pub fn listed(&self, number: Option<&str>, name: &str) -> Option<&Listed> {
        let plain = |t: &str| format!(" {} ", t.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" "));
        let title = plain(name);
        self.motors.iter().find(|m| number.is_some_and(|n| m.numbers.iter().any(|x| n.starts_with(&**x))) || m.words.iter().any(|w| title.contains(&plain(w))))
    }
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
        let years = |p| all.iter().filter(|s| s.program == p).map(|s| s.year).collect::<Vec<u16>>();
        assert_eq!(years(Program::Frc), (2010..=2027).rev().collect::<Vec<_>>());
        assert_eq!(years(Program::Ftc), [2026]);
        for s in &all {
            assert!(s.source.as_deref().is_some_and(|u| u.starts_with("https://")), "{}", s.year);
            for l in s.all_limits().into_iter().flatten() {
                assert!(l.value > 0.0 && !l.rule.is_empty() && matches!(&*l.unit, "in" | "lb" | "A" | "psi" | ""), "{} {l:?}", s.year);
            }
        }
        // The checks of the newest seasons show the text of each rule
        for s in all.iter().filter(|s| s.is_final && s.year >= 2026) {
            let rules = s.all_limits().into_iter().flatten().map(|l| &l.rule).filter(|r| *r != "R619").chain(&s.one_direction).chain(&s.motor_rule).chain(&s.no_weight_limit);
            for r in rules.chain(s.start_box.iter().chain(&s.match_box).map(|b| &b.rule)) {
                assert!(s.texts.contains_key(r), "{} {r}", s.year);
            }
        }
        // Nobody can know the limits before the manual is published
        assert!(!all[0].is_final && all[0].weight.is_none() && all[0].drive_motors.is_none());
        assert_eq!(season(2026).and_then(|s| s.weight).map(|l| l.metric().round()), Some(52.0));
    }

    #[test]
    fn a_project_has_a_program_and_its_own_limits_before_the_manual() {
        let mut d = Document::new("R");
        d.season = Some(2027);
        d.extra.insert(TYPED.into(), serde_json::json!({ "weight": 50, "zone_low": 60, "zone_high": 150, "height": "tall", "extension": -4, "one_direction": true }));
        let s = chosen(&d).unwrap();
        assert_eq!((s.weight.as_ref().map(Limit::metric), &*s.weight.as_ref().unwrap().rule, s.zone()), (Some(50.0), "typed", Some([60.0, 150.0])));
        assert!(s.height.is_none() && s.extension.is_none() && s.one_direction.is_some());
        // A published limit stays
        d.season = Some(2026);
        assert_eq!(chosen(&d).unwrap().weight.unwrap().value, 115.0);
        assert_eq!(frc_year(&d), Some(2026));
        d.extra.insert(PROGRAM.into(), "ftc".into());
        let s = chosen(&d).unwrap();
        assert!(s.weight.is_none() && s.start_box.unwrap().size_in == [18.0; 3] && frc_year(&d).is_none());
        d.season = Some(2027);
        assert!(chosen(&d).is_none());
    }

    #[test]
    fn the_motors_of_the_library_are_in_the_lists() {
        let library = crate::Library::builtin();
        let (frc, ftc) = (season(2026).unwrap(), seasons().into_iter().find(|s| s.program == Program::Ftc).unwrap());
        let found = |s: &Season, id: &str| library.get(id).and_then(|c| s.listed(c.part_number.as_deref(), &c.name)).map(|l| l.name.clone());
        assert_eq!(found(&frc, "wcp-kraken-x60-foc").as_deref(), Some("WCP Kraken x60"));
        assert_eq!(found(&frc, "775pro").as_deref(), Some("WCP RS775 Pro"));
        for id in ["rev-neo-2-0", "rev-neo-550", "rev-neo-vortex", "ctre-falcon-500", "ctre-minion", "ttb-pulsar-775", "cim", "mini-cim", "rev-hd-hex-40-1"] {
            assert!(found(&frc, id).is_some(), "{id}");
        }
        for id in ["gobilda-5203-312", "gobilda-5000-rex", "rev-hd-hex", "rev-core-hex"] {
            assert!(found(&ftc, id).is_some(), "{id}");
        }
        assert!(found(&frc, "gobilda-5203-312").is_none() && found(&ftc, "rev-neo-550").is_none());
        assert!(frc.listed(None, "Neodymium magnet").is_none());
    }
}
