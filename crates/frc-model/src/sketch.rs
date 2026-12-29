//! Sketches: points, curves and constraints in a plane. The solver is `ezpz`; this file is the only place that knows it.
//!
//! The solved positions are stored, so a file can be shown without a solver. A changed dimension is solved again by the
//! command that changes it.

use crate::{Error, Result};
use ezpz::datatypes::inputs::{DatumCircle, DatumCircularArc, DatumDistance, DatumLineSegment, DatumPoint};
use ezpz::datatypes::AngleKind;
use ezpz::{Config, Constraint as Rule, ConstraintRequest, IdGenerator};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Point {
    pub id: u32,
    pub x: f64,
    pub y: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Curve {
    pub id: u32,
    #[serde(flatten)]
    pub kind: CurveKind,
    /// Helps to place other curves and gives no edge
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub construction: bool,
}

/// Curves refer to points by ID
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum CurveKind {
    Line { a: u32, b: u32 },
    /// Counter-clockwise from `a` to `b`
    Arc { center: u32, a: u32, b: u32 },
    Circle { center: u32, radius: f64 },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Constraint {
    pub id: u32,
    #[serde(flatten)]
    pub kind: ConstraintKind,
}

/// Letters `a`, `b` are points; `line`, `other`, `curve` are curves. Values are millimetres and degrees.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ConstraintKind {
    Fixed { a: u32, x: f64, y: f64 },
    Coincident { a: u32, b: u32 },
    Horizontal { line: u32 },
    Vertical { line: u32 },
    Parallel { line: u32, other: u32 },
    Perpendicular { line: u32, other: u32 },
    Angle { line: u32, other: u32, degrees: f64 },
    EqualLength { line: u32, other: u32 },
    EqualRadius { curve: u32, other: u32 },
    Length { line: u32, value: f64 },
    Distance { a: u32, b: u32, value: f64 },
    /// `b.x - a.x`
    DistanceX { a: u32, b: u32, value: f64 },
    /// `b.y - a.y`
    DistanceY { a: u32, b: u32, value: f64 },
    PointOnLine { a: u32, line: u32 },
    Midpoint { a: u32, line: u32 },
    Symmetric { a: u32, b: u32, line: u32 },
    Radius { curve: u32, value: f64 },
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Sketch {
    pub points: Vec<Point>,
    pub curves: Vec<Curve>,
    #[serde(default)]
    pub constraints: Vec<Constraint>,
}

/// What the solver knows about a sketch
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Freedom {
    /// Points and curves that can still move
    pub free: Vec<u32>,
}

/// One closed line of an outline
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Segment {
    Line { from: [f64; 2], to: [f64; 2] },
    /// Through `mid`
    Arc { from: [f64; 2], mid: [f64; 2], to: [f64; 2] },
    Circle { center: [f64; 2], radius: f64 },
    /// Cubic, with two control points. Steps with a calculated outline use it; a sketch has no such curve.
    Bezier { from: [f64; 2], c1: [f64; 2], c2: [f64; 2], to: [f64; 2] },
}

/// An outer outline with its holes
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Region {
    pub outer: Vec<Segment>,
    pub holes: Vec<Vec<Segment>>,
}

/// Two ends of a line that are closer than this are one point
const SAME: f64 = 1e-6;

impl Sketch {
    pub fn next_id(&self) -> u32 {
        let ids = self.points.iter().map(|p| p.id).chain(self.curves.iter().map(|c| c.id)).chain(self.constraints.iter().map(|c| c.id));
        ids.max().map_or(1, |n| n.saturating_add(1))
    }

    pub fn add_point(&mut self, [x, y]: [f64; 2]) -> u32 {
        let id = self.next_id();
        self.points.push(Point { id, x, y });
        id
    }

    pub fn add_curve(&mut self, kind: CurveKind) -> u32 {
        let id = self.next_id();
        self.curves.push(Curve { id, kind, construction: false });
        id
    }

    fn constrain(&mut self, kind: ConstraintKind) {
        let id = self.next_id();
        self.constraints.push(Constraint { id, kind });
    }

    /// Closed line through the points, without constraints
    pub fn polygon(points: &[[f64; 2]]) -> Sketch {
        let mut s = Sketch::default();
        let ids: Vec<u32> = points.iter().map(|p| s.add_point(*p)).collect();
        for i in 0..ids.len() {
            s.add_curve(CurveKind::Line { a: ids[i], b: ids[(i + 1) % ids.len()] });
        }
        s
    }

    /// Rectangle with its low corner at `at`, fully constrained: a change of `width` or `height` is one dimension
    pub fn rectangle(at: [f64; 2], width: f64, height: f64) -> Sketch {
        let [x, y] = at;
        let mut s = Sketch::polygon(&[[x, y], [x + width, y], [x + width, y + height], [x, y + height]]);
        let (p, c): (Vec<u32>, Vec<u32>) = (s.points.iter().map(|p| p.id).collect(), s.curves.iter().map(|c| c.id).collect());
        s.constrain(ConstraintKind::Fixed { a: p[0], x, y });
        for i in [0, 2] {
            s.constrain(ConstraintKind::Horizontal { line: c[i] });
        }
        for i in [1, 3] {
            s.constrain(ConstraintKind::Vertical { line: c[i] });
        }
        s.constrain(ConstraintKind::Length { line: c[0], value: width });
        s.constrain(ConstraintKind::Length { line: c[1], value: height });
        s
    }

    pub fn circle(center: [f64; 2], radius: f64) -> Sketch {
        let mut s = Sketch::default();
        let c = s.add_point(center);
        let curve = s.add_curve(CurveKind::Circle { center: c, radius });
        s.constrain(ConstraintKind::Fixed { a: c, x: center[0], y: center[1] });
        s.constrain(ConstraintKind::Radius { curve, value: radius });
        s
    }

    pub fn point(&self, id: u32) -> Option<&Point> {
        self.points.iter().find(|p| p.id == id)
    }

    pub fn curve(&self, id: u32) -> Option<&Curve> {
        self.curves.iter().find(|c| c.id == id)
    }

    /// IDs are unique, references exist and have the right kind, numbers are usable
    pub fn validate(&self) -> Result<()> {
        let bad = |text: String| Err(Error::Validation(format!("sketch: {text}")));
        let mut ids = HashSet::new();
        let all = self.points.iter().map(|p| p.id).chain(self.curves.iter().map(|c| c.id)).chain(self.constraints.iter().map(|c| c.id));
        for id in all {
            if !ids.insert(id) {
                return bad(format!("two items have the number {id}"));
            }
        }
        if self.points.len() > 5000 || self.curves.len() > 5000 || self.constraints.len() > 10000 {
            return bad("too many items".into());
        }
        if self.points.iter().any(|p| !p.x.is_finite() || !p.y.is_finite() || p.x.abs() > 1e6 || p.y.abs() > 1e6) {
            return bad("a point has no usable position".into());
        }
        let points: HashSet<u32> = self.points.iter().map(|p| p.id).collect();
        for c in &self.curves {
            let used = match c.kind {
                CurveKind::Line { a, b } if a == b => return bad(format!("line {} has one point twice", c.id)),
                CurveKind::Line { a, b } => vec![a, b],
                CurveKind::Arc { center, a, b } if center == a || center == b || a == b => {
                    return bad(format!("arc {} has one point twice", c.id));
                }
                CurveKind::Arc { center, a, b } => vec![center, a, b],
                CurveKind::Circle { radius, .. } if !radius.is_finite() || radius <= 0.0 => {
                    return bad(format!("the radius of circle {} must be greater than zero", c.id));
                }
                CurveKind::Circle { center, .. } => vec![center],
            };
            if let Some(missing) = used.iter().find(|p| !points.contains(p)) {
                return bad(format!("curve {} uses point {missing}, which does not exist", c.id));
            }
        }
        let line = |id: u32| matches!(self.curve(id).map(|c| &c.kind), Some(CurveKind::Line { .. }));
        let round = |id: u32| matches!(self.curve(id).map(|c| &c.kind), Some(CurveKind::Arc { .. } | CurveKind::Circle { .. }));
        let point = |id: u32| points.contains(&id);
        let positive = |v: f64| v.is_finite() && v > 0.0;
        for c in &self.constraints {
            use ConstraintKind::*;
            let ok = match c.kind {
                Fixed { a, x, y } => point(a) && x.is_finite() && y.is_finite(),
                Coincident { a, b } => point(a) && point(b) && a != b,
                Horizontal { line: l } | Vertical { line: l } => line(l),
                Parallel { line: l, other } | Perpendicular { line: l, other } | EqualLength { line: l, other } => {
                    line(l) && line(other) && l != other
                }
                Angle { line: l, other, degrees } => line(l) && line(other) && l != other && degrees.is_finite(),
                EqualRadius { curve, other } => round(curve) && round(other) && curve != other,
                Length { line: l, value } => line(l) && positive(value),
                Distance { a, b, value } => point(a) && point(b) && a != b && positive(value),
                DistanceX { a, b, value } | DistanceY { a, b, value } => point(a) && point(b) && a != b && value.is_finite(),
                PointOnLine { a, line: l } | Midpoint { a, line: l } => point(a) && line(l),
                Symmetric { a, b, line: l } => point(a) && point(b) && a != b && line(l),
                Radius { curve, value } => round(curve) && positive(value),
            };
            if !ok {
                return bad(format!("constraint {} does not fit its items or its value is not usable", c.id));
            }
        }
        Ok(())
    }

    /// Moves the points so that all constraints are satisfied. On an error the sketch does not change.
    pub fn solve(&mut self) -> Result<Freedom> {
        self.validate()?;
        let mut ids = IdGenerator::default();
        let points: BTreeMap<u32, DatumPoint> = self.points.iter().map(|p| (p.id, DatumPoint::new(&mut ids))).collect();
        let mut start: Vec<(ezpz::Id, f64)> = self.points.iter().flat_map(|p| [(points[&p.id].id_x(), p.x), (points[&p.id].id_y(), p.y)]).collect();
        let mut circles: HashMap<u32, DatumCircle> = HashMap::new();
        let mut rules = vec![];
        for c in &self.curves {
            match c.kind {
                CurveKind::Circle { center, radius } => {
                    let r = DatumDistance::new(ids.next_id());
                    start.push((r.id, radius));
                    circles.insert(c.id, DatumCircle { center: points[&center], radius: r });
                }
                CurveKind::Arc { .. } => rules.push(Rule::Arc(self.arc(c.id, &points))),
                CurveKind::Line { .. } => {}
            }
        }
        let own = rules.len();
        let line = |id: u32| match self.curve(id).map(|c| &c.kind) {
            Some(CurveKind::Line { a, b }) => DatumLineSegment::new(points[a], points[b]),
            _ => unreachable!("checked by validate"),
        };
        let mut owner = vec![None; own];
        for c in &self.constraints {
            use ConstraintKind::*;
            let made: Vec<Rule> = match c.kind {
                Fixed { a, x, y } => vec![Rule::Fixed(points[&a].id_x(), x), Rule::Fixed(points[&a].id_y(), y)],
                Coincident { a, b } => vec![Rule::PointsCoincident(points[&a], points[&b])],
                Horizontal { line: l } => vec![Rule::ScalarEqual(line(l).p0.id_y(), line(l).p1.id_y())],
                Vertical { line: l } => vec![Rule::ScalarEqual(line(l).p0.id_x(), line(l).p1.id_x())],
                Parallel { line: l, other } => vec![Rule::LinesAtAngle(line(l), line(other), AngleKind::Parallel)],
                Perpendicular { line: l, other } => vec![Rule::LinesAtAngle(line(l), line(other), AngleKind::Perpendicular)],
                Angle { line: l, other, degrees } => {
                    vec![Rule::LinesAtAngle(line(l), line(other), AngleKind::Other(ezpz::datatypes::Angle::from_degrees(degrees)))]
                }
                EqualLength { line: l, other } => vec![Rule::LinesEqualLength(line(l), line(other))],
                EqualRadius { curve, other } => match (circles.get(&curve), circles.get(&other)) {
                    (Some(a), Some(b)) => vec![Rule::ScalarEqual(a.radius.id, b.radius.id)],
                    (Some(c), None) => {
                        let arc = self.arc(other, &points);
                        vec![Rule::DistanceVar(arc.center, arc.start, c.radius)]
                    }
                    (None, Some(c)) => {
                        let arc = self.arc(curve, &points);
                        vec![Rule::DistanceVar(arc.center, arc.start, c.radius)]
                    }
                    (None, None) => {
                        let (a, b) = (self.arc(curve, &points), self.arc(other, &points));
                        vec![Rule::LinesEqualLength(DatumLineSegment::new(a.center, a.start), DatumLineSegment::new(b.center, b.start))]
                    }
                },
                Length { line: l, value } => vec![Rule::Distance(line(l).p0, line(l).p1, value)],
                Distance { a, b, value } => vec![Rule::Distance(points[&a], points[&b], value)],
                DistanceX { a, b, value } => vec![Rule::HorizontalDistance(points[&b], points[&a], value)],
                DistanceY { a, b, value } => vec![Rule::VerticalDistance(points[&b], points[&a], value)],
                PointOnLine { a, line: l } => vec![Rule::PointLineDistance(points[&a], line(l), 0.0)],
                Midpoint { a, line: l } => vec![Rule::Midpoint(line(l), points[&a])],
                Symmetric { a, b, line: l } => vec![Rule::Symmetric(line(l), points[&a], points[&b])],
                Radius { curve, value } => match circles.get(&curve) {
                    Some(c) => vec![Rule::CircleRadius(*c, value)],
                    None => vec![Rule::ArcRadius(self.arc(curve, &points), value)],
                },
            };
            owner.extend(made.iter().map(|_| Some(c.id)));
            rules.extend(made);
        }
        if rules.is_empty() {
            return Ok(Freedom { free: self.points.iter().map(|p| p.id).chain(circles.keys().copied()).collect() });
        }
        let requests: Vec<_> = rules.into_iter().map(ConstraintRequest::highest_priority).collect();
        let config = Config::default().with_convergence_tolerance(1e-10).with_max_iterations(200);
        let failed = |text: &str| Error::Validation(format!("the sketch cannot be solved: {text}"));
        let solved = ezpz::solve_analysis(&requests, start, config).map_err(|e| failed(&e.error().to_string()))?;
        if solved.outcome.is_unsatisfied() {
            let mut names: Vec<String> = solved.outcome.unsatisfied().iter().filter_map(|&i| owner[i]).map(|id| id.to_string()).collect();
            names.dedup();
            return Err(failed(&format!("these constraints contradict others: {}", names.join(", "))));
        }
        let mut next = self.clone();
        for p in &mut next.points {
            let at = solved.outcome.final_value_point(&points[&p.id]);
            (p.x, p.y) = (tidy(at.x), tidy(at.y));
        }
        for c in &mut next.curves {
            if let CurveKind::Circle { radius, .. } = &mut c.kind {
                *radius = tidy(solved.outcome.final_value_distance(&circles[&c.id].radius));
            }
        }
        next.validate()?;
        let free: HashSet<ezpz::Id> = solved.analysis.underconstrained().iter().copied().collect();
        let loose = points.iter().filter(|(_, d)| free.contains(&d.id_x()) || free.contains(&d.id_y())).map(|(id, _)| *id);
        let mut free: Vec<u32> = loose.chain(circles.iter().filter(|(_, c)| free.contains(&c.radius.id)).map(|(id, _)| *id)).collect();
        free.sort();
        *self = next;
        Ok(Freedom { free })
    }

    fn arc(&self, id: u32, points: &BTreeMap<u32, DatumPoint>) -> DatumCircularArc {
        match self.curve(id).map(|c| &c.kind) {
            Some(CurveKind::Arc { center, a, b }) => DatumCircularArc { center: points[center], start: points[a], end: points[b] },
            _ => unreachable!("checked by validate"),
        }
    }

    /// Closed outlines with their holes, ready for an extrusion. Construction curves do not count.
    pub fn regions(&self) -> Result<Vec<Region>> {
        self.validate()?;
        let bad = |text: &str| Error::Validation(format!("the sketch has no closed outline: {text}"));
        let at = |id: u32| self.point(id).map(|p| [p.x, p.y]).expect("checked by validate");
        let same = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]) < SAME;
        let mut loops: Vec<Vec<Segment>> = vec![];
        let mut open: Vec<Segment> = vec![];
        for c in self.curves.iter().filter(|c| !c.construction) {
            match c.kind {
                CurveKind::Circle { center, radius } => loops.push(vec![Segment::Circle { center: at(center), radius }]),
                CurveKind::Line { a, b } if same(at(a), at(b)) => return Err(bad("a line has no length")),
                CurveKind::Line { a, b } => open.push(Segment::Line { from: at(a), to: at(b) }),
                CurveKind::Arc { center, a, b } => {
                    let (c, a, b) = (at(center), at(a), at(b));
                    let (from, mut to) = ((a[1] - c[1]).atan2(a[0] - c[0]), (b[1] - c[1]).atan2(b[0] - c[0]));
                    if to <= from {
                        to += std::f64::consts::TAU;
                    }
                    let (r, middle) = ((a[0] - c[0]).hypot(a[1] - c[1]), (from + to) / 2.0);
                    open.push(Segment::Arc { from: a, mid: [c[0] + r * middle.cos(), c[1] + r * middle.sin()], to: b });
                }
            }
        }
        while let Some(first) = open.pop() {
            let start = first.ends().0;
            let mut chain = vec![first];
            loop {
                let end = chain.last().expect("the chain has a first part").ends().1;
                if same(start, end) {
                    break;
                }
                let next: Vec<usize> = open.iter().enumerate().filter(|(_, s)| same(s.ends().0, end) || same(s.ends().1, end)).map(|(i, _)| i).collect();
                match next[..] {
                    [] => return Err(bad("a line ends without a neighbour")),
                    [i] => {
                        let s = open.swap_remove(i);
                        chain.push(if same(s.ends().0, end) { s } else { s.reversed() });
                    }
                    _ => return Err(bad("more than two lines meet in one point")),
                }
            }
            loops.push(chain);
        }
        if loops.is_empty() {
            return Err(bad("it has no lines"));
        }
        nest(loops)
    }
}

