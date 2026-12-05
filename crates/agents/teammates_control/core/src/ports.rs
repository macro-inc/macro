//! One port per area: the owning crate's admin service, adapted in this
//! crate (`runtime_area`).

use std::future::Future;

use hosted_runtimes_core::runtime_admin::{RuntimeCommand, RuntimeOutcome};

use crate::areas::agents::{AgentsCommand, AgentsOutcome};
use crate::areas::computers::{ComputersCommand, ComputersOutcome};
use crate::areas::hosts::{HostsCommand, HostsOutcome};
use crate::areas::images::{ImagesCommand, ImagesOutcome};
use crate::areas::mail::{MailCommand, MailOutcome};
use crate::areas::proxies::{ProxiesCommand, ProxiesOutcome};
use crate::{Actor, AdminCommand, AdminError, AdminOutcome, AuditRecord};

/// The `runtime` area.
pub trait RuntimeArea: Send + Sync + 'static {
    /// Run one runtime command.
    fn run(
        &self,
        command: RuntimeCommand,
    ) -> impl Future<Output = Result<RuntimeOutcome, AdminError>> + Send;
}

/// The `images` area.
pub trait ImagesArea: Send + Sync + 'static {
    /// Run one images command.
    fn run(
        &self,
        command: ImagesCommand,
    ) -> impl Future<Output = Result<ImagesOutcome, AdminError>> + Send;
}

/// The `hosts` area.
pub trait HostsArea: Send + Sync + 'static {
    /// Run one hosts command.
    fn run(
        &self,
        command: HostsCommand,
    ) -> impl Future<Output = Result<HostsOutcome, AdminError>> + Send;
}

/// The `computers` area.
pub trait ComputersArea: Send + Sync + 'static {
    /// Run one computers command.
    fn run(
        &self,
        command: ComputersCommand,
    ) -> impl Future<Output = Result<ComputersOutcome, AdminError>> + Send;
}

/// The `proxies` area.
pub trait ProxiesArea: Send + Sync + 'static {
    /// Run one proxies command.
    fn run(
        &self,
        command: ProxiesCommand,
    ) -> impl Future<Output = Result<ProxiesOutcome, AdminError>> + Send;
}

/// The `mail` area.
pub trait MailArea: Send + Sync + 'static {
    /// Run one mail command.
    fn run(
        &self,
        command: MailCommand,
    ) -> impl Future<Output = Result<MailOutcome, AdminError>> + Send;
}

/// The `agents` area.
pub trait AgentsArea: Send + Sync + 'static {
    /// Run one agents command.
    fn run(
        &self,
        command: AgentsCommand,
    ) -> impl Future<Output = Result<AgentsOutcome, AdminError>> + Send;
}

/// Runs an operator's command: the control plane, as the route sees it.
pub trait AdminCommands: Send + Sync + 'static {
    /// Run `command`, sent by `actor`.
    fn run(
        &self,
        actor: Actor,
        command: AdminCommand,
    ) -> impl Future<Output = Result<AdminOutcome, AdminError>> + Send;
}

/// The append-only audit log of admin commands.
pub trait AdminAudit: Send + Sync + 'static {
    /// The error a write fails with.
    type Err: std::error::Error + Send + Sync + 'static;

    /// Append `record`.
    fn record(&self, record: AuditRecord) -> impl Future<Output = Result<(), Self::Err>> + Send;
}
