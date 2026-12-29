//! Everything about geometry that does not need OCCT.
//!
//! - [`outline`]: the outlines of all steps that are an extrusion or a revolution, also of gears and sprockets
//! - [`protocol`]: messages of the geometry process (`frc-geometry-worker`)
//! - [`engine`]: starts, watches and restarts that process, checks its answers and remembers them
//! - [`step`]: one STEP file from several
//! - [`tree`]: rays through a mesh, and the volume that two meshes share
//! - [`near`]: a place where two meshes touch or cross
//! - [`files`]: STL, OBJ, 3MF and DXF

pub mod engine;
pub mod files;
pub mod near;
pub mod outline;
pub mod protocol;
pub mod step;
pub mod tree;

pub use engine::{Engine, Failure, bought};
pub use protocol::{Body, canonical};
