use crate::api::search::simple::{SearchError, simple_channel};
use crate::api::search::terms::{
    channel_name_search_term, drop_wordless_terms, record_term_counts, split_search_terms,
    trimmed_query, typed_terms,
};
use chrono::{DateTime, Utc};
use indexmap::IndexMap;
use search_service_core::adapters::SearchAdapters;
use std::collections::{HashMap, HashSet};

use crate::api::context::SearchHandlerState;
use crate::api::search::SearchPaginationParams;
use axum::{
    Router,
    extract::{self, State},
    response::Json,
    routing::post,
};
use channels_core::channel_names::ChannelNames;
use channels_core::channel_search::ChannelSearchReads as _;
use channels_core::models::ChannelHistoryInfo;
use macro_user_id::user_id::{MacroUserId, MacroUserIdStr};
use messages_core::channel_message_search::ChannelMessageSearch as _;
use opensearch_client::search::channels::{ChannelSearchArgs, ChannelSortMode};
use opensearch_client::search::model::SearchGotoContent;
use search_cursor_types::{SearchCursorOption, SearchMethodCursor};
use search_types::MatchType;
use search_types::channel::{
    ChannelMessageSearchResponseItem, ChannelNameSearchRequest, ChannelNameSearchResponse,
    ChannelNameSearchResponseItem, ChannelSearchRequest, ChannelSearchResponse,
    ChannelSearchResponseItem, ChannelSearchResponseItemWithMetadata, ChannelSearchResult,
    ChannelSortTimestamp,
};
use sqlx::types::Uuid;
use {
    macro_authorization_inbound::InternalOnly,
    macro_authorization_inbound::MacroAuthorizationExtractor,
    macro_authorization_inbound::UserOrInternal,
};

/// Fetches the per-user channel history info and message deletion states
/// backing channel search enrichment. Channels without history info are the
/// caller's signal to drop the hit (no access / channel gone).
async fn fetch_channel_enrichment<Adapters: SearchAdapters>(
    ctx: &SearchHandlerState<Adapters>,
    user_id: &str,
    results: &[opensearch_client::search::model::SearchHit],
) -> Result<
    (
        HashMap<Uuid, ChannelHistoryInfo>,
        HashMap<Uuid, Option<DateTime<Utc>>>,
    ),
    SearchError,
> {
    let channel_ids: Vec<Uuid> = results.iter().map(|r| r.entity_id).collect();

    // Message IDs are needed so we can flag any that have been deleted.
    let message_ids: Vec<Uuid> = results
        .iter()
        .filter_map(|r| match &r.goto {
            Some(SearchGotoContent::Channels(goto)) => Some(goto.channel_message_id),
            _ => None,
        })
        .collect();

    let channels = ctx.adapters.channels();
    let channel_messages = ctx.adapters.channel_messages();
    tokio::try_join!(
        async {
            channels
                .channel_history_info(user_id, &channel_ids)
                .await
                .map_err(anyhow::Error::from)
        },
        async {
            channel_messages
                .message_deletion_states(&message_ids)
                .await
                .map_err(|e| {
                    anyhow::Error::from(e).context("unable to fetch message deletion states")
                })
        },
    )
    .map_err(SearchError::InternalError)
}

/// Enriches channel message search results with metadata
#[tracing::instrument(skip(ctx, user_id, results), err)]
pub(in crate::api::search) async fn enrich_channels<Adapters: SearchAdapters>(
    ctx: &SearchHandlerState<Adapters>,
    user_id: &str,
    results: Vec<opensearch_client::search::model::SearchHit>,
    sort_timestamp: ChannelSortTimestamp,
) -> Result<Vec<ChannelSearchResponseItemWithMetadata>, SearchError> {
    let results: Vec<opensearch_client::search::model::SearchHit> = results
        .into_iter()
        .filter(|r| r.entity_type == opensearch_types::SearchEntityType::Channels)
        .collect();

    if results.is_empty() {
        return Ok(vec![]);
    }

    let (channel_histories, message_states) =
        fetch_channel_enrichment(ctx, user_id, &results).await?;

    // Construct enriched results
    let enriched_results =
        construct_search_result(results, channel_histories, message_states, sort_timestamp)
            .map_err(SearchError::InternalError)?;

    Ok(enriched_results)
}

