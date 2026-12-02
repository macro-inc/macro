//! The residential proxy pool agent teammates' browsers lease from
//! (`team_agents::domain::browser_proxies`): its `/team_agents` routes, its
//! round every [`ROUND_INTERVAL`] on every replica, and the
//! `agent_browser_proxies` operator command ([`cli`]).

use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use chrono::{DateTime, Utc};
use entity_access::domain::ports::EntityAccessService;
use hosted_runtimes::domain::ids::ComputerId;
use hosted_runtimes::domain::lifecycle::{PurchaseRefund, SubscriptionItemId};
use hosted_runtimes::domain::models::{PurchaseBilling, PurchaseTerms, Quote, SubscriptionItem};
use hosted_runtimes::domain::ports::{Billing, BillingError, ChargeStatus, ItemCharge, NoComps};
use hosted_runtimes::domain::service::{ComputerService, SystemClock};
use hosted_runtimes::domain::size::ComputerSize;
use hosted_runtimes::outbound::pg::PgComputerRepo;
use macro_authorization::{MacroAuthorizationService, MacroAuthorizationState};
use sqlx::PgPool;
use team_agents::domain::browser_proxies::{BrowserProxyService, BrowserProxyServiceImpl};
use team_agents::inbound::browser_network_router::{
    BrowserNetworkRouterState, browser_network_router,
};
use team_agents::outbound::agent_addresses::AgentAddresses;
use team_agents::outbound::hosted_runtimes_computers::HostedRuntimesComputers;
use team_agents::outbound::http_proxy_prober::HttpProxyProber;
use team_agents::outbound::kms_proxy_credentials::{AwsKmsCiphertexts, KmsProxyCredentials};
use team_agents::outbound::pg_browser_proxies::PgBrowserProxyStore;
use team_agents::outbound::pg_team_agents_repo::PgTeamAgentsRepo;
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;
use uuid::Uuid;

use crate::config::Config;

pub(crate) mod cli;

/// How often the pool runs a round.
const ROUND_INTERVAL: Duration = Duration::from_secs(60);

/// How long shutdown waits for a round in progress to commit its lease
/// changes: a round checks at most 16 proxies, 8 at a time, each bounded to
/// 15 s (twice, when the gateway is asked directly too), within the task's
/// 120 s stop timeout.
pub(crate) const DRAIN_TIMEOUT: Duration = Duration::from_secs(60);

/// Agents' computers as the pool reads them: which computer is an agent's,
/// and whether it sleeps. Computers are sold by authentication_service, so
/// this computer service sells none ([`NoComputerSales`]).
type AgentComputers = HostedRuntimesComputers<
    PgComputerRepo,
    NoComputerSales,
    SystemClock,
    PgComputerRepo,
    NoComps,
    PgComputerRepo,
>;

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
    let computers = PgComputerRepo::new(pool.clone(), config.computer_billing_policy()?);
    Ok(BrowserProxyServiceImpl::new(
        PgBrowserProxyStore::new(pool.clone()),
        KmsProxyCredentials::new(AwsKmsCiphertexts::new(
            kms,
            config.agent_browser_proxy_kms_key_id.as_ref().to_owned(),
        )),
        HttpProxyProber::new()?,
        PgTeamAgentsRepo::new(pool.clone()),
        HostedRuntimesComputers::new(
            Arc::new(ComputerService::new(
                computers.clone(),
                NoComputerSales,
                SystemClock,
                computers.clone(),
            )),
            computers,
        ),
        AgentAddresses {
            environment: config.environment,
        },
    ))
}

/// `GET /team_agents/me/browser_network`, `POST .../renew` and
/// `POST .../failed` for the agent's computer, with the agent's own key, and
/// `GET /team_agents/{agent_user_id}/browser_network/events` for its team's
/// owner and admins.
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

/// Billing for a computer service that sells nothing: the pool only reads
/// computers, and computers are bought and billed through
/// authentication_service. Every billing call is refused as
/// [`BillingError::NotAvailable`].
#[derive(Clone, Copy)]
pub(crate) struct NoComputerSales;

impl Billing for NoComputerSales {
    fn sales_available(&self) -> bool {
        false
    }

    async fn quote(&self, _: Uuid, _: ComputerSize) -> Result<Quote, BillingError> {
        Err(BillingError::NotAvailable)
    }

    async fn purchase_terms(
        &self,
        _: Uuid,
        _: &[ComputerSize],
        _: &PurchaseBilling,
    ) -> Result<PurchaseTerms, BillingError> {
        Err(BillingError::NotAvailable)
    }

    async fn purchase_price(
        &self,
        _: Uuid,
        _: ComputerSize,
    ) -> Result<stripe::PriceId, BillingError> {
        Err(BillingError::NotAvailable)
    }

    async fn add_computer(
        &self,
        _: Uuid,
        _: ComputerId,
        _: &stripe::PriceId,
        _: &[SubscriptionItem],
        _: ItemCharge,
        _: &str,
    ) -> Result<SubscriptionItemId, BillingError> {
        Err(BillingError::NotAvailable)
    }

    async fn settle_computer_add(
        &self,
        _: Uuid,
        _: ComputerId,
        _: &str,
    ) -> Result<Option<SubscriptionItemId>, BillingError> {
        Err(BillingError::NotAvailable)
    }

    async fn charge_status(&self, _: &str) -> Result<Option<ChargeStatus>, BillingError> {
        Err(BillingError::NotAvailable)
    }

    async fn computer_item(
        &self,
        _: Uuid,
        _: ComputerId,
    ) -> Result<Option<SubscriptionItemId>, BillingError> {
        Err(BillingError::NotAvailable)
    }

    async fn remove_computer(
        &self,
        _: Uuid,
        _: &SubscriptionItemId,
        _: &str,
    ) -> Result<(), BillingError> {
        Err(BillingError::NotAvailable)
    }

    async fn refund_computer_purchase(
        &self,
        _: Uuid,
        _: ComputerId,
        _: &str,
    ) -> Result<Option<PurchaseRefund>, BillingError> {
        Err(BillingError::NotAvailable)
    }

    async fn require_paid_plan(&self, _: Uuid) -> Result<(), BillingError> {
        Err(BillingError::NotAvailable)
    }

    async fn period_end(&self, _: Uuid) -> Result<DateTime<Utc>, BillingError> {
        Err(BillingError::NotAvailable)
    }
}
