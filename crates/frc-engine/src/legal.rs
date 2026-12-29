//! Rules about the size, the bumpers and the motors of a robot, for the drawing and for every saved pose.
//!
//! The numbers come from [`crate::season`]. A thing that the drawing does not show is unknown, never a pass.

use crate::Library;
use crate::checks::{Extent, Finding, Level, P, Reach, at_least, compare, finding, hull, outside};
use crate::mass::{MassReport, mass_of};
use crate::scene::{Aside, Origin, Scene};
use crate::season::{Limit, Season, Volume};
use frc_geometry::Body;
use frc_model::{Document, FeatureKind, Id, MechanismKind, Transform};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

/// Typed facts of the robot: `bumper_kg`, `drive_motors`, `motors`, `servos`
pub const FACTS: &str = "facts";
/// A shorter side of the frame is a chamfer or a round corner
const SIDE: f64 = 100.0;

/// Positions of joints with a name, for example "Shoot"
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Position {
    pub name: String,
    pub values: HashMap<Id, f64>,
    /// The robot starts the match like this
    pub start: bool,
}

/// The poses that the project keeps
pub fn positions(document: &Document) -> Vec<Position> {
    let one = |p: &Value| {
        let values = p["values"].as_object()?.iter().filter_map(|(id, v)| Some((id.parse().ok()?, v.as_f64().filter(|v| v.is_finite())?))).collect();
        Some(Position { name: p["name"].as_str()?.to_owned(), values, start: p["start"] == true })
    };
    document.extra.get("poses").and_then(|p| p.as_array()).into_iter().flatten().filter_map(one).collect()
}

/// A straight side of the frame
struct Side {
    from: P,
    way: P,
    length: f64,
}

/// The long sides of an outline. Each edge of a round frame is a side, like in the manual.
fn sides(frame: &[P]) -> Vec<Side> {
    let all: Vec<Side> = (0..frame.len()).filter_map(|i| {
        let (a, b) = (frame[i], frame[(i + 1) % frame.len()]);
        let length = (b[0] - a[0]).hypot(b[1] - a[1]);
        (length > 0.0).then(|| Side { from: a, way: [(b[0] - a[0]) / length, (b[1] - a[1]) / length], length })
    }).collect();
    if all.iter().any(|s| s.length >= SIDE) { all.into_iter().filter(|s| s.length >= SIDE).collect() } else { all }
}

impl Side {
    /// Distance outside the line of this side, and the place along it
    fn at(&self, p: P) -> (f64, f64) {
        let v = [p[0] - self.from[0], p[1] - self.from[1]];
        (v[0] * self.way[1] - v[1] * self.way[0], v[0] * self.way[0] + v[1] * self.way[1])
    }
}

/// The side of the frame that a point is over, and if it is beside that side
fn over(sides: &[Side], p: P, small: f64) -> Option<(usize, bool)> {
    let places: Vec<(usize, f64, f64)> = sides.iter().enumerate().map(|(n, s)| (n, s.at(p).0, s.at(p).1)).filter(|s| s.1 > 0.0).collect();
    let within = places.iter().filter(|s| (-small..=sides[s.0].length + small).contains(&s.2)).min_by(|a, b| a.1.total_cmp(&b.1));
    within.map(|s| (s.0, false)).or_else(|| places.iter().max_by(|a, b| a.1.total_cmp(&b.1)).map(|s| (s.0, true)))
}

/// The robot with its joints in one position
#[derive(Clone, Debug, Default)]
struct Posed {
    name: String,
    height: f64,
    outside: f64,
    /// Sides of the frame with something over them
    over: BTreeSet<usize>,
    beside: bool,
    items: Vec<Id>,
    /// Outline from above
    outline: Vec<P>,
}

pub struct Rules<'a> {
    pub document: &'a Document,
    pub library: &'a Library,
    pub scene: &'a Scene,
    pub bodies: &'a [Option<Arc<Body>>],
    pub season: &'a Season,
    pub mass: &'a MassReport,
    pub extent: &'a Extent,
}

