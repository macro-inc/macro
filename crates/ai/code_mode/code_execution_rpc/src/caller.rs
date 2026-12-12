//! Who may call what. A caller is the Macro service its mTLS certificate
//! names (a URI SAN `spiffe://macro.com/<env>/<service>`, issued by the
//! internal CA). Only the agent harness may submit runs or checks: the
//! service runs attacker-controlled code, and nothing else has a reason to.

use macro_rpc::server::SpiffePolicy;

pub use crate::generated::Rpc;

/// A Macro service that calls the code execution service.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::EnumString, strum::IntoStaticStr)]
#[strum(serialize_all = "kebab-case")]
pub enum CallerService {
    /// `agent-harness-service`.
    AgentHarnessService,
}

impl CallerService {
    /// Every recognized calling service.
    pub const ALL: &'static [Self] = &[Self::AgentHarnessService];
}

/// Whether `caller` may invoke `rpc`.
pub fn allows(rpc: Rpc, caller: CallerService) -> bool {
    let callers: &[CallerService] = match rpc {
        Rpc::CodeExecutionServiceRun | Rpc::CodeExecutionServiceCheck => {
            &[CallerService::AgentHarnessService]
        }
    };
    callers.contains(&caller)
}

/// The policy the server enforces: per-RPC SPIFFE allowlist, checked by the
/// generated `AuthorizedCodeExecutionService` before any handler runs.
pub type Policy = SpiffePolicy<CallerService, fn(Rpc, CallerService) -> bool>;

/// The service's caller policy.
pub fn policy() -> Policy {
    SpiffePolicy::new(allows)
}

#[cfg(test)]
mod test;
