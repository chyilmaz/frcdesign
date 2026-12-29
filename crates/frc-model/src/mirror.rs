//! The same part on the other side of a plane, with all its steps

use crate::math::{Frame, Vec3, add, dot, scale, sub, unit};
use crate::part::{EdgeSet, FeatureKind};
use crate::sketch::{ConstraintKind, CurveKind, Sketch};
use crate::{Error, Id, Part, Result, Transform};

/// A plane that things are mirrored on
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Plane {
    pub point: Vec3,
    pub normal: Vec3,
}

impl Plane {
    pub fn checked(self) -> Result<Plane> {
        let normal = unit(self.normal).filter(|_| self.point.iter().all(|v| v.is_finite())).ok_or_else(|| Error::Validation("a direction must not be zero".into()))?;
        Ok(Plane { normal, ..self })
    }

    pub fn direction(&self, v: Vec3) -> Vec3 {
        sub(v, scale(self.normal, 2.0 * dot(v, self.normal)))
    }

    pub fn of(&self, p: Vec3) -> Vec3 {
        add(self.direction(sub(p, self.point)), self.point)
    }

    /// The same plane for coordinates that `t` brings to the ones of this plane
    pub fn within(&self, t: &Transform) -> Plane {
        let back = t.inverse();
        Plane { point: back.point(self.point), normal: back.direction(self.normal) }
    }

    /// Mirrored on `inner` in its own coordinates, placed by `t`, and mirrored on this plane. Two mirrors are a turn.
    pub fn around(&self, t: &Transform, inner: &Plane) -> Transform {
        let of = |v: Vec3| self.direction(t.direction(inner.direction(v)));
        let frame = Frame { origin: self.of(t.point(inner.of([0.0; 3]))), z: of([0.0, 0.0, 1.0]), x: of([1.0, 0.0, 0.0]) };
        Transform::from_frame(&frame)
    }

    /// Y points the other way, because a mirrored frame is left-handed
    fn frame(&self, f: &Frame) -> Frame {
        Frame { origin: self.of(f.origin), z: self.direction(f.z), x: self.direction(f.x) }
    }
}

fn sketch(s: &mut Sketch) {
    s.points.iter_mut().for_each(|p| p.y = -p.y);
    for c in &mut s.curves {
        if let CurveKind::Arc { a, b, .. } = &mut c.kind {
            std::mem::swap(a, b);
        }
    }
    for c in &mut s.constraints {
        if let ConstraintKind::Fixed { y: v, .. } | ConstraintKind::DistanceY { value: v, .. } | ConstraintKind::Angle { degrees: v, .. } = &mut c.kind {
            *v = -*v;
        }
    }
}

fn step(kind: &mut FeatureKind, plane: &Plane) -> Result<()> {
    use FeatureKind::*;
    match kind {
        Box { frame, size, .. } => {
            let y = plane.direction(frame.y());
            *frame = plane.frame(frame);
            frame.origin = add(frame.origin, scale(y, size[1]));
        }
        Tube { frame, .. } | Cylinder { frame, .. } | HexShaft { frame, .. } | Gear { frame, .. } | Pulley { frame, .. } | Sprocket { frame, .. } => *frame = plane.frame(frame),
        // Letters stay readable: the text starts on the other side
        Text { frame, .. } => {
            *frame = plane.frame(frame);
            frame.x = scale(frame.x, -1.0);
        }
        Extrude { frame, sketch: s, .. } | Revolve { frame, sketch: s, .. } => {
            *frame = plane.frame(frame);
            sketch(s);
        }
        Hole { frame, points, .. } => {
            *frame = plane.frame(frame);
            points.iter_mut().for_each(|p| p[1] = -p[1]);
        }
        Fillet { edges, .. } | Chamfer { edges, .. } => match edges {
            EdgeSet::All => {}
            EdgeSet::Parallel { direction } => *direction = plane.direction(*direction),
            EdgeSet::Near { points } => points.iter_mut().for_each(|p| *p = plane.of(*p)),
        },
        LinearPattern { direction, second, .. } => {
            *direction = plane.direction(*direction);
            if let Some(s) = second {
                s.direction = plane.direction(s.direction);
            }
        }
        // The turn goes the other way round
        CircularPattern { center, axis, .. } => (*center, *axis) = (plane.of(*center), scale(plane.direction(*axis), -1.0)),
        Mirror { center, normal, .. } => (*center, *normal) = (plane.of(*center), plane.direction(*normal)),
        Step { .. } => return Err(Error::Validation("a STEP file cannot be mirrored".into())),
        Bodies { bodies } => bodies.iter_mut().flat_map(|b| &mut b.steps).try_for_each(|s| step(s, plane))?,
    }
    Ok(())
}

impl Part {
    /// A new part that is this one on the other side of a plane
    pub fn mirrored(&self, plane: &Plane) -> Result<Part> {
        let (plane, mut part) = (plane.checked()?, Part { id: Id::new(), ..self.clone() });
        for f in &mut part.features {
            step(&mut f.kind, &plane)?;
            if f.kind.frame().is_some_and(|x| x.validate().is_err()) {
                return Err(Error::Validation(format!("{:?} cannot be mirrored", self.name)));
            }
        }
        // The record of a maker would build the part again as it was. What the part is for the rules stays.
        let made = part.extra.remove("make");
        if let Some(id) = made.as_ref().and_then(|r| r["id"].as_str()).filter(|id| ["bumper", "outside", "piece", "field"].contains(id)) {
            part.extra.entry("aside").or_insert(id.into());
        }
        Ok(part)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::length;

    #[test]
    fn two_mirrors_are_a_turn() {
        let t = Transform::translation([40.0, 5.0, 7.0]).then_local(&Transform::turn([1.0, 2.0, 0.5], 0.7));
        let (outer, inner) = (Plane { point: [0.0, 3.0, 0.0], normal: [0.0, 1.0, 0.0] }, Plane { point: [10.0, 0.0, 0.0], normal: [1.0, 0.0, 0.0] });
        let both = outer.around(&t, &inner);
        for p in [[0.0; 3], [12.0, -4.0, 9.0], [3.0, 80.0, -20.0]] {
            assert!(length(sub(both.point(p), outer.of(t.point(inner.of(p))))) < 1e-9);
        }
    }
}
