//! The name sources of a unified search, read through the service's stores.

use crm_core::auth::CrmTeamReceipt;
use entity_access_core::models::MemberTeamRole;
use item_filters::{ChannelFilters, CrmCompanyFilters};
use macro_user_id::{lowercased::Lowercase, user_id::MacroUserId};
use name_search::NameSearchError;
use opensearch_client::search::unified::UnifiedChatSearchArgs;
use search_cursor_types::{SearchCursorOption, SearchMethodCursor};
use search_service_core::adapters::SearchAdapters;
use search_service_core::names::{ChannelNamesRead, CrmSearch, NameIndex, NameMatch};
use search_service_core::unified_page::SourcePage;
use shared_types::user::UserContext;

use crate::api::context::SearchHandlerState;
use crate::api::search::crm_company;
use crate::api::search::simple::{SearchError, simple_channel, simple_chat};

/// The service's name stores for chats and channels, in Postgres.
pub(super) struct StoreNameSources<'a, Adapters: SearchAdapters>(
    pub &'a SearchHandlerState<Adapters>,
);

/// The caller's CRM companies, through CRM's own service.
pub(super) struct RequestCrm<'a, Adapters: SearchAdapters> {
    pub ctx: &'a SearchHandlerState<Adapters>,
    pub user_context: &'a UserContext,
}

fn page(
    (hits, next): (
        Vec<opensearch_client::search::model::SearchHit>,
        SearchCursorOption,
    ),
) -> SourcePage {
    SourcePage { hits, next }
}

impl<Adapters: SearchAdapters> NameIndex for StoreNameSources<'_, Adapters> {
    type Error = SearchError;

    async fn chat_names(
        &self,
        user: &MacroUserId<Lowercase<'_>>,
        chats: &UnifiedChatSearchArgs,
        matching: NameMatch<'_>,
        limit: u32,
        cursor: Option<SearchMethodCursor>,
    ) -> Result<SourcePage, SearchError> {
        simple_chat::search_names(
            &self.0.db,
            user,
            &simple_chat::FilterChatResponse {
                ids_only: chats.ids_only,
                chat_ids: chats.chat_ids.clone(),
            },
            matching.term.to_string(),
            matching.excluded_terms,
            &chats.tag_groups,
            limit,
            SearchCursorOption::NotDone(cursor),
        )
        .await
        .map(page)
    }

    async fn channel_names(
        &self,
        user: &MacroUserId<Lowercase<'_>>,
        filters: &ChannelFilters,
        matching: NameMatch<'_>,
        exact_match: bool,
        limit: u32,
        cursor: Option<SearchMethodCursor>,
    ) -> Result<ChannelNamesRead, SearchError> {
        let read = simple_channel::search_names(
            &*self.0.channel_names,
            user,
            filters,
            matching.term.to_string(),
            matching.excluded_terms,
            exact_match,
            limit,
            SearchCursorOption::NotDone(cursor),
        )
        .await;
        match read {
            Ok(hits) => Ok(ChannelNamesRead::Page(page(hits))),
            Err(SearchError::NameSearch(NameSearchError::TimedOut)) => {
                Ok(ChannelNamesRead::TimedOut)
            }
            Err(error) => Err(error),
        }
    }
}

impl<Adapters: SearchAdapters> CrmSearch for RequestCrm<'_, Adapters> {
    type Access = CrmTeamReceipt<MemberTeamRole>;
    type Error = SearchError;

    /// See [`crm_company::resolve_crm_team_receipt`]; the service only asks
    /// when the caller opted into CRM.
    async fn team_access(&self) -> Result<Option<CrmTeamReceipt<MemberTeamRole>>, SearchError> {
        crm_company::resolve_crm_team_receipt(self.ctx, self.user_context, true).await
    }

    async fn company_names(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
        filters: &CrmCompanyFilters,
        matching: NameMatch<'_>,
        limit: u32,
        cursor: Option<SearchMethodCursor>,
    ) -> Result<SourcePage, SearchError> {
        crm_company::search_company_names(
            self.ctx,
            access,
            filters,
            matching.term.to_string(),
            matching.excluded_terms,
            limit,
            SearchCursorOption::NotDone(cursor),
        )
        .await
        .map(page)
    }
}
