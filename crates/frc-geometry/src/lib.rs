//! Everything about geometry that does not need OCCT.
//!
//! - [`outline`]: the outlines of all steps that are an extrusion or a revolution, also of gears and sprockets
//! - [`protocol`]: messages of the geometry process (`frc-geometry-worker`)
//! - [`engine`]: starts, watches and restarts that process, checks its answers and remembers them
//! - [`files`]: STL, OBJ, 3MF and DXF

pub mod engine;
pub mod files;
pub mod outline;
pub mod protocol;

pub use engine::{Engine, Failure};
pub use protocol::{Body, canonical};
