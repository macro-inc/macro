//! Composition helpers for hosts that gate and record AI usage without owning
//! Stripe: quota admission, the usage recorder that asks the
//! authentication service to settle, and operator credit grants.

#[cfg(feature = "pg-admission")]
use crate::AiStandingReader;
use crate::{
    AiAdmissionService, AiPricing, AiUsageBilling, AiUsageEnforcement, BillingAdmissionService,
    domain::{BillingServiceImpl, ports::NoOpSettlementTrigger},
    outbound::{
        HttpPaymentGateway, HttpSettlementTrigger, NoOpPaymentGateway, PgBillingRepo,
        PgUsageReader, RolesTeamsEntitlementSource, SettlingUsageRecorder,
    },
};
use ai_usage::UsageRecorder;
use authentication_service_client::AuthServiceClient;
use roles_and_permissions::domain::port::UserRolesAndPermissionsService;
use sqlx::PgPool;
use std::sync::Arc;
use teams::domain::team_repo::TeamRepository;

#[cfg(all(test, feature = "pg-admission"))]
mod test;

/// Where a host's settlement requests go.
///
/// Settlement (credit consumption and automatic reloads) runs in the
/// authentication service, which owns Stripe. A host that records
/// counted usage asks it to settle the payer after each completion so a
/// reload fires when the balance runs low rather than on the next Billing
/// page view. The authentication service's own `ENABLE_AI_USAGE_BILLING`
/// policy decides whether a request does anything, and its reconciliation
/// sweep settles anyone whose request was lost; a host's route only decides
/// whether it asks at all.
#[derive(Clone)]
pub enum SettlementRoute {
    /// Never ask. Usage is still recorded and counted.
    Off,
    /// Ask the authentication service through its internal API.
    AuthService(Arc<AuthServiceClient>),
}

/// A host enabled `ENABLE_AI_USAGE_BILLING` without the authentication
/// service key its settlement requests must present.
#[derive(Debug, thiserror::Error)]
#[error(
    "ENABLE_AI_USAGE_BILLING is true but no authentication service client is configured; set AUTHENTICATION_SERVICE_SECRET_KEY or disable billing"
)]
pub struct MissingSettlementClient;

impl SettlementRoute {
    /// Resolve the route from the host's `ENABLE_AI_USAGE_BILLING` policy and
    /// the authentication service client its configuration could build.
    ///
    /// Billing enabled without a client is a misconfiguration worth failing
    /// startup over: the host would record chargeable usage that only the
    /// sweep ever settles. A client without billing is fine and goes unused.
    pub fn from_policy(
        billing: AiUsageBilling,
        auth_client: Option<Arc<AuthServiceClient>>,
    ) -> Result<Self, MissingSettlementClient> {
        match (billing, auth_client) {
            (AiUsageBilling::Disabled, _) => Ok(Self::Off),
            (AiUsageBilling::Enabled, Some(client)) => Ok(Self::AuthService(client)),
            (AiUsageBilling::Enabled, None) => Err(MissingSettlementClient),
        }
    }
}

/// Compose quota admission for hosts without an existing billing service.
/// Adapter construction stays in this owning-domain composition root. `pricing`
/// is the host's mandatory startup configuration.
#[cfg(feature = "pg-admission")]
pub fn pg_admission_service(
    pool: PgPool,
    enforcement: AiUsageEnforcement,
    pricing: AiPricing,
) -> Arc<dyn AiAdmissionService> {
    admission_service(
        pool.clone(),
        roles_and_permissions::domain::service::UserRolesAndPermissionsServiceImpl::new(
            roles_and_permissions::outbound::pgpool::MacroDB::new(pool.clone()),
        ),
        teams::outbound::team_repo::TeamRepositoryImpl::new(pool),
        enforcement,
        pricing,
    )
}

/// Postgres-backed [`crate::domain::EntitlementSource`]: plans from roles,
/// seats from team membership.
#[cfg(feature = "pg-admission")]
pub type PgEntitlementSource = RolesTeamsEntitlementSource<
    roles_and_permissions::domain::service::UserRolesAndPermissionsServiceImpl<
        roles_and_permissions::outbound::pgpool::MacroDB,
    >,
    teams::outbound::team_repo::TeamRepositoryImpl,
>;

