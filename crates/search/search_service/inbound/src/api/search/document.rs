use crate::api::search::simple::SearchError;
use indexmap::IndexMap;
use macro_user_id::user_id::MacroUserIdStr;
use name_search::highlight_name;
use opensearch_client::search::model::SearchGotoContent;
use opensearch_types::SearchEntityType;
use properties_types::{EntityReference, EntityType};
use search_service_core::adapters::SearchAdapters;
use search_types::SearchHighlight;
use search_types::document::{
    DocumentSearchResponseItem, DocumentSearchResponseItemWithMetadata, DocumentSearchResult,
};
use soup_types::SoupProperty;
use sqlx::types::Uuid;
use std::collections::HashMap;
use system_properties_core::model::SystemPropertyKey;

use crate::api::context::SearchHandlerState;

/// Enriches document search results with metadata
#[tracing::instrument(skip(ctx, user_id, results, search_term), err)]
pub(in crate::api::search) async fn enrich_documents<Adapters: SearchAdapters>(
    ctx: &SearchHandlerState<Adapters>,
    user_id: &str,
    results: Vec<opensearch_client::search::model::SearchHit>,
    search_term: Option<&str>,
) -> Result<Vec<DocumentSearchResponseItemWithMetadata>, SearchError> {
    let results: Vec<opensearch_client::search::model::SearchHit> = results
        .into_iter()
        .filter(|r| r.entity_type == SearchEntityType::Documents)
        .collect();

    if results.is_empty() {
        return Ok(vec![]);
    }
    // Extract document IDs from results
    let document_ids: Vec<String> = results.iter().map(|r| r.entity_id.to_string()).collect();

    // Fetch document metadata from database
    let document_histories =
        macro_db_client::document::get_document_history::get_document_history_info(
            &ctx.db,
            user_id,
            &document_ids,
        )
        .await
        .map_err(SearchError::InternalError)?;

    let entity_refs: Vec<EntityReference> = document_histories
        .iter()
        .map(|(id, info)| {
            let entity_type = info
                .sub_type
                .map(EntityType::from)
                .unwrap_or(EntityType::Document);
            EntityReference::new(id.clone(), entity_type)
        })
        .collect();

    // Scope tags to the viewer so another user's personal tags never leak into
    // the response. System properties still ride along via the key list.
    let viewer_user_id =
        MacroUserIdStr::parse_from_str(user_id).map_err(|_| SearchError::InvalidUserId)?;
    let properties_map = if !entity_refs.is_empty() {
        properties_outbound::entity_properties_get_query::get_bulk_entity_properties_values_filtered(
            &ctx.db,
            &entity_refs,
            SystemPropertyKey::all_system_property_keys(),
            Some(&viewer_user_id),
        )
        .await
        .inspect_err(|e| tracing::error!(error=?e, "failed to fetch entity properties"))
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
        .collect::<HashMap<_, _>>()
    } else {
        HashMap::new()
    };

    // Construct enriched results
    let enriched_results =
        construct_search_result(results, document_histories, properties_map, search_term)
            .map_err(SearchError::InternalError)?;

    Ok(enriched_results)
}

pub fn construct_search_result(
    search_results: Vec<opensearch_client::search::model::SearchHit>,
    document_histories: HashMap<
        String,
        macro_db_client::document::get_document_history::DocumentHistoryInfo,
    >,
    properties_map: HashMap<String, Vec<SoupProperty>>,
    search_term: Option<&str>,
) -> anyhow::Result<Vec<DocumentSearchResponseItemWithMetadata>> {
    // construct entity hit map of id -> vec<hits> using IndexMap to preserve insertion order
    let mut entity_id_hit_map: IndexMap<Uuid, Vec<DocumentSearchResult>> = search_results
        .into_iter()
        .map(|hit| {
            let result = if let Some(SearchGotoContent::Documents(goto)) = hit.goto {
                DocumentSearchResult {
                    node_id: Some(goto.node_id),
                    highlight: hit.highlight.into(),
                    raw_content: goto.raw_content,
                    score: hit.score,
                }
            } else {
                // name match
                DocumentSearchResult {
                    node_id: None,
                    highlight: hit.highlight.into(),
                    raw_content: None,
                    score: hit.score,
                }
            };
            (hit.entity_id, result)
        })
        .fold(IndexMap::new(), |mut map, (entity_id, result)| {
            map.entry(entity_id).or_insert_with(Vec::new).push(result);
            map
        });

    // Docs that appear via content hits may still have a name that matches the
    // query, but the OpenSearch content query does not search the name field so
    // no `highlight.name` comes back. Synthesize one from the doc's name so the
    // sidebar can render the name highlight for those rows too.
    if let Some(term) = search_term {
        for (entity_id, hits) in entity_id_hit_map.iter_mut() {
            if hits.iter().any(|h| h.highlight.name.is_some()) {
                continue;
            }
            let Some(info) = document_histories.get(&entity_id.to_string()) else {
                continue;
            };
            let Some(highlighted) = highlight_name(&info.file_name, term) else {
                continue;
            };
            hits.push(DocumentSearchResult {
                node_id: None,
                highlight: SearchHighlight {
                    name: Some(highlighted),
                    ..Default::default()
                },
                raw_content: None,
                score: None,
            });
        }
    }

    // now construct the search results in the original search result order.
    // The index keeps a trashed document until it is purged, so a hit on a
    // trashed document is dropped here, like a hit on one that is gone.
    let result: Vec<DocumentSearchResponseItemWithMetadata> = entity_id_hit_map
        .into_iter()
        .filter_map(|(entity_id, hits)| {
            if let Some(info) = document_histories
                .get(&entity_id.to_string())
                .filter(|info| info.deleted_at.is_none())
            {
                let info = info.clone();
                let metadata = search_types::document::DocumentMetadata {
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
                Some(DocumentSearchResponseItemWithMetadata {
                    metadata: Some(metadata),
                    properties,
                    extra: DocumentSearchResponseItem {
                        id: entity_id,
                        name: info.file_name.clone(),
                        document_id: entity_id,
                        document_name: info.file_name,
                        owner_id: info.owner,
                        file_type: info.file_type,
                        sub_type: info.sub_type,
                        document_search_results: hits,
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
