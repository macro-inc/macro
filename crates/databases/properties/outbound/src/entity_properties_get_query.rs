//! Queries to read the properties attached to entities.

use std::collections::{HashMap, HashSet};

use chrono::{DateTime, Utc};

use properties_types::service::entity_property::EntityProperty;
use properties_types::service::entity_property_with_definition::EntityPropertyWithDefinition;
use properties_types::service::property_definition::PropertyDefinition;
use properties_types::service::property_value::PropertyValue;
use properties_types::{DataType, EntityPropertyReference, EntityReference, EntityType};
use sqlx::{Pool, Postgres};
use uuid::Uuid;

use super::{property_option_queries, status_catalogs};
use properties_core::model::{EntityPropertyInfo, PropertyOptionInfo};

/// Database row from the joined query.
struct PropertyRow {
    property_definition_id: Uuid,
    team_id: Option<Uuid>,
    user_id: Option<String>,
    database_id: Option<Uuid>,
    display_name: String,
    data_type: DataType,
    is_multi_select: bool,
    is_system: bool,
    values: Option<serde_json::Value>,
}

/// Get all properties attached to an entity, with their definitions, values, and options.
/// Tag properties are restricted to definitions the viewer can see: their own
/// and their teams'. Results are sorted by display_name (case-insensitive).
#[tracing::instrument(skip(pool))]
pub async fn get_entity_properties(
    pool: &Pool<Postgres>,
    entity_id: &str,
    entity_type: EntityType,
    tag_viewer_user_id: &str,
) -> anyhow::Result<Vec<EntityPropertyInfo>> {
    // Fetch all entity properties with their definitions
    let mut rows = sqlx::query_as!(
        PropertyRow,
        r#"
        SELECT
            ep.property_definition_id,
            pd.team_id,
            pd.user_id,
            pd.database_id,
            pd.display_name,
            pd.data_type as "data_type: DataType",
            pd.is_multi_select,
            pd.is_system,
            ep.values as "values: serde_json::Value"
        FROM entity_properties ep
        INNER JOIN property_definitions pd ON pd.id = ep.property_definition_id
        WHERE ep.entity_id = $1
          AND ep.entity_type = $2
          AND (
            pd.data_type <> $4
            OR pd.user_id = $3
            OR pd.team_id IN (SELECT tu.team_id FROM team_user tu WHERE tu.user_id = $3)
          )
        ORDER BY LOWER(pd.display_name)
        "#,
        entity_id,
        entity_type as EntityType,
        tag_viewer_user_id,
        DataType::Tag as DataType,
    )
    .fetch_all(pool)
    .await?;
    // A task's built-in Status reads as its catalog's copy.
    status_catalogs::show_catalog_copies(
        pool,
        rows.iter_mut()
            .filter(|row| {
                row.property_definition_id
                    == system_properties_core::model::SystemPropertyKey::STATUS_UUID
            })
            .filter_map(|row| Some((entity_id, row.values.as_mut()?, None))),
    )
    .await?;

    if rows.is_empty() {
        return Ok(Vec::new());
    }

    // Collect all property definition IDs that are select types to fetch options
    let select_prop_ids: Vec<Uuid> = rows
        .iter()
        .filter(|r| {
            matches!(
                r.data_type,
                DataType::SelectString | DataType::SelectNumber | DataType::Tag
            )
        })
        .map(|r| r.property_definition_id)
        .collect();

    let values = rows
        .iter_mut()
        .map(|row| match row.values.take() {
            None => Ok(None),
            Some(v) if v.is_null() => Ok(None),
            Some(v) => serde_json::from_value::<PropertyValue>(v).map(Some),
        })
        .collect::<Result<Vec<_>, _>>()?;

    // Fetch options for all select-type properties in one query
    let mut options_map: HashMap<Uuid, Vec<PropertyOptionInfo>> =
        property_option_queries::get_entity_read_options_batch(
            pool,
            &select_prop_ids,
            &selected_option_ids(values.iter().flatten()),
            Some(tag_viewer_user_id).filter(|viewer| !viewer.is_empty()),
        )
        .await?
        .into_iter()
        .map(|(definition, options)| {
            let options = options
                .into_iter()
                .map(|option| PropertyOptionInfo {
                    id: option.id,
                    display_order: option.display_order,
                    value: option.value,
                })
                .collect();
            (definition, options)
        })
        .collect();

    // Build result
    let mut result = Vec::with_capacity(rows.len());
    for (row, value) in rows.into_iter().zip(values) {
        let options = options_map
            .remove(&row.property_definition_id)
            .unwrap_or_default();

        result.push(EntityPropertyInfo {
            property_definition_id: row.property_definition_id,
            owner: properties_types::PropertyOwner::from_optional_ids(
                row.team_id,
                row.user_id,
                row.database_id,
                row.is_system,
            ),
            display_name: row.display_name,
            data_type: row.data_type,
            is_multi_select: row.is_multi_select,
            is_system: row.is_system,
            value,
            options,
        });
    }

    Ok(result)
}

