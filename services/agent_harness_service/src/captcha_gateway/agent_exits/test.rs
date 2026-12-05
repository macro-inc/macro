use std::collections::HashMap;
use std::sync::Arc;

use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};
use team_agents_core::browser_network::key::BrowserNetworkKey;
use team_agents_core::models::TeamAgentError;
use {entity_access_core::models::AdminTeamRole, entity_access_core::models::EntityAccessReceipt};
use {
    team_agents_core::browser_network::AgentBrowserNetwork,
    team_agents_core::browser_network::LeaseRenewed,
    team_agents_core::browser_network::ProxyFailed, team_agents_core::browser_network::ProxyScheme,
    team_agents_core::browser_network::ProxySecret,
    team_agents_core::browser_network::ProxyUpstream,
    team_agents_core::browser_network::RenewLease,
};
use {
    team_agents_core::browser_proxies::BrowserNetworkEvents,
    team_agents_core::browser_proxies::BrowserProxyService,
    team_agents_core::browser_proxies::ComputerCaller,
    team_agents_core::browser_proxies::EventCursor,
    team_agents_core::browser_proxies::ImportReport,
    team_agents_core::browser_proxies::ImportedProxy,
    team_agents_core::browser_proxies::PoolCounts, team_agents_core::browser_proxies::RoundReport,
};

use super::{NoPool, PoolExits};
use crate::captcha_gateway::solves::AgentExits;
use crate::solver_runs::test::{AGENT, OTHER_AGENT};

/// The pool's sign-in, a secret nothing may show.
pub(crate) const POOL_PASSWORD: &str = "pool-s3cret";

pub(crate) fn agent(id: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(id).unwrap().into_owned()
}

/// The exit a leasing agent's browser runs through.
pub(crate) fn upstream() -> ProxyUpstream {
    ProxyUpstream {
        scheme: ProxyScheme::Http,
        host: "gate.example".parse().unwrap(),
        port: std::num::NonZeroU16::new(8000).unwrap(),
        username: ProxySecret::new("pool-user".to_owned()),
        password: ProxySecret::new(POOL_PASSWORD.to_owned()),
    }
}

#[derive(Debug, thiserror::Error)]
#[error("the pool is down")]
pub(crate) struct PoolDown;

/// The pool as the gateway reads it: who leases which exit; `None` fails
/// every read. Only `exit_of` is reached.
pub(crate) struct Leases(pub(crate) Option<HashMap<String, ProxyUpstream>>);

impl Leases {
    /// `agent` leases [`upstream`].
    pub(crate) fn of(agent: &str) -> Arc<Self> {
        Arc::new(Self(Some(HashMap::from([(agent.to_owned(), upstream())]))))
    }
}

impl BrowserProxyService for Leases {
    async fn computer(&self, _: &BrowserNetworkKey) -> Result<ComputerCaller, TeamAgentError> {
        unreachable!("the gateway reads exits only")
    }

    async fn own_network(&self, _: ComputerCaller) -> Result<AgentBrowserNetwork, TeamAgentError> {
        unreachable!("the gateway reads exits only")
    }

    async fn renew(
        &self,
        _: ComputerCaller,
        _: RenewLease,
    ) -> Result<LeaseRenewed, TeamAgentError> {
        unreachable!("the gateway reads exits only")
    }

    async fn report_failed(&self, _: ComputerCaller, _: ProxyFailed) -> Result<(), TeamAgentError> {
        unreachable!("the gateway reads exits only")
    }

    async fn exit_of(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<Option<ProxyUpstream>, TeamAgentError> {
        let leases = self
            .0
            .as_ref()
            .ok_or_else(|| TeamAgentError::internal(PoolDown))?;
        Ok(leases.get(agent.as_ref()).cloned())
    }

    async fn import(&self, _: Vec<ImportedProxy>) -> Result<ImportReport, TeamAgentError> {
        unreachable!("the gateway reads exits only")
    }

    async fn drain(&self) -> Result<u32, TeamAgentError> {
        unreachable!("the gateway reads exits only")
    }

    async fn round(&self) -> RoundReport {
        unreachable!("the gateway reads exits only")
    }

    async fn counts(&self) -> Result<PoolCounts, TeamAgentError> {
        unreachable!("the gateway reads exits only")
    }

    async fn events(
        &self,
        _: EntityAccessReceipt<AdminTeamRole>,
        _: &MacroUserIdStr<'_>,
        _: Option<EventCursor>,
        _: u16,
    ) -> Result<BrowserNetworkEvents, TeamAgentError> {
        unreachable!("the gateway reads exits only")
    }
}

#[tokio::test]
async fn an_agent_that_leases_a_proxy_exits_through_it_and_one_without_browses_directly() {
    let exits = PoolExits(Leases::of(AGENT));

    assert_eq!(
        exits.upstream_of(&agent(AGENT)).await.unwrap(),
        Some(upstream())
    );
    assert_eq!(exits.upstream_of(&agent(OTHER_AGENT)).await.unwrap(), None);
}

#[tokio::test]
async fn an_unreadable_pool_is_an_error_not_a_direct_exit() {
    let exits = PoolExits(Arc::new(Leases(None)));

    assert!(exits.upstream_of(&agent(AGENT)).await.is_err());
}

#[tokio::test]
async fn without_a_pool_no_agent_has_an_exit() {
    assert_eq!(NoPool.upstream_of(&agent(AGENT)).await.unwrap(), None);
}
