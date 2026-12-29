//! Messages of the geometry process.
//!
//! A request is one JSON line: `{"id": 1, "request": Request}`. The answer is one JSON line `{"id": 1, "ok": ..., "error":
//! null, "bytes": n}` and then `n` bytes. The bytes of a body are, little-endian: positions and normals (3 × f32 for each
//! vertex), indices (3 × u32 for each triangle), points of the edges (3 × f32).

use frc_model::math::Vec3;
use frc_model::{Feature, FeatureKind, Id, Transform};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Request {
    /// The answer is empty; used to start the process early
    Ready,
    /// The answer is [`Solid`]
    Build {
        steps: Vec<FeatureKind>,
        /// Smaller triangles, for files
        #[serde(default)]
        fine: bool,
    },
    /// The bytes are the STEP file. `nodes` refer to products, and after them to earlier nodes; the last node is the root.
    Step { products: Vec<Product>, nodes: Vec<Node> },
    /// The answer is the volume that `a` and `b` share, in mm³. `transform` places `b` in the coordinates of `a`.
    Overlap { a: Vec<FeatureKind>, b: Vec<FeatureKind>, transform: Transform },
    /// The answer is one [`View`] for each pair of a direction to the viewer and a direction to the right
    Views { steps: Vec<FeatureKind>, directions: Vec<(Vec3, Vec3)> },
    /// Ends the process as a crash in OCCT would do it; for tests
    Crash,
    /// Never answers; for tests
    Hang,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Product {
    pub name: String,
    pub steps: Vec<FeatureKind>,
    /// Red, green, blue from 0 to 1
    pub color: Vec3,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Node {
    pub name: String,
    pub children: Vec<Child>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Child {
    pub name: String,
    pub index: usize,
    pub transform: Transform,
}

/// An operation that failed. The process stays usable.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Fault {
    /// Position of the failed step in the request
    pub step: Option<usize>,
    pub message: String,
}

impl Fault {
    pub fn new(step: Option<usize>, message: impl Into<String>) -> Self {
        Fault { step, message: message.into() }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "surface", rename_all = "snake_case")]
pub enum Surface {
    /// With the outward normal
    Plane { center: Vec3, normal: Vec3, x: Vec3 },
    /// `center` is on the axis, in the middle of the face
    Cylinder { center: Vec3, axis: Vec3, x: Vec3, radius: f64, hole: bool },
    Other,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Face {
    #[serde(flatten)]
    pub surface: Surface,
    pub area: f64,
    /// Number of triangles; the faces are in the order of the triangles
    pub triangles: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "curve", rename_all = "snake_case")]
pub enum Curve {
    Line,
    Circle { center: Vec3, axis: Vec3, radius: f64 },
    Other,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Edge {
    #[serde(flatten)]
    pub curve: Curve,
    pub start: Vec3,
    pub middle: Vec3,
    pub end: Vec3,
    /// Number of points in the edge data
    pub points: u32,
}

/// Exact measures from OCCT, not from the mesh, and the sizes of the mesh
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Solid {
    pub volume: f64,
    pub area: f64,
    pub center: Vec3,
    /// xx, yy, zz, xy, xz, yz about the centre of mass, in mm^5 for the density 1
    pub inertia: [f64; 6],
    pub low: Vec3,
    pub high: Vec3,
    /// Separate bodies; more than one is usually a mistake
    pub bodies: usize,
    pub faces: Vec<Face>,
    pub edges: Vec<Edge>,
    pub vertices: usize,
    pub triangles: usize,
    pub edge_points: usize,
    /// Time in the geometry process
    pub ms: f64,
}

/// What a viewer sees of the edges, in millimetres from the origin of the part
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct View {
    pub lines: Vec<ViewLine>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ViewLine {
    pub hidden: bool,
    pub points: Vec<[f64; 2]>,
}

/// Checked geometry of one part
#[derive(Clone, Debug, PartialEq)]
pub struct Body {
    pub solid: Solid,
    /// As the geometry process sent it, ready for the viewport
    pub mesh: Vec<u8>,
}

fn floats(bytes: &[u8]) -> impl Iterator<Item = f32> + '_ {
    bytes.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b))
}

impl Body {
    pub fn positions(&self) -> Vec<[f32; 3]> {
        let all: Vec<f32> = floats(&self.mesh[..self.solid.vertices * 12]).collect();
        all.as_chunks::<3>().0.to_vec()
    }

    pub fn triangles(&self) -> Vec<[u32; 3]> {
        let start = self.solid.vertices * 24;
        let all: Vec<u32> =
            self.mesh[start..start + self.solid.triangles * 12].as_chunks::<4>().0.iter().map(|b| u32::from_le_bytes(*b)).collect();
        all.as_chunks::<3>().0.to_vec()
    }

    /// Points of each edge
    pub fn edge_lines(&self) -> Vec<Vec<[f32; 3]>> {
        let start = self.solid.vertices * 24 + self.solid.triangles * 12;
        let all: Vec<f32> = floats(&self.mesh[start..]).collect();
        let mut points = all.as_chunks::<3>().0.iter().copied();
        self.solid.edges.iter().map(|e| points.by_ref().take(e.points as usize).collect()).collect()
    }

    /// Only geometry that passes may be shown: the lengths agree, all numbers are finite, each vertex exists, and the
    /// closed mesh has nearly the volume of the solid.
    pub fn check(&self) -> Result<(), String> {
        let s = &self.solid;
        if self.mesh.len() != s.vertices * 24 + s.triangles * 12 + s.edge_points * 12 {
            return Err("the mesh has the wrong length".into());
        }
        if s.faces.iter().map(|f| f.triangles as usize).sum::<usize>() != s.triangles
            || s.edges.iter().map(|e| e.points as usize).sum::<usize>() != s.edge_points
        {
            return Err("the faces or the edges do not give the mesh".into());
        }
        if !(s.volume.is_finite() && s.volume > 0.0) || s.low.iter().chain(&s.high).any(|v| !v.is_finite()) {
            return Err("the solid has no volume".into());
        }
        if floats(&self.mesh[..s.vertices * 24]).any(|v| !v.is_finite()) {
            return Err("the mesh has a number that is not finite".into());
        }
        let (points, triangles) = (self.positions(), self.triangles());
        if triangles.iter().flatten().any(|&i| i as usize >= points.len()) {
            return Err("a triangle has a vertex that does not exist".into());
        }
        // Relative to the centre, so a large distance from the origin does not reduce the accuracy
        let p = |i: u32| -> Vec3 { std::array::from_fn(|k| points[i as usize][k] as f64 - s.center[k]) };
        let six: f64 = triangles.iter().map(|t| t.map(p)).map(|[a, b, c]| frc_model::math::dot(a, frc_model::math::cross(b, c))).sum();
        // A coarse mesh of round parts is smaller than the solid
        if (six / 6.0 - s.volume).abs() > 0.05 * s.volume {
            return Err(format!("the mesh has the volume {}, the solid {}", six / 6.0, s.volume));
        }
        Ok(())
    }
}

/// The active steps without names. Two parts with the same shape give the same steps, so they share one body. The second
/// list has the feature of each step.
pub fn canonical(features: &[Feature]) -> (Vec<FeatureKind>, Vec<Id>) {
    let (mut steps, mut ids) = (vec![], vec![]);
    let mut number: HashMap<Id, Id> = HashMap::new();
    for f in features.iter().filter(|f| f.enabled) {
        let mut kind = f.kind.clone();
        if let FeatureKind::LinearPattern { feature, .. } | FeatureKind::CircularPattern { feature, .. } | FeatureKind::Mirror { feature, .. } =
            &mut kind
        {
            // A repeat of a step that is switched off is also off
            let Some(n) = number.get(feature) else { continue };
            *feature = *n;
        }
        number.insert(f.id, Id::from_number(steps.len() as u128));
        steps.push(kind);
        ids.push(f.id);
    }
    (steps, ids)
}

#[cfg(test)]
mod tests {
    use super::*;
    use frc_model::Part;

    #[test]
    fn equal_shapes_give_equal_steps() {
        let mut a = Part::plate("A", 100.0, 50.0, 3.0);
        let mirror = |feature| Feature::new("M", FeatureKind::Mirror { feature, center: [0.0; 3], normal: [1.0, 0.0, 0.0] });
        a.features.push(mirror(a.features[0].id));
        let mut b = Part::plate("B", 100.0, 50.0, 3.0);
        b.features.push(mirror(b.features[0].id));
        assert_eq!(canonical(&a.features).0, canonical(&b.features).0);
        assert_eq!(canonical(&a.features).1, [a.features[0].id, a.features[1].id]);
        b.features[0].enabled = false;
        assert!(canonical(&b.features).0.is_empty());
    }
}