/// Removes noise of the solver far below any tolerance, so 99.99999999999 becomes 100
fn tidy(v: f64) -> f64 {
    let rounded = (v * 1e9).round() / 1e9;
    if rounded == 0.0 { 0.0 } else { rounded }
}

impl Segment {
    /// First and last point; equal for a circle
    fn ends(&self) -> ([f64; 2], [f64; 2]) {
        match self {
            Segment::Line { from, to } | Segment::Arc { from, to, .. } | Segment::Bezier { from, to, .. } => (*from, *to),
            Segment::Circle { center, radius } => ([center[0] + radius, center[1]], [center[0] + radius, center[1]]),
        }
    }

    fn reversed(self) -> Segment {
        match self {
            Segment::Line { from, to } => Segment::Line { from: to, to: from },
            Segment::Arc { from, mid, to } => Segment::Arc { from: to, mid, to: from },
            Segment::Bezier { from, c1, c2, to } => Segment::Bezier { from: to, c1: c2, c2: c1, to: from },
            circle => circle,
        }
    }
}

/// Corner points of a closed line; arcs become short lines
pub fn flatten(outline: &[Segment]) -> Vec<[f64; 2]> {
    let mut out = vec![];
    for s in outline {
        match *s {
            Segment::Line { from, .. } => out.push(from),
            Segment::Circle { center, radius } => {
                out.extend((0..64).map(|i| (i as f64 / 64.0 * std::f64::consts::TAU).sin_cos()).map(|(s, c)| [center[0] + radius * c, center[1] + radius * s]));
            }
            Segment::Arc { from, mid, to } => match arc_of(from, mid, to) {
                Some((center, radius, start, sweep)) => {
                    let steps = ((sweep.abs() / 0.1).ceil() as usize).max(2);
                    out.extend((0..steps).map(|i| (start + sweep * i as f64 / steps as f64).sin_cos()).map(|(s, c)| [center[0] + radius * c, center[1] + radius * s]));
                }
                None => out.push(from),
            },
            Segment::Bezier { from, c1, c2, to } => out.extend((0..6).map(|i| {
                let t = i as f64 / 6.0;
                let k = [(1.0 - t).powi(3), 3.0 * t * (1.0 - t).powi(2), 3.0 * t * t * (1.0 - t), t.powi(3)];
                std::array::from_fn(|n| k[0] * from[n] + k[1] * c1[n] + k[2] * c2[n] + k[3] * to[n])
            })),
        }
    }
    out
}

