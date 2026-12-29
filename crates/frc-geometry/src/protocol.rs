//! Messages of the geometry process.
//!
//! A request is one JSON line: `{"id": 1, "request": Request}`. The answer is one JSON line `{"id": 1, "ok": ..., "error":
//! null, "bytes": n}` and then `n` bytes. The bytes of a body are, little-endian: positions and normals (3 × f32 for each
//! vertex), indices (3 × u32 for each triangle), points of the edges (3 × f32), then the indices of each coarser mesh. The
//! coarser meshes use the same vertices.

use crate::tree::Tree;
use frc_model::math::Vec3;
use frc_model::{Feature, FeatureKind, Id, Transform};
use std::sync::{Arc, OnceLock};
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
    /// The answer is [`Solid`] without triangles and edges
    Describe { steps: Vec<FeatureKind> },
    /// The bytes are the STEP file. `nodes` refer to products, and after them to earlier nodes; the last node is the root.
    Step { products: Vec<Product>, nodes: Vec<Node> },
    /// Products of a STEP file in the assets. The answer is a [`Split`]; the bytes are one STEP file for each part.
    Split { sha256: String },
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

/// What is in a STEP file with several products. Numbers are places in `products`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Split {
    pub products: Vec<SplitProduct>,
    pub uses: Vec<SplitUse>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SplitProduct {
    pub name: String,
    pub assembly: bool,
    /// 0x1rrggbb, or 0 when the file gave no colour
    pub color: u32,
    /// Bytes of its own file; nothing for an assembly
    pub size: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SplitUse {
    /// `None` at the top of the file
    pub parent: Option<usize>,
    pub child: usize,
    pub name: String,
    pub transform: Transform,
    pub color: u32,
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
    /// 0x1rrggbb, or 0 when the file gave no colour
    #[serde(default, skip_serializing_if = "none")]
    pub color: u32,
}

fn none(v: &u32) -> bool {
    *v == 0
}

/// A mesh with fewer triangles, for a picture from far away
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Coarse {
    pub triangles: usize,
    /// Largest distance from the first mesh, in mm
    pub error: f64,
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
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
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
    /// From fine to coarse
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub coarse: Vec<Coarse>,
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
#[derive(Clone)]
pub struct Body {
    pub solid: Solid,
    /// As the geometry process sent it, ready for the viewport
    pub mesh: Vec<u8>,
    tree: OnceLock<Arc<Tree>>,
}

impl PartialEq for Body {
    fn eq(&self, other: &Body) -> bool {
        self.solid == other.solid && self.mesh == other.mesh
    }
}

impl std::fmt::Debug for Body {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "Body({:?}, {} bytes)", self.solid, self.mesh.len())
    }
}

fn floats(bytes: &[u8]) -> impl Iterator<Item = f32> + '_ {
    bytes.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b))
}

impl Body {
    pub fn new(solid: Solid, mesh: Vec<u8>) -> Body {
        Body { solid, mesh, tree: OnceLock::new() }
    }

    /// For rays; made at the first use
    pub fn tree(&self) -> &Tree {
        self.tree.get_or_init(|| Arc::new(Tree::new(self)))
    }

    /// Points and triangles that are at most 0.3 mm away from the mesh, for the sizes of a robot
    pub fn rough(&self) -> (Vec<[f32; 3]>, Vec<[u32; 3]>) {
        let (points, fine) = (self.positions(), self.triangles());
        let mut start = self.solid.vertices * 24 + self.solid.triangles * 12 + self.solid.edge_points * 12;
        let mut best = fine;
        for c in &self.solid.coarse {
            let end = start + c.triangles * 12;
            if c.error <= 0.3 {
                let all: Vec<u32> = self.mesh[start..end].as_chunks::<4>().0.iter().map(|b| u32::from_le_bytes(*b)).collect();
                best = all.as_chunks::<3>().0.to_vec();
            }
            start = end;
        }
        // Only the points that are used
        let (mut new, mut out) = (vec![u32::MAX; points.len()], vec![]);
        for i in best.iter_mut().flatten() {
            let n = &mut new[*i as usize];
            if *n == u32::MAX {
                *n = out.len() as u32;
                out.push(points[*i as usize]);
            }
            *i = *n;
        }
        (out, best)
    }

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
        let all: Vec<f32> = floats(&self.mesh[start..start + self.solid.edge_points * 12]).collect();
        let mut points = all.as_chunks::<3>().0.iter().copied();
        self.solid.edges.iter().map(|e| points.by_ref().take(e.points as usize).collect()).collect()
    }

    /// Only geometry that passes may be shown: the lengths agree, all numbers are finite, each vertex exists, and the
    /// closed mesh has nearly the volume of the solid. The file of a maker can have open surfaces, so `bought` skips the volume.
    pub fn check(&self, bought: bool) -> Result<(), String> {
        let s = &self.solid;
        if self.mesh.len() != s.vertices * 24 + (s.triangles + s.coarse.iter().map(|c| c.triangles).sum::<usize>()) * 12 + s.edge_points * 12 {
            return Err("the mesh has the wrong length".into());
        }
        if s.faces.iter().map(|f| f.triangles as usize).sum::<usize>() != s.triangles
            || s.edges.iter().map(|e| e.points as usize).sum::<usize>() != s.edge_points
        {
            return Err("the faces or the edges do not give the mesh".into());
        }
        if !(s.volume.is_finite() && (bought || s.volume > 0.0)) || s.low.iter().chain(&s.high).any(|v| !v.is_finite()) {
            return Err("the solid has no volume".into());
        }
        if floats(&self.mesh[..s.vertices * 24]).any(|v| !v.is_finite()) {
            return Err("the mesh has a number that is not finite".into());
        }
        let (points, triangles) = (self.positions(), self.triangles());
        if triangles.iter().flatten().any(|&i| i as usize >= points.len()) {
            return Err("a triangle has a vertex that does not exist".into());
        }
        if bought {
            return Ok(());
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
