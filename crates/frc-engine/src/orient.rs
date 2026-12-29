//! Place of the file of a maker in the coordinates of a component. Makers draw in any direction; the library has one rule
//! for each kind of part, see [`crate::library::Component::features`].

use frc_geometry::protocol::{Solid, Surface};
use frc_model::math::{Vec3, add, dot, length, scale, sub, unit};
use frc_model::{Frame, Transform};

/// Round faces on one axis
struct Axis {
    point: Vec3,
    direction: Vec3,
    area: f64,
    radius: f64,
}

fn axes(solid: &Solid) -> Vec<Axis> {
    let mut out: Vec<Axis> = vec![];
    for f in &solid.faces {
        let Surface::Cylinder { center, axis, radius, .. } = f.surface else { continue };
        let same = |a: &&mut Axis| {
            let v = sub(center, a.point);
            dot(axis, a.direction).abs() > 0.99999 && length(sub(v, scale(a.direction, dot(v, a.direction)))) < 0.05
        };
        match out.iter_mut().find(same) {
            Some(a) => (a.area, a.radius) = (a.area + f.area, a.radius.max(radius)),
            None => out.push(Axis { point: center, direction: axis, area: f.area, radius }),
        }
    }
    out.sort_by(|a, b| b.area.total_cmp(&a.area));
    out
}

/// The axis of something that turns, from its mass: two of its three moments of inertia are equal. A tread or a hex bore has no round face.
fn spin(solid: &Solid) -> Option<Axis> {
    let [a, b, c, off @ ..] = solid.inertia;
    let most = a.max(b).max(c);
    if off.iter().any(|v| v.abs() > 0.02 * most) {
        return None;
    }
    let all = [a, b, c];
    let k = (0..3).find(|k| {
        let [i, j] = [(k + 1) % 3, (k + 2) % 3].map(|n| all[n]);
        (i - j).abs() < 0.04 * most && (all[*k] - i).abs() > 0.1 * most
    })?;
    Some(Axis { point: solid.center, direction: std::array::from_fn(|i| if i == k { 1.0 } else { 0.0 }), area: 0.0, radius: 0.0 })
}

/// Smallest and largest coordinate of the solid along a direction
fn span(solid: &Solid, d: Vec3) -> [f64; 2] {
    let (mut low, mut high) = (0.0, 0.0);
    for i in 0..3 {
        let (a, b) = (solid.low[i] * d[i], solid.high[i] * d[i]);
        (low, high) = (low + a.min(b), high + a.max(b));
    }
    [low, high]
}

/// `origin` becomes the zero point and `up` the Z axis. The X axis of the file stays X as well as possible.
fn standing(origin: Vec3, up: Vec3) -> Transform {
    let along = |v: Vec3| unit(sub(v, scale(up, dot(v, up)))).filter(|_| dot(v, up).abs() < 0.9);
    let x = along([1.0, 0.0, 0.0]).or_else(|| along([0.0, 1.0, 0.0])).unwrap_or([0.0, 0.0, 1.0]);
    Transform::from_frame(&Frame { origin, z: up, x }).inverse()
}

/// Outermost large flat face that looks along `d`: where a motor is screwed on
fn seat(solid: &Solid, d: Vec3) -> Option<f64> {
    let flat = || {
        solid.faces.iter().filter_map(move |f| match f.surface {
            Surface::Plane { center, normal, .. } if dot(normal, d) > 0.9999 => Some((dot(center, d), f.area)),
            _ => None,
        })
    };
    let largest = flat().map(|f| f.1).fold(0.0, f64::max);
    flat().filter(|f| f.1 > 0.3 * largest).map(|f| f.0).max_by(f64::total_cmp)
}

