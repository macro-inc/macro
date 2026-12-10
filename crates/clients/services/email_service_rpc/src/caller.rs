//! Who may call what. A caller is the Macro service its mTLS certificate
//! names (a URI SAN `spiffe://macro.com/<env>/<service>`, issued by the
//! internal CA); each generated [`Rpc`] variant lists the services that
//! may call it.

use macro_rpc::server::SpiffePolicy;

pub use crate::generated::Rpc;

/// A Macro service that calls the email service.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::EnumString, strum::IntoStaticStr)]
#[strum(serialize_all = "kebab-case")]
pub enum CallerService {
    /// `email-service`: its API, its pub/sub workers and the Focus worker,
    /// which share one Doppler config and so one certificate.
    EmailService,
    /// `authentication-service`.
    AuthenticationService,
    /// `document-storage-service`.
    DocumentStorageService,
    /// `agent-harness-service`.
    AgentHarnessService,
}

impl CallerService {
    /// Every recognized calling service.
    pub const ALL: &'static [Self] = &[
        Self::EmailService,
        Self::AuthenticationService,
        Self::DocumentStorageService,
        Self::AgentHarnessService,
    ];
}

/// Whether `caller` may invoke `rpc`.
pub fn allows(rpc: Rpc, caller: CallerService) -> bool {
    use CallerService::{
        AgentHarnessService, AuthenticationService, DocumentStorageService, EmailService,
    };
    let callers: &[CallerService] = match rpc {
        // Recent mail for the harness's scheduling and routine suggestions.
        Rpc::RecentMailListRecentMessages => &[AgentHarnessService],
        // team_agents' oversight reads, served from the authentication
        // service, the document storage service's GraphQL and the harness's
        // operator commands.
        Rpc::AgentMailboxesGetMailbox
        | Rpc::AgentMailboxesListMessages
        | Rpc::AgentMailboxesGetMessage
        | Rpc::AgentMailboxesListIndexed
        | Rpc::AgentMailboxesGetIndexed => &[
            AuthenticationService,
            DocumentStorageService,
            AgentHarnessService,
        ],
        // An agent's mailbox is made and deleted with the agent, which the
        // authentication service seats and removes.
        Rpc::AgentMailboxesProvision | Rpc::AgentMailboxesRelease => &[AuthenticationService],
        // The operator's `mail` area, forwarded by the harness.
        Rpc::MailAdminRun => &[AgentHarnessService],
        // The Focus worker, which ships in the email service's stack and
        // shares its certificate.
        Rpc::DraftRepliesDraftAhead => &[EmailService],
    };
    callers.contains(&caller)
}

/// Per-RPC SPIFFE caller policy enforced by the generated `Authorized*`
/// server wrappers.
pub fn policy() -> SpiffePolicy<CallerService, fn(Rpc, CallerService) -> bool> {
    SpiffePolicy::new(allows)
}

#[cfg(test)]
mod test;