/// Database row data for entity property with definition
struct EntityPropertyRow {
    entity_property_id: Uuid,
    entity_id: String,
    entity_type: EntityType,
    property_definition_id: Uuid,
    entity_property_created_at: chrono::DateTime<chrono::Utc>,
    entity_property_updated_at: chrono::DateTime<chrono::Utc>,
    definition_team_id: Option<Uuid>,
    definition_user_id: Option<String>,
    definition_database_id: Option<Uuid>,
    display_name: String,
    data_type: DataType,
    is_multi_select: bool,
    specific_entity_type: Option<Option<EntityType>>,
    definition_created_at: chrono::DateTime<chrono::Utc>,
    definition_updated_at: chrono::DateTime<chrono::Utc>,
    definition_is_system: bool,
    values: Option<sqlx::types::JsonValue>,
}

/// Helper to convert a database row into EntityPropertyWithDefinition
fn row_to_entity_property_with_definition(
    row: EntityPropertyRow,
) -> anyhow::Result<EntityPropertyWithDefinition> {
    let owner = properties_types::PropertyOwner::from_optional_ids(
        row.definition_team_id,
        row.definition_user_id,
        row.definition_database_id,
        row.definition_is_system,
    );

    let property_definition = PropertyDefinition {
        id: row.property_definition_id,
        owner,
        display_name: row.display_name,
        data_type: row.data_type,
        is_multi_select: row.is_multi_select,
        specific_entity_type: row.specific_entity_type.flatten(),
        created_at: row.definition_created_at,
        updated_at: row.definition_updated_at,
        is_system: row.definition_is_system,
        is_metadata: false,
    };

    let property = EntityProperty {
        id: row.entity_property_id,
        entity_id: row.entity_id.clone(),
        entity_type: row.entity_type,
        property_definition_id: row.property_definition_id,
        created_at: row.entity_property_created_at,
        updated_at: row.entity_property_updated_at,
    };

    // Deserialize JSONB value (handle NULL)
    let value: Option<PropertyValue> = match row.values {
        None => None,
        Some(json_value) if json_value.is_null() => None,
        Some(json_value) => Some(serde_json::from_value(json_value).map_err(|e| {
            tracing::error!(
                error = ?e,
                entity_property_id = %row.entity_property_id,
                entity_id = %row.entity_id,
                "failed to deserialize property value from JSONB"
            );
            anyhow::Error::from(e).context("failed to deserialize property value from JSONB")
        })?),
    };

    Ok(EntityPropertyWithDefinition {
        property,
        definition: property_definition,
        value,
        options: None,
    })
}

/// Helper to sort properties by display name
fn sort_properties_by_display_name(properties: &mut [EntityPropertyWithDefinition]) {
    properties.sort_by(|a, b| {
        a.definition
            .display_name
            .to_lowercase()
            .cmp(&b.definition.display_name.to_lowercase())
    });
}

/// Validates and cleans select option values by deduplicating and filtering invalid IDs
fn validate_and_clean_select_option_value(
    property: &mut EntityPropertyWithDefinition,
    options: &[properties_types::service::property_option::PropertyOption],
) {
    let Some(PropertyValue::SelectOption(option_ids)) = &property.value else {
        return;
    };

    if option_ids.is_empty() {
        return;
    }

    // Handle case where property has option IDs but no valid options exist in DB
    if options.is_empty() {
        tracing::warn!(
            entity_property_id = %property.property.id,
            property_definition_id = %property.definition.id,
            option_ids_count = option_ids.len(),
            "select property has option IDs but no valid options exist in DB, clearing value"
        );
        property.value = Some(PropertyValue::SelectOption(vec![]));
        return;
    }

    // Deduplicate and validate option IDs
    let original_count = option_ids.len();
    let unique_ids: HashSet<Uuid> = option_ids.iter().copied().collect();
    let unique_count = unique_ids.len();

    let valid_ids_set: HashSet<Uuid> = options.iter().map(|opt| opt.id).collect();
    let valid_option_ids: Vec<Uuid> = unique_ids
        .into_iter()
        .filter(|id| valid_ids_set.contains(id))
        .collect();

    let has_invalid = valid_option_ids.len() != unique_count;
    let has_duplicates = unique_count != original_count;

    if has_invalid || has_duplicates {
        let invalid_count = unique_count - valid_option_ids.len();
        let duplicate_count = original_count - unique_count;

        tracing::warn!(
            entity_property_id = %property.property.id,
            property_definition_id = %property.definition.id,
            original_count = original_count,
            valid_count = valid_option_ids.len(),
            invalid_count = invalid_count,
            duplicate_count = duplicate_count,
            "filtered and deduplicated option IDs from entity property value"
        );

        property.value = Some(PropertyValue::SelectOption(valid_option_ids));
    }
}

