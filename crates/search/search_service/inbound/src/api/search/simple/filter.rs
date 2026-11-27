//! Access facts behind the content sources of a unified search, read through
//! the existing per-source filters, and the email filters search rejects.

use item_filters::{
    CalendarEventFilters, CallFilters, ChannelFilters, ChatFilters, DocumentFilters, ProjectFilters,
};
use macro_user_id::{lowercased::Lowercase, user_id::MacroUserId};
use search_service_core::access::{
    AccessFacts, CalendarScope, CallScope, ItemAllowlist, SearchInbox,
};
use search_service_core::email_search::MAX_EMAIL_PROJECTS;
use search_types::calendar_event::CalendarEventSearchScope;
use uuid::Uuid;

use crate::api::{
    context::SearchHandlerState,
    search::simple::{
        SearchError, simple_calendar_event::filter_calendar_events,
        simple_call_record::filter_calls, simple_channel::filter_channels,
        simple_chat::filter_chats, simple_document::filter_documents,
        simple_project::filter_projects,
    },
};

#[cfg(test)]
mod test;

/// The access facts of one request: the service's stores, and the set of
/// calendar events the request searches.
pub(super) struct RequestAccessFacts<'a> {
    pub ctx: &'a SearchHandlerState,
    pub calendar_event_scope: CalendarEventSearchScope,
}

impl AccessFacts for RequestAccessFacts<'_> {
    type Error = SearchError;

    async fn documents(
        &self,
        user_id: &str,
        filters: &DocumentFilters,
    ) -> Result<ItemAllowlist, SearchError> {
        let response = filter_documents(self.ctx, user_id, filters).await?;
        Ok(ItemAllowlist {
            ids: response.document_ids,
            ids_only: response.ids_only,
        })
    }

    async fn chats(
        &self,
        user_id: &str,
        filters: &ChatFilters,
    ) -> Result<ItemAllowlist, SearchError> {
        let response = filter_chats(self.ctx, user_id, filters).await?;
        Ok(ItemAllowlist {
            ids: response.chat_ids,
            ids_only: response.ids_only,
        })
    }

    async fn projects(
        &self,
        user_id: &str,
        filters: &ProjectFilters,
    ) -> Result<ItemAllowlist, SearchError> {
        let response = filter_projects(self.ctx, user_id, filters).await?;
        Ok(ItemAllowlist {
            ids: response.project_ids,
            ids_only: response.ids_only,
        })
    }

    async fn channels(
        &self,
        user_id: &str,
        organization_id: Option<i32>,
        filters: &ChannelFilters,
    ) -> Result<Vec<Uuid>, SearchError> {
        Ok(filter_channels(self.ctx, user_id, organization_id, filters)
            .await?
            .channel_ids)
    }

    async fn calls(&self, user_id: &str, filters: &CallFilters) -> Result<CallScope, SearchError> {
        let response = filter_calls(self.ctx, user_id, filters).await?;
        Ok(CallScope {
            call_ids: response.call_ids,
            channel_ids: response.channel_ids,
        })
    }

    async fn calendar_events(
        &self,
        user_id: &str,
        filters: &CalendarEventFilters,
    ) -> Result<CalendarScope, SearchError> {
        let response =
            filter_calendar_events(self.ctx, user_id, filters, self.calendar_event_scope).await?;
        Ok(CalendarScope {
            calendar_event_ids: response.calendar_event_ids,
            link_ids: response.link_ids,
            ids_only: response.ids_only,
        })
    }

    /// Every inbox the caller can reach: their own, connected and delegated.
    async fn search_inboxes(
        &self,
        user: &MacroUserId<Lowercase<'_>>,
    ) -> Result<Vec<SearchInbox>, SearchError> {
        let links = email_db_client::links::get::fetch_search_inboxes_for_macro_id(
            &self.ctx.db,
            user.as_ref(),
        )
        .await
        .map_err(SearchError::InternalError)?;
        Ok(links
            .into_iter()
            .map(|link| SearchInbox {
                link_id: link.id,
                deleting: link.deleting,
            })
            .collect())
    }
}

/// Email filters search cannot apply, rejected instead of ignored: the CRM
/// filters widen a list to the team's mailboxes under per-mailbox consent,
/// which only listing email implements.
pub(super) fn reject_unsupported_email_filters(
    filters: &item_filters::EmailFilters,
) -> Result<(), SearchError> {
    if !filters.crm_domains.is_empty() {
        return Err(SearchError::UnsupportedEmailFilter("crm_domains"));
    }
    if !filters.crm_addresses.is_empty() {
        return Err(SearchError::UnsupportedEmailFilter("crm_addresses"));
    }
    if filters.project_ids.len() > MAX_EMAIL_PROJECTS {
        return Err(SearchError::TooManyEmailProjects(MAX_EMAIL_PROJECTS));
    }
    Ok(())
}
