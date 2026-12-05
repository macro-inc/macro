//! [`AgentExits`] over the residential proxy pool
//! (`team_agents::domain::browser_proxies`): an agent that leases a proxy
//! exits through it, with its sign-in, exactly as its browser does; one
//! without a lease browses directly and solves proxyless.

use std::sync::Arc;

use macro_user_id::user_id::MacroUserIdStr;
use team_agents::domain::browser_network::ProxyUpstream;
use team_agents::domain::browser_proxies::BrowserProxyService;

use super::solves::{AgentExits, ExitUnknown};

#[cfg(test)]
pub(crate) mod test;

/// No pool (the brain bench): every agent reaches the web directly.
#[cfg(any(test, feature = "brain-bench"))]
pub(crate) struct NoPool;

#[cfg(any(test, feature = "brain-bench"))]
#[async_trait::async_trait]
impl AgentExits for NoPool {
    async fn upstream_of(
        &self,
        _: &MacroUserIdStr<'static>,
    ) -> Result<Option<ProxyUpstream>, ExitUnknown> {
        Ok(None)
    }
}

/// The pool agents' browsers lease from.
pub(crate) struct PoolExits<Proxies>(pub(crate) Arc<Proxies>);

#[async_trait::async_trait]
impl<Proxies: BrowserProxyService> AgentExits for PoolExits<Proxies> {
    async fn upstream_of(
        &self,
        agent: &MacroUserIdStr<'static>,
    ) -> Result<Option<ProxyUpstream>, ExitUnknown> {
        // The error names what failed, never a sign-in: none is read until the lease is.
        self.0.exit_of(agent).await.map_err(|error| {
            tracing::error!(error = ?error, "the agent's browser exit could not be read");
            ExitUnknown
        })
    }
}
