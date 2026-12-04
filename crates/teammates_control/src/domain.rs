//! The root command and outcome, the areas' ports and the dispatch.

pub mod areas;
mod command;
mod control_plane;
mod error;
mod ports;

pub use command::{AdminCommand, AdminCommandKind, AdminOutcome};
pub use control_plane::ControlPlane;
pub use error::AdminError;
pub use ports::RuntimeArea;