/// Compose [`PgEntitlementSource`] over one database pool, for hosts that
/// only read plans.
#[cfg(feature = "pg-admission")]
pub fn pg_entitlement_source(pool: PgPool) -> PgEntitlementSource {
    RolesTeamsEntitlementSource::new(
        roles_and_permissions::domain::service::UserRolesAndPermissionsServiceImpl::new(
            roles_and_permissions::outbound::pgpool::MacroDB::new(pool.clone()),
        ),
        teams::outbound::team_repo::TeamRepositoryImpl::new(pool),
    )
}

/// Postgres-backed [`CreditGrantService`] for operator tools.
#[cfg(feature = "pg-admission")]
pub type PgCreditGrantService = crate::domain::CreditGrantService<
    RolesTeamsEntitlementSource<
        roles_and_permissions::domain::service::UserRolesAndPermissionsServiceImpl<
            roles_and_permissions::outbound::pgpool::MacroDB,
        >,
        teams::outbound::team_repo::TeamRepositoryImpl,
    >,
    crate::outbound::PgCreditGrantRepo,
>;

/// Compose credit grants over one database pool. Needs no pricing or Stripe:
/// the grant only books ledger credit, and the next settlement uses it.
#[cfg(feature = "pg-admission")]
pub fn pg_credit_grant_service(pool: PgPool) -> PgCreditGrantService {
    crate::domain::CreditGrantService::new(
        RolesTeamsEntitlementSource::new(
            roles_and_permissions::domain::service::UserRolesAndPermissionsServiceImpl::new(
                roles_and_permissions::outbound::pgpool::MacroDB::new(pool.clone()),
            ),
            teams::outbound::team_repo::TeamRepositoryImpl::new(pool.clone()),
        ),
        crate::outbound::PgCreditGrantRepo::new(pool),
    )
}

/// Compose admission from the host's existing roles service, team repository and
/// database pool. Both admission and billing receive the same explicit policy.
/// This service never settles usage, requests collection, or installs financial
/// funding: its settlement policy stays disabled regardless of the host's
/// `ENABLE_AI_USAGE_BILLING`. Hosts already owning a billing instance can wrap
/// it with [`BillingAdmissionService`].
pub fn admission_service<P, T>(
    pool: PgPool,
    permissions: P,
    teams: T,
    enforcement: AiUsageEnforcement,
    pricing: AiPricing,
) -> Arc<dyn AiAdmissionService>
where
    P: UserRolesAndPermissionsService,
    T: TeamRepository,
{
    Arc::new(billing_admission(
        pool,
        permissions,
        teams,
        enforcement,
        pricing,
    ))
}

/// Admission over a billing service that never settles, requests
/// collection or installs funding.
fn billing_admission<P, T>(
    pool: PgPool,
    permissions: P,
    teams: T,
    enforcement: AiUsageEnforcement,
    pricing: AiPricing,
) -> BillingAdmissionService<impl crate::BillingService>
where
    P: UserRolesAndPermissionsService,
    T: TeamRepository,
{
    let billing = BillingServiceImpl::new(
        RolesTeamsEntitlementSource::new(permissions, teams),
        PgUsageReader::new(pool.clone()),
        PgBillingRepo::new(pool, pricing),
        NoOpPaymentGateway,
        pricing,
    )
    .with_enforcement(enforcement);
    BillingAdmissionService::new(Arc::new(billing), enforcement)
}

/// Compose standing reads that answer as [`pg_admission_service`] admits:
/// for a host that must notice when a refused user can spend again.
#[cfg(feature = "pg-admission")]
pub fn pg_standing_reader(
    pool: PgPool,
    enforcement: AiUsageEnforcement,
    pricing: AiPricing,
) -> Arc<dyn AiStandingReader> {
    Arc::new(billing_admission(
        pool.clone(),
        roles_and_permissions::domain::service::UserRolesAndPermissionsServiceImpl::new(
            roles_and_permissions::outbound::pgpool::MacroDB::new(pool.clone()),
        ),
        teams::outbound::team_repo::TeamRepositoryImpl::new(pool),
        enforcement,
        pricing,
    ))
}

