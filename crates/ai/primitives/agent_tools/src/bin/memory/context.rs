//! Memory host composition using the shared, configured tool services.

use std::sync::Arc;

use agent_tools::{ToolServiceContext, build_tool_service_context_from_env};
use document_storage_rpc::{
    ChannelNameSearchQuery, ErrorCode, ErrorResponse, Search, UnifiedSearchQuery,
};
use search_types::channel::ChannelNameSearchResponse;
use search_types::unified::UnifiedSearchResponse;
use tokio_util::task::TaskTracker;

use memory_outbound::config::Config;

/// Stub search client for the standalone memory binary, which has no DSS mTLS
/// credentials and never registers the search tools.
struct UnavailableSearch;

impl Search for UnavailableSearch {
    type Error = ErrorResponse;

    async fn search_unified(
        &self,
        _query: UnifiedSearchQuery,
    ) -> Result<UnifiedSearchResponse, Self::Error> {
        Err(ErrorResponse::new(
            ErrorCode::Internal,
            "search is unavailable in the standalone memory binary",
        ))
    }

    async fn search_channel_names(
        &self,
        _query: ChannelNameSearchQuery,
    ) -> Result<ChannelNameSearchResponse, Self::Error> {
        Err(ErrorResponse::new(
            ErrorCode::Internal,
            "search is unavailable in the standalone memory binary",
        ))
    }
}

/// Build memory's tools at startup with the same quota policy as other hosts.
/// The memory domain binds its exempt `Memory` feature when it starts an operation;
/// the shared context must not globally exempt independently initiated AI tools.
/// Memory usage is exempt from counting, so nothing recorded here is ever
/// chargeable and the recorder never requests settlement.
#[tracing::instrument(skip_all, err)]
pub async fn build_tool_service_context(
    pool: sqlx::PgPool,
    config: &Config,
    event_task_tracker: TaskTracker,
    import_jobs: agent_tools::ImportJobs,
) -> anyhow::Result<ToolServiceContext> {
    let recorder = ai_usage_outbound::composition::pg_recorder_with_enforcement(
        pool.clone(),
        config.enable_ai_usage_enforcement,
    );
    build_tool_service_context_from_env(
        pool,
        event_task_tracker,
        import_jobs,
        config.enable_ai_usage_enforcement,
        config.ai_pricing,
        recorder,
        // No authentication service here: there are no connectors (they need
        // one), and the email tools cannot look up send-as aliases.
        None,
        email_core::senders::UnavailableEmailSenderProvider,
        &config.flags,
        Arc::new(UnavailableSearch),
        None,
    )
    .await
}
