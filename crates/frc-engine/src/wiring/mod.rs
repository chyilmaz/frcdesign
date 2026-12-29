//! Wiring of a robot: the devices and their wires, the way of each wire through the robot, checks and the cut list.

pub mod auto;
pub mod check;
mod circuit;
pub mod devices;
mod ftc;
pub mod list;
pub mod routes;
mod surface;
pub mod terminals;
mod world;

pub use auto::{Proposal, propose};
pub use routes::{Cache, Routes};
