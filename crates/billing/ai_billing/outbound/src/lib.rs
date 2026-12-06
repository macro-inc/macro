#![deny(missing_docs)]
//! Part of `ai_billing`: the outbound adapters behind the core's ports: storage, queues and external clients.
//!
//! Outbound adapters: Postgres (including operator credit grants), Stripe, the roles + teams entitlement resolver,
//! the internal settlement trigger and subscription-period reader, the
//! sweep's candidate finder, and the settling usage recorder.

/// How hosts that do not own Stripe compose admission, recording and credit grants.
pub mod composition;
/// Startup configuration: the mandatory pricing values and the billing switch.
pub mod config;
pub mod entitlement;
pub mod http_payment_gateway;
pub mod http_settlement_trigger;
pub mod pg_billing_repo;
pub mod pg_credit_grant_repo;
pub mod pg_funding_repo;
pub mod pg_settlement_candidates;
pub mod pg_usage_changes;
pub mod pg_usage_reader;
pub mod settling_recorder;
pub mod stripe_gateway;

pub use entitlement::RolesTeamsEntitlementSource;
pub use http_payment_gateway::HttpPaymentGateway;
pub use http_settlement_trigger::HttpSettlementTrigger;
pub use pg_billing_repo::PgBillingRepo;
pub use pg_credit_grant_repo::PgCreditGrantRepo;
pub use pg_funding_repo::PgFundingRepo;
pub use pg_settlement_candidates::PgSettlementCandidates;
pub use pg_usage_changes::{PgUsageChangeListener, PgUsageChangePublisher};
pub use pg_usage_reader::PgUsageReader;
pub use settling_recorder::SettlingUsageRecorder;
pub use stripe_gateway::{NoOpPaymentGateway, StripePaymentGateway};

#[cfg(test)]
#[path = "../../tests/support/service_fakes.rs"]
#[expect(
    dead_code,
    reason = "Shared core fixtures expose modes used by the domain suites"
)]
mod service_fakes;
#[cfg(test)]
mod test;

#[cfg(test)]
#[path = "../../tests/support/pricing.rs"]
mod pricing_fixture;
