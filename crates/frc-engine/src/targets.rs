//! Places that a mechanism must reach: the official ones of the field, each with its section of the manual, and own ones.

use crate::checks::{Extent, extremes, outside};
use crate::motion::{Free, Joints, Link, moved};
use crate::works::Robot;
use frc_model::Id;
use frc_model::math::Vec3;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

pub const KEY: &str = "targets";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// The tool is between two heights
    Reach,
    /// The tool is above a height
    Over,
    /// The whole robot is below a height
    Under,
}

/// An own target, in millimetres above the floor
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Target {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    #[serde(default)]
    pub low: Option<f64>,
    #[serde(default)]
    pub high: Option<f64>,
    /// Least distance outside the frame
    #[serde(default)]
    pub out: f64,
    /// For official ones
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub section: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
}

#[derive(Deserialize)]
struct Official {
    id: String,
    name: String,
    kind: Kind,
    low_in: Option<f64>,
    high_in: Option<f64>,
    section: String,
    note: String,
}

#[derive(Deserialize)]
struct Year {
    year: u16,
    source: String,
    targets: Vec<Official>,
}

/// Places on the field of a season; empty when nobody read its manual for this
pub fn official(year: u16) -> Vec<Target> {
    let all: Vec<Year> = serde_json::from_str(include_str!("../../../data/seasons/targets.json")).expect("tested by `official_places_have_a_section`");
    let of = |y: Year| {
        let source = y.source;
        y.targets.into_iter().map(move |t| Target {
            id: t.id, name: t.name, kind: t.kind, low: t.low_in.map(|v| v * 25.4), high: t.high_in.map(|v| v * 25.4), out: 0.0, section: Some(t.section), note: Some(t.note), source: Some(source.clone()),
        })
    };
    all.into_iter().find(|y| y.year == year).map(of).into_iter().flatten().collect()
}

#[derive(Clone, Debug, Serialize)]
pub struct Answer {
    #[serde(flatten)]
    pub target: Target,
    pub reached: bool,
    /// Distance that is missing at the best position
    pub miss: f64,
    pub values: BTreeMap<Id, f64>,
    /// The item that gets there, and its point at this position
    pub path: Option<Vec<Id>>,
    pub item: Option<String>,
    pub point: Option<Vec3>,
}

/// One item with its joints
struct Tool {
    leaf: usize,
    links: Vec<Link>,
    points: Vec<Vec3>,
}

impl Tool {
    /// Missing distance and the point that is nearest to the target.
    /// `all` are the positions of all joints, see `Joints`
    fn miss(&self, t: &Target, all: &[f64], e: &Extent) -> (f64, Vec3) {
        let place = moved(&self.links, all);
        let (low, high) = (t.low.unwrap_or(f64::NEG_INFINITY), t.high.unwrap_or(f64::INFINITY));
        let mut best = (f64::INFINITY, [0.0; 3]);
        let (mut under, mut above) = (None::<Vec3>, None::<Vec3>);
        for p in &self.points {
            let p = place.point(*p);
            let z = p[2] - e.low[2];
            let side = if t.out > 0.0 { (t.out - outside(&e.frame, [p[0], p[1]])).max(0.0) } else { 0.0 };
            let gap = (low - z).max(z - high).max(0.0).hypot(side);
            if gap < best.0 {
                best = (gap, p);
            }
            if side == 0.0 {
                if z < low && under.is_none_or(|u| p[2] > u[2]) { under = Some(p) }
                if z > high && above.is_none_or(|u| p[2] < u[2]) { above = Some(p) }
            }
        }
        // A tall item covers the height between its points
        if let (true, Some(u), Some(a)) = (best.0 > 0.0, under, above) {
            let z = (low + high) / 2.0 + e.low[2];
            let k = (z - u[2]) / (a[2] - u[2]);
            best = (0.0, std::array::from_fn(|i| u[i] + (a[i] - u[i]) * k));
        }
        best
    }
}

/// Smallest value over the joints `used`: even positions first, then the best ones get better one joint after the other
fn smallest(free: &[Free], used: &[usize], now: &[f64], cost: impl Fn(&[f64]) -> f64) -> (f64, Vec<f64>) {
    let step = |n: usize| ((n * n + n + 41) as f64).sqrt().fract();
    let count = if used.len() == 1 { 180 } else { 400 };
    let mut starts = vec![(cost(now), now.to_vec())];
    for k in 0..=count {
        let mut v = now.to_vec();
        for (n, j) in used.iter().enumerate() {
            let part = if used.len() == 1 { k as f64 / count as f64 } else { (k as f64 * step(n)).fract() };
            v[*j] = free[*j].range[0] + (free[*j].range[1] - free[*j].range[0]) * part;
        }
        starts.push((cost(&v), v));
        if starts[starts.len() - 1].0 <= 0.0 {
            return starts.pop().expect("it was added");
        }
    }
    starts.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut best = starts[0].clone();
    for (mut value, mut at) in starts.into_iter().take(4) {
        let mut size = 0.1;
        while size > 1e-5 && value > 0.0 {
            let before = value;
            for j in used {
                let [low, high] = free[*j].range;
                for way in [size, -size] {
                    let mut next = at.clone();
                    next[*j] = (at[*j] + way * (high - low)).clamp(low, high);
                    let v = cost(&next);
                    if v < value {
                        (value, at) = (v, next);
                    }
                }
            }
            if before - value < 1e-9 {
                size /= 2.0;
            }
        }
        if value < best.0 {
            best = (value, at);
        }
    }
    best
}

