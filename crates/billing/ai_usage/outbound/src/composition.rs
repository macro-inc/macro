//! The Postgres usage recorder and journal, composed from the core's
//! services and this crate's repositories.

use std::sync::Arc;

use ai_usage_core::counting::AiUsageEnforcement;
use ai_usage_core::service::UsageServiceImpl;
use ai_usage_core::tracking::{UsageTracking, UsageTrackingService};
use ai_usage_core::{UsageRecorder, with_tracking};

use crate::PgUsageRepo;
use crate::pg_tracking_repo::PgTrackingRepo;

/// Construct the owning-domain observational journal, without financial adapters.
pub fn pg_tracking(pool: sqlx::PgPool) -> Arc<dyn UsageTracking> {
    Arc::new(UsageTrackingService::new(Arc::new(PgTrackingRepo::new(
        pool,
    ))))
}

/// Build Postgres analytics with a separate awaited observational capability.
/// Producers must bind that capability per operation; `record` remains analytics-only.
///
/// Internal/evaluation callers may use this disabled default. Production hosts
/// must use [`pg_recorder_with_enforcement`] with their startup configuration.
pub fn pg_recorder(pool: sqlx::PgPool) -> Arc<dyn UsageRecorder> {
    pg_recorder_with_enforcement(pool, AiUsageEnforcement::Disabled)
}

/// Build configured prospective usage counting, retaining observational tracking.
/// This does not enable financial accounting or settlement.
pub fn pg_recorder_with_enforcement(
    pool: sqlx::PgPool,
    enforcement: AiUsageEnforcement,
) -> Arc<dyn UsageRecorder> {
    let analytics = Arc::new(
        UsageServiceImpl::new(PgUsageRepo::new(pool.clone())).with_enforcement(enforcement),
    );
    with_tracking(analytics, pg_tracking(pool))
}