/// Centre, radius, start angle and signed sweep of an arc through three points; `None` for three points on a line
pub fn arc_of(a: [f64; 2], m: [f64; 2], b: [f64; 2]) -> Option<([f64; 2], f64, f64, f64)> {
    let d = 2.0 * (a[0] * (m[1] - b[1]) + m[0] * (b[1] - a[1]) + b[0] * (a[1] - m[1]));
    if d.abs() < 1e-12 {
        return None;
    }
    let sq = |p: [f64; 2]| p[0] * p[0] + p[1] * p[1];
    let c = [
        (sq(a) * (m[1] - b[1]) + sq(m) * (b[1] - a[1]) + sq(b) * (a[1] - m[1])) / d,
        (sq(a) * (b[0] - m[0]) + sq(m) * (a[0] - b[0]) + sq(b) * (m[0] - a[0])) / d,
    ];
    let angle = |p: [f64; 2]| (p[1] - c[1]).atan2(p[0] - c[0]);
    let tau = std::f64::consts::TAU;
    let (start, to_mid, to_end) = (angle(a), (angle(m) - angle(a)).rem_euclid(tau), (angle(b) - angle(a)).rem_euclid(tau));
    let sweep = if to_mid <= to_end { to_end } else { to_end - tau };
    Some((c, (a[0] - c[0]).hypot(a[1] - c[1]), start, sweep))
}

