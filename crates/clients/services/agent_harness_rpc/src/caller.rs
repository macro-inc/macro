//! Who may call what. A caller is the Macro service its mTLS certificate
//! names (a URI SAN `spiffe://macro.com/<environment>/<service>`, issued by
//! the internal CA); each RPC lists the services that use it.

/// A Macro service that calls the harness.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::EnumString, strum::IntoStaticStr)]
#[strum(serialize_all = "kebab-case")]
pub enum CallerService {
    /// `authentication-service`: agent teammates' lifecycle, team and
    /// account deletion.
    AuthenticationService,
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
    /// `AgentRepos.CreateRepo`.
    CreateRepo,
    /// `AgentRepos.EnsureRepo`.
    EnsureRepo,
    /// `AgentRepos.DeleteRepo`.
    DeleteRepo,
    /// `AgentRepos.GetVoice`.
    GetVoice,
    /// `AgentRepos.SetVoice`.
    SetVoice,
    /// `AgentRepos.SetProfile`.
    SetProfile,
    /// `OwnedEntities.PurgeOwnedAgentSession`.
    PurgeOwnedAgentSession,
    /// `OwnedEntities.PurgeOwnedScheduledAction`.
    PurgeOwnedScheduledAction,
    /// `OwnedEntities.DeleteUserAgentSessions`.
    DeleteUserAgentSessions,
    /// `OwnedEntities.DeleteUserScheduledActions`.
    DeleteUserScheduledActions,
    /// `OwnedEntities.RemoveAgentConnections`.
    RemoveAgentConnections,
}

impl Rpc {
    /// Whether `caller` may make this call.
    pub fn allows(self, caller: CallerService) -> bool {
        use CallerService::AuthenticationService;
        let callers: &[CallerService] = match self {
            // Agent teammates are invited, edited and removed by the
            // authentication service's team agents.
            Self::CreateRepo
            | Self::EnsureRepo
            | Self::DeleteRepo
            | Self::GetVoice
            | Self::SetVoice
            | Self::SetProfile
            | Self::RemoveAgentConnections => &[AuthenticationService],
            // Team and account deletion.
            Self::PurgeOwnedAgentSession
            | Self::PurgeOwnedScheduledAction
            | Self::DeleteUserAgentSessions
            | Self::DeleteUserScheduledActions => &[AuthenticationService],
        };
        callers.contains(&caller)
    }
}

#[cfg(test)]
mod test;
