//! Builds the service from its adapters.

use std::sync::Arc;

use feature_flags::FeatureFlags;
use rate_limit::RateLimitService;
use ses_client::Ses;
use sqlx::PgPool;
use static_file_service_client::StaticFileServiceClient;

use crate::domain::service::ContractsService;
use crate::outbound::accounts::{MacroAccounts, Rollout};
use crate::outbound::pg_packet_store::PgPacketStore;
use crate::outbound::ses_mailer::SesMailer;
use crate::outbound::static_file_documents::StaticFileDocuments;
use crate::outbound::system_clock::SystemClock;

/// The Contracts service over MacroDB, the static file service, and SES.
/// `app_origin` is the web app's address, which mailed links point at.
pub fn build_service<Flags, Limiter>(
    pool: PgPool,
    static_files: StaticFileServiceClient,
    ses: Ses,
    app_origin: String,
    rollout: Rollout<Flags>,
    limiter: Limiter,
) -> ContractsService
where
    Flags: FeatureFlags + 'static,
    Limiter: RateLimitService,
{
    ContractsService::new(
        Arc::new(PgPacketStore::new(pool.clone())),
        Arc::new(StaticFileDocuments::new(static_files)),
        Arc::new(SesMailer::new(ses, pool.clone(), app_origin)),
        Arc::new(MacroAccounts::new(pool, rollout, limiter)),
        Arc::new(SystemClock),
    )
}