/// Signed area; positive for a counter-clockwise line
pub fn area(points: &[[f64; 2]]) -> f64 {
    (0..points.len()).map(|i| (points[i], points[(i + 1) % points.len()])).map(|(a, b)| a[0] * b[1] - b[0] * a[1]).sum::<f64>() / 2.0
}

fn inside(p: [f64; 2], polygon: &[[f64; 2]]) -> bool {
    let mut odd = false;
    for i in 0..polygon.len() {
        let (a, b) = (polygon[i], polygon[(i + 1) % polygon.len()]);
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0] {
            odd = !odd;
        }
    }
    odd
}

/// Sorts closed lines into outer lines and the holes directly inside them
pub fn nest(loops: Vec<Vec<Segment>>) -> Result<Vec<Region>> {
    let flat: Vec<Vec<[f64; 2]>> = loops.iter().map(|l| flatten(l)).collect();
    if flat.iter().any(|f| area(f).abs() < 1e-9) {
        return Err(Error::Validation("the sketch has an outline without area".into()));
    }
    let contains = |a: usize, b: usize| a != b && area(&flat[a]).abs() > area(&flat[b]).abs() && inside(flat[b][0], &flat[a]);
    let depth: Vec<usize> = (0..loops.len()).map(|i| (0..loops.len()).filter(|&j| contains(j, i)).count()).collect();
    let mut regions = vec![];
    for i in (0..loops.len()).filter(|&i| depth[i] % 2 == 0) {
        let holes = (0..loops.len()).filter(|&j| depth[j] == depth[i] + 1 && contains(i, j)).map(|j| loops[j].clone()).collect();
        regions.push(Region { outer: loops[i].clone(), holes });
    }
    Ok(regions)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn size(s: &Sketch) -> (f64, f64) {
        let range = |f: fn(&Point) -> f64| s.points.iter().map(f).fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(v), b.max(v)));
        let (x, y) = (range(|p| p.x), range(|p| p.y));
        (x.1 - x.0, y.1 - y.0)
    }

    fn set_length(s: &mut Sketch, nth: usize, v: f64) {
        let c = s.constraints.iter_mut().filter_map(|c| match &mut c.kind {
            ConstraintKind::Length { value, .. } => Some(value),
            _ => None,
        });
        *c.into_iter().nth(nth).unwrap() = v;
    }

    #[test]
    fn a_dimension_moves_the_points() {
        let mut s = Sketch::rectangle([0.0, 0.0], 100.0, 60.0);
        assert!(s.solve().unwrap().free.is_empty());
        set_length(&mut s, 0, 152.4);
        s.solve().unwrap();
        assert_eq!(size(&s), (152.4, 60.0));
        set_length(&mut s, 1, 25.4);
        s.solve().unwrap();
        assert_eq!(size(&s), (152.4, 25.4));
    }

    #[test]
    fn a_missing_constraint_leaves_points_free() {
        let mut s = Sketch::rectangle([0.0, 0.0], 100.0, 60.0);
        s.constraints.pop(); // the height
        assert!(!s.solve().unwrap().free.is_empty());
    }

    #[test]
    fn a_contradiction_is_an_error_and_changes_nothing() {
        let mut s = Sketch::rectangle([0.0, 0.0], 100.0, 60.0);
        let line = s.curves[2].id; // opposite side of the width
        s.constrain(ConstraintKind::Length { line, value: 90.0 });
        let before = s.clone();
        assert!(s.solve().unwrap_err().to_string().contains("contradict"));
        assert_eq!(s, before);
    }

    #[test]
    fn every_constraint_is_satisfied() {
        // Two lines and one circle with loose positions
        let mut s = Sketch::default();
        let p: Vec<u32> = [[0.0, 0.0], [48.0, 3.0], [55.0, 41.0], [20.0, 22.0]].iter().map(|p| s.add_point(*p)).collect();
        let (a, b) = (s.add_curve(CurveKind::Line { a: p[0], b: p[1] }), s.add_curve(CurveKind::Line { a: p[1], b: p[2] }));
        let c = s.add_curve(CurveKind::Circle { center: p[3], radius: 4.0 });
        s.constrain(ConstraintKind::Fixed { a: p[0], x: 0.0, y: 0.0 });
        s.constrain(ConstraintKind::Horizontal { line: a });
        s.constrain(ConstraintKind::Length { line: a, value: 50.0 });
        s.constrain(ConstraintKind::Angle { line: a, other: b, degrees: 60.0 });
        s.constrain(ConstraintKind::EqualLength { line: a, other: b });
        s.constrain(ConstraintKind::DistanceX { a: p[0], b: p[3], value: 20.0 });
        s.constrain(ConstraintKind::DistanceY { a: p[0], b: p[3], value: 25.0 });
        s.constrain(ConstraintKind::Radius { curve: c, value: 6.0 });
        assert!(s.solve().unwrap().free.is_empty());
        let at = |id| s.point(id).map(|p| (p.x, p.y)).unwrap();
        assert_eq!(at(p[1]), (50.0, 0.0));
        assert_eq!(at(p[3]), (20.0, 25.0));
        let (x, y) = at(p[2]);
        assert!((x - 75.0).abs() < 1e-6 && (y - 50.0 * 60f64.to_radians().sin()).abs() < 1e-6, "{x} {y}");
        assert_eq!(s.curve(c).unwrap().kind, CurveKind::Circle { center: p[3], radius: 6.0 });
    }

    #[test]
    fn regions_find_holes_and_islands() {
        let mut s = Sketch::rectangle([0.0, 0.0], 100.0, 100.0);
        for (r, x) in [(30.0, 50.0), (10.0, 50.0), (2.0, 5.0)] {
            let c = s.add_point([x, 50.0]);
            s.add_curve(CurveKind::Circle { center: c, radius: r });
        }
        let r = s.regions().unwrap();
        assert_eq!(r.len(), 2); // the plate, and the island inside the large hole
        let plate = r.iter().find(|r| r.outer.len() == 4).unwrap();
        assert_eq!(plate.holes.len(), 2);
    }

    #[test]
    fn an_open_line_is_an_error() {
        let mut s = Sketch::polygon(&[[0.0, 0.0], [10.0, 0.0], [10.0, 10.0]]);
        s.curves.pop();
        assert!(s.regions().unwrap_err().to_string().contains("closed"));
    }

    #[test]
    fn an_arc_closes_an_outline() {
        // Half disc
        let mut s = Sketch::default();
        let p: Vec<u32> = [[0.0, 0.0], [10.0, 0.0], [-10.0, 0.0]].iter().map(|p| s.add_point(*p)).collect();
        s.add_curve(CurveKind::Arc { center: p[0], a: p[1], b: p[2] });
        s.add_curve(CurveKind::Line { a: p[2], b: p[1] });
        let r = s.regions().unwrap();
        let a = area(&flatten(&r[0].outer)).abs();
        assert!((a - 157.08).abs() < 0.5, "{a}");
    }

    #[test]
    fn bad_references_are_refused() {
        let mut s = Sketch::rectangle([0.0, 0.0], 10.0, 10.0);
        s.constrain(ConstraintKind::Horizontal { line: 999 });
        assert!(s.validate().is_err());
        let mut s = Sketch::circle([0.0, 0.0], 5.0);
        s.curves[0].kind = CurveKind::Circle { center: 77, radius: 5.0 };
        assert!(s.validate().is_err());
    }
}
