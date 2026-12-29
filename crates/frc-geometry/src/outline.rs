//! Outlines in a plane for the steps that sweep one.

use frc_model::math::{Vec3, add, scale};
use frc_model::sketch::{Region, Segment};
use frc_model::{BeltProfile, Bore, FeatureKind, Frame, Mode};
use std::f64::consts::{PI, TAU};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sweep {
    /// Vector of the extrusion
    Along(Vec3),
    /// About the Y axis of the frame, in radians
    Turn(f64),
}

/// A step as outlines and their movement
#[derive(Clone, Debug)]
pub struct Swept {
    pub frame: Frame,
    pub regions: Vec<Region>,
    pub sweep: Sweep,
    pub mode: Mode,
}

/// `None` for a step that is not a sweep. The step must be valid.
pub fn swept(kind: &FeatureKind) -> Option<Swept> {
    use FeatureKind::*;
    let along = |frame: &Frame, length: f64, regions, mode| Swept { frame: *frame, regions, sweep: Sweep::Along(scale(frame.z, length)), mode };
    Some(match kind {
        Box { frame, size: [w, h, t], mode } => along(frame, *t, vec![region(rectangle(0.0, 0.0, *w, *h), vec![])], *mode),
        Tube { frame, width: w, height: h, wall, length } => {
            let (x, y) = (w / 2.0, h / 2.0);
            let inner = rectangle(wall - x, wall - y, x - wall, y - wall);
            along(frame, *length, vec![region(rectangle(-x, -y, x, y), vec![inner])], Mode::Add)
        }
        Cylinder { frame, diameter, length, bore, mode } => along(frame, *length, vec![region(circle(diameter / 2.0), hole(bore))], *mode),
        HexShaft { frame, across_flats, length, bore } => along(frame, *length, vec![region(hexagon(*across_flats), hole(bore))], Mode::Add),
        Extrude { frame, sketch, depth, symmetric, mode } => {
            let start = if *symmetric { scale(frame.z, -depth / 2.0) } else { [0.0; 3] };
            let frame = Frame { origin: add(frame.origin, start), ..*frame };
            along(&frame, *depth, sketch.regions().ok()?, *mode)
        }
        Revolve { frame, sketch, angle, mode } => {
            Swept { frame: *frame, regions: sketch.regions().ok()?, sweep: Sweep::Turn(angle.to_radians()), mode: *mode }
        }
        Gear { frame, teeth, module_mm, width, pressure_angle, backlash, bore } => {
            along(frame, *width, vec![region(gear(*teeth, *module_mm, pressure_angle.to_radians(), *backlash), hole(bore))], Mode::Add)
        }
        Pulley { frame, teeth, profile, width, clearance, bore } => along(frame, *width, vec![region(pulley(*teeth, *profile, *clearance), hole(bore))], Mode::Add),
        Text { frame, text, height, depth, mode } => along(frame, *depth, frc_model::text::regions(text, *height), *mode),
        Sprocket { frame, teeth, pitch, roller, width, bore } => {
            along(frame, *width, vec![region(sprocket(*teeth, *pitch, *roller), hole(bore))], Mode::Add)
        }
        _ => return None,
    })
}

fn region(outer: Vec<Segment>, holes: Vec<Vec<Segment>>) -> Region {
    Region { outer, holes }
}

fn closed(points: &[[f64; 2]]) -> Vec<Segment> {
    (0..points.len()).map(|i| Segment::Line { from: points[i], to: points[(i + 1) % points.len()] }).collect()
}