/// Defensively clears stale select options/values from non-select properties
fn clear_stale_select_data(property: &mut EntityPropertyWithDefinition) {
    if property.options.is_some() {
        tracing::warn!(
            entity_property_id = %property.property.id,
            property_definition_id = %property.definition.id,
            data_type = ?property.definition.data_type,
            "non-select property has options attached, clearing"
        );
        property.options = None;
    }

    if matches!(property.value, Some(PropertyValue::SelectOption(_))) {
        tracing::warn!(
            entity_property_id = %property.property.id,
            property_definition_id = %property.definition.id,
            data_type = ?property.definition.data_type,
            "non-select property has SelectOption value, clearing"
        );
        property.value = None;
    }
}

/// The option ids the read values select, so their options are attached
/// whichever catalog they belong to.
fn selected_option_ids<'a>(values: impl Iterator<Item = &'a PropertyValue>) -> Vec<Uuid> {
    let mut ids = HashSet::new();
    for value in values {
        if let PropertyValue::SelectOption(selected) = value {
            ids.extend(selected.iter().copied());
        }
    }
    ids.into_iter().collect()
}

/// Helper to fetch and attach property options to properties.
/// Also validates and deduplicates option IDs in property values.
/// Defensively clears stale options/values on non-select properties.
async fn attach_property_options(
    pool: &Pool<Postgres>,
    properties: &mut [EntityPropertyWithDefinition],
    viewer: Option<&str>,
) -> anyhow::Result<()> {
    // Collect select-type property IDs for batch fetch
    let property_ids_needing_options: Vec<Uuid> = properties
        .iter()
        .filter(|p| {
            matches!(
                p.definition.data_type,
                DataType::SelectString | DataType::SelectNumber | DataType::Tag
            )
        })
        .map(|p| p.definition.id)
        .collect();

    // Fetch all options in one query (empty if no select properties)
    let options_map = if !property_ids_needing_options.is_empty() {
        property_option_queries::get_entity_read_options_batch(
            pool,
            &property_ids_needing_options,
            &selected_option_ids(properties.iter().filter_map(|p| p.value.as_ref())),
            viewer,
        )
        .await?
    } else {
        HashMap::new()
    };

    // Process ALL properties
    for property in properties {
        let is_select_type = matches!(
            property.definition.data_type,
            DataType::SelectString | DataType::SelectNumber | DataType::Tag
        );

        if is_select_type {
            let options = options_map
                .get(&property.definition.id)
                .cloned()
                .unwrap_or_default();

            property.options = Some(options.clone());
            validate_and_clean_select_option_value(property, &options);
        } else {
            clear_stale_select_data(property);
        }
    }

    Ok(())
}

/// Fetch and attach property options to properties across multiple entities in ONE query.
/// Optimized for bulk operations - collects all unique select-type property IDs across all entities,
/// fetches options once, then distributes to each property.
async fn attach_property_options_bulk(
    pool: &Pool<Postgres>,
    entity_properties_map: &mut HashMap<String, Vec<EntityPropertyWithDefinition>>,
    viewer: Option<&str>,
) -> anyhow::Result<()> {
    let property_ids_needing_options: HashSet<Uuid> = entity_properties_map
        .values()
        .flatten()
        .filter(|p| {
            matches!(
                p.definition.data_type,
                DataType::SelectString | DataType::SelectNumber | DataType::Tag
            )
        })
        .map(|p| p.definition.id)
        .collect();

    let options_map = if !property_ids_needing_options.is_empty() {
        let property_ids_vec: Vec<Uuid> = property_ids_needing_options.into_iter().collect();
        let selected = selected_option_ids(
            entity_properties_map
                .values()
                .flatten()
                .filter_map(|p| p.value.as_ref()),
        );
        property_option_queries::get_entity_read_options_batch(
            pool,
            &property_ids_vec,
            &selected,
            viewer,
        )
        .await?
    } else {
        HashMap::new()
    };

    for properties in entity_properties_map.values_mut() {
        for property in properties.iter_mut() {
            let is_select_type = matches!(
                property.definition.data_type,
                DataType::SelectString | DataType::SelectNumber | DataType::Tag
            );
            if is_select_type {
                let options = options_map
                    .get(&property.definition.id)
                    .cloned()
                    .unwrap_or_default();
                validate_and_clean_select_option_value(property, &options);
                property.options = Some(options);
            } else {
                clear_stale_select_data(property);
            }
        }
    }

    Ok(())
}

