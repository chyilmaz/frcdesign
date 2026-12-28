//! The assistant. It works on a draft copy of the project with the same commands as a person. The result is a proposal;
//! the project changes only when the person accepts it, as one step that can be undone.

pub mod agent;
pub mod provider;
pub mod tools;

pub use agent::{Event, Outcome, Task, work};
pub use provider::{ChatError, Kind, Message, Provider, Reply};