/// `up` is the direction that the file draws upwards
pub fn place(category: &str, solid: &Solid, up: Vec3) -> Transform {
    let middle = scale(add(solid.low, solid.high), 0.5);
    let size = sub(solid.high, solid.low);
    let all = axes(solid);
    // The point of an axis that is nearest to the middle
    let near = |a: &Axis| add(a.point, scale(a.direction, dot(sub(middle, a.point), a.direction)));
    // Turns about the axis `z` and has the coordinate `floor` along it at zero
    let on_axis = |a: &Axis, z: Vec3, floor: f64| standing(add(near(a), scale(z, floor - dot(near(a), z))), z);
    match category {
        "motor" => {
            if let Some(a) = all.first() {
                // The shaft leaves the body on the side where more is in front of the seat
                let side = |d: Vec3| seat(solid, d).map(|s| (span(solid, d)[1] - s, d, s));
                let sides = [side(a.direction), side(scale(a.direction, -1.0))];
                if let Some((_, shaft, face)) = sides.into_iter().flatten().max_by(|a, b| a.0.total_cmp(&b.0)) {
                    return on_axis(a, scale(shaft, -1.0), -face);
                }
            }
        }
        "wheel" | "bearing" | "shaft" | "power_transmission" => {
            let spin = spin(solid);
            let turns = |a: &&Axis| spin.as_ref().is_none_or(|s| dot(a.direction, s.direction).abs() > 0.9999);
            if let Some(a) = all.iter().filter(turns).find(|a| length(sub(near(a), middle)) < 0.02 * length(size) + 0.5).or(spin.as_ref()) {
                let z = if dot(a.direction, up) < -1e-6 { scale(a.direction, -1.0) } else { a.direction };
                return on_axis(a, z, span(solid, z)[0]);
            }
        }
        "swerve_module" => {
            let floor = span(solid, up)[0];
            // The wheel is the only large round thing that touches the floor
            let wheel = |a: &&Axis| dot(a.direction, up).abs() < 0.01 && a.radius > 20.0 && (dot(a.point, up) - a.radius - floor).abs() < 6.0;
            if let Some(a) = all.iter().find(wheel) {
                // The middle of the tread, not of the whole module
                let round: Vec<Vec3> = solid.faces.iter().filter_map(|f| match f.surface {
                    Surface::Cylinder { center, axis, radius, .. } if dot(axis, a.direction).abs() > 0.99999 && (radius - a.radius).abs() < 0.5 => Some(center),
                    _ => None,
                }).collect();
                let sum = round.iter().fold([0.0; 3], |s, c| add(s, *c));
                let c = scale(sum, 1.0 / round.len().max(1) as f64);
                let stands = standing(add(c, scale(up, floor - dot(c, up))), up);
                // The rest of a module is on the inner side of its wheel. In the front left corner that is behind and to the right.
                let turns = (0..4).map(|n| Transform::turn([0.0, 0.0, 1.0], f64::from(n) * std::f64::consts::FRAC_PI_2).then_local(&stands));
                let inner = |t: &Transform| { let [x, y, _] = t.point(middle); -x - y };
                return turns.max_by(|a, b| (inner(a) + 1e-6).total_cmp(&inner(b))).unwrap_or(stands);
            }
        }
        _ => {}
    }
    standing(add(middle, scale(up, span(solid, up)[0] - dot(middle, up))), up)
}

#[cfg(test)]
mod tests {
    use super::*;
    use frc_geometry::protocol::Face;

    fn face(surface: Surface, area: f64) -> Face {
        Face { surface, area, triangles: 1, color: 0 }
    }

    fn solid(low: Vec3, high: Vec3, faces: Vec<Face>) -> Solid {
        Solid {
            volume: 1.0, area: 1.0, center: [0.0; 3], inertia: [0.0; 6], low, high, bodies: 1, faces, edges: vec![], vertices: 0, triangles: 0,
            edge_points: 0, coarse: vec![], ms: 0.0,
        }
    }

    fn near(a: Vec3, b: Vec3) {
        assert!(length(sub(a, b)) < 1e-9, "{a:?} is not {b:?}");
    }

