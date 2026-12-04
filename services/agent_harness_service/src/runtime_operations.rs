//! The operator's teammate runtime routes (`teammates_admin channels` and
//! `teammates_admin runtime`): release channels over MacroDB and the release
//! catalog in `TEAMMATE_RUNTIME_BUCKET`, and, where this deployment drives a
//! fleet, one computer's runtime update. Internal callers only, so the
//! operator needs neither database nor AWS access.

use std::sync::Arc;

use axum::Router;
use hosted_runtimes_core::channel_admin::ChannelAdmin;
use hosted_runtimes_core::service::SystemClock;
use hosted_runtimes_inbound::operator_router::{
    ReleaseChannelsRouterState, RuntimeUpdatesRouterState, release_channels_router,
    runtime_updates_router,
};
use hosted_runtimes_outbound::pg::PgReleaseChannels;
use hosted_runtimes_outbound::runtime_release_catalog::S3RuntimeReleaseCatalog;
use macro_authorization_core::ports::MacroAuthorizationService;
use macro_authorization_inbound::MacroAuthorizationState;
use sqlx::PgPool;

use crate::computers::Operator;
use crate::config::Config;

/// `/internal/release-channels*`, and `/internal/runtime-updates*` when
/// `operator` is present.
pub(crate) async fn router<Auth: MacroAuthorizationService>(
    config: &Config,
    pool: &PgPool,
    operator: Option<Arc<Operator>>,
    authorization_state: MacroAuthorizationState<Auth>,
) -> Router {
    let catalog = S3RuntimeReleaseCatalog::from_client(
        macro_aws_config::s3_client().await,
        config.teammate_runtime_bucket.clone(),
    );
    let channels = release_channels_router(ReleaseChannelsRouterState {
        admin: Arc::new(ChannelAdmin::new(
            PgReleaseChannels::new(pool.clone()),
            catalog,
            SystemClock,
        )),
        authorization_state: authorization_state.clone(),
    });
    match operator {
        Some(updates) => channels.merge(runtime_updates_router(RuntimeUpdatesRouterState {
            updates,
            authorization_state,
        })),
        None => channels,
    }
}
