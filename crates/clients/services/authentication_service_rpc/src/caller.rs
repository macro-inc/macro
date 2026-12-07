//! Who may call what. A caller is the Macro service its mTLS certificate
//! names (a URI SAN `spiffe://macro.com/<environment>/<service>`, issued by
//! the internal CA); each RPC lists the services that use it.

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

/// The scheme and trust domain of every caller identity.
const IDENTITY_PREFIX: &str = "spiffe://macro.com/";

/// An identity that names no caller.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0:?} names no calling service")]
pub struct UnknownCaller(pub String);

impl CallerService {
    /// The service a certificate's identity names, in any environment:
    /// each environment has its own CA, so the CA already keeps them apart.
    pub fn from_identity(identity: &str) -> Result<Self, UnknownCaller> {
        use nom::Parser;
        use nom::bytes::complete::{tag, take_till1};
        use nom::combinator::{all_consuming, rest};
        use nom::sequence::preceded;

        let path_segment = || take_till1(|character| character == '/');
        let mut parser = all_consuming(preceded(
            (tag(IDENTITY_PREFIX), path_segment(), tag("/")),
            rest,
        ));
        let parsed: nom::IResult<&str, &str> = parser.parse(identity);
        parsed
            .ok()
            .and_then(|(_, service)| service.parse().ok())
            .ok_or_else(|| UnknownCaller(identity.to_owned()))
    }
}

/// One RPC of the internal API.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::EnumIter, strum::IntoStaticStr)]
pub enum Rpc {
    /// `ProviderTokens.GetGoogleAccessToken`.
    GetGoogleAccessToken,
    /// `ProviderTokens.GetMicrosoftAccessToken`.
    GetMicrosoftAccessToken,
    /// `ProviderTokens.GetMicrosoftDisconnectToken`.
    GetMicrosoftDisconnectToken,
    /// `ProviderTokens.GetGithubLink`.
    GetGithubLink,
    /// `AccountLinks.RemoveLink`.
    RemoveLink,
    /// `AccountLinks.DeleteGithubLink`.
    DeleteGithubLink,
    /// `AccountLinks.GetCompletedMicrosoftGrant`.
    GetCompletedMicrosoftGrant,
    /// `AccountLinks.RevokeMicrosoftGrant`.
    RevokeMicrosoftGrant,
    /// `AccountLinks.RelocateInboxGrant`.
    RelocateInboxGrant,
    /// `AccountLinks.DeleteInboxGrantUser`.
    DeleteInboxGrantUser,
    /// `AiBilling.Settle`.
    Settle,
    /// `AiBilling.GetSubscriptionPeriod`.
    GetSubscriptionPeriod,
    /// `TeamAgentOperations.FinishAgentRemoval`.
    FinishAgentRemoval,
    /// `TeamAgentOperations.IssueAgentEnrollment`.
    IssueAgentEnrollment,
    /// `TeamAgentOperations.RedeliverAgentEnrollment`.
    RedeliverAgentEnrollment,
}

impl Rpc {
    /// Whether `caller` may make this call.
    pub fn allows(self, caller: CallerService) -> bool {
        use CallerService::{
            AgentHarnessService, CalendarService, DocumentStorageService, EmailService,
        };
        let callers: &[CallerService] = match self {
            // Gmail tokens: mail sync, Google calendar sync and mutations, the
            // composer's send-as, the agent's email tools.
            Self::GetGoogleAccessToken => &[
                EmailService,
                CalendarService,
                DocumentStorageService,
                AgentHarnessService,
            ],
            // Outlook tokens: mail sync and calendar sync.
            Self::GetMicrosoftAccessToken => &[EmailService, CalendarService],
            // The inbox lifecycle and shared inboxes are the email service's.
            Self::GetMicrosoftDisconnectToken
            | Self::RemoveLink
            | Self::GetCompletedMicrosoftGrant
            | Self::RevokeMicrosoftGrant
            | Self::RelocateInboxGrant
            | Self::DeleteInboxGrantUser => &[EmailService],
            // The connectors' GitHub link.
            Self::GetGithubLink | Self::DeleteGithubLink => {
                &[DocumentStorageService, AgentHarnessService]
            }
            // AI usage is metered by the harness.
            Self::Settle | Self::GetSubscriptionPeriod => &[AgentHarnessService],
            Self::FinishAgentRemoval
            | Self::IssueAgentEnrollment
            | Self::RedeliverAgentEnrollment => &[AgentHarnessService],
        };
        callers.contains(&caller)
    }
}

#[cfg(test)]
mod test;
