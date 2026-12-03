use crate::api::context::SearchHandlerState;
use crate::api::search::simple::SearchError;
use indexmap::IndexMap;
use macro_user_id::user_id::MacroUserIdStr;
use opensearch_client::search::model::SearchGotoContent;
use properties_types::{EntityReference, EntityType};
use search_service_core::adapters::SearchAdapters;
use search_types::chat::{
    ChatMessageSearchResult, ChatSearchResponseItem, ChatSearchResponseItemWithMetadata,
};
use soup_types::SoupProperty;
use sqlx::types::Uuid;
use std::collections::HashMap;
use system_properties_core::model::SystemPropertyKey;

/// Enriches chat search results with metadata
#[tracing::instrument(skip(ctx, user_id, results), err)]
pub(in crate::api::search) async fn enrich_chats<Adapters: SearchAdapters>(
    ctx: &SearchHandlerState<Adapters>,
    user_id: &str,
    results: Vec<opensearch_client::search::model::SearchHit>,
) -> Result<Vec<ChatSearchResponseItemWithMetadata>, SearchError> {
    let results: Vec<opensearch_client::search::model::SearchHit> = results
        .into_iter()
        .filter(|r| r.entity_type == opensearch_types::SearchEntityType::Chats)
        .collect();

    if results.is_empty() {
        return Ok(vec![]);
    }
    // Extract chat IDs from results
    let chat_ids: Vec<String> = results.iter().map(|r| r.entity_id.to_string()).collect();

    // Fetch chat metadata from database
    let chat_histories =
        macro_db_client::chat::get::get_chat_history_info(&ctx.db, user_id, &chat_ids)
            .await
            .map_err(SearchError::InternalError)?;

    // Fetch chat properties (e.g. tags) so rows can render and re-check
    // them, mirroring the documents/emails enrichment.
    let chat_entity_refs: Vec<EntityReference> = chat_ids
        .iter()
        .map(|id| EntityReference::new(id.to_string(), EntityType::Chat))
        .collect();
    // Scope tags to the viewer so another user's personal tags never leak into
    // the response. System properties still ride along via the key list.
    let viewer_user_id =
        MacroUserIdStr::parse_from_str(user_id).map_err(|_| SearchError::InvalidUserId)?;
    let properties_map: HashMap<String, Vec<SoupProperty>> =
        properties_outbound::entity_properties_get_query::get_bulk_entity_properties_values_filtered(
            &ctx.db,
            &chat_entity_refs,
            SystemPropertyKey::all_system_property_keys(),
            Some(&viewer_user_id),
        )
        .await
        .inspect_err(|e| tracing::error!(error=?e, "failed to fetch chat properties"))
        .unwrap_or_default()
        .into_iter()
        .map(|(id, props)| {
            (
                id,
                props
                    .into_iter()
                    .map(SoupProperty::from)
                    .collect::<Vec<_>>(),
            )
        })
        .collect();

    // Construct enriched results
    let enriched_results = construct_search_result(results, chat_histories, properties_map)
        .map_err(SearchError::InternalError)?;

    Ok(enriched_results)
}

pub fn construct_search_result(
    search_results: Vec<opensearch_client::search::model::SearchHit>,
    chat_histories: HashMap<String, macro_db_client::chat::get::ChatHistoryInfo>,
    properties_map: HashMap<String, Vec<SoupProperty>>,
) -> anyhow::Result<Vec<ChatSearchResponseItemWithMetadata>> {
    // construct entity hit map of id -> vec<hits> using IndexMap to preserve insertion order
    let entity_id_hit_map: IndexMap<Uuid, Vec<ChatMessageSearchResult>> = search_results
        .into_iter()
        .map(|hit| {
            let result = if let Some(SearchGotoContent::Chats(goto)) = hit.goto {
                ChatMessageSearchResult {
                    chat_message_id: Some(goto.chat_message_id),
                    role: Some(goto.role),
                    highlight: hit.highlight.into(),
                    score: hit.score,
                }
            } else {
                // name match
                ChatMessageSearchResult {
                    chat_message_id: None,
                    role: None,
                    highlight: hit.highlight.into(),
                    score: hit.score,
                }
            };
            (hit.entity_id, result)
        })
        .fold(IndexMap::new(), |mut map, (entity_id, result)| {
            map.entry(entity_id).or_insert_with(Vec::new).push(result);
            map
        });

    // now construct the search results in the original search result order.
    // The index keeps a trashed chat's messages until it is purged, so a hit
    // on a trashed chat is dropped here, like a hit on one that is gone.
    let result: Vec<ChatSearchResponseItemWithMetadata> = entity_id_hit_map
        .into_iter()
        .filter_map(|(entity_id, hits)| {
            if let Some(info) = chat_histories
                .get(&entity_id.to_string())
                .filter(|info| info.deleted_at.is_none())
            {
                let info = info.clone();
                let metadata = search_types::chat::ChatMetadata {
                    created_at: info.created_at,
                    updated_at: info.updated_at,
                    viewed_at: info.viewed_at,
                    project_id: info.project_id.clone(),
                    deleted_at: info.deleted_at,
                };
                let properties = properties_map
                    .get(&entity_id.to_string())
                    .cloned()
                    .filter(|p| !p.is_empty());
                Some(ChatSearchResponseItemWithMetadata {
                    metadata: Some(metadata),
                    properties,
                    extra: ChatSearchResponseItem {
                        id: entity_id,
                        chat_id: entity_id,
                        owner_id: info.user_id.clone(),
                        user_id: info.user_id,
                        name: info.name,
                        chat_search_results: hits,
                    },
                })
            } else {
                None
            }
        })
        .collect();

    Ok(result)
}

#[cfg(test)]
mod test;
