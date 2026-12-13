use axum::extract::FromRef;
use calendar_events_core::ports::CalendarEventLabelReader;
use channels_core::channel_names::ChannelNames;
use email_thread_summary_core::{ThreadSummaryError, ThreadSummaryReader};
use macro_authorization_inbound::MacroAuthorizationState;
use opensearch_client::OpensearchClient;
use readonly_pool::ReadOnlyPool;
use search_service_core::adapters::SearchAdapters;
use std::sync::Arc;

/// Minimal state required by search handlers, over the host's choice of
/// [`SearchAdapters`].
#[derive(Clone)]
pub struct SearchHandlerState<Adapters: SearchAdapters> {
    /// Read-only database connection for search queries
    pub db: ReadOnlyPool,
    /// Viewer-aware channel names for channel and call results.
    pub channel_names: Arc<dyn ChannelNames<Err = sqlx::Error>>,
    /// OpenSearch client for full-text search
    pub opensearch_client: Arc<OpensearchClient>,
    /// Resolves the caller's team membership to mint CRM capability receipts.
    pub entity_access_service: Arc<Adapters::TeamAccess>,
    /// Authorization state used to authenticate search requests.
    pub authorization_state: MacroAuthorizationState<Adapters::Authorization>,
    /// Whether calendar events participate in search. Off in deployed
    /// environments until the calendar index has been created and backfilled;
    /// gating here covers every caller of the search API at once, the AI
    /// search tools included.
    pub calendar_search_enabled: bool,
    /// Says whose calendar each event hit is on and what the caller is there,
    /// by the rule every calendar reader shares.
    pub calendar_event_labels: Arc<dyn CalendarEventLabelReader>,
    /// Reads the summary each email hit shows.
    pub thread_summaries: Arc<dyn ThreadSummaryReader<Err = ThreadSummaryError>>,
    /// Which callers get dynamic multi-term matching on document content.
    pub term_matching_rollout: Arc<dyn search_service_core::term_matching::TermMatchingRollout>,
    /// How many unified searches each caller runs at once in this process.
    /// One instance per process, shared by every router that mounts search.
    pub search_lanes: Arc<search_service_core::search_lanes::SearchLanes>,
    /// The search allowance each account's user API keys share, counted in
    /// buckets every process reads.
    pub api_key_search_buckets: Arc<dyn search_service_core::search_allowance::SearchTokenBuckets>,
    /// The adapters the search reads go through.
    pub adapters: Adapters,
}

impl<Adapters: SearchAdapters> FromRef<SearchHandlerState<Adapters>>
    for MacroAuthorizationState<Adapters::Authorization>
{
    fn from_ref(state: &SearchHandlerState<Adapters>) -> Self {
        state.authorization_state.clone()
    }
}

impl<Adapters: SearchAdapters> SearchHandlerState<Adapters> {
    /// Assemble the email search scoping use case from the adapters.
    pub(crate) fn email_search(
        &self,
    ) -> search_service_core::email_search::EmailSearchService<Adapters::Emails> {
        search_service_core::email_search::EmailSearchService(self.adapters.emails())
    }

    /// Assemble the email correspondent suggestion use case from the adapters.
    pub(crate) fn email_correspondents(
        &self,
    ) -> search_service_core::email_correspondents::EmailCorrespondentsService<
        Adapters::Correspondents,
    > {
        search_service_core::email_correspondents::EmailCorrespondentsService(
            self.adapters.correspondents(),
        )
    }

    /// Assemble the lookup of the names typed into search operators.
    pub(crate) fn operator_names(
        &self,
    ) -> search_service_core::operator_names::OperatorNamesService<Adapters::OperatorNames> {
        search_service_core::operator_names::OperatorNamesService(self.adapters.operator_names())
    }

    /// Assemble the agent-session search use case from the adapters.
    pub(crate) fn agent_session_search(
        &self,
    ) -> search_service_core::agent_session::AgentSessionSearchService<Adapters::AgentSessions>
    {
        search_service_core::agent_session::AgentSessionSearchService(
            self.adapters.agent_sessions(),
        )
    }
}
