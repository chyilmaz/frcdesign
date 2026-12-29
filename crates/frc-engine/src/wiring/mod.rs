//! Wiring of a robot: the devices and their wires, the way of each wire through the robot, checks and the cut list.

pub mod auto;
pub mod check;
pub mod devices;
pub mod list;
pub mod routes;
mod surface;
pub mod terminals;
mod world;

pub use auto::{Proposal, propose};
pub use routes::{Cache, Routes};