/// Compose the production usage recorder for a host without an existing
/// billing service: configured counting and per-attempt tracking, inside the
/// settling wrapper that asks the authentication service to settle after
/// counted usage lands ([`SettlingUsageRecorder`]).
#[cfg(feature = "pg-admission")]
pub fn pg_settling_recorder(
    pool: PgPool,
    enforcement: AiUsageEnforcement,
    pricing: AiPricing,
    route: SettlementRoute,
) -> Arc<dyn UsageRecorder> {
    settling_recorder(
        pool.clone(),
        roles_and_permissions::domain::service::UserRolesAndPermissionsServiceImpl::new(
            roles_and_permissions::outbound::pgpool::MacroDB::new(pool.clone()),
        ),
        teams::outbound::team_repo::TeamRepositoryImpl::new(pool),
        enforcement,
        pricing,
        route,
    )
}

/// Compose the settling usage recorder from the host's existing roles service,
/// team repository and database pool.
///
/// The wrapper is used whatever the route: it retries a usage write that
/// fails, which the bare recorder does not. With
/// [`SettlementRoute::AuthService`] it reads the payer's position after each
/// counted write and asks the authentication service to settle when usage is
/// uncovered; the position's subscription period is read through the same
/// service, as the document cognition service does. With
/// [`SettlementRoute::Off`] the billing position is never read. Neither
/// settles anything in this process.
pub fn settling_recorder<P, T>(
    pool: PgPool,
    permissions: P,
    teams: T,
    enforcement: AiUsageEnforcement,
    pricing: AiPricing,
    route: SettlementRoute,
) -> Arc<dyn UsageRecorder>
where
    P: UserRolesAndPermissionsService,
    T: TeamRepository,
{
    let usage = Arc::new(
        ai_usage::domain::service::UsageServiceImpl::new(ai_usage::outbound::PgUsageRepo::new(
            pool.clone(),
        ))
        .with_enforcement(enforcement),
    );
    let entitlements = RolesTeamsEntitlementSource::new(permissions, teams);
    let analytics: Arc<dyn UsageRecorder> = match route {
        SettlementRoute::Off => Arc::new(SettlingUsageRecorder::new(
            usage,
            Arc::new(
                BillingServiceImpl::new(
                    entitlements,
                    PgUsageReader::new(pool.clone()),
                    PgBillingRepo::new(pool.clone(), pricing),
                    NoOpPaymentGateway,
                    pricing,
                )
                .with_enforcement(enforcement),
            ),
            NoOpSettlementTrigger,
            AiUsageBilling::Disabled,
        )),
        SettlementRoute::AuthService(client) => Arc::new(SettlingUsageRecorder::new(
            usage,
            Arc::new(
                BillingServiceImpl::new(
                    entitlements,
                    PgUsageReader::new(pool.clone()),
                    PgBillingRepo::new(pool.clone(), pricing),
                    HttpPaymentGateway::new(client.clone()),
                    pricing,
                )
                .with_enforcement(enforcement),
            ),
            HttpSettlementTrigger::new(client),
            AiUsageBilling::Enabled,
        )),
    };
    ai_usage::with_tracking(analytics, ai_usage::pg_tracking(pool))
}

/// Live AI usage over Postgres: positions read like the summary (never
/// settling, and asking no payment provider), with usage aggregates shared
/// by the seats that read them together, and payers resolved from roles and
/// teams.
#[cfg(feature = "pg-admission")]
pub type PgAiUsageRealtime = crate::domain::AiUsageRealtimeService<
    BillingServiceImpl<
        PgEntitlementSource,
        crate::domain::SharedUsageReads<PgUsageReader>,
        PgBillingRepo,
        NoOpPaymentGateway,
    >,
    PgEntitlementSource,
>;

/// Compose live AI usage for a host that serves it. `pool` must be the
/// primary: a push follows a write, and a lagging replica would read it back
/// stale. `enforcement` and `pricing` are the host's startup configuration,
/// which must match the authentication service's for pushes to match the
/// summary. Run it with [`crate::outbound::PgUsageChangeListener`].
#[cfg(feature = "pg-admission")]
pub fn pg_ai_usage_realtime(
    pool: PgPool,
    enforcement: AiUsageEnforcement,
    pricing: AiPricing,
) -> PgAiUsageRealtime {
    let usage = crate::domain::SharedUsageReads::new(PgUsageReader::new(pool.clone()));
    let invalidator = usage.invalidator();
    crate::domain::AiUsageRealtimeService::with_shared_reads(
        BillingServiceImpl::new(
            pg_entitlement_source(pool.clone()),
            usage,
            PgBillingRepo::new(pool.clone(), pricing),
            NoOpPaymentGateway,
            pricing,
        )
        .with_enforcement(enforcement),
        pg_entitlement_source(pool),
        invalidator,
    )
}
