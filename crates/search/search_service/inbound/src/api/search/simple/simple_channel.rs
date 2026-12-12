use crate::api::search::simple::SearchError;
use channels_core::channel_names::ChannelNames;
use channels_core::channel_search::ChannelSearchReads as _;
use channels_core::models::ChannelType;
use item_filters::ChannelFilters;
use macro_user_id::user_id::MacroUserId;
use name_search::{ChannelNameSearchScope, NameSearchError};
use opensearch_client::search::model::{Highlight, SearchHit};
use search_service_core::adapters::SearchAdapters;
use sqlx::types::Uuid;
use std::collections::HashSet;

use crate::api::context::SearchHandlerState;
use search_service_core::operator_names::as_typed;

#[derive(Debug, Clone)]
pub(in crate::api::search) struct FilterChannelResponse {
    pub channel_ids: Vec<sqlx::types::Uuid>,
}

/// Performs the viewer-aware name search over the channels the user is in,
/// narrowed by the filters' `channel_ids` and `channel_types`, leaving out
/// the channels whose name holds one of `excluded_terms`. A term's phrase
/// quotes are syntax, as everywhere a query is read, so `"ana@example.com"`
/// matches that whole address. Organization channels no longer exist
/// (`comms_channels.org_id` is always null), so an `org_id` filter matches no
/// channel, as it does for the message index.
#[expect(
    clippy::too_many_arguments,
    reason = "each argument narrows the one name search it runs"
)]
#[tracing::instrument(
    skip(channel_names, user_id, filters, term, excluded_terms),
    fields(
        term_len = term.len(),
        excluded_terms = excluded_terms.len(),
        outcome = tracing::field::Empty,
    )
)]
pub(in crate::api::search) async fn search_names<'a>(
    channel_names: &dyn ChannelNames<Err = sqlx::Error>,
    user_id: &MacroUserId<macro_user_id::lowercased::Lowercase<'a>>,
    filters: &ChannelFilters,
    term: String,
    excluded_terms: &[String],
    exact_match: bool,
    limit: u32,
    cursor: search_cursor_types::SearchCursorOption,
) -> Result<(Vec<SearchHit>, search_cursor_types::SearchCursorOption), SearchError> {
    let found = find_names(
        channel_names,
        user_id,
        filters,
        term,
        excluded_terms,
        exact_match,
        limit,
        cursor,
    )
    .await;
    let outcome = match &found {
        Ok(_) => "found",
        Err(SearchError::NameSearch(NameSearchError::TimedOut)) => "timed_out",
        Err(error) => {
            tracing::error!(error = %error, "channel name search failed");
            "failed"
        }
    };
    tracing::Span::current().record("outcome", outcome);
    found
}

#[expect(
    clippy::too_many_arguments,
    reason = "each argument narrows the one name search it runs"
)]
async fn find_names<'a>(
    channel_names: &dyn ChannelNames<Err = sqlx::Error>,
    user_id: &MacroUserId<macro_user_id::lowercased::Lowercase<'a>>,
    filters: &ChannelFilters,
    term: String,
    excluded_terms: &[String],
    exact_match: bool,
    limit: u32,
    cursor: search_cursor_types::SearchCursorOption,
) -> Result<(Vec<SearchHit>, search_cursor_types::SearchCursorOption), SearchError> {
    let inner_cursor = match cursor {
        search_cursor_types::SearchCursorOption::Done => {
            return Ok((vec![], search_cursor_types::SearchCursorOption::Done));
        }
        search_cursor_types::SearchCursorOption::NotDone(c) => c,
    };
    if filters.org_id.is_some() {
        return Ok((vec![], search_cursor_types::SearchCursorOption::Done));
    }
    let channel_ids = filters
        .channel_ids
        .iter()
        .map(|id| {
            id.parse::<Uuid>()
                .map_err(|_| SearchError::InvalidChannelId(id.clone()))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let channel_types = filters
        .channel_types
        .iter()
        .map(|label| {
            label
                .parse::<ChannelType>()
                .map_err(|_| SearchError::InvalidChannelType(label.clone()))
        })
        .collect::<Result<Vec<_>, _>>()?;

    name_search::search_channel_names(
        channel_names,
        user_id,
        ChannelNameSearchScope {
            channel_ids: &channel_ids,
            channel_types: &channel_types,
            excluded_terms,
        },
        as_typed(&term),
        exact_match,
        limit,
        inner_cursor,
    )
    .await
    .map_err(SearchError::NameSearch)
    .map(|response| {
        let hits = response
            .items
            .into_iter()
            .map(|result| SearchHit {
                entity_id: result.entity_id,
                entity_type: result.entity_type,
                score: None,
                highlight: Highlight {
                    name: Some(result.name),
                    ..Default::default()
                },
                goto: None,
                updated_at: Some(result.updated_at),
            })
            .collect();
        (hits, response.cursor)
    })
}

#[tracing::instrument(skip(ctx, user_id, filters), err)]
pub(in crate::api::search) async fn filter_channels<Adapters: SearchAdapters>(
    ctx: &SearchHandlerState<Adapters>,
    user_id: &str,
    // Channel membership alone decides which channels a user may search.
    _organization_id: Option<i32>,
    filters: &ChannelFilters,
) -> Result<FilterChannelResponse, SearchError> {
    let channel_ids = ctx
        .adapters
        .channels()
        .user_channel_ids(user_id)
        .await
        .map_err(|e| SearchError::InternalError(e.into()))?;

    // If the user has no channels, return an empty response
    if channel_ids.is_empty() {
        return Ok(FilterChannelResponse {
            channel_ids: vec![],
        });
    }

    // filter through specific channel ids if provided
    let channel_ids = if !filters.channel_ids.is_empty() {
        let available_ids: HashSet<String> = filters
            .channel_ids
            .iter()
            .map(|id| id.to_string())
            .collect();

        channel_ids
            .into_iter()
            .filter(|id| available_ids.contains(&id.to_string()))
            .collect()
    } else {
        channel_ids
    };

    // filter through org_id if provided
    let channel_ids = if let Some(org_id) = filters.org_id {
        macro_db_client::items::filter::filter_channels_by_org_id(&ctx.db, &channel_ids, org_id)
            .await?
    } else {
        channel_ids
    };

    Ok(FilterChannelResponse { channel_ids })
}

#[cfg(test)]
mod test;