/// Looks up an entity property by its ID.
/// Returns entity reference (for permissions) and definition ID (for required property check).
#[tracing::instrument(skip(pool))]
pub async fn lookup_entity_property(
    pool: &Pool<Postgres>,
    entity_property_id: Uuid,
) -> anyhow::Result<Option<EntityPropertyReference>> {
    let row = sqlx::query!(
        r#"
SELECT
    ep.entity_id,
    ep.entity_type as "entity_type: EntityType",
    ep.property_definition_id
FROM entity_properties ep
WHERE ep.id = $1
        "#,
        entity_property_id
    )
    .fetch_optional(pool)
    .await?;

    Ok(row.map(|r| EntityPropertyReference {
        entity_id: r.entity_id,
        entity_type: r.entity_type,
        property_definition_id: r.property_definition_id,
    }))
}

/// Gets entity properties with their definitions and values.
/// Includes both custom and system properties.
#[tracing::instrument(skip(pool))]
pub async fn get_entity_properties_values(
    pool: &Pool<Postgres>,
    entity_id: &str,
    entity_type: EntityType,
    viewer: Option<&str>,
) -> anyhow::Result<Vec<EntityPropertyWithDefinition>> {
    let mut rows = sqlx::query!(
        r#"
SELECT
    ep.id as entity_property_id,
    ep.entity_id,
    ep.entity_type as "entity_type: EntityType",
    ep.property_definition_id,
    ep.values as "values: sqlx::types::JsonValue",
    ep.created_at as entity_property_created_at,
    ep.updated_at as entity_property_updated_at,
    pd.team_id as definition_team_id,
    pd.user_id as definition_user_id,
    pd.database_id as definition_database_id,
    pd.display_name,
    pd.data_type as "data_type: DataType",
    pd.is_multi_select,
    pd.specific_entity_type as "specific_entity_type: Option<EntityType>",
    pd.created_at as definition_created_at,
    pd.updated_at as definition_updated_at,
    pd.is_system as definition_is_system
FROM entity_properties ep
INNER JOIN property_definitions pd ON ep.property_definition_id = pd.id
WHERE ep.entity_id = $1 AND ep.entity_type = $2
        "#,
        entity_id,
        entity_type as EntityType
    )
    .fetch_all(pool)
    .await?;
    // A task's built-in Status reads as its catalog's copy.
    status_catalogs::show_catalog_copies(
        pool,
        rows.iter_mut()
            .filter(|row| {
                row.property_definition_id
                    == system_properties_core::model::SystemPropertyKey::STATUS_UUID
            })
            .filter_map(|row| Some((row.entity_id.as_str(), row.values.as_mut()?, None))),
    )
    .await?;

    let mut result: Vec<EntityPropertyWithDefinition> = rows
        .into_iter()
        .map(|row| {
            row_to_entity_property_with_definition(EntityPropertyRow {
                entity_property_id: row.entity_property_id,
                entity_id: row.entity_id,
                entity_type: row.entity_type,
                property_definition_id: row.property_definition_id,
                entity_property_created_at: row.entity_property_created_at,
                entity_property_updated_at: row.entity_property_updated_at,
                definition_team_id: row.definition_team_id,
                definition_user_id: row.definition_user_id,
                definition_database_id: row.definition_database_id,
                display_name: row.display_name,
                data_type: row.data_type,
                is_multi_select: row.is_multi_select,
                specific_entity_type: row.specific_entity_type,
                definition_created_at: row.definition_created_at,
                definition_updated_at: row.definition_updated_at,
                definition_is_system: row.definition_is_system,
                values: row.values,
            })
        })
        .collect::<anyhow::Result<Vec<_>>>()?;

    // Sort by display name
    sort_properties_by_display_name(&mut result);

    // Fetch and attach property options
    attach_property_options(pool, &mut result, viewer).await?;

    Ok(result)
}