impl Rules<'_> {
    fn fact(&self, key: &str) -> Option<f64> {
        self.document.extra.get(FACTS)?[key].as_f64().filter(|v| v.is_finite() && *v >= 0.0)
    }

    /// What may stand out of the frame
    fn small(&self) -> f64 {
        self.season.start_overhang.as_ref().map_or(crate::checks::SMALL_PART, Limit::metric)
    }

    /// Sizes for each list of places
    fn posed(&self, all: Vec<(String, Vec<Transform>)>) -> Vec<Posed> {
        let (floor, frame) = (self.extent.low[2], &self.extent.frame);
        let (sides, small) = (sides(frame), self.small());
        let points: Vec<Option<Vec<[f64; 3]>>> = self.bodies.iter().map(|b| b.as_ref().map(|b| b.rough().0.iter().map(|p| p.map(f64::from)).collect())).collect();
        // Parts that no joint moves are the same in each pose
        let mut fixed: Option<Posed> = None;
        let add = |out: &mut Posed, places: &[Transform], moving: bool| {
            for (leaf, t) in self.scene.leaves.iter().zip(places).filter(|(l, _)| l.moving == moving && l.aside.is_none()) {
                let Some(points) = &points[leaf.shape] else { continue };
                let mut far = 0.0;
                let mut flat: Vec<P> = Vec::with_capacity(points.len());
                for p in points {
                    let p = t.point(*p);
                    out.height = out.height.max(p[2] - floor);
                    flat.push([p[0], p[1]]);
                }
                if frame.len() > 2 {
                    // The outline of an item is farthest where the item is
                    let ring = hull(flat);
                    for p in &ring {
                        let d = outside(frame, *p);
                        far = f64::max(far, d);
                        if d > small && let Some((n, beside)) = over(&sides, *p, small) {
                            out.over.insert(n);
                            out.beside |= beside;
                        }
                    }
                    out.outside = out.outside.max(far);
                    if far > small {
                        out.items.extend(leaf.path.last());
                    }
                } else {
                    out.outline.extend(hull(flat));
                }
            }
        };
        all.into_iter().map(|(name, places)| {
            let still = fixed.get_or_insert_with(|| {
                let mut p = Posed::default();
                add(&mut p, &places, false);
                p
            });
            let mut p = Posed { name, ..still.clone() };
            add(&mut p, &places, true);
            p.outline = hull(std::mem::take(&mut p.outline));
            p
        }).collect()
    }

    /// Everything except the weight without bumpers and the wires
    pub fn check(&self, positions: &[Position], reach: Option<&Reach>) -> Vec<Finding> {
        let mut out = vec![];
        let mut all = vec![(String::new(), self.scene.leaves.iter().map(|l| l.transform).collect())];
        all.extend(positions.iter().map(|p| (p.name.clone(), Scene::places(self.document, &p.values))));
        let all = self.posed(all);
        let start = positions.iter().position(|p| p.start).map(|n| &all[n + 1]);
        self.sizes(&all, start, reach, &mut out);
        self.boxes(&all, start, reach, &mut out);
        self.bumpers(&mut out);
        self.motors(&mut out);
        out
    }

    fn sizes(&self, all: &[Posed], start: Option<&Posed>, reach: Option<&Reach>, out: &mut Vec<Finding>) {
        let s = self.season;
        // Without a start pose nobody knows if the drawing shows it
        let first = start.unwrap_or(&all[0]);
        let code = |known, other| if start.is_some() { known } else { other };
        out.extend(compare(code("start_height_pose", "start_height"), first.height, &s.start_height, "mm").map(|f| Finding { detail: first.name.clone(), ..f }));
        let framed = self.extent.frame.len() > 2;
        if framed && first.outside > self.small() {
            if let Some(limit) = &s.start_overhang {
                let level = if start.is_some() { Level::Error } else { Level::Warning };
                out.push(Finding {
                    rule: Some(limit.rule.clone()), value: Some(first.outside), limit: Some(limit.metric()), unit: "mm", items: first.items.clone(), detail: first.name.clone(),
                    ..finding(code("start_overhang_pose", "start_overhang"), level)
                });
            }
        } else if framed && start.is_some() {
            out.extend(compare("start_overhang_pose", first.outside, &s.start_overhang, "mm").map(|f| Finding { level: Level::Pass, ..f }));
        }
        // The worst pose gives the number, and the text names each pose that fails
        let worst = |code, value: fn(&Posed) -> f64, limit: &Option<Limit>| {
            let most = all.iter().max_by(|a, b| value(a).total_cmp(&value(b)))?;
            let f = compare(code, value(most), limit, "mm")?;
            let bad: Vec<&str> = all.iter().filter(|p| Some(value(p)) > f.limit && !p.name.is_empty()).map(|p| &*p.name).collect();
            Some((most, Finding { detail: if bad.is_empty() { most.name.clone() } else { bad.join(", ") }, ..f }))
        };
        out.extend(worst("height", |p| p.height, &s.height).map(|f| f.1));
        if !framed {
            return;
        }
        if all.iter().any(|p| p.outside > self.small()) {
            match worst("extension", |p| p.outside, &s.extension) {
                Some((p, f)) => out.push(Finding { items: p.items.clone(), ..f }),
                None => out.push(Finding { items: all[0].items.clone(), ..finding("extension", Level::Unknown) }),
            }
        }
        let Some(rule) = &s.one_direction else { return };
        let one = |code, level| Finding { rule: Some(rule.clone()), ..finding(code, level) };
        if let Some(p) = all.iter().find(|p| p.over.len() > 1) {
            let names: Vec<&str> = all.iter().filter(|p| p.over.len() > 1 && !p.name.is_empty()).map(|p| &*p.name).collect();
            out.push(Finding { value: Some(p.over.len() as f64), limit: Some(1.0), items: p.items.clone(), detail: names.join(", "), ..one("directions", Level::Error) });
        } else if let Some(names) = reach.map(|r| &r.different).filter(|n| !n.is_empty()) {
            out.push(Finding { detail: names.join(", "), ..one("directions_possible", Level::Warning) });
        } else if all.iter().any(|p| !p.over.is_empty()) {
            out.push(Finding { value: Some(1.0), limit: Some(1.0), ..one("directions", Level::Pass) });
        }
        if let Some(p) = all.iter().find(|p| p.beside) {
            out.push(Finding { items: p.items.clone(), detail: p.name.clone(), ..one("beside_side", Level::Warning) });
        }
    }

    /// Boxes of FTC, turned as it is best for the robot
    fn boxes(&self, all: &[Posed], start: Option<&Posed>, reach: Option<&Reach>, out: &mut Vec<Finding>) {
        let of = |code, p: &Posed, v: &Volume| fit(code, &p.outline, p.height, v).map(|f| Finding { detail: p.name.clone(), ..f });
        if let Some(v) = &self.season.start_box {
            out.extend(of(if start.is_some() { "start_box_pose" } else { "start_box" }, start.unwrap_or(&all[0]), v));
        }
        let Some(v) = &self.season.match_box else { return };
        // The limit is the same for each, so the greatest value is the worst
        let worst = all.iter().filter_map(|p| of("match_box", p, v)).max_by(|a, b| (a.level == Level::Error).cmp(&(b.level == Level::Error)).then(a.value.partial_cmp(&b.value).unwrap_or(std::cmp::Ordering::Equal)));
        out.extend(worst);
        if let Some(r) = reach {
            let mut outline = all[0].outline.clone();
            outline.extend(&r.around);
            out.extend(fit("match_box_reach", &hull(outline), r.height, v).map(|f| Finding { level: if f.level == Level::Error { Level::Warning } else { f.level }, ..f }));
        }
    }

    fn bumpers(&self, out: &mut Vec<Finding>) {
        let s = self.season;
        let leaves: Vec<usize> = (0..self.scene.leaves.len()).filter(|n| self.scene.leaves[*n].aside == Some(Aside::Bumper)).collect();
        let ids = |list: &[usize]| list.iter().filter_map(|n| self.scene.leaves[*n].path.last().copied()).collect::<Vec<Id>>();
        if let Some(limit) = &s.weight_with_bumpers {
            let known: Vec<Option<f64>> = leaves.iter().map(|n| {
                let shape = self.scene.leaves[*n].shape;
                mass_of(&self.scene.shapes[shape].origin, self.bodies[shape].as_deref(), self.document, self.library)
            }).collect();
            let typed = self.fact("bumper_kg");
            let robot = self.mass.mass_without_battery_kg;
            let drawn: f64 = known.iter().flatten().sum();
            let sum = robot + typed.unwrap_or(drawn);
            let f = compare("weight_bumpers", sum, &Some(limit.clone()), "kg").expect("there is a limit");
            let missing: Vec<usize> = leaves.iter().zip(&known).filter(|k| k.1.is_none()).map(|k| *k.0).collect();
            let rest = self.mass.unknown.iter().any(|id| !leaves.iter().any(|n| self.scene.leaves[*n].path.last() == Some(id)));
            out.push(if f.level == Level::Error || typed.is_some() && !rest {
                f
            } else if typed.is_none() && (leaves.is_empty() || !missing.is_empty()) {
                Finding { level: Level::Unknown, code: "bumper_weight_unknown", items: ids(&missing), ..f }
            } else if rest {
                Finding { level: Level::Unknown, code: "weight_bumpers_incomplete", ..f }
            } else {
                f
            });
        }
        if leaves.is_empty() {
            if let Some(rule) = &s.bumper_sides {
                out.push(Finding { rule: Some(rule.clone()), ..finding("no_bumpers", Level::Unknown) });
            }
            return;
        }
        let sides = sides(&self.extent.frame);
        if self.extent.frame.len() < 3 || sides.is_empty() {
            return;
        }
        // Place of each bumper item: its side, how far out it starts and ends, its heights and its length
        struct Item { leaf: usize, side: usize, out: [f64; 2], high: [f64; 2], long: f64 }
        let floor = self.extent.low[2];
        let mut farthest: f64 = 0.0;
        let items: Vec<Item> = leaves.iter().flat_map(|n| {
            let leaf = &self.scene.leaves[*n];
            let points: Vec<[f64; 3]> = self.bodies[leaf.shape].iter().flat_map(|b| b.rough().0).map(|p| leaf.transform.point(p.map(f64::from))).collect();
            // Square to each side; a corner between two bumpers is farther from the corner of the frame, and that is legal
            farthest = points.iter().flat_map(|p| sides.iter().map(|s| s.at([p[0], p[1]]).0)).fold(farthest, f64::max);
            // One body can be a bumper for more than one side
            sides.iter().enumerate().filter_map(|(side, s)| {
                let near: Vec<([f64; 3], f64, f64)> = points.iter().map(|p| (*p, s.at([p[0], p[1]]))).filter(|p| p.1.0 > -3.0).map(|(p, (d, along))| (p, d, along)).collect();
                let range = |f: &dyn Fn(&([f64; 3], f64, f64)) -> f64| near.iter().map(f).fold([f64::MAX, f64::MIN], |[l, h], v| [l.min(v), h.max(v)]);
                let along = range(&|p| p.2);
                (near.len() > 2).then(|| Item { leaf: *n, side, out: range(&|p| p.1), high: range(&|p| p.0[2] - floor), long: along[1].min(s.length) - along[0].max(0.0) })
            }).collect::<Vec<_>>()
        }).collect();
        // Screws, numbers and the fabric are thin
        let solid: Vec<&Item> = items.iter().filter(|i| i.long >= SIDE.min(sides[i.side].length * 0.5) && i.out[1] - i.out[0] >= 10.0 && i.high[1] - i.high[0] >= 25.0).collect();
        // The error of 0.1 mm is less than anybody can measure on foam
        let round = |v: f64| (v * 10.0).round() / 10.0;
        out.extend(compare("bumper_out", round(farthest), &s.bumper_out, "mm").map(|f| Finding { level: if f.level == Level::Error { f.level } else { Level::Pass }, ..f }));
        let bare: Vec<usize> = (0..sides.len()).filter(|n| !solid.iter().any(|i| i.side == *n)).collect();
        if let (Some(rule), false) = (&s.bumper_sides, bare.is_empty()) {
            out.push(Finding { rule: Some(rule.clone()), value: Some(bare.len() as f64), ..finding("bumper_side_missing", Level::Error) });
        }
        if solid.is_empty() {
            return;
        }
        let lowest = |f: &dyn Fn(&Item) -> f64| solid.iter().map(|i| (f(i), i.leaf)).min_by(|a, b| a.0.total_cmp(&b.0)).expect("there is a solid item");
        let (tall, leaf) = lowest(&|i| i.high[1] - i.high[0]);
        out.extend(at_least("bumper_height", round(tall), &s.bumper_height, "mm").map(|f| Finding { items: ids(&[leaf]), ..f }));
        // The outer one of two layers is the padding
        let mut depth: Option<(f64, usize)> = None;
        let mut single = false;
        for n in (0..sides.len()).filter(|n| !bare.contains(n)) {
            let layers: Vec<&&Item> = solid.iter().filter(|i| i.side == n).collect();
            let Some(outer) = layers.iter().max_by(|a, b| a.out[1].total_cmp(&b.out[1])) else { continue };
            single |= !layers.iter().any(|i| i.out[1] < outer.out[1] - 10.0);
            let d = outer.out[1] - outer.out[0].max(0.0);
            depth = depth.filter(|x| x.0 <= d).or(Some((d, outer.leaf)));
        }
        if let Some((d, leaf)) = depth {
            out.extend(at_least("bumper_depth", round(d), &s.bumper_depth, "mm").map(|f| Finding {
                // One body for padding and backing does not show how much is padding
                level: if single && f.level == Level::Pass { Level::Unknown } else { f.level }, code: if single && f.level == Level::Pass { "bumper_layers" } else { f.code }, items: ids(&[leaf]), ..f
            }));
        }
        if let Some([low, high]) = s.zone() {
            let below = solid.iter().map(|i| i.high[0]).fold(f64::MIN, f64::max);
            let above = solid.iter().map(|i| i.high[1]).fold(f64::MAX, f64::min);
            let base = Finding { rule: s.bumper_zone_rule.clone(), unit: "mm", ..finding("bumper_low", Level::Pass) };
            let ok = |good| if good { Level::Pass } else { Level::Error };
            out.push(Finding { value: Some(below), limit: Some(low), level: ok(below <= low + 0.1), ..base.clone() });
            out.push(Finding { code: "bumper_high", value: Some(above), limit: Some(high), level: ok(above >= high - 0.1), ..base });
        }
        if s.number_height.is_some() {
            // Digits of the maker of bumpers; the drawing of another program has only shapes
            let mut digits: Option<f64> = None;
            let mut places = BTreeSet::new();
            for i in &items {
                let Origin::Part(id) = &self.scene.shapes[self.scene.leaves[i.leaf].shape].origin else { continue };
                let texts = self.document.part(*id).into_iter().flat_map(|p| &p.features).filter(|f| f.enabled);
                for h in texts.filter_map(|f| if let FeatureKind::Text { height, text, .. } = &f.kind { text.chars().any(|c| c.is_ascii_digit()).then_some(*height) } else { None }) {
                    if i.long < h { continue; }
                    digits = Some(digits.map_or(h, |d| d.min(h)));
                    places.insert(i.side);
                }
            }
            match digits {
                None => out.push(Finding { rule: s.number_height.as_ref().map(|l| l.rule.clone()), ..finding("bumper_no_number", Level::Unknown) }),
                Some(h) => {
                    let few = places.len() < 3;
                    let f = at_least("bumper_number", h, &s.number_height, "mm").expect("there is a limit");
                    out.push(if few { Finding { code: "bumper_few_numbers", level: Level::Error, value: Some(places.len() as f64), limit: Some(3.0), unit: "", ..f } } else { f });
                }
            }
        }
    }

    fn motors(&self, out: &mut Vec<Finding>) {
        let s = self.season;
        let drives = self.document.mechanisms.iter().filter(|m| matches!(m.kind, MechanismKind::Drivetrain { .. }));
        let count = |f: Finding| Finding { level: if f.level == Level::Warning { Level::Pass } else { f.level }, ..f };
        // Motors in the drawing, by the key of the component; the ones inside a swerve module are only in the mechanism
        let mut used: BTreeMap<String, Vec<Id>> = BTreeMap::new();
        let (mut motors, mut servos, mut modules) = (0u32, 0u32, 0u32);
        for leaf in self.scene.leaves.iter().filter(|l| l.aside.is_none()) {
            let Origin::Component(key) = &self.scene.shapes[leaf.shape].origin else { continue };
            let Some(c) = self.library.get(key) else { continue };
            let servo = c.specs.get("actuatorType").is_some_and(|v| v == "servo");
            match &*c.category {
                "motor" if servo => servos += 1,
                "motor" => {
                    motors += 1;
                    used.entry(key.clone()).or_default().extend(leaf.path.last());
                }
                "swerve_module" => modules += 1,
                _ => {}
            }
        }
        for m in &self.document.mechanisms {
            used.entry(m.motor.clone()).or_default();
        }
        let named: u32 = drives.map(|m| m.motors).sum();
        let drive = self.fact("drive_motors").or((named > 0).then_some(f64::from(named))).or((modules > 0).then_some(f64::from(modules)));
        match drive {
            Some(n) => out.extend(compare("drive_motors", n, &s.drive_motors, "").map(count)),
            None if motors > 0 && s.drive_motors.is_some() => {
                out.push(Finding { rule: s.drive_motors.as_ref().map(|l| l.rule.clone()), limit: s.drive_motors.as_ref().map(|l| l.value), ..finding("drive_motors_unknown", Level::Unknown) });
            }
            None => {}
        }
        let planned: u32 = self.document.mechanisms.iter().map(|m| m.motors).sum();
        let motors = self.fact("motors").unwrap_or(f64::from(motors.max(planned)));
        let servos = self.fact("servos").unwrap_or(f64::from(servos));
        out.extend(compare("motors_most", motors, &s.motors_most, "").map(count));
        out.extend(compare("servos_most", servos, &s.servos_most, "").map(count));
        if s.motors.is_empty() || used.is_empty() {
            return;
        }
        let known: Vec<_> = used.iter().filter_map(|(key, ids)| Some((self.library.get(key)?, ids))).collect();
        let other: Vec<_> = known.iter().filter(|(c, _)| s.listed(c.part_number.as_deref(), &c.name).is_none()).collect();
        let base = |code, level| Finding { rule: s.motor_rule.clone(), ..finding(code, level) };
        if other.is_empty() {
            let names: BTreeSet<&str> = known.iter().filter_map(|(c, _)| Some(&*s.listed(c.part_number.as_deref(), &c.name)?.name)).collect();
            if !names.is_empty() {
                out.push(Finding { detail: names.into_iter().collect::<Vec<_>>().join(", "), ..base("motors_listed", Level::Pass) });
            }
        } else {
            let detail = other.iter().map(|(c, _)| &*c.name).collect::<Vec<_>>().join(", ");
            let items = other.iter().flat_map(|(_, ids)| ids.iter().copied()).collect();
            // In FRC another brushed motor is legal behind a small breaker
            let (code, level) = if s.motors_open { ("motor_not_listed", Level::Warning) } else { ("motor_illegal", Level::Error) };
            out.push(Finding { items, detail, ..base(code, level) });
        }
    }
}