/// Enriches channel message hits into one unified response item per message,
/// keeping the per-message hit order OpenSearch returned.
#[tracing::instrument(skip(ctx, user_id, results), err)]
pub(in crate::api::search) async fn enrich_channel_messages<Adapters: SearchAdapters>(
    ctx: &SearchHandlerState<Adapters>,
    user_id: &str,
    results: Vec<opensearch_client::search::model::SearchHit>,
) -> Result<Vec<ChannelMessageSearchResponseItem>, SearchError> {
    let results: Vec<opensearch_client::search::model::SearchHit> = results
        .into_iter()
        .filter(|r| r.entity_type == opensearch_types::SearchEntityType::Channels)
        .collect();

    if results.is_empty() {
        return Ok(vec![]);
    }

    let viewer_user_id =
        MacroUserIdStr::parse_from_str(user_id).map_err(|_| SearchError::InvalidUserId)?;
    let channel_ids: Vec<Uuid> = {
        let mut seen = HashSet::new();
        results
            .iter()
            .map(|hit| hit.entity_id)
            .filter(|id| seen.insert(*id))
            .collect()
    };

    let ((channel_histories, message_states), channel_names) =
        tokio::try_join!(fetch_channel_enrichment(ctx, user_id, &results), async {
            ctx.channel_names
                .batch_resolve_channel_names(&channel_ids, viewer_user_id)
                .await
                .map_err(|e| SearchError::InternalError(e.into()))
        },)?;

    Ok(construct_channel_message_items(
        results,
        channel_histories,
        message_states,
        channel_names,
    ))
}

/// Enriches channel name hits with channel metadata.
#[tracing::instrument(skip(ctx, user_id, results), err)]
pub(in crate::api::search) async fn enrich_channel_names<Adapters: SearchAdapters>(
    ctx: &SearchHandlerState<Adapters>,
    user_id: &str,
    results: Vec<opensearch_client::search::model::SearchHit>,
) -> Result<Vec<ChannelNameSearchResponseItem>, SearchError> {
    if results.is_empty() {
        return Ok(vec![]);
    }

    let (channel_histories, _) = fetch_channel_enrichment(ctx, user_id, &results).await?;
    Ok(construct_channel_name_items(results, channel_histories))
}

fn construct_channel_name_items(
    search_results: Vec<opensearch_client::search::model::SearchHit>,
    channel_histories: HashMap<Uuid, ChannelHistoryInfo>,
) -> Vec<ChannelNameSearchResponseItem> {
    search_results
        .into_iter()
        .filter_map(|hit| {
            let info = channel_histories.get(&hit.entity_id)?;
            Some(ChannelNameSearchResponseItem {
                metadata: Some(search_types::channel::ChannelMetadata {
                    created_at: info.created_at,
                    updated_at: info.updated_at,
                    viewed_at: info.viewed_at,
                    interacted_at: info.interacted_at,
                }),
                id: hit.entity_id,
                owner_id: Some(info.user_id.clone()),
                channel_type: info.channel_type.clone(),
                channel_id: hit.entity_id,
                highlight: hit.highlight.into(),
                score: hit.score,
            })
        })
        .collect()
}

/// Splits channel hits into message hits (OpenSearch content matches, which
/// carry goto content) and name hits (Postgres channel name matches, which
/// carry none).
pub(in crate::api::search) fn split_channel_hits(
    hits: Vec<opensearch_client::search::model::SearchHit>,
) -> (
    Vec<opensearch_client::search::model::SearchHit>,
    Vec<opensearch_client::search::model::SearchHit>,
) {
    hits.into_iter().partition(|hit| hit.goto.is_some())
}