/// Gets entity properties with their definitions and values for multiple entities.
/// Returns a HashMap where the key is the entity_id and the value is Vec<EntityPropertyWithDefinition>.
/// Includes both custom and system properties.
#[tracing::instrument(skip(pool))]
pub async fn get_bulk_entity_properties_values(
    pool: &Pool<Postgres>,
    entity_refs: &[EntityReference],
    viewer: Option<&str>,
) -> anyhow::Result<HashMap<String, Vec<EntityPropertyWithDefinition>>> {
    if entity_refs.is_empty() {
        return Ok(HashMap::new());
    }

    // Use UNNEST to match entity_id and entity_type as pairs
    let entity_ids: Vec<String> = entity_refs.iter().map(|r| r.entity_id.clone()).collect();
    let entity_types: Vec<EntityType> = entity_refs.iter().map(|r| r.entity_type).collect();

    let mut rows = sqlx::query!(
        r#"
SELECT
    ep.id as entity_property_id,
    ep.entity_id,
    ep.entity_type as "entity_type: EntityType",
    ep.property_definition_id,
    ep.values as "values: sqlx::types::JsonValue",
    ep.created_at as entity_property_created_at,
    ep.updated_at as entity_property_updated_at,
    pd.team_id as definition_team_id,
    pd.user_id as definition_user_id,
    pd.database_id as definition_database_id,
    pd.display_name,
    pd.data_type as "data_type: DataType",
    pd.is_multi_select,
    pd.specific_entity_type as "specific_entity_type: Option<EntityType>",
    pd.created_at as definition_created_at,
    pd.updated_at as definition_updated_at,
    pd.is_system as definition_is_system
FROM entity_properties ep
INNER JOIN property_definitions pd ON ep.property_definition_id = pd.id
WHERE (ep.entity_id, ep.entity_type) IN (
    SELECT * FROM UNNEST($1::TEXT[], $2::property_entity_type[])
)
"#,
        &entity_ids,
        &entity_types as &[EntityType]
    )
    .fetch_all(pool)
    .await?;
    // A task's built-in Status reads as its catalog's copy.
    status_catalogs::show_catalog_copies(
        pool,
        rows.iter_mut()
            .filter(|row| {
                row.property_definition_id
                    == system_properties_core::model::SystemPropertyKey::STATUS_UUID
            })
            .filter_map(|row| Some((row.entity_id.as_str(), row.values.as_mut()?, None))),
    )
    .await?;

    // Group by entity_id
    let mut entity_properties_map: HashMap<String, Vec<EntityPropertyWithDefinition>> =
        HashMap::new();

    for row in rows {
        let entity_id = row.entity_id.clone();
        let property_with_definition = row_to_entity_property_with_definition(EntityPropertyRow {
            entity_property_id: row.entity_property_id,
            entity_id: row.entity_id,
            entity_type: row.entity_type,
            property_definition_id: row.property_definition_id,
            entity_property_created_at: row.entity_property_created_at,
            entity_property_updated_at: row.entity_property_updated_at,
            definition_team_id: row.definition_team_id,
            definition_user_id: row.definition_user_id,
            definition_database_id: row.definition_database_id,
            display_name: row.display_name,
            data_type: row.data_type,
            is_multi_select: row.is_multi_select,
            specific_entity_type: row.specific_entity_type,
            definition_created_at: row.definition_created_at,
            definition_updated_at: row.definition_updated_at,
            definition_is_system: row.definition_is_system,
            values: row.values,
        })?;

        entity_properties_map
            .entry(entity_id)
            .or_default()
            .push(property_with_definition);
    }

    // Sort each entity's properties by display name
    for properties in entity_properties_map.values_mut() {
        sort_properties_by_display_name(properties);
    }

    attach_property_options_bulk(pool, &mut entity_properties_map, viewer).await?;

    // Ensure all requested entity_ids are present in the result, even if they have no properties
    for entity_ref in entity_refs {
        entity_properties_map
            .entry(entity_ref.entity_id.clone())
            .or_default();
    }

    Ok(entity_properties_map)
}