/// All targets of the season and of the project
pub fn reach(robot: &Robot, values: &HashMap<Id, f64>, tool: Option<&[Id]>, extent: &Extent) -> Result<Vec<Answer>, String> {
    let mut all = robot.document.season.map(official).unwrap_or_default();
    if let Some(own) = robot.document.extra.get(KEY) {
        all.extend(serde_json::from_value::<Vec<Target>>(own.clone()).map_err(|e| format!("own targets: {e}"))?);
    }
    let (joints_of, _) = Joints::of(robot.document, values, None);
    let (free, now) = (&joints_of.free, joints_of.now());
    let mut shapes: HashMap<usize, Vec<Vec3>> = HashMap::new();
    let mut items = vec![];
    for leaf in robot.shown() {
        let Some(b) = robot.body(leaf) else { continue };
        let l = &robot.scene.leaves[leaf];
        let points = shapes.entry(l.shape).or_insert_with(|| extremes(&b.rough().0.iter().map(|p| p.map(f64::from)).collect::<Vec<_>>())).iter().map(|p| l.transform.point(*p)).collect();
        items.push(Tool { leaf, links: joints_of.links(&l.path), points });
    }
    let used = |tools: &[&Tool]| joints_of.used(tools.iter().flat_map(|t| &t.links));
    // Without a chosen tool, everything that moves; without joints, everything
    let chosen: Vec<&Tool> = match tool {
        Some(path) => items.iter().filter(|t| robot.scene.leaves[t.leaf].path.starts_with(path)).collect(),
        None if items.iter().any(|t| !t.links.is_empty()) => items.iter().filter(|t| !t.links.is_empty()).collect(),
        None => items.iter().collect(),
    };
    let named = |at: &[f64], used: &[usize]| used.iter().map(|j| (free[*j].id, at[*j])).collect::<BTreeMap<Id, f64>>();
    let answer = |t: Target| {
        if t.kind == Kind::Under {
            let every: Vec<&Tool> = items.iter().collect();
            let joints = used(&every);
            let top = |v: &[f64]| {
                let mut out = (f64::NEG_INFINITY, None);
                let all = joints_of.all(v);
                for i in &items {
                    let place = moved(&i.links, &all);
                    for p in &i.points {
                        let p = place.point(*p);
                        if p[2] - extent.low[2] > out.0 {
                            out = (p[2] - extent.low[2], Some((i.leaf, p)));
                        }
                    }
                }
                out
            };
            let limit = t.high.unwrap_or(f64::INFINITY);
            let (miss, at) = smallest(free, &joints, &now, |v| (top(v).0 - limit).max(0.0));
            let item = top(&at).1;
            return Answer {
                target: t, reached: miss < 0.05, miss, values: named(&at, &joints),
                path: item.map(|i| robot.path(i.0)), item: item.map(|i| robot.name(i.0).into()), point: item.map(|i| i.1),
            };
        }
        // Items with the same joints are one tool
        let mut groups: Vec<(Vec<usize>, Vec<&Tool>)> = vec![];
        for i in &chosen {
            let joints = used(&[i]);
            match groups.iter_mut().find(|g| g.0 == joints) {
                Some(g) => g.1.push(i),
                None => groups.push((joints, vec![i])),
            }
        }
        let mut best: Option<(f64, f64, Vec<f64>, Vec<usize>, usize, Vec3)> = None;
        for (joints, tools) in &groups {
            let nearest = |v: &[f64]| {
                let all = joints_of.all(v);
                tools.iter().map(|i| (i.miss(&t, &all, extent), i.leaf)).min_by(|a, b| a.0.0.total_cmp(&b.0.0)).expect("a group has an item")
            };
            let (miss, mut at) = smallest(free, joints, &now, |v| nearest(v).0.0);
            if miss <= 0.0 {
                // Not farther than needed
                let mut start = now.clone();
                if nearest(&start).0.0 <= 0.0 {
                    at = start.clone();
                }
                for _ in 0..20 {
                    let middle: Vec<f64> = start.iter().zip(&at).map(|(a, b)| (a + b) / 2.0).collect();
                    if nearest(&middle).0.0 <= 0.0 { at = middle } else { start = middle }
                }
            }
            let way = joints.iter().map(|j| ((at[*j] - now[*j]) / (free[*j].range[1] - free[*j].range[0])).abs()).sum::<f64>();
            let ((_, p), leaf) = nearest(&at);
            if best.as_ref().is_none_or(|b| (miss, way) < (b.0, b.1)) {
                best = Some((miss, way, at, joints.clone(), leaf, p));
            }
        }
        match best {
            None => Answer { target: t, reached: false, miss: f64::INFINITY, values: BTreeMap::new(), path: None, item: None, point: None },
            Some((miss, _, at, joints, leaf, p)) => Answer { target: t, reached: miss < 0.05, miss, values: named(&at, &joints), path: Some(robot.path(leaf)), item: Some(robot.name(leaf).into()), point: Some(p) },
        }
    };
    Ok(all.into_iter().map(answer).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn official_places_have_a_section() {
        let all = official(2026);
        assert_eq!(all.len(), 7);
        for t in &all {
            assert!(t.section.is_some() && t.source.as_deref().is_some_and(|s| s.starts_with("https://")) && t.low.is_none_or(|l| t.high.is_none_or(|h| l < h)), "{t:?}");
        }
        // The middle of the high rung is 1600.2 mm above the floor
        let high = all.iter().find(|t| t.id == "high_rung").unwrap();
        assert!(((high.low.unwrap() + high.high.unwrap()) / 2.0 - 63.0 * 25.4).abs() < 1e-9);
        assert!(official(2025).is_empty());
    }
}
