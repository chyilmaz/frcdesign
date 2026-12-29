//! FRCDesign document core.
//!
//! This crate owns the authoritative, parametric project state. It has no dependency on the window, on OCCT, on Tauri or
//! on the operating system beyond the file system, so it is tested from the command line. Derived geometry (B-Rep,
//! meshes) is never stored here; it is rebuilt by the geometry process and cached by the desktop core.
//!
//! See `docs/architecture/phase-2-foundation.md`.

mod assembly;
mod clip;
mod command;
pub mod compare;
mod document;
mod edit;
mod history;
mod id;
pub mod math;
pub mod merge;
mod mirror;
mod mechanism;
pub mod part;
mod schema;
pub mod sketch;
mod store;
pub mod text;

pub use assembly::{Assembly, Electrical, Follow, Instance, Joint, JointKind, Source};
pub use clip::Clip;
pub use command::{Command, Placement};
pub use document::{Document, Units};
pub use history::History;
pub use id::Id;
pub use edit::Copies;
pub use mirror::Plane;
pub use math::{Frame, Transform};
pub use mechanism::{Mechanism, MechanismKind, Note, Wire, WireEnd, WireKind};
pub use part::{BeltProfile, Bore, Counterbore, EdgeSet, Feature, FeatureKind, MAX_SIZE, MIN_SIZE, Mode, Part, Repeat};
pub use schema::FORMAT;
pub use store::{Loaded, load, pack, save, unpack};

use std::fmt;

/// The result type of this crate.
pub type Result<T> = std::result::Result<T, Error>;

/// Every way a document operation can fail. User input and I/O never panic; they return one of these.
#[derive(Debug)]
pub enum Error {
    /// A file could not be read or written.
    Io(std::io::Error),
    /// A file was not valid JSON for its type.
    Json(serde_json::Error),
    /// The project was written by a newer application. It is neither opened nor overwritten.
    NewerFormat { found: u32, supported: u32 },
    /// A value broke a rule, for example a dimension that is not positive.
    Validation(String),
    /// An ID was used that the document does not contain.
    NotFound(Id),
    /// A stored value could not be parsed, for example a malformed ID.
    Parse(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Io(e) => write!(f, "file error: {e}"),
            Error::Json(e) => write!(f, "json error: {e}"),
            Error::NewerFormat { found, supported } => {
                write!(f, "project format {found} is newer than the supported format {supported}; it was not opened or changed")
            }
            Error::Validation(m) => write!(f, "invalid value: {m}"),
            Error::NotFound(id) => write!(f, "there is no item with the id {id}"),
            Error::Parse(m) => write!(f, "cannot parse: {m}"),
        }
    }
}

impl Error {
    /// The message without the prefix, for use inside another message
    pub fn text(&self) -> String {
        match self {
            Error::Validation(m) | Error::Parse(m) => m.clone(),
            other => other.to_string(),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e)
    }
}

impl From<serde_json::Error> for Error {
    fn from(e: serde_json::Error) -> Self {
        Error::Json(e)
    }
}
