//! The root command and outcome, the areas' ports and the dispatch.

pub mod areas;
mod audit;
mod command;
mod control_plane;
mod error;
mod ports;

pub use audit::{Actor, AuditRecord, AuditedRequest};
pub use command::{AdminCommand, AdminCommandKind, AdminOutcome};
pub use control_plane::{ControlPlane, Unbuilt};
pub use error::AdminError;
pub use ports::{
    AdminAudit, AdminCommands, AgentsArea, ComputersArea, HostsArea, ImagesArea, MailArea,
    ProxiesArea, RuntimeArea,
};