    #[test]
    fn a_wheel_without_round_faces_turns_about_its_mass() {
        // Only the small rollers are round, and they lie across
        let roller = face(Surface::Cylinder { center: [0.0, 5.0, 0.0], axis: [0.6, 0.0, 0.8], x: [0.0, 1.0, 0.0], radius: 4.0, hole: false }, 100.0);
        let mut s = solid([-50.0, 0.0, -50.0], [50.0, 10.0, 50.0], vec![roller]);
        (s.inertia, s.center) = ([6.0, 10.0, 6.0, 0.0, 0.0, 0.0], [0.0, 5.0, 0.0]);
        near(place("wheel", &s, [0.0, 0.0, 1.0]).point([0.0, 0.0, 0.0]), [0.0; 3]);
        near(place("wheel", &s, [0.0, 0.0, 1.0]).point([0.0, 10.0, 0.0]), [0.0, 0.0, 10.0]);
    }

    #[test]
    fn a_motor_stands_on_its_seat_with_the_shaft_below() {
        let round = |radius, x: f64, area| face(Surface::Cylinder { center: [x, 7.0, 5.0], axis: [1.0, 0.0, 0.0], x: [0.0, 1.0, 0.0], radius, hole: false }, area);
        let flat = |x, n: f64, area| face(Surface::Plane { center: [x, 7.0, 5.0], normal: [n, 0.0, 0.0], x: [0.0, 1.0, 0.0] }, area);
        // The body goes from 0 to 50 along X and the shaft from 50 to 80
        let s = solid([0.0, -23.0, -25.0], [80.0, 37.0, 35.0], vec![round(30.0, 25.0, 9000.0), round(4.0, 65.0, 700.0), flat(0.0, -1.0, 2800.0), flat(50.0, 1.0, 2700.0), flat(80.0, 1.0, 50.0)]);
        let t = place("motor", &s, [0.0, 0.0, 1.0]);
        near(t.point([50.0, 7.0, 5.0]), [0.0; 3]);
        near(t.point([0.0, 7.0, 5.0]), [0.0, 0.0, 50.0]);
        near(t.point([80.0, 7.0, 5.0]), [0.0, 0.0, -30.0]);
    }

    #[test]
    fn a_wheel_lies_on_its_side_and_other_parts_keep_their_direction() {
        let round = face(Surface::Cylinder { center: [10.0, 0.0, 0.0], axis: [0.0, 1.0, 0.0], x: [1.0, 0.0, 0.0], radius: 50.0, hole: false }, 9000.0);
        let s = solid([-40.0, -12.0, -50.0], [60.0, 12.0, 50.0], vec![round]);
        near(place("wheel", &s, [0.0, 0.0, 1.0]).point([10.0, -12.0, 0.0]), [0.0; 3]);
        let other = place("electronics", &s, [0.0, 1.0, 0.0]);
        near(other.point([10.0, -12.0, 0.0]), [0.0; 3]);
        near(other.point([11.0, 12.0, 0.0]), [1.0, 0.0, 24.0]);
    }

    #[test]
    fn a_swerve_module_stands_with_its_wheel_on_the_origin() {
        let tread = face(Surface::Cylinder { center: [66.0, -66.0, 50.0], axis: [1.0, 0.0, 0.0], x: [0.0, 1.0, 0.0], radius: 50.0, hole: false }, 9000.0);
        let s = solid([0.0, -189.0, 0.0], [189.0, 0.0, 156.0], vec![tread]);
        let t = place("swerve_module", &s, [0.0, 0.0, 1.0]);
        near(t.point([66.0, -66.0, 0.0]), [0.0; 3]);
        // The far corner of the module is on the inner side of the front left corner of a robot
        near(t.point([189.0, -189.0, 0.0]), [-123.0, -123.0, 0.0]);
    }
}
