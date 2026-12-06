#![deny(missing_docs)]
//! The teammates control plane: one typed command, [`AdminCommand`], for
//! everything an operator changes about agent teammates' infrastructure,
//! served by agent_harness_service at `POST /internal/admin` and sent by
//! `teammates_admin`. Each area's command and handler belong to the crate
//! that owns the area; this crate holds the root type, the dispatch, its
//! span, and the `runtime` area over `hosted_runtimes`' admin service.

mod agents_area;
pub mod areas;
mod audit;
mod command;
mod computers_area;
mod control_plane;
mod error;
mod hosts_area;
mod images_area;
mod ports;
mod proxies_area;
mod runtime_area;
pub mod wire;

pub use audit::{Actor, AuditRecord, AuditedRequest};
pub use command::{AdminCommand, AdminCommandKind, AdminOutcome};
pub use control_plane::{ControlPlane, Unbuilt};
pub use error::AdminError;
pub use ports::{
    AdminAudit, AdminCommands, AgentsArea, ComputersArea, HostsArea, ImagesArea, MailArea,
    ProxiesArea, RuntimeArea,
};
