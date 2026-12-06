//! One port per area: the owning crate's admin service, adapted in
//! [`crate::outbound`].

use std::future::Future;

use hosted_runtimes::domain::runtime_admin::{RuntimeCommand, RuntimeOutcome};

use crate::domain::areas::agents::{AgentCommand, AgentOutcome};
use crate::domain::areas::computers::{ComputerCommand, ComputerOutcome};
use crate::domain::areas::hosts::{HostCommand, HostOutcome};
use crate::domain::areas::images::{ImagesCommand, ImagesOutcome};
use crate::domain::areas::mail::{MailCommand, MailOutcome};
use crate::domain::areas::proxies::{ProxyCommand, ProxyOutcome};
use crate::domain::{Actor, AdminCommand, AdminError, AdminOutcome, AuditRecord, AuditedRequest};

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
        command: HostCommand,
    ) -> impl Future<Output = Result<HostOutcome, AdminError>> + Send;
}

/// The `computers` area.
pub trait ComputersArea: Send + Sync + 'static {
    /// Run one computers command.
    fn run(
        &self,
        command: ComputerCommand,
    ) -> impl Future<Output = Result<ComputerOutcome, AdminError>> + Send;
}

/// The `proxies` area.
pub trait ProxiesArea: Send + Sync + 'static {
    /// Run one proxies command.
    fn run(
        &self,
        command: ProxyCommand,
    ) -> impl Future<Output = Result<ProxyOutcome, AdminError>> + Send;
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
        command: AgentCommand,
    ) -> impl Future<Output = Result<AgentOutcome, AdminError>> + Send;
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

    /// The first `command` of `area` on `target` that finished `ok`, as
    /// requested; `None` when none did.
    fn first_done(
        &self,
        area: &'static str,
        command: &'static str,
        target: &str,
    ) -> impl Future<Output = Result<Option<AuditedRequest>, Self::Err>> + Send;
}