/// The direction of the frame that is nearest the point, for the search of the reach
pub(crate) fn side_of(frame: &[P], p: P) -> Option<usize> {
    over(&sides(frame), p, crate::checks::SMALL_PART).map(|s| s.0)
}

/// Turns the outline so that it fits best, and gives the size that is nearest the limit or over it
fn fit(code: &'static str, outline: &[P], height: f64, v: &Volume) -> Option<Finding> {
    if outline.len() < 3 {
        return None;
    }
    let [l, w, h] = v.size_in.map(|v| v * 25.4);
    let limits = [l.max(w), l.min(w)];
    let angles = (0..outline.len()).map(|i| {
        let (a, b) = (outline[i], outline[(i + 1) % outline.len()]);
        (b[1] - a[1]).atan2(b[0] - a[0])
    });
    let part = |a: f64| {
        let range = |x: f64, y: f64| {
            let [low, high] = outline.iter().map(|p| p[0] * x + p[1] * y).fold([f64::MAX, f64::MIN], |[l, h], v| [l.min(v), h.max(v)]);
            high - low
        };
        let (a, b) = (range(a.cos(), a.sin()), range(-a.sin(), a.cos()));
        [(a.max(b), limits[0]), (a.min(b), limits[1])].into_iter().max_by(|x, y| (x.0 / x.1).total_cmp(&(y.0 / y.1))).expect("there are two sides")
    };
    let flat = std::iter::once(0.0).chain(angles).map(part).min_by(|x, y| (x.0 / x.1).total_cmp(&(y.0 / y.1)))?;
    let (value, limit) = if height / h > flat.0 / flat.1 { (height, h) } else { flat };
    // As exact as the maker of the tool for the size can be
    let value = (value * 100.0).round() / 100.0;
    compare(code, value, &Some(Limit { value: limit, unit: "mm".into(), rule: v.rule.clone() }), "mm")
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: [P; 4] = [[0.0, 0.0], [700.0, 0.0], [700.0, 600.0], [0.0, 600.0]];

    #[test]
    fn a_point_is_over_one_side_or_beside_it() {
        let s = sides(&FRAME);
        assert_eq!(over(&s, [800.0, 300.0], 6.35), Some((1, false)));
        assert_eq!(over(&s, [300.0, -40.0], 6.35), Some((0, false)));
        assert_eq!(over(&s, [900.0, 700.0], 6.35), Some((1, true)));
        assert_eq!(over(&s, [300.0, 300.0], 6.35), None);
        // A small chamfer is not a side
        let cut = [[20.0, 0.0], [680.0, 0.0], [700.0, 20.0], [700.0, 600.0], [0.0, 600.0], [0.0, 20.0]];
        assert_eq!(sides(&cut).len(), 4);
    }

    #[test]
    fn a_turned_robot_fits_the_box() {
        let v = Volume { size_in: [24.0, 18.0, 29.0], rule: "R105".into() };
        let turned = |deg: f64, w: f64, l: f64| -> Vec<P> {
            let (s, c) = deg.to_radians().sin_cos();
            hull([[0.0, 0.0], [w, 0.0], [w, l], [0.0, l]].map(|p: P| [c * p[0] - s * p[1], s * p[0] + c * p[1]]).to_vec())
        };
        let level = |deg, w, l, h| fit("x", &turned(deg, w, l), h, &v).unwrap().level;
        assert_eq!(level(0.0, 400.0, 580.0, 300.0), Level::Pass);
        assert_eq!(level(31.0, 580.0, 400.0, 300.0), Level::Pass);
        assert_eq!(level(31.0, 500.0, 500.0, 300.0), Level::Error);
        let f = fit("x", &turned(12.0, 400.0, 400.0), 740.0, &v).unwrap();
        assert_eq!((f.level, f.value, f.limit.map(f64::round)), (Level::Error, Some(740.0), Some(737.0)));
    }

    #[test]
    fn poses_are_read_from_the_project() {
        let mut d = Document::new("R");
        let id = Id::new();
        d.extra.insert("poses".into(), serde_json::json!([{ "id": "x", "name": "Up", "values": { id.to_string(): 45.0, "no id": 3 }, "start": true }, { "name": 5 }, { "name": "Down", "values": {} }]));
        let p = positions(&d);
        assert_eq!((p.len(), p[0].values[&id], p[0].values.len(), p[0].start, p[1].start), (2, 45.0, 1, true, false));
    }
}
