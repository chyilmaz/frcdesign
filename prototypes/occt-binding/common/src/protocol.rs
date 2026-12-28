//! Typed messages of the `build_box` operation, version 1.
//!
//! Request line: `{"id": 1, "op": "build_box", "request": BoxRequest}`. Answer line: `{"id": 1, "ok": BoxAnswer, "error":
//! null, "code": null, "bytes": n}`, then `n` bytes: positions, normals (3 × f32 for each vertex) and indices (3 × u32 for
//! each triangle), little-endian. This is the layout that the viewport already reads.
//!
//! Lengths are millimetres. A box has its low corner in `at`; width is along X, height along Y and thickness along Z.

use crate::{Mesh, Vec3};
use serde::{Deserialize, Serialize};

pub const VERSION: u32 = 1;

/// Limits of the geometry process for each dimension, in millimetres. They are not limits of the document.
/// Below the minimum a dimension comes near the tolerance of OCCT (1e-7 mm). Above the maximum the 32-bit numbers of the
/// mesh are coarser than 0.008 mm.
pub const MIN_SIZE: f64 = 0.001;
pub const MAX_SIZE: f64 = 100_000.0;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Unit {
    #[serde(rename = "mm")]
    Millimetre,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BoxRequest {
    pub v: u32,
    pub unit: Unit,
    /// Width, height, thickness
    pub size: Vec3,
    pub at: Vec3,
}

impl BoxRequest {
    pub fn new(size: Vec3) -> Self {
        BoxRequest { v: VERSION, unit: Unit::Millimetre, size, at: [0.0; 3] }
    }

    /// Used by the core before it sends, and by the geometry process before it builds
    pub fn validate(&self) -> Result<(), Fault> {
        if self.v != VERSION {
            return Err(Fault::new(
                Code::InvalidRequest,
                format!("build_box version {} is not supported, only {VERSION}", self.v),
            ));
        }
        for (name, value) in ["width", "height", "thickness"].into_iter().zip(self.size) {
            if !(MIN_SIZE..=MAX_SIZE).contains(&value) {
                let text = format!("{name} must be from {MIN_SIZE} to {MAX_SIZE} mm, got {value}");
                return Err(Fault::new(Code::InvalidDimension, text));
            }
        }
        if let Some(bad) = self.at.iter().find(|v| !(-MAX_SIZE..=MAX_SIZE).contains(*v)) {
            return Err(Fault::new(Code::InvalidDimension, format!("position must be within {MAX_SIZE} mm, got {bad}")));
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Code {
    /// Not JSON, an unknown operation, a missing or unknown field, or another version
    InvalidRequest,
    InvalidDimension,
    /// OCCT reported an error, or its result is not a valid solid
    Kernel,
}

/// An operation that failed. The process stays usable.
#[derive(Clone, Debug, PartialEq)]
pub struct Fault {
    pub code: Code,
    pub message: String,
}

impl Fault {
    pub fn new(code: Code, message: impl Into<String>) -> Self {
        Fault { code, message: message.into() }
    }
}

impl From<String> for Fault {
    fn from(message: String) -> Self {
        Fault::new(Code::Kernel, message)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BoxAnswer {
    pub v: u32,
    /// What was built, as the geometry process read it
    pub request: BoxRequest,
    pub solid: Solid,
    pub mesh: MeshSize,
    pub ms: Milliseconds,
}

/// Exact measures of the solid from OCCT, not from the mesh
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Solid {
    /// The shape is one solid and not, for example, a shell
    pub solid: bool,
    /// Result of `BRepCheck_Analyzer`
    pub valid: bool,
    pub vertices: usize,
    pub edges: usize,
    pub volume: f64,
    pub area: f64,
    pub center: Vec3,
    pub low: Vec3,
    pub high: Vec3,
    /// In the order of the triangles in the mesh
    pub faces: Vec<Face>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Face {
    #[serde(flatten)]
    pub surface: Surface,
    /// Number of triangles of this face
    pub triangles: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "surface", rename_all = "snake_case")]
pub enum Surface {
    /// With the outward normal
    Plane {
        normal: Vec3,
    },
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct MeshSize {
    pub vertices: usize,
    pub triangles: usize,
}

/// Times inside the geometry process
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Milliseconds {
    pub solid: f64,
    pub mesh_and_measures: f64,
    pub payload: f64,
}

impl BoxAnswer {
    /// Compares the answer and its mesh with the request. Only geometry that passes may replace older geometry.
    pub fn check(&self, request: &BoxRequest, payload: &[u8]) -> Result<(), String> {
        if self.v != VERSION || self.request != *request {
            return Err("the answer is for another request".into());
        }
        let s = &self.solid;
        if !s.solid || !s.valid || (s.vertices, s.edges, s.faces.len()) != (8, 12, 6) {
            return Err("the shape is not a valid box".into());
        }
        let near = |a: f64, b: f64, tolerance: f64| (a - b).abs() <= tolerance; // false for NaN
        let volume: f64 = request.size.iter().product();
        if !near(s.volume, volume, 1e-9 * volume) {
            return Err(format!("volume {}, expected {volume}", s.volume));
        }
        for i in 0..3 {
            let (low, high) = (request.at[i], request.at[i] + request.size[i]);
            if !near(s.low[i], low, 1e-6) || !near(s.high[i], high, 1e-6) {
                return Err(format!("the box is from {:?} to {:?}", s.low, s.high));
            }
        }
        if s.faces.iter().map(|f| f.triangles as usize).sum::<usize>() != self.mesh.triangles {
            return Err("the triangles of the faces do not give the mesh".into());
        }
        let mesh = Mesh::read(payload, self.mesh).ok_or("the mesh has the wrong length")?;
        check_mesh(&mesh, s, volume)
    }
}

/// The mesh is finite, its triangles exist and point outward, and it has the bounds and the volume of the solid
fn check_mesh(mesh: &Mesh, solid: &Solid, volume: f64) -> Result<(), String> {
    if mesh.positions.iter().chain(&mesh.normals).any(|v| !v.is_finite()) {
        return Err("the mesh has a number that is not finite".into());
    }
    let (positions, normals) = (mesh.positions.as_chunks::<3>().0, mesh.normals.as_chunks::<3>().0);
    if mesh.indices.iter().any(|&i| i as usize >= positions.len()) {
        return Err("a triangle has a vertex that does not exist".into());
    }
    for i in 0..3 {
        let values = || positions.iter().map(|p| p[i]);
        let (low, high) = (values().fold(f32::INFINITY, f32::min), values().fold(f32::NEG_INFINITY, f32::max));
        if low != solid.low[i] as f32 && (low as f64 - solid.low[i]).abs() > 1e-6
            || high != solid.high[i] as f32 && (high as f64 - solid.high[i]).abs() > 1e-6
        {
            return Err(format!("the mesh is from {low} to {high} on axis {i}"));
        }
    }
    // Relative to the centre, so a large distance from the origin does not reduce the accuracy
    let point = |i: u32| -> Vec3 { std::array::from_fn(|k| positions[i as usize][k] as f64 - solid.center[k]) };
    let mut six = 0.0;
    for t in mesh.indices.as_chunks::<3>().0 {
        let [a, b, c] = t.map(point);
        let (u, v): (Vec3, Vec3) = (std::array::from_fn(|i| b[i] - a[i]), std::array::from_fn(|i| c[i] - a[i]));
        let across = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
        let double_area = across.iter().map(|v| v * v).sum::<f64>().sqrt();
        for &corner in t {
            let normal = normals[corner as usize].map(f64::from);
            let length = normal.iter().map(|n| n * n).sum::<f64>().sqrt();
            let along: f64 = (0..3).map(|i| across[i] * normal[i]).sum();
            // All faces of a box are planes, so a triangle is exactly perpendicular to the normal of its corners
            if (length - 1.0).abs() > 1e-5 || along <= 0.999_999 * double_area {
                return Err("a triangle and its normal do not agree".into());
            }
        }
        six += (0..3).map(|i| a[i] * across[i]).sum::<f64>();
    }
    if (six / 6.0 - volume).abs() > 1e-3 * volume {
        return Err(format!("the mesh has the volume {}, expected {volume}", six / 6.0));
    }
    Ok(())
}