/// Builds one per-message item per content hit, named by `channel_names` (the
/// viewer's names for the channels). Drops hits whose channel has
/// no history info for the caller (no access / channel gone) and hits whose
/// message no longer exists in the DB (stale OpenSearch entries); soft-deleted
/// messages are kept with `deleted_at` set. Name hits from the Postgres channel
/// name search carry no goto content and are skipped here; they become channel
/// items through `construct_channel_name_items`.
pub fn construct_channel_message_items(
    search_results: Vec<opensearch_client::search::model::SearchHit>,
    channel_histories: HashMap<Uuid, ChannelHistoryInfo>,
    message_states: HashMap<Uuid, Option<DateTime<Utc>>>,
    channel_names: HashMap<Uuid, String>,
) -> Vec<ChannelMessageSearchResponseItem> {
    search_results
        .into_iter()
        .filter_map(|hit| {
            let Some(SearchGotoContent::Channels(goto)) = hit.goto else {
                return None;
            };
            let info = channel_histories.get(&hit.entity_id)?;
            let deleted_at = *message_states.get(&goto.channel_message_id)?;
            Some(ChannelMessageSearchResponseItem {
                id: hit.entity_id,
                owner_id: Some(info.user_id.clone()),
                channel_type: info.channel_type.clone(),
                channel_id: hit.entity_id,
                channel_name: channel_names.get(&hit.entity_id).cloned(),
                message_id: goto.channel_message_id,
                thread_id: goto.thread_id,
                sender_id: goto.sender_id,
                created_at: goto.created_at,
                updated_at: goto.updated_at,
                deleted_at,
                highlight: hit.highlight.into(),
                score: hit.score,
            })
        })
        .collect()
}

pub fn construct_search_result(
    search_results: Vec<opensearch_client::search::model::SearchHit>,
    channel_histories: HashMap<Uuid, ChannelHistoryInfo>,
    message_states: HashMap<Uuid, Option<DateTime<Utc>>>,
    sort_timestamp: ChannelSortTimestamp,
) -> anyhow::Result<Vec<ChannelSearchResponseItemWithMetadata>> {
    // construct entity hit map of id -> vec<hits> using IndexMap to preserve insertion order
    let entity_id_hit_map: IndexMap<sqlx::types::Uuid, Vec<ChannelSearchResult>> = search_results
        .into_iter()
        .filter_map(|hit| {
            let result = if let Some(SearchGotoContent::Channels(goto)) = hit.goto {
                // Drop content-match hits whose underlying message no longer exists in
                // the DB — those are stale OpenSearch entries (e.g. hard-deleted) that
                // shouldn't surface to users.
                let deleted_at = *message_states.get(&goto.channel_message_id)?;
                ChannelSearchResult {
                    highlight: hit.highlight.into(),
                    score: hit.score,
                    message_id: Some(goto.channel_message_id),
                    thread_id: goto.thread_id,
                    sender_id: Some(goto.sender_id),
                    created_at: Some(goto.created_at),
                    updated_at: Some(goto.updated_at),
                    deleted_at,
                }
            } else {
                // name match
                ChannelSearchResult {
                    highlight: hit.highlight.into(),
                    score: hit.score,
                    message_id: None,
                    thread_id: None,
                    sender_id: None,
                    created_at: None,
                    updated_at: None,
                    deleted_at: None,
                }
            };
            Some((hit.entity_id, result))
        })
        .fold(IndexMap::new(), |mut map, (entity_id, result)| {
            map.entry(entity_id).or_insert_with(Vec::new).push(result);
            map
        });

    // now construct the search results in the original search result order
    let result: Vec<ChannelSearchResponseItemWithMetadata> = entity_id_hit_map
        .into_iter()
        .filter_map(|(entity_id, mut hits)| {
            match sort_timestamp {
                ChannelSortTimestamp::Message => {
                    hits.sort_by(|a, b| {
                        b.created_at
                            .cmp(&a.created_at)
                            .then_with(|| b.message_id.cmp(&a.message_id))
                    });
                }
                ChannelSortTimestamp::Thread => {}
            }

            if let Some(info) = channel_histories.get(&entity_id) {
                let info = info.clone();
                let metadata = search_types::channel::ChannelMetadata {
                    created_at: info.created_at,
                    updated_at: info.updated_at,
                    viewed_at: info.viewed_at,
                    interacted_at: info.interacted_at,
                };
                Some(ChannelSearchResponseItemWithMetadata {
                    metadata: Some(metadata),
                    extra: ChannelSearchResponseItem {
                        id: entity_id,
                        channel_id: entity_id,
                        owner_id: Some(info.user_id),
                        channel_type: info.channel_type,
                        channel_message_search_results: hits,
                    },
                })
            } else {
                None
            }
        })
        .collect();

    Ok(result)
}