/// Gets entity properties with their definitions and values for multiple entities, filtered by property definition IDs.
/// Returns a HashMap where the key is the entity_id and the value is Vec<EntityPropertyWithDefinition>.
/// Only returns properties matching the specified property_ids. When `viewer_user_id` is set,
/// also returns TAG properties owned by that user or their team.
#[tracing::instrument(skip(pool))]
pub async fn get_bulk_entity_properties_values_filtered(
    pool: &Pool<Postgres>,
    entity_refs: &[EntityReference],
    property_ids: &[Uuid],
    viewer_user_id: Option<&macro_user_id::user_id::MacroUserIdStr<'_>>,
) -> anyhow::Result<HashMap<String, Vec<EntityPropertyWithDefinition>>> {
    let viewer_user_id: Option<&str> = viewer_user_id.map(|u| u.as_ref());
    if entity_refs.is_empty() || (property_ids.is_empty() && viewer_user_id.is_none()) {
        // If no property_ids specified, return empty map for each entity
        let mut result = HashMap::new();
        for entity_ref in entity_refs {
            result.insert(entity_ref.entity_id.clone(), Vec::new());
        }
        return Ok(result);
    }

    let entity_ids: Vec<String> = entity_refs.iter().map(|r| r.entity_id.clone()).collect();
    let entity_types: Vec<EntityType> = entity_refs.iter().map(|r| r.entity_type).collect();

    let mut rows = sqlx::query!(
        r#"
SELECT
    ep.id as entity_property_id,
    ep.entity_id,
    ep.entity_type as "entity_type: EntityType",
    ep.property_definition_id,
    ep.values as "values: sqlx::types::JsonValue",
    ep.created_at as entity_property_created_at,
    ep.updated_at as entity_property_updated_at,
    pd.team_id as definition_team_id,
    pd.user_id as definition_user_id,
    pd.database_id as definition_database_id,
    pd.display_name,
    pd.data_type as "data_type: DataType",
    pd.is_multi_select,
    pd.specific_entity_type as "specific_entity_type: Option<EntityType>",
    pd.created_at as definition_created_at,
    pd.updated_at as definition_updated_at,
    pd.is_system as definition_is_system
FROM entity_properties ep
INNER JOIN property_definitions pd ON ep.property_definition_id = pd.id
WHERE (ep.entity_id, ep.entity_type) IN (
    SELECT * FROM UNNEST($1::TEXT[], $2::property_entity_type[])
)
AND (
    pd.id = ANY($3::UUID[])
    OR (
        $4::text IS NOT NULL
        AND pd.data_type = $5
        AND (
            pd.user_id = $4
            OR pd.team_id IN (SELECT tu.team_id FROM team_user tu WHERE tu.user_id = $4)
        )
    )
)
        "#,
        &entity_ids,
        &entity_types as &[EntityType],
        &property_ids,
        viewer_user_id,
        DataType::Tag as DataType
    )
    .fetch_all(pool)
    .await?;
    // A task's built-in Status reads as its catalog's copy.
    status_catalogs::show_catalog_copies(
        pool,
        rows.iter_mut()
            .filter(|row| {
                row.property_definition_id
                    == system_properties_core::model::SystemPropertyKey::STATUS_UUID
            })
            .filter_map(|row| Some((row.entity_id.as_str(), row.values.as_mut()?, None))),
    )
    .await?;

    let mut entity_properties_map: HashMap<String, Vec<EntityPropertyWithDefinition>> =
        HashMap::new();

    for row in rows {
        let entity_id = row.entity_id.clone();
        let property_with_definition = row_to_entity_property_with_definition(EntityPropertyRow {
            entity_property_id: row.entity_property_id,
            entity_id: row.entity_id,
            entity_type: row.entity_type,
            property_definition_id: row.property_definition_id,
            entity_property_created_at: row.entity_property_created_at,
            entity_property_updated_at: row.entity_property_updated_at,
            definition_team_id: row.definition_team_id,
            definition_user_id: row.definition_user_id,
            definition_database_id: row.definition_database_id,
            display_name: row.display_name,
            data_type: row.data_type,
            is_multi_select: row.is_multi_select,
            specific_entity_type: row.specific_entity_type,
            definition_created_at: row.definition_created_at,
            definition_updated_at: row.definition_updated_at,
            definition_is_system: row.definition_is_system,
            values: row.values,
        })?;

        entity_properties_map
            .entry(entity_id)
            .or_default()
            .push(property_with_definition);
    }

    for properties in entity_properties_map.values_mut() {
        sort_properties_by_display_name(properties);
    }

    attach_property_options_bulk(pool, &mut entity_properties_map, viewer_user_id).await?;

    for entity_ref in entity_refs {
        entity_properties_map
            .entry(entity_ref.entity_id.clone())
            .or_default();
    }

    Ok(entity_properties_map)
}

