use crate::api::search::simple::SearchError;
use item_filters::ChatFilters;
use macro_db_client::item_access::get_accessible_items::OwnItems;
use macro_user_id::user_id::MacroUserId;
use opensearch_client::search::model::{Highlight, SearchHit};
use search_service_core::adapters::SearchAdapters;
use shared_types::item::{ShareableItem, ShareableItemType, UserAccessibleItem};
use sqlx::{Pool, Postgres, types::Uuid};

use crate::api::context::SearchHandlerState;

#[derive(Debug)]
pub(in crate::api::search) struct FilterChatResponse {
    pub chat_ids: Vec<String>,
    pub ids_only: bool,
}

#[tracing::instrument(skip(ctx, user_id, filters), err)]
pub(in crate::api::search) async fn filter_chats<Adapters: SearchAdapters>(
    ctx: &SearchHandlerState<Adapters>,
    user_id: &str,
    filters: &ChatFilters,
) -> Result<FilterChatResponse, SearchError> {
    let chat_ids_response: Vec<UserAccessibleItem> = if !filters.chat_ids.is_empty() {
        // Item ids are provided, we want to get the list of those that are accessible to the user
        macro_db_client::item_access::validate_user_accessible_items(
            &ctx.db,
            user_id,
            filters
                .chat_ids
                .iter()
                .map(|id| ShareableItem {
                    item_id: id.to_string(),
                    item_type: ShareableItemType::Chat,
                })
                .collect(),
        )
        .await
        .map_err(SearchError::InternalError)?
    } else {
        // If both the project_ids and owners are empty, we want to get the list of everything the has access to but does not own
        // Otherwise, we need a list of all items the user has access to including what they own
        let should_exclude_owner = filters.project_ids.is_empty() && filters.owners.is_empty();
        // No filters are provided, we want to get the list of everything the has access to but does not own
        macro_db_client::item_access::get_accessible_items::get_user_accessible_items(
            &ctx.db,
            user_id,
            Some("chat".to_string()),
            if should_exclude_owner {
                OwnItems::Excluded
            } else {
                OwnItems::Included
            },
        )
        .await
        .map_err(SearchError::InternalError)?
    };

    let chat_ids: Vec<String> = chat_ids_response
        .iter()
        .map(|a| a.item_id.clone())
        .collect();

    // If custom ids are provided or project_ids are provided, we will want to
    // explicitly search over the ids provided in opensearch
    let ids_only = !filters.chat_ids.is_empty()
        || !filters.project_ids.is_empty()
        || !filters.owners.is_empty();

    // If project_ids are provided, we need to filter to only ids that are in those projects
    let chat_ids = if !filters.project_ids.is_empty() {
        macro_db_client::items::filter::filter_items_by_project_ids(
            &ctx.db,
            &chat_ids,
            ShareableItemType::Chat,
            &filters.project_ids,
        )
        .await
        .map_err(SearchError::InternalError)?
    } else {
        chat_ids
    };

    if chat_ids.is_empty() && ids_only {
        return Ok(FilterChatResponse {
            chat_ids: vec![],
            ids_only,
        });
    }

    let chat_ids = if !filters.owners.is_empty() {
        macro_db_client::items::filter::filter_items_by_owner_ids(
            &ctx.db,
            &chat_ids,
            ShareableItemType::Chat,
            &filters.owners,
        )
        .await
        .map_err(SearchError::InternalError)?
    } else {
        chat_ids
    };

    Ok(FilterChatResponse { chat_ids, ids_only })
}

/// Performs the name search over chat names, leaving out the chats whose
/// name holds one of `excluded_terms`.
#[allow(clippy::too_many_arguments)]
#[tracing::instrument(
    skip(db, user_id, term, excluded_terms),
    fields(term_len = term.len(), excluded_terms = excluded_terms.len()),
    err
)]
pub(in crate::api::search::simple) async fn search_names<'a>(
    db: &Pool<Postgres>,
    user_id: &MacroUserId<macro_user_id::lowercased::Lowercase<'a>>,
    filter_chat_response: &FilterChatResponse,
    term: String,
    excluded_terms: &[String],
    tag_groups: &[Vec<String>],
    limit: u32,
    cursor: search_cursor_types::SearchCursorOption,
) -> Result<(Vec<SearchHit>, search_cursor_types::SearchCursorOption), SearchError> {
    // If cursor is Done, no more results to fetch
    let inner_cursor = match cursor {
        search_cursor_types::SearchCursorOption::Done => {
            return Ok((vec![], search_cursor_types::SearchCursorOption::Done));
        }
        search_cursor_types::SearchCursorOption::NotDone(c) => c,
    };

    // Filters that narrow the chats to none (a folder or owner without
    // chats) match no chat names, as the content search drops the chats
    // index for them.
    if filter_chat_response.ids_only && filter_chat_response.chat_ids.is_empty() {
        return Ok((vec![], search_cursor_types::SearchCursorOption::Done));
    }

    let chat_uuids = filter_chat_response
        .chat_ids
        .iter()
        .map(|c| c.parse().unwrap())
        .collect::<Vec<Uuid>>();

    name_search::search_chat_names(
        db,
        user_id,
        &chat_uuids,
        term,
        excluded_terms,
        filter_chat_response.ids_only,
        tag_groups,
        limit,
        inner_cursor,
    )
    .await
    .map_err(SearchError::NameSearch)
    .map(|response| {
        let hits = response
            .items
            .into_iter()
            .map(|n| SearchHit {
                entity_id: n.entity_id,
                entity_type: n.entity_type,
                score: None,
                highlight: Highlight {
                    name: Some(n.name),
                    ..Default::default()
                },
                goto: None,
                updated_at: Some(n.updated_at),
            })
            .collect();
        (hits, response.cursor)
    })
}

#[cfg(test)]
mod test;
