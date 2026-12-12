//! Internal search adapter backing both DSS's gRPC `Search` service and
//! in-process `ChannelBot` tool calls (no network loopback).

use std::sync::{Arc, OnceLock};

use document_storage_rpc::{
    ChannelNameSearchQuery, ErrorCode, ErrorResponse, Search, UnifiedSearchQuery,
};
use macro_authorization_core::models::{CredentialOrigin, MacroUserAuthentication};
use model_user::UserContext;
use name_search::NameSearchError;
use search_service_inbound::api::context::SearchHandlerState;
use search_service_inbound::api::search::SearchPaginationParams;
use search_service_inbound::api::search::channel::execute_channel_name_search;
use search_service_inbound::api::search::simple::SearchError;
use search_service_inbound::api::search::unified::execute_unified_search;
use search_types::channel::ChannelNameSearchResponse;
use search_types::unified::UnifiedSearchResponse;

use crate::api::context::{ApiContext, DssSearchAdapters};

/// Concrete DSS search implementation over `SearchHandlerState`.
#[derive(Clone)]
pub(crate) struct DssSearch {
    state: SearchHandlerState<DssSearchAdapters>,
}

impl DssSearch {
    pub(crate) fn from_api_context(ctx: &ApiContext) -> Self {
        Self {
            state: SearchHandlerState::from(ctx),
        }
    }
}

fn map_search_error(error: SearchError) -> ErrorResponse {
    match &error {
        SearchError::NoUserId
        | SearchError::InvalidUserId
        | SearchError::InvalidPageSize
        | SearchError::EmptyQuery
        | SearchError::TooManyTerms
        | SearchError::OperatorsNeedAWord
        | SearchError::TooManyChannelNames(_)
        | SearchError::TooManyPersonNames(_)
        | SearchError::SpeakersDontCombine
        | SearchError::TypesDontCombine
        | SearchError::InvalidCursor
        | SearchError::InvalidCrmCompanyId(_)
        | SearchError::InvalidAgentSessionId(_)
        | SearchError::InvalidChannelId(_)
        | SearchError::InvalidChannelType(_)
        | SearchError::UnsupportedEmailFilter(_)
        | SearchError::TooManyEmailProjects(_)
        | SearchError::InvalidTimeZone
        | SearchError::NoQueryOrTermsProvided
        | SearchError::NoChannelIds
        | SearchError::NameSearch(NameSearchError::IncompatibleCursor) => {
            ErrorResponse::owned(ErrorCode::InvalidRequest, error.to_string())
        }
        SearchError::Busy
        | SearchError::RateLimited { .. }
        | SearchError::CorrespondentLookupTimedOut
        | SearchError::NameSearch(NameSearchError::TimedOut) => {
            ErrorResponse::owned(ErrorCode::SearchBusy, error.to_string())
        }
        SearchError::InternalAccessRequired
        | SearchError::Search(_)
        | SearchError::NameSearch(_)
        | SearchError::InternalError(_) => {
            tracing::error!(?error, "internal search failed");
            ErrorResponse::new(ErrorCode::Internal, "internal search failed")
        }
    }
}

impl Search for DssSearch {
    type Error = ErrorResponse;

    async fn search_unified(
        &self,
        query: UnifiedSearchQuery,
    ) -> Result<UnifiedSearchResponse, Self::Error> {
        let user = MacroUserAuthentication {
            origin: CredentialOrigin::Internal,
            agent_id: None,
            agent_via: None,
            routine_id: None,
            artifact_id: None,
            user_context: UserContext {
                user_id: query.acting_user.as_ref().to_owned(),
                fusion_user_id: String::new(),
                permissions: None,
                organization_id: None,
            },
            macro_user_id: query.acting_user,
        };
        let pagination = SearchPaginationParams {
            page: None,
            page_size: Some(query.page_size),
            cursor: query.cursor,
        };
        execute_unified_search(&self.state, &user, pagination, query.request)
            .await
            .map_err(map_search_error)
    }

    async fn search_channel_names(
        &self,
        query: ChannelNameSearchQuery,
    ) -> Result<ChannelNameSearchResponse, Self::Error> {
        let pagination = SearchPaginationParams {
            page: None,
            page_size: Some(query.page_size),
            cursor: query.cursor,
        };
        execute_channel_name_search(&self.state, &query.acting_user, pagination, query.request)
            .await
            .map_err(map_search_error)
    }
}

/// Late-bound handle so `ChannelBot` tools constructed before `ApiContext` run
/// search in-process inside DSS once startup finishes wiring `SearchHandlerState`.
#[derive(Clone, Default)]
pub(crate) struct LateBoundDssSearch {
    inner: Arc<OnceLock<DssSearch>>,
}

impl LateBoundDssSearch {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    pub(crate) fn bind(&self, search: DssSearch) {
        let _ = self.inner.set(search);
    }

    fn get(&self) -> Result<&DssSearch, ErrorResponse> {
        self.inner.get().ok_or_else(|| {
            ErrorResponse::new(ErrorCode::Internal, "in-process search not yet initialized")
        })
    }
}

impl Search for LateBoundDssSearch {
    type Error = ErrorResponse;

    async fn search_unified(
        &self,
        query: UnifiedSearchQuery,
    ) -> Result<UnifiedSearchResponse, Self::Error> {
        self.get()?.search_unified(query).await
    }

    async fn search_channel_names(
        &self,
        query: ChannelNameSearchQuery,
    ) -> Result<ChannelNameSearchResponse, Self::Error> {
        self.get()?.search_channel_names(query).await
    }
}
