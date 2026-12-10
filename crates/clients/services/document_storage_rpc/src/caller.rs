//! Who may call what. A caller is the Macro service its mTLS certificate
//! names (a URI SAN `spiffe://macro.com/<environment>/<service>`, issued by
//! the internal CA); each generated [`Rpc`] variant lists the services that
//! may call it.

use macro_rpc::server::SpiffePolicy;

pub use crate::generated::Rpc;

/// A Macro service that calls the document storage internal RPC API.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::EnumString, strum::IntoStaticStr)]
#[strum(serialize_all = "kebab-case")]
pub enum CallerService {
    /// `authentication-service`.
    AuthenticationService,
    /// `agent-harness-service`.
    AgentHarnessService,
}

impl CallerService {
    /// Every recognized calling service.
    pub const ALL: &'static [Self] = &[Self::AuthenticationService, Self::AgentHarnessService];
}

/// Whether `caller` may invoke `rpc`.
pub fn allows(rpc: Rpc, caller: CallerService) -> bool {
    let callers: &[CallerService] = match rpc {
        Rpc::CleanupDeleteUserItems
        | Rpc::CleanupPurgeOwnedEntity
        | Rpc::CleanupDeleteTeamPasswords
        | Rpc::CleanupInitializeStarterDocs => &[CallerService::AuthenticationService],
        Rpc::SearchSearchUnified | Rpc::SearchSearchChannelNames => {
            &[CallerService::AgentHarnessService]
        }
    };
    callers.contains(&caller)
}

/// Per-RPC SPIFFE caller policy enforced by generated
/// [`crate::generated::AuthorizedCleanup`] and
/// [`crate::generated::AuthorizedSearch`].
pub fn policy() -> SpiffePolicy<CallerService, fn(Rpc, CallerService) -> bool> {
    SpiffePolicy::new(allows)
}

#[cfg(test)]
mod test;
