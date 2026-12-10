//! Who may call what. A caller is the Macro service its mTLS certificate
//! names (a URI SAN `spiffe://macro.com/<environment>/<service>`, issued by
//! the internal CA); each generated [`Rpc`] variant lists the services that
//! may call it.

use macro_rpc::server::SpiffePolicy;

pub use crate::generated::Rpc;

/// A Macro service that calls the authentication service.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::EnumString, strum::IntoStaticStr)]
#[strum(serialize_all = "kebab-case")]
pub enum CallerService {
    /// `email-service` (its API and its pub/sub workers).
    EmailService,
    /// `calendar-service`.
    CalendarService,
    /// `document-storage-service`.
    DocumentStorageService,
    /// `agent-harness-service`.
    AgentHarnessService,
}

impl CallerService {
    /// Every recognized calling service.
    pub const ALL: &'static [Self] = &[
        Self::EmailService,
        Self::CalendarService,
        Self::DocumentStorageService,
        Self::AgentHarnessService,
    ];
}

/// Whether `caller` may invoke `rpc`.
pub fn allows(rpc: Rpc, caller: CallerService) -> bool {
    use CallerService::{
        AgentHarnessService, CalendarService, DocumentStorageService, EmailService,
    };
    let callers: &[CallerService] = match rpc {
        // Gmail tokens: mail sync, Google calendar sync and mutations, the
        // composer's send-as, the agent's email tools.
        Rpc::ProviderTokensGetGoogleAccessToken => &[
            EmailService,
            CalendarService,
            DocumentStorageService,
            AgentHarnessService,
        ],
        // Outlook tokens: mail sync and calendar sync.
        Rpc::ProviderTokensGetMicrosoftAccessToken => &[EmailService, CalendarService],
        // The inbox lifecycle and shared inboxes are the email service's.
        Rpc::ProviderTokensGetMicrosoftDisconnectToken
        | Rpc::AccountLinksRemoveLink
        | Rpc::AccountLinksGetCompletedMicrosoftGrant
        | Rpc::AccountLinksRevokeMicrosoftGrant
        | Rpc::AccountLinksRelocateInboxGrant
        | Rpc::AccountLinksDeleteInboxGrantUser => &[EmailService],
        // The connectors' GitHub link.
        Rpc::ProviderTokensGetGithubLink | Rpc::AccountLinksDeleteGithubLink => {
            &[DocumentStorageService, AgentHarnessService]
        }
        // AI usage is metered by the harness, which also operates agent computers.
        Rpc::AiBillingSettle
        | Rpc::AiBillingGetSubscriptionPeriod
        | Rpc::TeamAgentOperationsFinishAgentRemoval
        | Rpc::TeamAgentOperationsIssueAgentEnrollment
        | Rpc::TeamAgentOperationsRedeliverAgentEnrollment => &[AgentHarnessService],
    };
    callers.contains(&caller)
}

/// Per-RPC SPIFFE caller policy enforced by generated `Authorized<Service>`
/// server wrappers.
pub fn policy() -> SpiffePolicy<CallerService, fn(Rpc, CallerService) -> bool> {
    SpiffePolicy::new(allows)
}

#[cfg(test)]
mod test;
