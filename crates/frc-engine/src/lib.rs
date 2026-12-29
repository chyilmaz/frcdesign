//! Engineering on top of the document and its geometry. Nothing here changes a document; [`templates`] gives commands.

pub mod beam;
pub mod bom;
pub mod checks;
pub mod drawing;
pub mod drive;
pub mod guide;
pub mod holes;
pub mod library;
pub mod lighten;
pub mod mass;
pub mod materials;
pub mod mechanism;
pub mod orient;
pub mod overlap;
pub mod rules;
pub mod scene;
pub mod screws;
pub mod season;
pub mod sheet;
pub mod templates;
pub mod wires;
pub mod wiring;

pub use library::{Component, Library};
pub use scene::Scene;