pub fn router<Adapters: SearchAdapters>() -> Router<SearchHandlerState<Adapters>> {
    Router::new()
        .route("/", post(handler))
        .route("/name", post(name_handler))
}

/// Internal viewer-aware channel name search used by AI NameSearch.
pub async fn name_handler<Adapters: SearchAdapters>(
    State(ctx): State<SearchHandlerState<Adapters>>,
    authorization: MacroAuthorizationExtractor<Adapters::Authorization, InternalOnly>,
    extract::Query(query_params): extract::Query<SearchPaginationParams>,
    extract::Json(req): extract::Json<ChannelNameSearchRequest>,
) -> Result<Json<ChannelNameSearchResponse>, SearchError> {
    let user_context = authorization
        .authorization
        .acting_user
        .as_ref()
        .ok_or(SearchError::NoUserId)?
        .user_context
        .clone();

    let query = trimmed_query(&req.query)?;
    let page_size = query_params.page_size.unwrap_or(10);
    if !(0..=100).contains(&page_size) {
        return Err(SearchError::InvalidPageSize);
    }

    let user_id = MacroUserId::parse_from_str(&user_context.user_id)
        .map_err(|_| SearchError::InvalidUserId)?
        .lowercase();
    let cursor = query_params
        .cursor
        .as_deref()
        .and_then(SearchMethodCursor::decode)
        .map(|cursor| SearchCursorOption::NotDone(Some(cursor)))
        .unwrap_or_default();
    let (hits, next_cursor) = search_names_for(
        &*ctx.channel_names,
        &user_id,
        query,
        req.match_type,
        page_size,
        cursor,
    )
    .await?;
    let results = enrich_channel_names(&ctx, user_id.as_ref(), hits).await?;
    let next_cursor = match next_cursor {
        SearchCursorOption::NotDone(Some(cursor)) => cursor.encode(),
        _ => None,
    };

    Ok(Json(ChannelNameSearchResponse {
        results,
        next_cursor,
    }))
}

/// The channels `user_id` is in whose names hold the words of `query`,
/// without the `OR` that joins them, as channel names in `/search` drop it:
/// a channel's name is matched word by word.
async fn search_names_for<'a>(
    channel_names: &dyn ChannelNames<Err = sqlx::Error>,
    user_id: &MacroUserId<macro_user_id::lowercased::Lowercase<'a>>,
    query: &str,
    match_type: MatchType,
    page_size: u32,
    cursor: SearchCursorOption,
) -> Result<
    (
        Vec<opensearch_client::search::model::SearchHit>,
        SearchCursorOption,
    ),
    SearchError,
> {
    simple_channel::search_names(
        channel_names,
        user_id,
        &item_filters::ChannelFilters::default(),
        channel_name_search_term(&typed_terms(&[query.to_string()])),
        &[],
        match_type == MatchType::Exact,
        page_size,
        cursor,
    )
    .await
}

/// The terms a channel search matches, and how many it dropped as wordless.
#[derive(Debug, PartialEq)]
struct ChannelSearchTerms {
    terms: Vec<String>,
    dropped: usize,
}

/// Reads a channel search's terms. An exact match treats the query as a
/// single phrase (as if double-quoted) so multi-word input matches the literal
/// phrase; other match types split on whitespace and AND the resulting terms.
/// A search for one sender's messages needs no word: with none, it lists them.
fn channel_search_terms(
    query: Option<String>,
    terms: Option<Vec<String>>,
    match_type: MatchType,
    names_senders: bool,
) -> Result<ChannelSearchTerms, SearchError> {
    let raw_terms = match (query, terms) {
        (Some(q), _) if !q.trim().is_empty() => vec![q.trim().to_string()],
        (_, Some(t)) if !t.is_empty() => t,
        _ if names_senders => Vec::new(),
        _ => return Err(SearchError::NoQueryOrTermsProvided),
    };
    let terms = if match_type == MatchType::Exact {
        raw_terms
    } else {
        split_search_terms(&raw_terms)
    };
    let split_count = terms.len();
    let terms = drop_wordless_terms(terms, match_type);
    let dropped = split_count - terms.len();
    if (terms.is_empty() && !names_senders) || terms.iter().any(|term| term.trim().is_empty()) {
        return Err(SearchError::NoQueryOrTermsProvided);
    }
    Ok(ChannelSearchTerms { terms, dropped })
}