/// An entity property flattened into the shape the search index stores. Each
/// value lands under the field matching its type; the rest stay empty/None.
/// Covers every `PropertyValue` kind except multi-string.
#[derive(Default)]
pub struct IndexedEntityProperty {
    /// The property definition id this value belongs to.
    pub definition_id: String,
    /// Every equality-filterable value as a string: select-option UUIDs (and
    /// the system options copied Status options came from), entity-reference
    /// ids, links, text, bool as "true"/"false".
    pub values: Vec<String>,
    /// Numeric value (range + sort).
    pub number_value: Option<f64>,
    /// Date value as epoch milliseconds (range + sort).
    pub date_value: Option<i64>,
    /// Categories of the selected Status options; empty for every other property.
    pub status_categories: Vec<String>,
}

impl IndexedEntityProperty {
    fn is_empty(&self) -> bool {
        self.values.is_empty() && self.number_value.is_none() && self.date_value.is_none()
    }
}

/// Flatten one entity_properties row into the shape the search index stores.
/// Null and unparseable values yield None so one bad value can't fail the
/// whole index.
fn flatten_property_for_index(
    property_definition_id: Uuid,
    values: Option<serde_json::Value>,
    status_option_group: Option<String>,
    status_source_option_id: Option<Uuid>,
) -> Option<IndexedEntityProperty> {
    let value = values?;
    if value.is_null() {
        return None;
    }
    let parsed = match serde_json::from_value::<PropertyValue>(value) {
        Ok(parsed) => parsed,
        Err(e) => {
            tracing::warn!(
                error = ?e,
                definition_id = %property_definition_id,
                "skipping unparseable property value for index"
            );
            return None;
        }
    };
    let mut property = IndexedEntityProperty {
        definition_id: property_definition_id.to_string(),
        status_categories: status_option_group.into_iter().collect(),
        ..Default::default()
    };
    match parsed {
        // A copied Status option is also indexed under its system option, so a
        // filter on the system option finds it.
        PropertyValue::SelectOption(ids) => {
            property.values = ids
                .into_iter()
                .chain(status_source_option_id)
                .map(|id| id.to_string())
                .collect();
        }
        PropertyValue::EntityRef(refs) => {
            property.values = refs.into_iter().map(|r| r.entity_id).collect();
        }
        PropertyValue::Link(urls) => property.values = urls,
        PropertyValue::Str(s) => property.values = vec![s],
        PropertyValue::Bool(b) => property.values = vec![b.to_string()],
        PropertyValue::Num(n) => property.number_value = Some(n),
        PropertyValue::Date(d) => property.date_value = Some(d.at().timestamp_millis()),
        PropertyValue::DateRange(range) => {
            property.date_value = Some(range.start().timestamp_millis())
        }
    }
    if property.is_empty() {
        return None;
    }
    Some(property)
}

/// Fetch an entity's properties flattened for the search index. Each value
/// lands under the field matching its type (equality-filterable values as
/// strings, numbers, or epoch-millis dates); null and unparseable values are
/// skipped so one bad value can't fail the whole index.
#[tracing::instrument(skip(pool), err)]
pub async fn get_entity_properties_for_index(
    pool: &Pool<Postgres>,
    entity_id: &str,
    entity_type: EntityType,
) -> anyhow::Result<Vec<IndexedEntityProperty>> {
    let mut rows = sqlx::query!(
        r#"
        SELECT
            property_definition_id,
            values as "values: serde_json::Value",
            status_option_group,
            status_source_option_id
        FROM entity_properties
        WHERE entity_id = $1
          AND entity_type = $2
        "#,
        entity_id,
        entity_type as EntityType,
    )
    .fetch_all(pool)
    .await?;
    // A task's built-in Status reads as its catalog's copy.
    status_catalogs::show_catalog_copies(
        pool,
        rows.iter_mut()
            .filter(|row| {
                row.property_definition_id
                    == system_properties_core::model::SystemPropertyKey::STATUS_UUID
            })
            .filter_map(|row| {
                Some((
                    entity_id,
                    row.values.as_mut()?,
                    Some(&mut row.status_source_option_id),
                ))
            }),
    )
    .await?;

    Ok(rows
        .into_iter()
        .filter_map(|row| {
            flatten_property_for_index(
                row.property_definition_id,
                row.values,
                row.status_option_group,
                row.status_source_option_id,
            )
        })
        .collect())
}

