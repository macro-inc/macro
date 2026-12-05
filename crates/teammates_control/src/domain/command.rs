//! [`AdminCommand`] and [`AdminOutcome`]: one variant per area, each the
//! area's own command or outcome. Serialized flat: the area's tag `area`
//! next to the area command's own tag `command` (or `outcome`) and fields,
//! as in `{"area": "runtime", "command": "desired"}`.

use hosted_runtimes::domain::runtime_admin::{RuntimeCommand, RuntimeOutcome};
use serde::{Deserialize, Serialize};

use crate::domain::areas::agents::{AgentsCommand, AgentsOutcome};
use crate::domain::areas::computers::{ComputersCommand, ComputersOutcome};
use crate::domain::areas::hosts::{HostsCommand, HostsOutcome};
use crate::domain::areas::images::{ImagesCommand, ImagesOutcome};
use crate::domain::areas::mail::{MailCommand, MailOutcome};
use crate::domain::areas::proxies::{ProxiesCommand, ProxiesOutcome};

/// One operator command.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, strum::EnumDiscriminants)]
#[serde(tag = "area", rename_all = "camelCase")]
#[strum_discriminants(
    name(AdminCommandKind),
    doc = "Which command it is, without its fields.",
    derive(strum::EnumIter, strum::IntoStaticStr),
    strum(serialize_all = "camelCase")
)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
pub enum AdminCommand {
    /// The desired teammate runtime, and one computer's update.
    Runtime(RuntimeCommand),
    /// Published images and the desired image.
    Images(ImagesCommand),
    /// Firecracker hosts.
    Hosts(HostsCommand),
    /// One computer.
    Computers(ComputersCommand),
    /// The browser proxy pool.
    Proxies(ProxiesCommand),
    /// Agent mailboxes.
    Mail(MailCommand),
    /// Teammate provisioning.
    Agents(AgentsCommand),
}

/// What an [`AdminCommand`] did, in the same area.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "area", rename_all = "camelCase")]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
pub enum AdminOutcome {
    /// A runtime command's outcome.
    Runtime(RuntimeOutcome),
    /// An images command's outcome.
    Images(ImagesOutcome),
    /// A hosts command's outcome.
    Hosts(HostsOutcome),
    /// A computers command's outcome.
    Computers(ComputersOutcome),
    /// A proxies command's outcome.
    Proxies(ProxiesOutcome),
    /// A mail command's outcome.
    Mail(MailOutcome),
    /// An agents command's outcome.
    Agents(AgentsOutcome),
}

impl AdminCommand {
    /// Its area.
    pub fn area(&self) -> AdminCommandKind {
        AdminCommandKind::from(self)
    }

    /// Its command within the area, for spans.
    pub fn command(&self) -> &'static str {
        match self {
            Self::Runtime(command) => command.kind().into(),
            Self::Images(command) => command.kind().into(),
            Self::Hosts(command) => command.kind().into(),
            Self::Computers(command) => command.kind().into(),
            Self::Proxies(command) => command.kind().into(),
            Self::Mail(command) => command.kind().into(),
            Self::Agents(command) => command.kind().into(),
        }
    }

    /// The id or version it acts on, for spans.
    pub fn target(&self) -> Option<String> {
        match self {
            Self::Runtime(command) => command.target(),
            Self::Images(command) => command.target(),
            Self::Hosts(command) => command.target(),
            Self::Computers(command) => command.target(),
            Self::Proxies(command) => command.target(),
            Self::Mail(command) => command.target(),
            Self::Agents(command) => command.target(),
        }
    }

    /// Why the operator ran it, as they wrote it, for the audit log only
    /// (never a span or log: it is free text). A destructive command's area
    /// type requires one (an agent's removal); every other command has none.
    pub fn reason(&self) -> Option<String> {
        match self {
            Self::Runtime(_)
            | Self::Images(_)
            | Self::Hosts(_)
            | Self::Computers(_)
            | Self::Proxies(_)
            | Self::Mail(_)
            | Self::Agents(_) => None,
        }
    }
}
