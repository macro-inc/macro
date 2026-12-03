use crate::api::search::simple::SearchError;
use indexmap::IndexMap;
use macro_user_id::user_id::MacroUserIdStr;
use properties_types::{EntityReference, EntityType};
use search_service_core::adapters::SearchAdapters;
use search_types::project::{
    ProjectSearchResponseItem, ProjectSearchResponseItemWithMetadata, ProjectSearchResult,
};
use soup_types::SoupProperty;
use sqlx::types::Uuid;
use std::collections::HashMap;
use system_properties_core::model::SystemPropertyKey;

use crate::api::context::SearchHandlerState;

/// Enriches project search results with metadata
#[tracing::instrument(skip(ctx, user_id, results), err)]
pub(in crate::api::search) async fn enrich_projects<Adapters: SearchAdapters>(
    ctx: &SearchHandlerState<Adapters>,
    user_id: &str,
    results: Vec<opensearch_client::search::model::SearchHit>,
) -> Result<Vec<ProjectSearchResponseItemWithMetadata>, SearchError> {
    let results: Vec<opensearch_client::search::model::SearchHit> = results
        .into_iter()
        .filter(|r| r.entity_type == opensearch_types::SearchEntityType::Projects)
        .collect();

    if results.is_empty() {
        return Ok(vec![]);
    }
    // Extract project IDs from results
    let project_ids: Vec<String> = results.iter().map(|r| r.entity_id.to_string()).collect();

    // Fetch project metadata from database
    let project_histories =
        macro_db_client::projects::get_project_history::get_project_history_info(
            &ctx.db,
            user_id,
            &project_ids,
        )
        .await
        .map_err(SearchError::InternalError)?;

    // Fetch project properties (e.g. tags) so rows can render and re-check
    // them, mirroring the documents enrichment.
    let project_entity_refs: Vec<EntityReference> = project_ids
        .iter()
        .map(|id| EntityReference::new(id.to_string(), EntityType::Project))
        .collect();
    // Scope tags to the viewer so another user's personal tags never leak into
    // the response. System properties still ride along via the key list.
    let viewer_user_id =
        MacroUserIdStr::parse_from_str(user_id).map_err(|_| SearchError::InvalidUserId)?;
    let properties_map: HashMap<String, Vec<SoupProperty>> =
        properties_outbound::entity_properties_get_query::get_bulk_entity_properties_values_filtered(
            &ctx.db,
            &project_entity_refs,
            SystemPropertyKey::all_system_property_keys(),
            Some(&viewer_user_id),
        )
        .await
        .inspect_err(|e| tracing::error!(error=?e, "failed to fetch project properties"))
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
    let enriched_results = construct_search_result(results, project_histories, properties_map)
        .map_err(SearchError::InternalError)?;

    Ok(enriched_results)
}

pub fn construct_search_result(
    search_results: Vec<opensearch_client::search::model::SearchHit>,
    project_histories: HashMap<
        String,
        macro_db_client::projects::get_project_history::ProjectHistoryInfo,
    >,
    mut properties_map: HashMap<String, Vec<SoupProperty>>,
) -> anyhow::Result<Vec<ProjectSearchResponseItemWithMetadata>> {
    // construct entity hit map of id -> vec<hits> using IndexMap to preserve insertion order
    let entity_id_hit_map: IndexMap<Uuid, Vec<ProjectSearchResult>> = search_results
        .into_iter()
        .map(|hit| {
            let result = ProjectSearchResult {
                highlight: hit.highlight.into(),
                score: hit.score,
            };

            (hit.entity_id, result)
        })
        .fold(IndexMap::new(), |mut map, (entity_id, result)| {
            map.entry(entity_id).or_insert_with(Vec::new).push(result);
            map
        });

    // now construct the search results in the original search result order.
    // Trashing a project removes it from the index, but a hit read before
    // that removal lands is dropped here, like a hit on one that is gone.
    let result: Vec<ProjectSearchResponseItemWithMetadata> = entity_id_hit_map
        .into_iter()
        .filter_map(|(entity_id, hits)| {
            if let Some(info) = project_histories
                .get(&entity_id.to_string())
                .filter(|info| info.deleted_at.is_none())
            {
                let info = info.clone();
                let metadata = search_types::project::ProjectMetadata {
                    created_at: info.created_at,
                    updated_at: info.updated_at,
                    viewed_at: info.viewed_at,
                    parent_project_id: info.parent_project_id.clone(),
                    deleted_at: info.deleted_at,
                };
                Some(ProjectSearchResponseItemWithMetadata {
                    metadata: Some(metadata),
                    properties: properties_map
                        .remove(&entity_id.to_string())
                        .filter(|p| !p.is_empty()),
                    extra: ProjectSearchResponseItem {
                        id: entity_id,
                        owner_id: info.user_id.clone(),
                        name: info.name,
                        project_search_results: hits,
                        updated_at: info.updated_at,
                        created_at: info.created_at,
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
