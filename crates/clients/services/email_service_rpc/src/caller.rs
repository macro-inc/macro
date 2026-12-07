//! Who may call what. A caller is the Macro service its mTLS certificate
//! names (a URI SAN `spiffe://macro.com/<env>/<service>`, issued by the
//! internal CA); each RPC lists the services that use it.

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
    /// `RecentMail.ListRecentMessages`.
    ListRecentMessages,
    /// `AgentMailboxes.GetMailbox`.
    GetMailbox,
    /// `AgentMailboxes.ListMessages`.
    ListMessages,
    /// `AgentMailboxes.GetMessage`.
    GetMessage,
    /// `AgentMailboxes.ListIndexed`.
    ListIndexed,
    /// `AgentMailboxes.GetIndexed`.
    GetIndexed,
    /// `AgentMailboxes.Provision`.
    Provision,
    /// `AgentMailboxes.Release`.
    Release,
    /// `MailAdmin.Run`.
    RunMailCommand,
    /// `DraftReplies.DraftAhead`.
    DraftAhead,
}

impl Rpc {
    /// Whether `caller` may make this call.
    pub fn allows(self, caller: CallerService) -> bool {
        use CallerService::{
            AgentHarnessService, AuthenticationService, DocumentStorageService, EmailService,
        };
        let callers: &[CallerService] = match self {
            // Recent mail for the harness's scheduling and routine
            // suggestions.
            Self::ListRecentMessages => &[AgentHarnessService],
            // team_agents' oversight reads, served from the authentication
            // service, the document storage service's GraphQL and the
            // harness's operator commands.
            Self::GetMailbox
            | Self::ListMessages
            | Self::GetMessage
            | Self::ListIndexed
            | Self::GetIndexed => &[
                AuthenticationService,
                DocumentStorageService,
                AgentHarnessService,
            ],
            // An agent's mailbox is made and deleted with the agent, which
            // the authentication service seats and removes.
            Self::Provision | Self::Release => &[AuthenticationService],
            // The operator's `mail` area, forwarded by the harness.
            Self::RunMailCommand => &[AgentHarnessService],
            // The Focus worker, which ships in the email service's stack and
            // shares its certificate.
            Self::DraftAhead => &[EmailService],
        };
        callers.contains(&caller)
    }
}

#[cfg(test)]
mod test;