fn rectangle(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<Segment> {
    closed(&[[x0, y0], [x1, y0], [x1, y1], [x0, y1]])
}

fn circle(radius: f64) -> Vec<Segment> {
    vec![Segment::Circle { center: [0.0, 0.0], radius }]
}

/// Flat sides at the top and the bottom are parallel to X
fn hexagon(across_flats: f64) -> Vec<Segment> {
    let r = across_flats / 2.0 / (PI / 6.0).cos();
    closed(&std::array::from_fn::<_, 6, _>(|i| polar(r, i as f64 * PI / 3.0)))
}

fn hole(bore: &Bore) -> Vec<Vec<Segment>> {
    match *bore {
        Bore::None => vec![],
        Bore::Round { diameter } => vec![circle(diameter / 2.0)],
        Bore::Hex { across_flats } => vec![hexagon(across_flats)],
    }
}

fn polar(r: f64, angle: f64) -> [f64; 2] {
    [r * angle.cos(), r * angle.sin()]
}

/// Teeth of a gear as a rack with straight sides cuts them, so the feet and the undercut of a small gear are right
struct Teeth {
    pitch: f64,
    base: f64,
    root: f64,
    tip: f64,
    /// Half of the angle of a tooth at the pitch circle, and what the involute adds to it
    half: f64,
    /// Half of the angle between two teeth on the root circle
    floor: f64,
    /// Angle from tooth to tooth
    step: f64,
    /// Where the foot ends, as the way of the corner of the rack
    foot: f64,
}

impl Teeth {
    /// Standard full depth: addendum 1 module, dedendum 1.25 modules
    fn new(teeth: u32, module: f64, pressure_angle: f64, backlash: f64) -> Teeth {
        let pitch = module * teeth as f64 / 2.0;
        let (step, deep) = (TAU / teeth as f64, 1.25 * module);
        let half = step / 4.0 - backlash / 2.0 / pitch + pressure_angle.tan() - pressure_angle;
        let floor = (PI * module / 4.0 + backlash / 2.0 - deep * pressure_angle.tan()) / pitch;
        let mut t = Teeth { pitch, base: pitch * pressure_angle.cos(), root: pitch - deep, tip: pitch + module, half, floor, step, foot: deep / pressure_angle.tan() };
        // A tooth that would end in a point is lower
        while t.involute(t.roll(t.tip)) * t.tip < 0.02 * module {
            t.tip -= 0.01 * module;
        }
        if deep / pressure_angle.sin() > pitch * pressure_angle.sin() {
            // The corner cuts into the involute: the foot ends where the two curves cross
            let gap = |way: f64| step / 2.0 - t.involute(t.roll(way.hypot(t.root))) - t.fillet(way);
            let (mut low, mut high) = ((t.base.powi(2) - t.root.powi(2)).max(0.0).sqrt(), (t.tip.powi(2) - t.root.powi(2)).sqrt());
            for _ in 0..60 {
                let middle = (low + high) / 2.0;
                if gap(middle) < 0.0 { low = middle } else { high = middle }
            }
            t.foot = low;
        }
        t
    }

    fn roll(&self, r: f64) -> f64 {
        ((r / self.base).powi(2) - 1.0).max(0.0).sqrt()
    }

    /// Half of the angle of a tooth on the involute
    fn involute(&self, roll: f64) -> f64 {
        self.half - (roll - roll.atan())
    }

    /// Half of the angle between two teeth on the foot; `way` is the distance of the corner of the rack from the middle
    fn fillet(&self, way: f64) -> f64 {
        self.floor + (way / self.root).atan() - way / self.pitch
    }

    /// Right side of the tooth at the angle 0, from the root to the tip
    fn side(&self) -> Vec<Segment> {
        let foot = |way: f64| polar(way.hypot(self.root), self.fillet(way) - self.step / 2.0);
        let flank = |roll: f64| polar(self.base * (1.0 + roll * roll).sqrt(), -self.involute(roll));
        let mut out = curve(foot, 0.0, self.foot, 1);
        out.extend(curve(flank, self.roll(self.foot.hypot(self.root)), self.roll(self.tip), 2));
        // Both formulas give the same point; the outline must have one
        if let [.., Segment::Bezier { to, .. }, Segment::Bezier { from, .. }, _] = &mut out[..] {
            *from = *to;
        }
        out
    }
}

/// Cubic curves with the points and the directions of `f`
fn curve(f: impl Fn(f64) -> [f64; 2], from: f64, to: f64, parts: usize) -> Vec<Segment> {
    let h = (to - from) / parts as f64;
    let e = 1e-4 * h;
    let slope = |t: f64| {
        let (a, b) = (f(t - e), f(t + e));
        [(b[0] - a[0]) / (2.0 * e), (b[1] - a[1]) / (2.0 * e)]
    };
    (0..parts).map(|i| {
        let (a, b) = (from + h * i as f64, from + h * (i + 1) as f64);
        let (p, q, dp, dq) = (f(a), f(b), slope(a), slope(b));
        Segment::Bezier { from: p, c1: std::array::from_fn(|k| p[k] + dp[k] * h / 3.0), c2: std::array::from_fn(|k| q[k] - dq[k] * h / 3.0), to: q }
    }).collect()
}

fn turned(s: &Segment, angle: f64) -> Segment {
    let (sin, cos) = angle.sin_cos();
    let t = |p: [f64; 2]| [p[0] * cos - p[1] * sin, p[0] * sin + p[1] * cos];
    match *s {
        Segment::Line { from, to } => Segment::Line { from: t(from), to: t(to) },
        Segment::Arc { from, mid, to } => Segment::Arc { from: t(from), mid: t(mid), to: t(to) },
        Segment::Circle { center, radius } => Segment::Circle { center: t(center), radius },
        Segment::Bezier { from, c1, c2, to } => Segment::Bezier { from: t(from), c1: t(c1), c2: t(c2), to: t(to) },
    }
}

/// The other side of a tooth or a groove: mirrored at the X axis and in the other direction
fn other_side(side: &[Segment]) -> Vec<Segment> {
    let m = |p: [f64; 2]| [p[0], -p[1]];
    side.iter().rev().map(|s| match *s {
        Segment::Line { from, to } => Segment::Line { from: m(to), to: m(from) },
        Segment::Arc { from, mid, to } => Segment::Arc { from: m(to), mid: m(mid), to: m(from) },
        Segment::Circle { center, radius } => Segment::Circle { center: m(center), radius },
        Segment::Bezier { from, c1, c2, to } => Segment::Bezier { from: m(to), c1: m(c2), c2: m(c1), to: m(from) },
    }).collect()
}

/// `one` repeated about the centre; `ends` closes the way from the end of one to the start of the next one with an arc
fn around(count: u32, one: &[Segment]) -> Vec<Segment> {
    let step = TAU / count as f64;
    let ends = |s: &Segment| match *s {
        Segment::Line { from, to } | Segment::Arc { from, to, .. } | Segment::Bezier { from, to, .. } => (from, to),
        Segment::Circle { center, .. } => (center, center),
    };
    let mut copies: Vec<Vec<Segment>> = (0..count).map(|i| one.iter().map(|s| turned(s, step * i as f64)).collect()).collect();
    let starts: Vec<[f64; 2]> = copies.iter().map(|c| ends(&c[0]).0).collect();
    for (i, c) in copies.iter_mut().enumerate() {
        let (from, to) = (ends(&c[c.len() - 1]).1, starts[(i + 1) % starts.len()]);
        let (r, a) = (from[0].hypot(from[1]), from[1].atan2(from[0]));
        let sweep = (to[1].atan2(to[0]) - a).rem_euclid(TAU);
        c.push(Segment::Arc { from, mid: polar(r, a + sweep / 2.0), to });
    }
    copies.concat()
}

fn gear(teeth: u32, module: f64, pressure_angle: f64, backlash: f64) -> Vec<Segment> {
    let t = Teeth::new(teeth, module, pressure_angle, backlash);
    let mut one = t.side();
    let high = t.involute(t.roll(t.tip));
    let left = other_side(&one);
    one.push(Segment::Arc { from: polar(t.tip, -high), mid: polar(t.tip, 0.0), to: polar(t.tip, high) });
    one.extend(left);
    around(teeth, &one)
}

/// Grooves of arcs that touch each other; `clearance` moves the flanks away from the belt
fn pulley(teeth: u32, profile: BeltProfile, clearance: f64) -> Vec<Segment> {
    let g = profile.groove();
    let outside = profile.outside(teeth);
    let (bottom, flank) = (g.bottom + clearance, g.flank + clearance);
    let low = outside - g.depth + g.bottom;
    // Centres of the flank and of the round edge
    let c = [low + ((g.flank - g.bottom).powi(2) - g.shift.powi(2)).max(0.0).sqrt(), -g.shift];
    let (far, away, r) = (outside - g.edge, flank + g.edge, c[0].hypot(c[1]));
    let e = polar(far, c[1].atan2(c[0]) + ((far * far + r * r - away * away) / (2.0 * far * r)).clamp(-1.0, 1.0).acos());
    let from = |c: [f64; 2], r: f64, a: f64| [c[0] + r * a.cos(), c[1] + r * a.sin()];
    let to = |a: [f64; 2], b: [f64; 2]| (b[1] - a[1]).atan2(b[0] - a[0]);
    // The flank starts where the line through both centres meets the bottom arc
    let start = if g.shift > 0.0 { to(c, [low, 0.0]).rem_euclid(TAU) } else { PI };
    let end = to(c, e).rem_euclid(TAU);
    let mut side = vec![];
    if g.shift > 0.0 {
        side.push(Segment::Arc { from: from([low, 0.0], bottom, PI), mid: from([low, 0.0], bottom, (PI + start) / 2.0), to: from([low, 0.0], bottom, start) });
    }
    side.push(Segment::Arc { from: from(c, flank, start), mid: from(c, flank, (start + end) / 2.0), to: from(c, flank, end) });
    let (a, b) = (end + PI, to([0.0, 0.0], e) + TAU);
    side.push(Segment::Arc { from: from(c, flank, end), mid: from(e, g.edge, (a + b) / 2.0), to: from(e, g.edge, b) });
    let mut one = other_side(&side);
    one.extend(side);
    around(teeth, &one)
}

/// Roller seats and outside diameter as in ANSI B29.1. The flanks between them are straight, which is a simplification.
fn sprocket(teeth: u32, pitch: f64, roller: f64) -> Vec<Segment> {
    let step = TAU / teeth as f64;
    let on_pitch = pitch / 2.0 / (step / 2.0).sin();
    let seat = 0.5025 * roller + 0.0381;
    let outside = pitch * (0.6 + 1.0 / (step / 2.0).tan()) / 2.0;
    let tip = 0.1 * pitch / outside;
    let open = 70f64.to_radians();
    let mut out = vec![];
    for i in 0..teeth {
        let at = step * i as f64;
        let c = polar(on_pitch, at);
        let on_seat = |a: f64| [c[0] - seat * (at + a).cos(), c[1] - seat * (at + a).sin()];
        let next = at + step / 2.0;
        // Counter-clockwise about the sprocket: the seat from its low side to its high side, then the tooth
        out.push(Segment::Arc { from: on_seat(open), mid: on_seat(0.0), to: on_seat(-open) });
        out.push(Segment::Line { from: on_seat(-open), to: polar(outside, next - tip) });
        out.push(Segment::Arc { from: polar(outside, next - tip), mid: polar(outside, next), to: polar(outside, next + tip) });
        let c = polar(on_pitch, at + step);
        let low = [c[0] - seat * (at + step + open).cos(), c[1] - seat * (at + step + open).sin()];
        out.push(Segment::Line { from: polar(outside, next + tip), to: low });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use frc_model::sketch::{arc_of, area, flatten};

    fn ends(s: &Segment) -> ([f64; 2], [f64; 2]) {
        match s {
            Segment::Line { from, to } | Segment::Arc { from, to, .. } | Segment::Bezier { from, to, .. } => (*from, *to),
            Segment::Circle { .. } => unreachable!(),
        }
    }

    fn is_closed(outline: &[Segment]) -> bool {
        (0..outline.len()).all(|i| {
            let (a, b) = (ends(&outline[i]).1, ends(&outline[(i + 1) % outline.len()]).0);
            (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-9
        })
    }

    fn at(s: &Segment, t: f64) -> [f64; 2] {
        let &Segment::Bezier { from, c1, c2, to } = s else { panic!("not a curve") };
        let u = 1.0 - t;
        std::array::from_fn(|k| u * u * u * from[k] + 3.0 * u * u * t * c1[k] + 3.0 * u * t * t * c2[k] + t * t * t * to[k])
    }

    #[test]
    fn gear_flanks_are_involutes() {
        // 20 DP with 14.5 degrees and 32 DP with 20 degrees, as used in FRC, and teeth that are cut under
        for (module, degrees) in [(25.4 / 20.0, 14.5f64), (25.4 / 32.0, 20.0)] {
            let alpha = degrees.to_radians();
            for teeth in [8, 10, 12, 18, 20, 60, 84] {
                let g = gear(teeth, module, alpha, 0.0);
                assert!(is_closed(&g), "{teeth}");
                let (pitch, involute) = (module * teeth as f64 / 2.0, |a: f64| a.tan() - a);
                let base = pitch * alpha.cos();
                let mut worst: f64 = 0.0;
                for s in &g[1..3] {
                    for i in 0..=20 {
                        let p = at(s, i as f64 / 20.0);
                        let r = p[0].hypot(p[1]);
                        let exact = PI / (2.0 * teeth as f64) + involute(alpha) - involute((base / r).acos());
                        worst = worst.max((p[1].atan2(p[0]).abs() - exact).abs() * r);
                    }
                }
                assert!(worst < 0.0005, "{teeth} teeth: the flank is {worst} mm off");
            }
        }
    }

    /// Smallest distance between the outlines of two gears while they turn; negative if they cross
    fn play(z: [u32; 2], module: f64, degrees: f64, backlash: f64) -> f64 {
        let g = z.map(|z| flatten(&gear(z, module, degrees.to_radians(), backlash)));
        let far = module * (z[0] + z[1]) as f64 / 2.0;
        let inside = |p: [f64; 2], shape: &[[f64; 2]]| {
            let mut nearest = (f64::MAX, 0.0);
            let mut odd = false;
            for i in 0..shape.len() {
                let (a, b) = (shape[i], shape[(i + 1) % shape.len()]);
                let d = [b[0] - a[0], b[1] - a[1]];
                let t = (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / (d[0] * d[0] + d[1] * d[1])).clamp(0.0, 1.0);
                let away = (a[0] + t * d[0] - p[0]).hypot(a[1] + t * d[1] - p[1]);
                nearest = if away < nearest.0 { (away, 0.0) } else { nearest };
                if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < d[0] * (p[1] - a[1]) / d[1] + a[0] {
                    odd = !odd;
                }
            }
            if odd { -nearest.0 } else { nearest.0 }
        };
        let mut least = f64::MAX;
        for n in 0..12 {
            let turn = TAU / z[0] as f64 * n as f64 / 12.0;
            // A gap of the second gear is at the tooth of the first one
            let other = PI + PI / z[1] as f64 - turn * z[0] as f64 / z[1] as f64;
            let place = |p: &[f64; 2], a: f64, x: f64| [p[0] * a.cos() - p[1] * a.sin() + x, p[0] * a.sin() + p[1] * a.cos()];
            let (a, b): (Vec<_>, Vec<_>) = (g[0].iter().map(|p| place(p, turn, 0.0)).collect(), g[1].iter().map(|p| place(p, other, far)).collect());
            for (p, shape) in a.iter().map(|p| (p, &b)).chain(b.iter().map(|p| (p, &a))) {
                if p[0] > far * z[0] as f64 / (z[0] + z[1]) as f64 - 3.0 * module && p[0] < far * z[0] as f64 / (z[0] + z[1]) as f64 + 3.0 * module {
                    least = least.min(inside(*p, shape));
                }
            }
        }
        least
    }

    #[test]
    fn gears_turn_together_without_a_collision() {
        for (z, module, degrees) in [([12, 60], 1.27, 14.5), ([10, 10], 1.27, 20.0), ([14, 14], 1.27, 14.5), ([20, 84], 0.79375, 20.0), ([40, 41], 1.0, 20.0)] {
            // Exact teeth touch each other; the short lines of this test are at most some micrometres off
            let touch = play(z, module, degrees, 0.0);
            assert!((-0.006..0.02).contains(&touch), "{z:?}: {touch}");
            // Both gears have thinner teeth, so each side of a tooth has the play of one gear
            let free = play(z, module, degrees, 0.1);
            assert!((0.085..0.11).contains(&free), "{z:?}: {free}");
        }
    }

    #[test]
    fn a_tooth_is_half_of_the_pitch() {
        let t = Teeth::new(40, 1.27, 20f64.to_radians(), 0.1);
        assert!((t.involute(t.roll(25.4)) * 25.4 * 2.0 - (1.27 * PI / 2.0 - 0.1)).abs() < 1e-9);
    }

    #[test]
    fn sprockets_are_closed_and_do_not_cross_themselves() {
        for (teeth, pitch, roller) in [(9, 6.35, 3.302), (16, 9.525, 5.08), (22, 6.35, 3.302), (60, 9.525, 5.08)] {
            let s = sprocket(teeth, pitch, roller);
            assert!(is_closed(&s));
            let points = flatten(&s);
            let angles: Vec<f64> = points.iter().map(|p| p[1].atan2(p[0])).collect();
            let back = angles.windows(2).filter(|w| (w[1] - w[0]).rem_euclid(TAU) > PI).count();
            assert_eq!(back, 0, "{teeth}: the outline goes back");
            let on_pitch = pitch / 2.0 / (PI / teeth as f64).sin();
            let a = area(&points);
            assert!(a > 0.8 * PI * on_pitch.powi(2) * 0.9 && a < PI * (on_pitch + pitch).powi(2), "{teeth}: {a}");
        }
    }

    #[test]
    fn grooves_have_the_published_sizes() {
        for profile in [BeltProfile::Htd5m, BeltProfile::Htd3m, BeltProfile::Gt2_3m, BeltProfile::Gt2_2m] {
            for (teeth, clearance) in [(12, 0.0), (18, 0.05), (36, 0.0), (72, 0.1)] {
                let p = pulley(teeth, profile, clearance);
                assert!(is_closed(&p), "{profile:?} {teeth}");
                let r: Vec<f64> = flatten(&p).iter().map(|p| p[0].hypot(p[1])).collect();
                let (low, high) = (r.iter().copied().fold(f64::MAX, f64::min), r.iter().copied().fold(0.0, f64::max));
                let g = profile.groove();
                assert!((high - profile.outside(teeth)).abs() < 1e-6, "{profile:?} {teeth}: {high}");
                assert!((low - (high - g.depth - clearance)).abs() < 1e-3, "{profile:?} {teeth}: {low}");
                // The arcs touch each other without a corner: both centres and the common point are on one line
                let center = |s: &Segment| match *s {
                    Segment::Arc { from, mid, to } => arc_of(from, mid, to).unwrap().0,
                    _ => panic!("a groove has only arcs"),
                };
                for (i, s) in p.iter().enumerate() {
                    let ((c, d), to) = ((center(s), center(&p[(i + 1) % p.len()])), ends(s).1);
                    let (u, v) = ([to[0] - c[0], to[1] - c[1]], [to[0] - d[0], to[1] - d[1]]);
                    let corner = (u[0] * v[1] - u[1] * v[0]) / u[0].hypot(u[1]) / v[0].hypot(v[1]);
                    assert!(corner.abs() < 1e-3, "{profile:?} {teeth}: corner {corner} after {i}");
                }
            }
        }
    }

    #[test]
    fn a_hexagon_has_the_right_width() {
        let top = flatten(&hexagon(12.7)).iter().map(|p| p[1]).fold(f64::MIN, f64::max);
        assert!((top - 6.35).abs() < 1e-9);
    }
}
