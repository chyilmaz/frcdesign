//! Fields as data. A file in `data/fields` has the blue half with the official numbers in inches and the source of each
//! number; [`Field`] is the whole field in metres. The origin is the blue corner at the scoring table, as in WPILib: X goes
//! to the red wall, Z goes up.

use serde::{Deserialize, Serialize};
use serde_json::Value;

const FILES: [&str; 2] = [include_str!("../../../../data/fields/rebuilt-2026.json"), include_str!("../../../../data/fields/practice.json")];
const INCH: f64 = 0.0254;
const POUND: f64 = 0.453_592_37;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Alliance {
    Blue,
    Red,
}

impl Alliance {
    pub fn other(self) -> Alliance {
        if self == Alliance::Blue { Alliance::Red } else { Alliance::Blue }
    }

    pub fn index(self) -> usize {
        self as usize
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Shape {
    /// Size along X, Y and Z; the place is the middle of the lower side
    Box([f64; 3]),
    /// Points in X and Z, and the width along Y
    Profile(Vec<[f64; 2]>, f64),
    /// Six walls: distance between opposite walls, and the height of the upper edge above the floor. Two corners point along X.
    Hex([f64; 2]),
    /// A round bar along Y: diameter and length; the place is its middle
    Rung([f64; 2]),
    /// Six walls that go together: distance between them above and below, and the height of the upper edge above the floor. The
    /// place is the middle of the lower edge.
    Funnel([f64; 3]),
    /// Smallest solid around some points
    Hull(Vec<[f64; 3]>),
    /// A round bar between two points, with its diameter
    Bar([[f64; 3]; 2], f64),
}

#[derive(Clone, Debug, Serialize)]
pub struct Solid {
    pub name: String,
    pub shape: Shape,
    pub at: [f64; 3],
    /// About Z, in radians
    pub yaw: f64,
    pub alliance: Option<Alliance>,
    pub color: Option<String>,
    /// "clear", "net" or "metal"
    pub look: Option<String>,
    /// Wheels can drive on it
    pub climb: bool,
    pub source: String,
    /// What is not an official number
    pub note: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Tape {
    pub name: String,
    pub at: [f64; 2],
    pub size: [f64; 2],
    pub alliance: Option<Alliance>,
    pub source: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct Piece {
    pub name: String,
    pub radius: f64,
    pub mass_kg: f64,
    pub color: String,
    pub drag: f64,
    pub bounce: f64,
    pub note: Option<String>,
    pub source: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct Goal {
    pub name: String,
    pub alliance: Alliance,
    pub at: [f64; 2],
    /// Between opposite sides of the opening
    pub across: f64,
    pub rim: f64,
    /// Where a piece is inside: distance between opposite sides, and the height of its middle
    pub neck: [f64; 2],
    /// Between the goal and the exit
    pub delay_s: f64,
    /// Middle of the exits, and the direction away from the goal
    pub exit: [f64; 3],
    pub out: f64,
    pub spread: f64,
    pub exits: u32,
    pub exit_speed: f64,
    pub points: [i64; 2],
    pub source: String,
}

/// Where a person gives pieces to the robots
#[derive(Clone, Debug, Serialize)]
pub struct Feeder {
    pub name: String,
    pub alliance: Alliance,
    /// Middle of the opening
    pub at: [f64; 3],
    /// Direction into the field
    pub yaw: f64,
    pub width: f64,
    pub holds: usize,
    pub start: usize,
    pub speed: f64,
    pub slope: f64,
    /// Width and heights of the opening that takes pieces back
    pub takes: Option<(f64, [f64; 2])>,
    pub source: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct Rung {
    pub name: String,
    pub z: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct Level {
    pub name: String,
    /// The bumpers are above this height; without it the robot only leaves the floor
    pub above: Option<f64>,
    pub auto: i64,
    pub teleop: i64,
}

#[derive(Clone, Debug, Serialize)]
pub struct Climb {
    pub alliance: Alliance,
    pub at: [f64; 2],
    pub width: f64,
    pub rungs: Vec<Rung>,
    pub levels: Vec<Level>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Phase {
    pub name: String,
    pub seconds: f64,
    pub auto: bool,
    pub disabled: bool,
    /// The goal of this alliance gives no points: "first" had more points in autonomous, "second" is the other one
    pub off: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Tag {
    pub id: u32,
    pub at: [f64; 3],
    pub yaw: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct Start {
    pub name: String,
    pub at: [f64; 2],
    pub yaw: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct Field {
    pub id: String,
    pub name: String,
    pub season: Option<u16>,
    pub sources: Value,
    pub about: String,
    pub size: [f64; 2],
    /// Heights of the long sides and of the ends, and of the part of the ends that is not clear
    pub rails: [f64; 3],
    pub solids: Vec<Solid>,
    pub tapes: Vec<Tape>,
    pub piece: Option<Piece>,
    /// Pieces on the floor at the start
    pub pieces: Vec<[f64; 2]>,
    /// Most pieces that a robot can have at the start
    pub preload: usize,
    pub goals: Vec<Goal>,
    pub feeders: Vec<Feeder>,
    pub climbs: Vec<Climb>,
    pub phases: Vec<Phase>,
    /// Points count this long after a change of the phase
    pub grace_s: f64,
    /// Depth of the alliance zone from the wall
    pub zone: Option<f64>,
    /// Shots from outside the own zone break this rule
    pub zone_rule: Option<String>,
    pub tags: Vec<Tag>,
    pub tag_size: f64,
    pub starts: Vec<Start>,
}

fn n(v: &Value) -> f64 {
    v.as_f64().unwrap_or(0.0) * INCH
}

fn text(v: &Value) -> Option<String> {
    v.as_str().map(Into::into)
}

fn list(v: &Value) -> impl Iterator<Item = &Value> {
    v.as_array().into_iter().flatten()
}

fn three(v: &Value) -> [f64; 3] {
    [n(&v[0]), n(&v[1]), n(&v[2])]
}

/// The file of a field
pub fn file(id: &str) -> Option<Value> {
    FILES.iter().map(|f| serde_json::from_str::<Value>(f).expect("a field file is wrong")).find(|v| v["id"] == id)
}

pub fn all() -> Vec<Field> {
    FILES.iter().map(|f| Field::read(&serde_json::from_str(f).expect("a field file is wrong"))).collect()
}

/// The field of a season, or the practice field
pub fn of_season(year: Option<u16>) -> Field {
    let mut all = all();
    let at = all.iter().position(|f| f.season.is_some() && f.season == year).unwrap_or(all.len() - 1);
    all.swap_remove(at)
}

impl Field {
    pub fn read(v: &Value) -> Field {
        let size = [n(&v["size"][0]), n(&v["size"][1])];
        // Blue as in the file; red turned about the middle of the field
        let sides = |once: &Value| if once.as_bool() == Some(true) { vec![None] } else { vec![Some(Alliance::Blue), Some(Alliance::Red)] };
        let turn = |a: Option<Alliance>, x: f64, y: f64| if a == Some(Alliance::Red) { [size[0] - x, size[1] - y] } else { [x, y] };
        let yaw = |a: Option<Alliance>| if a == Some(Alliance::Red) { std::f64::consts::PI } else { 0.0 };
        const BOTH: [Alliance; 2] = [Alliance::Blue, Alliance::Red];

        let mut solids = vec![];
        for e in list(&v["elements"]) {
            let shape = if e["box"].is_array() {
                Shape::Box(three(&e["box"]))
            } else if e["profile"].is_array() {
                Shape::Profile(list(&e["profile"]).map(|p| [n(&p[0]), n(&p[1])]).collect(), n(&e["width"]))
            } else if e["hex"].is_array() {
                Shape::Hex([n(&e["hex"][0]), n(&e["hex"][1])])
            } else if e["funnel"].is_array() {
                Shape::Funnel(three(&e["funnel"]))
            } else if e["hull"].is_array() {
                Shape::Hull(list(&e["hull"]).map(three).collect())
            } else if e["bar"].is_array() {
                Shape::Bar([three(&e["bar"][0]), three(&e["bar"][1])], n(&e["bar"][2]))
            } else {
                Shape::Rung([n(&e["rung"][0]), n(&e["rung"][1])])
            };
            let [x, y, z] = three(&e["at"]);
            for a in sides(&e["once"]) {
                for y in if e["both"].as_bool() == Some(true) { vec![y, size[1] - y] } else { vec![y] } {
                    let [x, y] = turn(a, x, y);
                    solids.push(Solid {
                        name: text(&e["name"]).unwrap_or_default(), shape: shape.clone(), at: [x, y, z], yaw: yaw(a), alliance: a, color: text(&e["color"]),
                        look: text(&e["look"]), climb: e["climb"].as_bool() == Some(true), source: text(&e["source"]).unwrap_or_default(), note: text(&e["note"]),
                    });
                }
            }
        }
        let mut tapes = vec![];
        for l in list(&v["lines"]) {
            for a in sides(&l["once"]) {
                let at = turn(a, n(&l["at"][0]), n(&l["at"][1]));
                tapes.push(Tape { name: text(&l["name"]).unwrap_or_default(), at, size: [n(&l["size"][0]), n(&l["size"][1])], alliance: a, source: text(&l["source"]).unwrap_or_default() });
            }
        }
        let p = &v["piece"];
        let piece = p.is_object().then(|| Piece {
            name: text(&p["name"]).unwrap_or_default(), radius: n(&p["diameter"]) / 2.0,
            mass_kg: (p["mass_lb"][0].as_f64().unwrap_or(0.5) + p["mass_lb"][1].as_f64().unwrap_or(0.5)) / 2.0 * POUND,
            color: text(&p["color"]).unwrap_or_else(|| "#e0a72e".into()), drag: p["drag"].as_f64().unwrap_or(0.5), bounce: p["bounce"].as_f64().unwrap_or(0.4),
            note: text(&p["note"]), source: text(&p["source"]).unwrap_or_default(),
        });
        let mut pieces = vec![];
        for g in list(&v["staging"]) {
            let (nx, ny) = (g["count"][0].as_u64().unwrap_or(0), g["count"][1].as_u64().unwrap_or(0));
            let (w, h) = (n(&g["area"][0]) / nx.max(1) as f64, n(&g["area"][1]) / ny.max(1) as f64);
            for a in sides(&g["once"]) {
                for i in 0..nx * ny {
                    let (ix, iy) = ((i / ny) as f64, (i % ny) as f64);
                    let x = n(&g["at"][0]) + (ix - (nx - 1) as f64 / 2.0) * w;
                    let y = n(&g["at"][1]) + (iy - (ny - 1) as f64 / 2.0) * h;
                    pieces.push(turn(a, x, y));
                }
            }
        }
        let goals = list(&v["goals"])
            .flat_map(|g| {
                BOTH.map(|a| {
                    let x = &g["exits"];
                    let [ex, ey] = turn(Some(a), n(&x["at"][0]), n(&x["at"][1]));
                    Goal {
                        name: text(&g["name"]).unwrap_or_default(), alliance: a, at: turn(Some(a), n(&g["at"][0]), n(&g["at"][1])), across: n(&g["across"]),
                        rim: n(&g["rim"]), neck: if g["neck"].is_array() { [n(&g["neck"][0]), n(&g["neck"][1])] } else { [n(&g["across"]), n(&g["rim"])] }, delay_s: g["delay_s"].as_f64().unwrap_or(1.0), exit: [ex, ey, n(&x["z"])], out: yaw(Some(a)), spread: n(&x["spread"]),
                        exits: x["count"].as_u64().unwrap_or(1).max(1) as u32, exit_speed: x["speed"].as_f64().unwrap_or(1.0),
                        points: [g["points"]["active"].as_i64().unwrap_or(1), g["points"]["inactive"].as_i64().unwrap_or(0)], source: text(&g["source"]).unwrap_or_default(),
                    }
                })
            })
            .collect();
        let feeders = list(&v["feeders"])
            .flat_map(|f| {
                BOTH.map(|a| {
                    let [x, y] = turn(Some(a), n(&f["at"][0]), n(&f["at"][1]));
                    let t = &f["takes"];
                    Feeder {
                        name: text(&f["name"]).unwrap_or_default(), alliance: a, at: [x, y, (n(&f["z"][0]) + n(&f["z"][1])) / 2.0], yaw: yaw(Some(a)), width: n(&f["width"]),
                        holds: f["holds"].as_u64().unwrap_or(0) as usize, start: f["start"].as_u64().unwrap_or(0) as usize, speed: f["speed"].as_f64().unwrap_or(1.0),
                        slope: f["slope_deg"].as_f64().unwrap_or(0.0).to_radians(), takes: t.is_object().then(|| (n(&t["width"]), [n(&t["z"][0]), n(&t["z"][1])])),
                        source: text(&f["source"]).unwrap_or_default(),
                    }
                })
            })
            .collect();
        let c = &v["climb"];
        let climbs = if !c.is_object() { vec![] } else {
            BOTH.map(|a| Climb {
                alliance: a, at: turn(Some(a), n(&c["at"][0]), n(&c["at"][1])), width: n(&c["width"]),
                rungs: list(&c["rungs"]).map(|r| Rung { name: text(&r["name"]).unwrap_or_default(), z: n(&r["z"]) }).collect(),
                levels: list(&c["levels"]).map(|l| Level {
                    name: text(&l["name"]).unwrap_or_default(), above: l["above"].as_f64().map(|v| v * INCH), auto: l["auto"].as_i64().unwrap_or(0), teleop: l["teleop"].as_i64().unwrap_or(0),
                }).collect(),
            }).into()
        };
        let starts = BOTH.iter().flat_map(|a| list(&v["starts"]).map(move |s| {
            Start { name: text(&s["name"]).unwrap_or_default(), at: turn(Some(*a), n(&s["at"][0]), n(&s["at"][1])), yaw: s["yaw"].as_f64().unwrap_or(0.0).to_radians() + yaw(Some(*a)) }
        })).collect();
        Field {
            id: text(&v["id"]).unwrap_or_default(), name: text(&v["name"]).unwrap_or_default(), season: v["season"].as_u64().map(|y| y as u16), sources: v["sources"].clone(),
            about: text(&v["about"]).unwrap_or_default(), size, rails: ["side", "end", "solid_end"].map(|k| n(&v["rails"][k])), solids, tapes, piece, pieces,
            preload: v["preload"]["count"].as_u64().unwrap_or(0) as usize, goals, feeders, climbs,
            phases: list(&v["match"]["phases"]).filter_map(|p| serde_json::from_value(p.clone()).ok()).collect(), grace_s: v["match"]["grace_s"].as_f64().unwrap_or(0.0),
            zone: v["zone"]["depth"].as_f64().map(|d| d * INCH), zone_rule: text(&v["shoot_from_zone"]["rule"]),
            tags: list(&v["tags"]["list"]).map(|t| Tag { id: t[0].as_u64().unwrap_or(0) as u32, at: [n(&t[1]), n(&t[2]), n(&t[3])], yaw: t[4].as_f64().unwrap_or(0.0).to_radians() }).collect(),
            tag_size: n(&v["tags"]["size"]), starts,
        }
    }

    /// The start with this number for an alliance
    pub fn start(&self, alliance: Alliance, number: usize) -> Start {
        let each = self.starts.len() / 2;
        self.starts.get(alliance.index() * each + number.min(each.saturating_sub(1))).cloned().unwrap_or(Start { name: String::new(), at: [2.0, self.size[1] / 2.0], yaw: 0.0 })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rebuilt() -> Field {
        of_season(Some(2026))
    }

    #[test]
    fn the_field_of_2026_has_the_official_numbers() {
        let f = rebuilt();
        assert!((f.size[0] - 16.541).abs() < 1e-3 && (f.size[1] - 8.069).abs() < 1e-3);
        // 504 pieces: 360 in the middle, 24 in each depot, 24 in each chute, 48 in six robots
        assert_eq!(f.pieces.len() + f.feeders.iter().map(|f| f.start).sum::<usize>() + 6 * f.preload, 504);
        assert_eq!(f.tags.len(), 32);
        assert_eq!(f.phases.iter().map(|p| p.seconds).sum::<f64>(), 20.0 + 3.0 + 140.0);
        assert!(f.solids.iter().all(|s| !s.source.is_empty()), "every element has a source");
        for name in ["Hub", "Bump", "Trench arm", "Tower upright", "High rung", "Depot front"] {
            assert!(f.solids.iter().any(|s| s.name == name), "{name}");
        }
    }

    #[test]
    fn the_official_places_of_the_tags_agree_with_the_elements() {
        let f = rebuilt();
        let tag = |id| f.tags.iter().find(|t| t.id == id).unwrap().at;
        for g in &f.goals {
            // Tags 26 and 10 are in the middle of the outer sides of the hubs, 23.77 in from its middle
            let t = tag(if g.alliance == Alliance::Blue { 26 } else { 10 });
            assert!((t[1] - g.at[1]).abs() < 0.001 && ((t[0] - g.at[0]).abs() - 23.77 * INCH).abs() < 0.001, "{t:?} {:?}", g.at);
        }
        for c in &f.climbs {
            assert!((tag(if c.alliance == Alliance::Blue { 31 } else { 15 })[1] - c.at[1]).abs() < 0.001);
        }
        for p in &f.feeders {
            assert!((tag(if p.alliance == Alliance::Blue { 29 } else { 13 })[1] - p.at[1]).abs() < 0.001);
        }
        // The tags of the trenches are above the middle of the opening: 25.37 in from the guardrail
        let arm = f.solids.iter().find(|s| s.name == "Trench arm" && s.alliance == Some(Alliance::Blue)).unwrap();
        assert!((tag(17)[0] - arm.at[0]).abs() < 2.0 * INCH);
    }

    #[test]
    fn a_robot_can_go_between_the_hub_and_the_guardrail() {
        let f = rebuilt();
        // Hub, bump, side of the trench and opening fill the half width of the field exactly
        assert!((23.5 + 73.0 + 12.0 + 50.34 - f.size[1] / INCH / 2.0).abs() < 0.01);
    }

    #[test]
    fn a_season_without_a_field_uses_the_practice_field() {
        for year in [None, Some(2019)] {
            let f = of_season(year);
            assert!(f.id == "practice" && f.phases.is_empty() && !f.pieces.is_empty());
        }
    }
}
