//! Outlines in a plane for the steps that sweep one.

use frc_model::math::{Vec3, add, scale};
use frc_model::sketch::{Region, Segment};
use frc_model::{Bore, FeatureKind, Frame, Mode};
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
        Gear { frame, teeth, module_mm, width, pressure_angle, bore } => {
            along(frame, *width, vec![region(gear(*teeth, *module_mm, pressure_angle.to_radians()), hole(bore))], Mode::Add)
        }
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

/// Half of the angle of a tooth at the radius `r`
fn half_tooth(teeth: u32, pitch_radius: f64, pressure_angle: f64, r: f64) -> f64 {
    let involute = |a: f64| a.tan() - a;
    let base = pitch_radius * pressure_angle.cos();
    PI / (2.0 * teeth as f64) + involute(pressure_angle) - involute((base / r).min(1.0).acos())
}

/// Standard full-depth teeth: addendum 1 module, dedendum 1.25 modules. Each involute flank is two arcs through exact
/// points. Below the base circle the flank is a straight line to the centre, so an undercut is not shown.
fn gear(teeth: u32, module: f64, pressure_angle: f64) -> Vec<Segment> {
    let pitch = module * teeth as f64 / 2.0;
    let (base, tip, root) = (pitch * pressure_angle.cos(), pitch + module, pitch - 1.25 * module);
    let start = base.max(root);
    // Equal steps of the roll angle
    let roll = |r: f64| ((r / base).powi(2) - 1.0).max(0.0).sqrt();
    let radii: [f64; 5] = std::array::from_fn(|i| {
        let t = roll(start) + (roll(tip) - roll(start)) * i as f64 / 4.0;
        if i == 4 { tip } else { base * (1.0 + t * t).sqrt() }
    });
    let half = |r: f64| half_tooth(teeth, pitch, pressure_angle, r);
    let mut out = vec![];
    for i in 0..teeth {
        let middle = TAU * i as f64 / teeth as f64;
        let low = |r: f64| polar(r, middle - half(r));
        let high = |r: f64| polar(r, middle + half(r));
        let foot = half(start);
        if root < base {
            out.push(Segment::Line { from: polar(root, middle - foot), to: low(start) });
        }
        out.push(Segment::Arc { from: low(radii[0]), mid: low(radii[1]), to: low(radii[2]) });
        out.push(Segment::Arc { from: low(radii[2]), mid: low(radii[3]), to: low(radii[4]) });
        out.push(Segment::Arc { from: low(tip), mid: polar(tip, middle), to: high(tip) });
        out.push(Segment::Arc { from: high(radii[4]), mid: high(radii[3]), to: high(radii[2]) });
        out.push(Segment::Arc { from: high(radii[2]), mid: high(radii[1]), to: high(radii[0]) });
        if root < base {
            out.push(Segment::Line { from: high(start), to: polar(root, middle + foot) });
        }
        let next = middle + TAU / teeth as f64;
        out.push(Segment::Arc { from: polar(root, middle + foot), mid: polar(root, (middle + next) / 2.0), to: polar(root, next - foot) });
    }
    out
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
            Segment::Line { from, to } | Segment::Arc { from, to, .. } => (*from, *to),
            Segment::Circle { .. } => unreachable!(),
        }
    }

    fn is_closed(outline: &[Segment]) -> bool {
        (0..outline.len()).all(|i| {
            let (a, b) = (ends(&outline[i]).1, ends(&outline[(i + 1) % outline.len()]).0);
            (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-9
        })
    }

    #[test]
    fn gear_flanks_are_involutes() {
        // 20 DP, 14.5 degrees, as used for hex shaft gears
        let (module, alpha) = (25.4 / 20.0, 14.5f64.to_radians());
        for teeth in [12, 20, 60, 84] {
            let g = gear(teeth, module, alpha);
            assert!(is_closed(&g), "{teeth}");
            let pitch = module * teeth as f64 / 2.0;
            let mut worst: f64 = 0.0;
            for s in &g[..if module * (teeth as f64 / 2.0 - 1.25) < pitch * alpha.cos() { 7 } else { 5 }] {
                let &Segment::Arc { from, mid, to } = s else { continue };
                let (Some((c, r, a, sweep)), radius) = (arc_of(from, mid, to), |p: [f64; 2]| p[0].hypot(p[1])) else { continue };
                if (radius(from) - radius(to)).abs() < 1e-9 {
                    continue; // tip and root
                }
                for i in 0..=20 {
                    let p = [c[0] + r * (a + sweep * i as f64 / 20.0).cos(), c[1] + r * (a + sweep * i as f64 / 20.0).sin()];
                    let exact = half_tooth(teeth, pitch, alpha, radius(p));
                    worst = worst.max((p[1].atan2(p[0]).abs() - exact).abs() * radius(p));
                }
            }
            assert!(worst < 0.01, "{teeth} teeth: the flank is {worst} mm off");
        }
    }

    #[test]
    fn a_tooth_is_half_of_the_pitch() {
        let (r, alpha) = (25.4, 20f64.to_radians());
        assert!((half_tooth(40, r, alpha, r) * r * 2.0 - 1.27 * PI / 2.0).abs() < 1e-9);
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
    fn a_hexagon_has_the_right_width() {
        let top = flatten(&hexagon(12.7)).iter().map(|p| p[1]).fold(f64::MIN, f64::max);
        assert!((top - 6.35).abs() < 1e-9);
    }
}