/// Which property rows a page of [`get_entity_ids_with_properties`] reads.
#[derive(Debug, Clone, Copy, Default)]
pub struct EntityIdsWithPropertiesFilter<'a> {
    /// The page starts after this entity id; `None` starts at the first.
    pub after_entity_id: Option<&'a str>,
    /// Only rows written at or after this time count.
    pub updated_after: Option<DateTime<Utc>>,
    /// Only rows written before this time count.
    pub updated_before: Option<DateTime<Utc>>,
}

/// Page through the distinct entity ids that hold property rows of one
/// entity type, in entity id order after the filter's cursor. Used by the
/// search properties backfill. With a time bound, the block-range index on
/// `updated_at` finds the window's rows, and each page reads the window
/// again. The index narrows a recent window to a few block ranges, but rows
/// updated later land in old ranges too, so the further back a window lies,
/// the more of the table it reads: a window under a day old is the intended
/// use. An entity whose property was cleared in the window has no row left
/// to find.
#[tracing::instrument(skip(pool), err)]
pub async fn get_entity_ids_with_properties(
    pool: &Pool<Postgres>,
    entity_type: EntityType,
    filter: EntityIdsWithPropertiesFilter<'_>,
    limit: i64,
) -> anyhow::Result<Vec<String>> {
    let mut tx = pool.begin().await?;
    sqlx::query!("SET LOCAL statement_timeout = '60s'")
        .execute(&mut *tx)
        .await?;
    let rows = if filter.updated_after.is_none() && filter.updated_before.is_none() {
        sqlx::query_scalar!(
            r#"
            SELECT DISTINCT entity_id
            FROM entity_properties
            WHERE entity_id > COALESCE($2, '')
              AND entity_type = $1
            ORDER BY entity_id
            LIMIT $3
            "#,
            entity_type as EntityType,
            filter.after_entity_id,
            limit,
        )
        .fetch_all(&mut *tx)
        .await?
    } else {
        // OFFSET 0 keeps the type and the cursor out of the window scan: a
        // reused (generic) plan cannot tell how few rows they remove and
        // intersects the window with a scan of the whole entity_id index.
        sqlx::query_scalar!(
            r#"
            SELECT DISTINCT entity_id AS "entity_id!"
            FROM (
                SELECT entity_id, entity_type
                FROM entity_properties
                WHERE updated_at >= COALESCE($2::timestamptz, '-infinity')
                  AND updated_at < COALESCE($3::timestamptz, 'infinity')
                OFFSET 0
            ) window_rows
            WHERE entity_type = $1
              AND entity_id > COALESCE($4, '')
            ORDER BY 1
            LIMIT $5
            "#,
            entity_type as EntityType,
            filter.updated_after,
            filter.updated_before,
            filter.after_entity_id,
            limit,
        )
        .fetch_all(&mut *tx)
        .await?
    };
    tx.commit().await?;
    Ok(rows)
}

/// Batch variant of [`get_entity_properties_for_index`]: fetch the flattened
/// properties of many entities of one type in a single query, keyed by
/// entity id. Entities without properties are absent from the map.
#[tracing::instrument(skip(pool, entity_ids), err)]
pub async fn get_entity_properties_for_index_batch(
    pool: &Pool<Postgres>,
    entity_ids: &[String],
    entity_type: EntityType,
) -> anyhow::Result<HashMap<String, Vec<IndexedEntityProperty>>> {
    if entity_ids.is_empty() {
        return Ok(HashMap::new());
    }
    let mut rows = sqlx::query!(
        r#"
        SELECT
            entity_id,
            property_definition_id,
            values as "values: serde_json::Value",
            status_option_group,
            status_source_option_id
        FROM entity_properties
        WHERE entity_id = ANY($1)
          AND entity_type = $2
        "#,
        entity_ids,
        entity_type as EntityType,
    )
    .fetch_all(pool)
    .await?;
    // A task's built-in Status reads as its catalog's copy.
    status_catalogs::show_catalog_copies(
        pool,
        rows.iter_mut()
            .filter(|row| {
                row.property_definition_id
                    == system_properties_core::model::SystemPropertyKey::STATUS_UUID
            })
            .filter_map(|row| {
                Some((
                    row.entity_id.as_str(),
                    row.values.as_mut()?,
                    Some(&mut row.status_source_option_id),
                ))
            }),
    )
    .await?;

    let mut result: HashMap<String, Vec<IndexedEntityProperty>> = HashMap::new();
    for row in rows {
        let Some(property) = flatten_property_for_index(
            row.property_definition_id,
            row.values,
            row.status_option_group,
            row.status_source_option_id,
        ) else {
            continue;
        };
        result.entry(row.entity_id).or_default().push(property);
    }

    Ok(result)
}