/// Channel content search.
#[utoipa::path(
    post,
    path = "/search/channel",
    operation_id = "channel_search",
    params(
        ("page_size" = i64, Query, description = "Page size, defaults to 10."),
        ("cursor" = Option<String>, Query, description = "Base64-encoded cursor."),
    ),
    responses(
        (status = 200, body=ChannelSearchResponse),
        (status = 400, body=shared_types::response::ErrorResponse),
        (status = 401, body=shared_types::response::ErrorResponse),
        (status = 500, body=shared_types::response::ErrorResponse),
    )
)]
#[tracing::instrument(
    skip_all,
    fields(
        search.match_type = %req.match_type,
        search.terms = tracing::field::Empty,
        search.dropped_terms = tracing::field::Empty,
    ),
    err
)]
pub async fn handler<Adapters: SearchAdapters>(
    State(ctx): State<SearchHandlerState<Adapters>>,
    authorization: MacroAuthorizationExtractor<Adapters::Authorization, UserOrInternal>,
    extract::Query(query_params): extract::Query<SearchPaginationParams>,
    extract::Json(req): extract::Json<ChannelSearchRequest>,
) -> Result<Json<ChannelSearchResponse>, SearchError> {
    let user_id = authorization
        .authorization
        .user
        .user_context
        .user_id
        .clone();
    if user_id.is_empty() {
        return Err(SearchError::NoUserId);
    }
    let user_id = MacroUserId::parse_from_str(&user_id)
        .map_err(|_| SearchError::InvalidUserId)?
        .lowercase();

    let page_size = query_params.page_size.unwrap_or(10);
    if !(0..=100).contains(&page_size) {
        return Err(SearchError::InvalidPageSize);
    }

    let filters = req.filters.unwrap_or_default();
    let ChannelSearchTerms { terms, dropped } = channel_search_terms(
        req.query,
        req.terms,
        req.match_type,
        !filters.sender_ids.is_empty(),
    )?;
    record_term_counts(&tracing::Span::current(), terms.len(), dropped);

    let cursor = query_params
        .cursor
        .as_ref()
        .and_then(|c| SearchMethodCursor::decode(c));
    let cursor_option = cursor
        .map(|c| SearchCursorOption::NotDone(Some(c)))
        .unwrap_or_default();

    if filters.channel_ids.is_empty() {
        return Err(SearchError::NoChannelIds);
    }

    let channel_ids = simple_channel::filter_channels(
        &ctx,
        user_id.as_ref(),
        authorization
            .authorization
            .user
            .user_context
            .organization_id,
        &filters,
    )
    .await?
    .channel_ids;

    if channel_ids.is_empty() {
        return Ok(Json(ChannelSearchResponse {
            results: vec![],
            next_cursor: None,
            total_count: 0,
        }));
    }

    let sort_mode = match req.sort {
        ChannelSortTimestamp::Message => ChannelSortMode::Message,
        ChannelSortTimestamp::Thread => ChannelSortMode::Thread,
    };

    let args = ChannelSearchArgs {
        user_id: user_id.as_ref().to_string(),
        page_size,
        match_type: req.match_type.to_string(),
        cursor: cursor_option,
        terms,
        channel_ids: channel_ids.into_iter().map(|id| id.to_string()).collect(),
        thread_ids: filters.thread_ids,
        mentions: filters.mentions,
        sender_ids: filters.sender_ids,
        sort_mode,
    };

    let opensearch_client::search::channels::ChannelSearchResults {
        hits,
        next_cursor,
        total: total_count,
    } = ctx
        .opensearch_client
        .search_channel(args)
        .await
        .map_err(SearchError::Search)?;

    let results = enrich_channels(&ctx, user_id.as_ref(), hits, req.sort).await?;

    let next_cursor = match next_cursor {
        SearchCursorOption::NotDone(Some(c)) => c.encode(),
        _ => None,
    };

    Ok(Json(ChannelSearchResponse {
        results,
        next_cursor,
        total_count,
    }))
}

#[cfg(test)]
mod test;
