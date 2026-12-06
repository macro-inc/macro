//! Composition helpers for hosts that gate and record AI usage without owning
//! Stripe: quota admission, the usage recorder that asks the
//! authentication service to settle, and operator credit grants.

use crate::{
    HttpPaymentGateway, HttpSettlementTrigger, NoOpPaymentGateway, PgBillingRepo, PgUsageReader,
    RolesTeamsEntitlementSource, SettlingUsageRecorder,
};
use ai_billing_core::TeamSeats;
use ai_billing_core::{
    AiAdmissionService, AiPricing, AiUsageBilling, BillingAdmissionService, BillingServiceImpl,
    ports::NoOpSettlementTrigger,
};
use authentication_service_client::AuthServiceClient;
use roles_and_permissions_core::port::UserRolesAndPermissionsService;
use sqlx::PgPool;
use std::sync::Arc;
use {ai_usage_core::AiUsageEnforcement, ai_usage_core::UsageRecorder};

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
/// `teams` is the host's team-membership adapter (the teams domain's
/// `TeamRepositoryImpl`). `pricing` is the host's mandatory startup
/// configuration.
#[cfg(feature = "pg-admission")]
pub fn pg_admission_service<T: TeamSeats>(
    pool: PgPool,
    teams: T,
    enforcement: AiUsageEnforcement,
    pricing: AiPricing,
) -> Arc<dyn AiAdmissionService> {
    admission_service(pool.clone(), pg_roles(&pool), teams, enforcement, pricing)
}

/// The Postgres roles service the `pg_*` compositions read plans from.
#[cfg(feature = "pg-admission")]
pub type PgRoles = roles_and_permissions_core::service::UserRolesAndPermissionsServiceImpl<
    roles_and_permissions_outbound::pgpool::MacroDB,
>;

#[cfg(feature = "pg-admission")]
fn pg_roles(pool: &PgPool) -> PgRoles {
    roles_and_permissions_core::service::UserRolesAndPermissionsServiceImpl::new(
        roles_and_permissions_outbound::pgpool::MacroDB::new(pool.clone()),
    )
}

/// Postgres-backed [`ai_billing_core::EntitlementSource`]: plans from roles,
/// seats from the host's team-membership adapter.
#[cfg(feature = "pg-admission")]
pub type PgEntitlementSource<T> = RolesTeamsEntitlementSource<PgRoles, T>;

/// Compose [`PgEntitlementSource`] over one database pool, for hosts that
/// only read plans.
#[cfg(feature = "pg-admission")]
pub fn pg_entitlement_source<T: TeamSeats>(pool: PgPool, teams: T) -> PgEntitlementSource<T> {
    RolesTeamsEntitlementSource::new(pg_roles(&pool), teams)
}

/// Postgres-backed [`CreditGrantService`] for operator tools.
#[cfg(feature = "pg-admission")]
pub type PgCreditGrantService<T> =
    ai_billing_core::CreditGrantService<PgEntitlementSource<T>, crate::PgCreditGrantRepo>;

/// Compose credit grants over one database pool. Needs no pricing or Stripe:
/// the grant only books ledger credit, and the next settlement uses it.
#[cfg(feature = "pg-admission")]
pub fn pg_credit_grant_service<T: TeamSeats>(pool: PgPool, teams: T) -> PgCreditGrantService<T> {
    ai_billing_core::CreditGrantService::new(
        pg_entitlement_source(pool.clone(), teams),
        crate::PgCreditGrantRepo::new(pool),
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
    T: TeamSeats,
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
) -> BillingAdmissionService<impl ai_billing_core::BillingService>
where
    P: UserRolesAndPermissionsService,
    T: TeamSeats,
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
pub fn pg_standing_reader<T: TeamSeats>(
    pool: PgPool,
    teams: T,
    enforcement: AiUsageEnforcement,
    pricing: AiPricing,
) -> Arc<dyn ai_billing_core::AiStandingReader> {
    Arc::new(billing_admission(
        pool.clone(),
        pg_roles(&pool),
        teams,
        enforcement,
        pricing,
    ))
}

/// Compose the production usage recorder for a host without an existing
/// billing service: configured counting and per-attempt tracking, inside the
/// settling wrapper that asks the authentication service to settle after
/// counted usage lands ([`SettlingUsageRecorder`]).
#[cfg(feature = "pg-admission")]
pub fn pg_settling_recorder<T: TeamSeats>(
    pool: PgPool,
    teams: T,
    enforcement: AiUsageEnforcement,
    pricing: AiPricing,
    route: SettlementRoute,
) -> Arc<dyn UsageRecorder> {
    settling_recorder(
        pool.clone(),
        pg_roles(&pool),
        teams,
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
    T: TeamSeats,
{
    let usage = Arc::new(
        ai_usage_core::service::UsageServiceImpl::new(ai_usage_outbound::PgUsageRepo::new(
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
    ai_usage_core::with_tracking(analytics, ai_usage_outbound::composition::pg_tracking(pool))
}

/// Live AI usage over Postgres: positions read like the summary (never
/// settling, and asking no payment provider), with usage aggregates shared
/// by the seats that read them together, and payers resolved from roles and
/// teams.
#[cfg(feature = "pg-admission")]
pub type PgAiUsageRealtime<T> = ai_billing_core::AiUsageRealtimeService<
    BillingServiceImpl<
        PgEntitlementSource<T>,
        ai_billing_core::SharedUsageReads<PgUsageReader>,
        PgBillingRepo,
        NoOpPaymentGateway,
    >,
    PgEntitlementSource<T>,
>;

/// Compose live AI usage for a host that serves it. `pool` must be the
/// primary: a push follows a write, and a lagging replica would read it back
/// stale. `enforcement` and `pricing` are the host's startup configuration,
/// which must match the authentication service's for pushes to match the
/// summary. Run it with [`crate::PgUsageChangeListener`].
#[cfg(feature = "pg-admission")]
pub fn pg_ai_usage_realtime<T: TeamSeats + Clone>(
    pool: PgPool,
    teams: T,
    enforcement: AiUsageEnforcement,
    pricing: AiPricing,
) -> PgAiUsageRealtime<T> {
    let usage = ai_billing_core::SharedUsageReads::new(PgUsageReader::new(pool.clone()));
    let invalidator = usage.invalidator();
    ai_billing_core::AiUsageRealtimeService::with_shared_reads(
        BillingServiceImpl::new(
            pg_entitlement_source(pool.clone(), teams.clone()),
            usage,
            PgBillingRepo::new(pool.clone(), pricing),
            NoOpPaymentGateway,
            pricing,
        )
        .with_enforcement(enforcement),
        pg_entitlement_source(pool, teams),
        invalidator,
    )
}
