//! [`AdminCommand`] and [`AdminOutcome`]: one variant per area, each the
//! area's own command or outcome. Serialized flat: the area's tag `area`
//! next to the area command's own tag `command` (or `outcome`) and fields,
//! as in `{"area": "runtime", "command": "desired"}`.

use hosted_runtimes::domain::runtime_admin::{RuntimeCommand, RuntimeOutcome};
use serde::{Deserialize, Serialize};

use crate::domain::areas::agents::{AgentCommand, AgentOutcome};
use crate::domain::areas::computers::{ComputerCommand, ComputerOutcome};
use crate::domain::areas::hosts::{HostCommand, HostOutcome};
use crate::domain::areas::images::{ImagesCommand, ImagesOutcome};
use crate::domain::areas::mail::{MailCommand, MailOutcome};
use crate::domain::areas::proxies::{ProxyCommand, ProxyOutcome};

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
    Hosts(HostCommand),
    /// One computer.
    Computers(ComputerCommand),
    /// The browser proxy pool.
    Proxies(ProxyCommand),
    /// Agent mailboxes.
    Mail(MailCommand),
    /// Teammate provisioning.
    Agents(AgentCommand),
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
    Hosts(HostOutcome),
    /// A computers command's outcome.
    Computers(ComputerOutcome),
    /// A proxies command's outcome.
    Proxies(ProxyOutcome),
    /// A mail command's outcome.
    Mail(MailOutcome),
    /// An agents command's outcome.
    Agents(AgentOutcome),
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

    /// Why it runs, for the audit log: a closed set of kinds, set by the
    /// commands that take one.
    pub fn reason(&self) -> Option<&'static str> {
        match self {
            Self::Agents(command) => command.reason(),
            Self::Runtime(command) => command.reason(),
            Self::Images(_)
            | Self::Hosts(_)
            | Self::Computers(_)
            | Self::Proxies(_)
            | Self::Mail(_) => None,
        }
    }

    /// Whether it only checks and answers what it would do, changing
    /// nothing, for the audit log.
    pub fn dry_run(&self) -> bool {
        match self {
            Self::Hosts(HostCommand::Edit { dry_run, .. })
            | Self::Proxies(ProxyCommand::Import { dry_run, .. })
            | Self::Agents(
                AgentCommand::Create { dry_run, .. } | AgentCommand::Remove { dry_run, .. },
            ) => *dry_run,
            Self::Runtime(_)
            | Self::Images(_)
            | Self::Hosts(_)
            | Self::Computers(_)
            | Self::Proxies(_)
            | Self::Mail(_)
            | Self::Agents(_) => false,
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
}
