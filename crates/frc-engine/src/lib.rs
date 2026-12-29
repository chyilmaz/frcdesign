//! Engineering on top of the document and its geometry. Nothing here changes a document; [`templates`] gives commands.

pub mod beam;
pub mod bom;
pub mod checks;
pub mod detail;
pub mod drawing;
pub mod frame;
pub mod guide;
pub mod holes;
pub mod kit;
pub mod library;
pub mod fits;
pub mod lighten;
pub mod make;
pub mod mass;
pub mod materials;
pub mod mechanism;
pub mod motion;
pub mod mounts;
pub mod orient;
pub mod overlap;
pub mod plate;
pub mod relief;
pub mod rules;
pub mod scene;
pub mod screws;
pub mod season;
pub mod sheet;
pub mod sim;
pub mod solve;
pub mod targets;
pub mod templates;
pub mod wires;
pub mod wiring;
pub mod works;

pub use library::{Component, Library};
pub use scene::Scene;
