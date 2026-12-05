//! The residential proxy pool agent teammates' browsers lease from
//! (`team_agents_core::browser_proxies`): its `/team_agents` routes, its
//! round every [`ROUND_INTERVAL`] on every replica. The operator's imports
//! come through the control plane's `proxies` area (`runtime_operations`),
//! so they are encrypted with this service's KMS grant.

use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use entity_access_core::ports::EntityAccessService;
use hosted_runtimes_outbound::pg::PgComputerRepo;
use sqlx::PgPool;
use team_agents_core::browser_proxies::{BrowserProxyService, BrowserProxyServiceImpl};
use team_agents_inbound::browser_network_router::{
    BrowserNetworkRouterState, browser_network_router,
};
use team_agents_outbound::agent_addresses::AgentAddresses;
use team_agents_outbound::hosted_runtimes_computers::HostedRuntimesComputers;
use team_agents_outbound::http_proxy_prober::HttpProxyProber;
use team_agents_outbound::kms_proxy_credentials::{AwsKmsCiphertexts, KmsProxyCredentials};
use team_agents_outbound::pg_browser_proxies::PgBrowserProxyStore;
use team_agents_outbound::pg_team_agents_repo::PgTeamAgentsRepo;
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;
use uuid::Uuid;
use {hosted_runtimes_core::ports::PaidPlan, hosted_runtimes_core::ports::PaidPlanError};
use {hosted_runtimes_core::service::ComputerService, hosted_runtimes_core::service::SystemClock};
use {
    macro_authorization_core::ports::MacroAuthorizationService,
    macro_authorization_inbound::MacroAuthorizationState,
};
use {
    team_agents_core::browser_proxies::BrowserProxyService,
    team_agents_core::browser_proxies::BrowserProxyServiceImpl,
};
use {
    team_agents_inbound::browser_network_router::BrowserNetworkRouterState,
    team_agents_inbound::browser_network_router::browser_network_router,
};
use {
    team_agents_inbound::browser_proxies_router::BrowserProxiesRouterState,
    team_agents_inbound::browser_proxies_router::browser_proxies_router,
};
use {
    team_agents_outbound::kms_proxy_credentials::AwsKmsCiphertexts,
    team_agents_outbound::kms_proxy_credentials::KmsProxyCredentials,
};

use crate::config::Config;

/// How often the pool runs a round.
const ROUND_INTERVAL: Duration = Duration::from_secs(60);

/// How long shutdown waits for a round in progress to commit its lease
/// changes: a round checks at most 16 proxies, 8 at a time, each bounded to
/// 15 s (twice, when the gateway is asked directly too), within the task's
/// 120 s stop timeout.
pub(crate) const DRAIN_TIMEOUT: Duration = Duration::from_secs(60);

/// Agents' computers as the pool and the People read see them: which
/// computer is an agent's, and whether it sleeps. Computers are sold by
/// authentication_service, so this computer service sells none
/// ([`NoComputerSales`]).
pub(crate) type AgentComputers = HostedRuntimesComputers<
    PgComputerRepo,
    NoComputerSales,
    SystemClock,
    PgComputerRepo,
    PgComputerRepo,
>;

/// Agents' computers on `pool`, read only.
pub(crate) fn agent_computers(pool: &PgPool) -> AgentComputers {
    let computers = PgComputerRepo::new(pool.clone());
    HostedRuntimesComputers::new(
        Arc::new(ComputerService::new(
            computers.clone(),
            NoComputerSales,
            SystemClock,
            computers.clone(),
        )),
        computers,
    )
}

/// The pool over Postgres, KMS and Macro's own gateway checks.
pub(crate) type BrowserProxies = BrowserProxyServiceImpl<
    PgBrowserProxyStore,
    KmsProxyCredentials<AwsKmsCiphertexts>,
    HttpProxyProber,
    PgTeamAgentsRepo,
    AgentComputers,
    AgentAddresses,
>;

/// The pool, with its sign-ins under `AGENT_BROWSER_PROXY_KMS_KEY_ID`.
pub(crate) fn service(
    pool: &PgPool,
    kms: aws_sdk_kms::Client,
    config: &Config,
) -> anyhow::Result<BrowserProxies> {
    Ok(BrowserProxyServiceImpl::new(
        PgBrowserProxyStore::new(pool.clone()),
        KmsProxyCredentials::new(AwsKmsCiphertexts::new(
            kms,
            config.agent_browser_proxy_kms_key_id.as_ref().to_owned(),
        )),
        HttpProxyProber::new()?,
        PgTeamAgentsRepo::new(pool.clone()),
        agent_computers(pool),
        AgentAddresses {
            environment: config.environment,
        },
    ))
}

/// `GET /team_agents/me/browser_network`, `POST .../renew` and
/// `POST .../failed` for the agent's computer, with the agent's own key, and
/// `GET /team_agents/{agent_user_id}/browser_network/events` for its team's
/// owner and admins. The operator's `teammates_admin proxies` goes through
/// the control plane (`runtime_operations`).
pub(crate) fn router<Access, Auth>(
    service: Arc<BrowserProxies>,
    entity_access_service: Arc<Access>,
    authorization_state: MacroAuthorizationState<Auth>,
) -> Router
where
    Access: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    Router::new().nest(
        "/team_agents",
        browser_network_router(BrowserNetworkRouterState {
            service,
            entity_access_service,
            authorization_state,
        }),
    )
}

/// Runs the pool's round every [`ROUND_INTERVAL`] until `stop`: lapse
/// expired proxies, end unrenewed leases, check proxies, serve the waiting
/// line, gauge the pool. Each round is its own span
/// (`team_agents.browser_proxies.round`), whose steps run even when an
/// earlier one fails. Leases are claimed with SKIP LOCKED and the pool's
/// lock keeps replicas' changes one at a time, so every replica runs it.
pub(crate) fn spawn_rounds(
    service: Arc<BrowserProxies>,
    tasks: &TaskTracker,
    stop: CancellationToken,
) {
    tasks.spawn(async move {
        let mut interval = tokio::time::interval(ROUND_INTERVAL);
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tokio::select! {
                () = stop.cancelled() => return,
                _ = interval.tick() => {}
            }
            service.round().await;
        }
    });
}

/// The plan check of a computer service that sells nothing: the pool only
/// reads computers, and computers are got through authentication_service.
/// Every purchase is refused.
#[derive(Clone, Copy)]
pub(crate) struct NoComputerSales;

impl PaidPlan for NoComputerSales {
    async fn require_paid_plan(&self, _: Uuid) -> Result<(), PaidPlanError> {
        Err(PaidPlanError::NoSubscription)
    }
}
