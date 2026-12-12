//! Property definition query helpers.

use std::collections::HashMap;

use macro_user_id::user_id::MacroUserIdStr;
use properties_types::db::option_owner_from_columns;
use properties_types::service::property_definition::PropertyDefinition;
use properties_types::service::property_definition_with_options::PropertyDefinitionWithOptions;
use properties_types::service::property_option::{PropertyOption, PropertyOptionValue};
use properties_types::{DataType, EntityType, db};
use sqlx::{PgExecutor, Pool, Postgres};
use uuid::Uuid;

use super::query_error::{DEFINITION_NAME_INDEXES, OPTION_VALUE_INDEXES, violates_unique};
use properties_core::model::{
    CreatePropertyDefinitionOutcome, GetOrCreateTagDefinitionResult, PropertyDefinitionOwner,
};

/// Gets a single property definition by ID (includes system properties).
pub async fn get_property_definition(
    pool: &Pool<Postgres>,
    property_id: Uuid,
) -> anyhow::Result<Option<PropertyDefinition>> {
    let row = sqlx::query!(
        r#"
        SELECT
            id,
            team_id,
            user_id,
            database_id,
            display_name,
            data_type as "data_type: DataType",
            is_multi_select,
            specific_entity_type as "specific_entity_type: Option<EntityType>",
            created_at,
            updated_at,
            is_system
        FROM property_definitions
        WHERE id = $1
          -- Database columns are not part of the shared property namespace.
          AND database_id IS NULL
        "#,
        property_id
    )
    .fetch_optional(pool)
    .await?;

    let result = row.map(|row| {
        let db_prop = db::PropertyDefinition {
            id: row.id,
            team_id: row.team_id,
            user_id: row.user_id,
            database_id: row.database_id,
            display_name: row.display_name,
            data_type: row.data_type,
            is_multi_select: row.is_multi_select,
            specific_entity_type: row.specific_entity_type.flatten(),
            created_at: row.created_at,
            updated_at: row.updated_at,
            is_system: row.is_system,
        };
        PropertyDefinition::from(db_prop)
    });

    Ok(result)
}

/// Gets a single property definition by ID with ownership validation.
/// Returns None if the property doesn't exist, if the caller doesn't own it, or if it's a system property.
/// The caller owns it when it is their user property, or a property of the team they belong to.
/// System properties don't have owners and should be fetched via `get_property_definition`.
#[tracing::instrument(skip(pool, user_id))]
pub async fn get_property_definition_with_owner(
    pool: &Pool<Postgres>,
    property_id: Uuid,
    user_id: &MacroUserIdStr<'_>,
    team_id: Option<Uuid>,
) -> anyhow::Result<Option<PropertyDefinition>> {
    let user_id: &str = user_id.as_ref();
    let row = sqlx::query!(
        r#"
        SELECT
            id,
            team_id,
            user_id,
            database_id,
            display_name,
            data_type as "data_type: DataType",
            is_multi_select,
            specific_entity_type as "specific_entity_type: Option<EntityType>",
            created_at,
            updated_at,
            is_system
        FROM property_definitions
        WHERE id = $1
          AND is_system = FALSE
          AND (
            user_id = $2
            OR ($3::uuid IS NOT NULL AND team_id = $3)
          )
        "#,
        property_id,
        user_id,
        team_id
    )
    .fetch_optional(pool)
    .await?;

    Ok(row.map(|row| {
        PropertyDefinition::from(db::PropertyDefinition {
            id: row.id,
            team_id: row.team_id,
            user_id: row.user_id,
            database_id: row.database_id,
            display_name: row.display_name,
            data_type: row.data_type,
            is_multi_select: row.is_multi_select,
            specific_entity_type: row.specific_entity_type.flatten(),
            created_at: row.created_at,
            updated_at: row.updated_at,
            is_system: row.is_system,
        })
    }))
}

/// Sorts definitions the way every definition listing answers: by lowercased
/// display name, compared in Rust, then by id among names that compare equal.
/// The database collation orders names differently (it skips spaces and
/// punctuation), and neither listing's rows arrive in a fixed order for equal
/// names, so a listing sorted only in SQL would disagree with the listing that
/// carries options, and clients that cache both as one list would see it
/// reorder.
fn sort_by_lowercase_name<T>(rows: &mut [T], key: impl Fn(&T) -> (&str, Uuid)) {
    rows.sort_by_cached_key(|row| {
        let (name, id) = key(row);
        (name.to_lowercase(), id)
    });
}

/// Gets property definitions based on optional team and optional user access.
/// Set `include_system` to true to also include system properties.
#[tracing::instrument(skip(pool, user_id))]
pub async fn list_property_definitions(
    pool: &Pool<Postgres>,
    team_id: Option<Uuid>,
    user_id: Option<&MacroUserIdStr<'_>>,
    include_system: bool,
) -> anyhow::Result<Vec<PropertyDefinition>> {
    let user_id: Option<&str> = user_id.map(|u| u.as_ref());
    let rows = sqlx::query!(
        r#"
        SELECT
            id,
            team_id,
            user_id,
            database_id,
            display_name,
            data_type as "data_type: DataType",
            is_multi_select,
            specific_entity_type as "specific_entity_type: Option<EntityType>",
            created_at,
            updated_at,
            is_system
        FROM property_definitions
        WHERE
            ($3 AND is_system)
            OR (
                ($1::uuid IS NOT NULL AND team_id = $1)
                OR ($2::text IS NOT NULL AND user_id = $2)
            )
        ORDER BY LOWER(display_name) ASC
        "#,
        team_id,
        user_id,
        include_system
    )
    .fetch_all(pool)
    .await?;

    let mut result: Vec<PropertyDefinition> = rows
        .into_iter()
        .map(|row| {
            PropertyDefinition::from(db::PropertyDefinition {
                id: row.id,
                team_id: row.team_id,
                user_id: row.user_id,
                database_id: row.database_id,
                display_name: row.display_name,
                data_type: row.data_type,
                is_multi_select: row.is_multi_select,
                specific_entity_type: row.specific_entity_type.flatten(),
                created_at: row.created_at,
                updated_at: row.updated_at,
                is_system: row.is_system,
            })
        })
        .collect();
    sort_by_lowercase_name(&mut result, |d| (&d.display_name, d.id));

    Ok(result)
}

/// Gets property definitions with options based on team and optional user access.
/// Set `include_system` to true to also include system properties.
#[tracing::instrument(skip(pool, user_id))]
pub async fn list_property_definitions_with_options(
    pool: &Pool<Postgres>,
    team_id: Option<Uuid>,
    user_id: Option<&MacroUserIdStr<'_>>,
    include_system: bool,
) -> anyhow::Result<Vec<PropertyDefinitionWithOptions>> {
    read_property_definitions_with_options(pool, team_id, user_id, include_system, None).await
}

/// Read options for requested definitions visible to the caller, retaining empty option lists.
/// Options owned by a user or team are limited to the caller and its team (for
/// Status, the system catalog plus the caller's personal and team catalogs).
pub async fn get_visible_property_options_batch(
    pool: &Pool<Postgres>,
    property_definition_ids: &[Uuid],
    user_id: &MacroUserIdStr<'_>,
    team_id: Option<Uuid>,
) -> anyhow::Result<HashMap<Uuid, Vec<PropertyOption>>> {
    if property_definition_ids.is_empty() {
        return Ok(HashMap::new());
    }
    Ok(read_property_definitions_with_options(
        pool,
        team_id,
        Some(user_id),
        true,
        Some(property_definition_ids),
    )
    .await?
    .into_iter()
    .map(|row| (row.definition.id, row.property_options))
    .collect())
}

/// One definition joined with one of its options, or with none.
struct DefinitionOptionRow {
    id: Uuid,
    team_id: Option<Uuid>,
    user_id: Option<String>,
    database_id: Option<Uuid>,
    display_name: String,
    data_type: DataType,
    is_multi_select: bool,
    specific_entity_type: Option<Option<EntityType>>,
    created_at: chrono::DateTime<chrono::Utc>,
    updated_at: chrono::DateTime<chrono::Utc>,
    is_system: bool,
    option_id: Option<Uuid>,
    option_display_order: Option<i32>,
    option_number_value: Option<f64>,
    option_string_value: Option<String>,
    option_color: Option<String>,
    option_group: Option<String>,
    option_owner_user_id: Option<String>,
    option_owner_team_id: Option<Uuid>,
    option_source_option_id: Option<Uuid>,
    option_archived_at: Option<chrono::DateTime<chrono::Utc>>,
    option_created_at: Option<chrono::DateTime<chrono::Utc>>,
    option_updated_at: Option<chrono::DateTime<chrono::Utc>>,
}

async fn read_property_definitions_with_options(
    pool: &Pool<Postgres>,
    team_id: Option<Uuid>,
    user_id: Option<&MacroUserIdStr<'_>>,
    include_system: bool,
    property_definition_ids: Option<&[Uuid]>,
) -> anyhow::Result<Vec<PropertyDefinitionWithOptions>> {
    let user_id: Option<&str> = user_id.map(|u| u.as_ref());
    // Two statements, not one with an optional id filter: a prepared statement
    // shared by both shapes settles on a generic plan that scans every
    // definition even when it is asked for one id.
    let rows = match property_definition_ids {
        None => {
            sqlx::query_as!(
                DefinitionOptionRow,
                r#"
        SELECT
            pd.id,
            pd.team_id,
            pd.user_id,
            pd.database_id,
            pd.display_name,
            pd.data_type as "data_type: DataType",
            pd.is_multi_select,
            pd.specific_entity_type as "specific_entity_type: Option<EntityType>",
            pd.created_at,
            pd.updated_at,
            pd.is_system,
            po.id as "option_id?",
            po.display_order as "option_display_order?",
            po.number_value as option_number_value,
            po.string_value as option_string_value,
            po.color as option_color,
            po.option_group as option_group,
            po.owner_user_id as option_owner_user_id,
            po.owner_team_id as option_owner_team_id,
            po.source_option_id as option_source_option_id,
            po.archived_at as option_archived_at,
            po.created_at as "option_created_at?",
            po.updated_at as "option_updated_at?"
        FROM property_definitions pd
        LEFT JOIN property_options po ON pd.id = po.property_definition_id
            -- Options owned by other users and teams (other Status catalogs)
            -- are not the caller's; unowned options always pass. Matches
            -- idx_property_options_definition_owner, so the read seeks to the
            -- caller's options. A missing caller or team stays a NULL array
            -- element, which matches nothing; coalescing it would let custom
            -- plans fall back to filtering every owner's copies.
            AND COALESCE(po.owner_user_id, '') = ANY(ARRAY['', $2])
            AND COALESCE(po.owner_team_id, '00000000-0000-0000-0000-000000000000'::uuid)
                = ANY(ARRAY['00000000-0000-0000-0000-000000000000'::uuid, $1])
        WHERE
            (
                ($3 AND pd.is_system)
                OR ($1::uuid IS NOT NULL AND pd.team_id = $1)
                OR ($2::text IS NOT NULL AND pd.user_id = $2)
            )
        ORDER BY LOWER(pd.display_name), po.display_order, po.number_value, LOWER(po.string_value)
        "#,
                team_id,
                user_id,
                include_system,
            )
            .fetch_all(pool)
            .await?
        }
        Some(ids) => {
            sqlx::query_as!(
                DefinitionOptionRow,
                r#"
        SELECT
            pd.id,
            pd.team_id,
            pd.user_id,
            pd.database_id,
            pd.display_name,
            pd.data_type as "data_type: DataType",
            pd.is_multi_select,
            pd.specific_entity_type as "specific_entity_type: Option<EntityType>",
            pd.created_at,
            pd.updated_at,
            pd.is_system,
            po.id as "option_id?",
            po.display_order as "option_display_order?",
            po.number_value as option_number_value,
            po.string_value as option_string_value,
            po.color as option_color,
            po.option_group as option_group,
            po.owner_user_id as option_owner_user_id,
            po.owner_team_id as option_owner_team_id,
            po.source_option_id as option_source_option_id,
            po.archived_at as option_archived_at,
            po.created_at as "option_created_at?",
            po.updated_at as "option_updated_at?"
        FROM property_definitions pd
        LEFT JOIN property_options po ON pd.id = po.property_definition_id
            -- Options owned by other users and teams (other Status catalogs)
            -- are not the caller's; unowned options always pass. Matches
            -- idx_property_options_definition_owner, so the read seeks to the
            -- caller's options. A missing caller or team stays a NULL array
            -- element, which matches nothing; coalescing it would let custom
            -- plans fall back to filtering every owner's copies.
            AND COALESCE(po.owner_user_id, '') = ANY(ARRAY['', $2])
            AND COALESCE(po.owner_team_id, '00000000-0000-0000-0000-000000000000'::uuid)
                = ANY(ARRAY['00000000-0000-0000-0000-000000000000'::uuid, $1])
        WHERE
            pd.id = ANY($4)
            AND (
                ($3 AND pd.is_system)
                OR ($1::uuid IS NOT NULL AND pd.team_id = $1)
                OR ($2::text IS NOT NULL AND pd.user_id = $2)
            )
        ORDER BY LOWER(pd.display_name), po.display_order, po.number_value, LOWER(po.string_value)
        "#,
                team_id,
                user_id,
                include_system,
                ids,
            )
            .fetch_all(pool)
            .await?
        }
    };

    let mut property_map: HashMap<Uuid, PropertyDefinitionWithOptions> = HashMap::new();

    for row in rows {
        let owner = properties_types::PropertyOwner::from_optional_ids(
            row.team_id,
            row.user_id.clone(),
            row.database_id,
            row.is_system,
        );

        let property_def = PropertyDefinition {
            id: row.id,
            owner,
            display_name: row.display_name.clone(),
            data_type: row.data_type,
            is_multi_select: row.is_multi_select,
            specific_entity_type: row.specific_entity_type.flatten(),
            created_at: row.created_at,
            updated_at: row.updated_at,
            is_system: row.is_system,
            is_metadata: false,
        };

        let entry = property_map
            .entry(row.id)
            .or_insert_with(|| PropertyDefinitionWithOptions {
                definition: property_def,
                property_options: Vec::new(),
            });

        // Only process options if option_id is present (from LEFT JOIN)
        if let Some(option_id) = row.option_id
            && (row.data_type == DataType::SelectNumber
                || row.data_type == DataType::SelectString
                || row.data_type == DataType::Tag)
        {
            let value = match (row.option_number_value, &row.option_string_value) {
                (Some(num), None) => PropertyOptionValue::Number(num),
                (None, Some(str)) => PropertyOptionValue::String(str.clone()),
                (Some(_), Some(_)) => {
                    return Err(
                        properties_types::db::DbConversionError::PropertyOptionBothValuesSet {
                            id: option_id,
                        }
                        .into(),
                    );
                }
                (None, None) => {
                    return Err(
                        properties_types::db::DbConversionError::PropertyOptionNoValueSet {
                            id: option_id,
                        }
                        .into(),
                    );
                }
            };

            let option = PropertyOption {
                id: option_id,
                property_definition_id: row.id,
                display_order: row.option_display_order.unwrap_or(0),
                value,
                color: row.option_color,
                group: row.option_group,
                owner: option_owner_from_columns(
                    row.option_owner_user_id,
                    row.option_owner_team_id,
                ),
                source_option_id: row.option_source_option_id,
                archived: row.option_archived_at.is_some(),
                created_at: row.option_created_at.unwrap_or(row.created_at),
                updated_at: row.option_updated_at.unwrap_or(row.updated_at),
            };
            entry.property_options.push(option);
        }
    }

    let mut results: Vec<PropertyDefinitionWithOptions> = property_map.into_values().collect();

    sort_by_lowercase_name(&mut results, |d| {
        (&d.definition.display_name, d.definition.id)
    });

    Ok(results)
}

/// Creates a new property definition, atomically creating any select options
/// alongside it.
#[tracing::instrument(skip(pool, options, owner))]
pub async fn create_property_definition(
    pool: &Pool<Postgres>,
    owner: PropertyDefinitionOwner<'_>,
    display_name: &str,
    data_type: DataType,
    is_multi_select: bool,
    specific_entity_type: Option<EntityType>,
    options: Vec<PropertyOption>,
) -> anyhow::Result<CreatePropertyDefinitionOutcome> {
    let (team_id, user_id) = owner.into_ids();
    let user_id: Option<&str> = user_id.map(|u| u.as_ref());

    let id = macro_uuid::generate_uuid_v7();

    let mut tx = pool.begin().await?;

    // A unique violation aborts the transaction; dropping it rolls back.
    let row = match sqlx::query!(
        r#"
        INSERT INTO property_definitions (
            id,
            team_id,
            user_id,
            display_name,
            data_type,
            is_multi_select,
            specific_entity_type
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7)
        RETURNING
            id,
            team_id,
            user_id,
            database_id,
            display_name,
            data_type as "data_type: DataType",
            is_multi_select,
            specific_entity_type as "specific_entity_type: Option<EntityType>",
            created_at,
            updated_at
        "#,
        id,
        team_id,
        user_id,
        display_name,
        data_type as DataType,
        is_multi_select,
        specific_entity_type as Option<EntityType>
    )
    .fetch_one(&mut *tx)
    .await
    {
        Ok(row) => row,
        Err(err) if violates_unique(&err, &DEFINITION_NAME_INDEXES) => {
            return Ok(CreatePropertyDefinitionOutcome::DuplicateName);
        }
        Err(err) => return Err(err.into()),
    };

    let db_property_def = db::PropertyDefinition {
        id: row.id,
        team_id: row.team_id,
        user_id: row.user_id,
        database_id: row.database_id,
        display_name: row.display_name,
        data_type: row.data_type,
        is_multi_select: row.is_multi_select,
        specific_entity_type: row.specific_entity_type.flatten(),
        created_at: row.created_at,
        updated_at: row.updated_at,
        is_system: false, // User-created properties are never system properties
    };

    for option in options {
        match create_property_option_tx(
            &mut tx,
            db_property_def.id,
            option.display_order,
            option.value,
            option.color,
        )
        .await
        {
            Ok(()) => {}
            Err(err) if violates_unique(&err, &OPTION_VALUE_INDEXES) => {
                return Ok(CreatePropertyDefinitionOutcome::DuplicateOptionValue);
            }
            Err(err) => return Err(err.into()),
        }
    }

    tx.commit().await?;

    Ok(CreatePropertyDefinitionOutcome::Created(
        db_property_def.into(),
    ))
}

/// Creates a database-owned definition without adding it to shared property lists.
#[tracing::instrument(skip(executor), err)]
pub async fn create_database_property_definition(
    executor: impl PgExecutor<'_>,
    id: Uuid,
    database_id: Uuid,
    display_name: &str,
    data_type: DataType,
    is_multi_select: bool,
    specific_entity_type: Option<EntityType>,
) -> Result<PropertyDefinition, sqlx::Error> {
    let row = sqlx::query_as!(
        db::PropertyDefinition,
        r#"
        INSERT INTO property_definitions (
            id, database_id, display_name, data_type, is_multi_select, specific_entity_type
        )
        VALUES ($1, $2, $3, $4, $5, $6)
        RETURNING
            id, team_id, user_id, database_id, display_name,
            data_type AS "data_type: DataType",
            is_multi_select,
            specific_entity_type AS "specific_entity_type: EntityType",
            created_at, updated_at, is_system
        "#,
        id,
        database_id,
        display_name,
        data_type as DataType,
        is_multi_select,
        specific_entity_type as Option<EntityType>,
    )
    .fetch_one(executor)
    .await?;
    Ok(row.into())
}

/// A definition a user may bind as a column of `database_id`: a system one,
/// their own, one of their teams', or one the database owns. `None` for
/// anything else, which is indistinguishable from a missing definition.
#[tracing::instrument(skip(pool, user_id), err)]
pub async fn get_bindable_property_definition(
    pool: &Pool<Postgres>,
    property_definition_id: Uuid,
    user_id: &str,
    database_id: Uuid,
) -> anyhow::Result<Option<PropertyDefinition>> {
    let row = sqlx::query_as!(
        db::PropertyDefinition,
        r#"
        SELECT
            id, team_id, user_id, database_id, display_name,
            data_type AS "data_type: DataType",
            is_multi_select,
            specific_entity_type AS "specific_entity_type: EntityType",
            created_at, updated_at, is_system
        FROM property_definitions
        WHERE id = $1
          AND (
            is_system
            OR user_id = $2
            OR database_id = $3
            OR team_id IN (SELECT team_id FROM team_user WHERE user_id = $2)
          )
        "#,
        property_definition_id,
        user_id,
        database_id,
    )
    .fetch_optional(pool)
    .await?;
    Ok(row.map(PropertyDefinition::from))
}

/// The definitions among `property_definition_ids` the user owns, directly
/// or through a team they belong to; never a system or database-owned one.
#[tracing::instrument(skip(pool, user_id), err)]
pub async fn get_editable_property_definition_ids(
    pool: &Pool<Postgres>,
    property_definition_ids: &[Uuid],
    user_id: &str,
) -> anyhow::Result<Vec<Uuid>> {
    Ok(sqlx::query_scalar!(
        r#"
        SELECT id
        FROM property_definitions
        WHERE id = ANY($1)
          AND NOT is_system
          AND (
            user_id = $2
            OR team_id IN (SELECT team_id FROM team_user WHERE user_id = $2)
          )
        "#,
        property_definition_ids,
        user_id,
    )
    .fetch_all(pool)
    .await?)
}

/// Definitions by id without options, database-owned ones included.
/// Missing ids are skipped. Authorization is the caller's.
#[tracing::instrument(skip(pool), err)]
pub async fn get_property_definitions(
    pool: &Pool<Postgres>,
    property_definition_ids: &[Uuid],
) -> anyhow::Result<Vec<PropertyDefinition>> {
    if property_definition_ids.is_empty() {
        return Ok(Vec::new());
    }
    let rows = sqlx::query_as!(
        db::PropertyDefinition,
        r#"
        SELECT
            id, team_id, user_id, database_id, display_name,
            data_type AS "data_type: DataType",
            is_multi_select,
            specific_entity_type AS "specific_entity_type: EntityType",
            created_at, updated_at, is_system
        FROM property_definitions
        WHERE id = ANY($1)
        "#,
        property_definition_ids,
    )
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(PropertyDefinition::from).collect())
}

/// Definitions by id with their options, database-owned ones included.
/// Missing ids are skipped. Authorization is the caller's.
#[tracing::instrument(skip(pool), err)]
pub async fn get_property_definitions_with_options(
    pool: &Pool<Postgres>,
    property_definition_ids: &[Uuid],
) -> anyhow::Result<Vec<PropertyDefinitionWithOptions>> {
    let definitions = get_property_definitions(pool, property_definition_ids).await?;
    let mut options =
        super::property_option_queries::get_property_options_batch(pool, property_definition_ids)
            .await?;
    Ok(definitions
        .into_iter()
        .map(|definition| {
            let property_options = options.remove(&definition.id).unwrap_or_default();
            PropertyDefinitionWithOptions {
                definition,
                property_options,
            }
        })
        .collect())
}

/// Inserts a property option within an existing transaction.
pub(super) async fn create_property_option_tx(
    tx: &mut sqlx::Transaction<'_, Postgres>,
    property_definition_id: Uuid,
    display_order: i32,
    value: PropertyOptionValue,
    color: Option<String>,
) -> Result<(), sqlx::Error> {
    let id = macro_uuid::generate_uuid_v7();
    let (number_value, string_value) = value.to_db_values();

    sqlx::query!(
        r#"
        INSERT INTO property_options (
            id,
            property_definition_id,
            display_order,
            number_value,
            string_value,
            color
        )
        VALUES ($1, $2, $3, $4, $5, $6)
        "#,
        id,
        property_definition_id,
        display_order,
        number_value,
        string_value,
        color
    )
    .execute(&mut **tx)
    .await?;

    Ok(())
}

/// Display name used for the auto-provisioned tag definition.
pub const TAG_DEFINITION_DISPLAY_NAME: &str = "Tags";

/// Gets the single tag definition owned by the given owner, if it exists.
#[tracing::instrument(skip(pool, owner), err)]
pub async fn get_tag_definition(
    pool: &Pool<Postgres>,
    owner: PropertyDefinitionOwner<'_>,
) -> anyhow::Result<Option<PropertyDefinition>> {
    let (team_id, user_id) = owner.into_ids();
    let user_id: Option<&str> = user_id.map(|u| u.as_ref());

    let row = sqlx::query!(
        r#"
        SELECT
            id,
            team_id,
            user_id,
            database_id,
            display_name,
            data_type as "data_type: DataType",
            is_multi_select,
            specific_entity_type as "specific_entity_type: Option<EntityType>",
            created_at,
            updated_at,
            is_system
        FROM property_definitions
        WHERE data_type = $3
          AND (
            ($1::uuid IS NOT NULL AND team_id = $1)
            OR ($2::text IS NOT NULL AND user_id = $2)
          )
        LIMIT 1
        "#,
        team_id,
        user_id,
        DataType::Tag as DataType
    )
    .fetch_optional(pool)
    .await?;

    Ok(row.map(|row| {
        PropertyDefinition::from(db::PropertyDefinition {
            id: row.id,
            team_id: row.team_id,
            user_id: row.user_id,
            database_id: row.database_id,
            display_name: row.display_name,
            data_type: row.data_type,
            is_multi_select: row.is_multi_select,
            specific_entity_type: row.specific_entity_type.flatten(),
            created_at: row.created_at,
            updated_at: row.updated_at,
            is_system: row.is_system,
        })
    }))
}

/// Returns the owner's tag definition, creating it on first use.
///
/// Tag definitions are TAG-typed, multi-select, and unique per owner (enforced by a partial
/// unique index). A lost create race re-fetches the definition the winner just created.
#[tracing::instrument(skip(pool, owner), err)]
pub async fn get_or_create_tag_definition(
    pool: &Pool<Postgres>,
    owner: PropertyDefinitionOwner<'_>,
) -> anyhow::Result<GetOrCreateTagDefinitionResult> {
    if let Some(definition) = get_tag_definition(pool, owner).await? {
        return Ok(GetOrCreateTagDefinitionResult {
            definition,
            created: false,
        });
    }

    match create_property_definition(
        pool,
        owner,
        TAG_DEFINITION_DISPLAY_NAME,
        DataType::Tag,
        true,
        None,
        Vec::new(),
    )
    .await
    {
        Ok(CreatePropertyDefinitionOutcome::Created(definition)) => {
            Ok(GetOrCreateTagDefinitionResult {
                definition,
                created: true,
            })
        }
        // A lost race leaves the winner's definition to read back.
        outcome => match get_tag_definition(pool, owner).await? {
            Some(definition) => Ok(GetOrCreateTagDefinitionResult {
                definition,
                created: false,
            }),
            None => match outcome {
                Err(create_error) => Err(create_error),
                Ok(_) => Err(anyhow::anyhow!(
                    "tag definition create conflicted but none exists"
                )),
            },
        },
    }
}

/// Gets the tag definitions visible to a user — their own plus their teams' —
/// with options attached. Team membership is resolved in the query.
#[tracing::instrument(skip(pool, user_id))]
pub async fn get_caller_tag_definitions_with_options(
    pool: &Pool<Postgres>,
    user_id: &str,
) -> anyhow::Result<Vec<PropertyDefinitionWithOptions>> {
    let rows = sqlx::query!(
        r#"
        SELECT
            pd.id,
            pd.team_id,
            pd.user_id,
            pd.database_id,
            pd.display_name,
            pd.data_type as "data_type: DataType",
            pd.is_multi_select,
            pd.specific_entity_type as "specific_entity_type: Option<EntityType>",
            pd.created_at,
            pd.updated_at,
            pd.is_system,
            po.id as "option_id?",
            po.display_order as "option_display_order?",
            po.number_value as option_number_value,
            po.string_value as option_string_value,
            po.color as option_color,
            po.created_at as "option_created_at?",
            po.updated_at as "option_updated_at?"
        FROM property_definitions pd
        LEFT JOIN property_options po ON pd.id = po.property_definition_id
        WHERE
            pd.data_type = $2
            AND (
                pd.user_id = $1
                OR pd.team_id IN (SELECT tu.team_id FROM team_user tu WHERE tu.user_id = $1)
            )
        ORDER BY pd.user_id NULLS LAST, po.display_order, LOWER(po.string_value)
        "#,
        user_id,
        DataType::Tag as DataType
    )
    .fetch_all(pool)
    .await?;

    let mut ordered_ids: Vec<Uuid> = Vec::new();
    let mut property_map: HashMap<Uuid, PropertyDefinitionWithOptions> = HashMap::new();

    for row in rows {
        let owner = properties_types::PropertyOwner::from_optional_ids(
            row.team_id,
            row.user_id.clone(),
            row.database_id,
            row.is_system,
        );

        let property_def = PropertyDefinition {
            id: row.id,
            owner,
            display_name: row.display_name.clone(),
            data_type: row.data_type,
            is_multi_select: row.is_multi_select,
            specific_entity_type: row.specific_entity_type.flatten(),
            created_at: row.created_at,
            updated_at: row.updated_at,
            is_system: row.is_system,
            is_metadata: false,
        };

        if !property_map.contains_key(&row.id) {
            ordered_ids.push(row.id);
        }
        let entry = property_map
            .entry(row.id)
            .or_insert_with(|| PropertyDefinitionWithOptions {
                definition: property_def,
                property_options: Vec::new(),
            });

        if let Some(option_id) = row.option_id {
            let value = match (row.option_number_value, &row.option_string_value) {
                (Some(num), None) => PropertyOptionValue::Number(num),
                (None, Some(str)) => PropertyOptionValue::String(str.clone()),
                (Some(_), Some(_)) => {
                    return Err(
                        properties_types::db::DbConversionError::PropertyOptionBothValuesSet {
                            id: option_id,
                        }
                        .into(),
                    );
                }
                (None, None) => {
                    return Err(
                        properties_types::db::DbConversionError::PropertyOptionNoValueSet {
                            id: option_id,
                        }
                        .into(),
                    );
                }
            };

            entry.property_options.push(PropertyOption {
                id: option_id,
                property_definition_id: row.id,
                display_order: row.option_display_order.unwrap_or(0),
                value,
                color: row.option_color,
                group: None,
                owner: None,
                source_option_id: None,
                archived: false,
                created_at: row.option_created_at.unwrap_or(row.created_at),
                updated_at: row.option_updated_at.unwrap_or(row.updated_at),
            });
        }
    }

    Ok(ordered_ids
        .into_iter()
        .filter_map(|id| property_map.remove(&id))
        .collect())
}

/// Deletes a property definition and all associated data (cascades).
#[tracing::instrument(skip(pool))]
pub async fn delete_property_definition(
    pool: &Pool<Postgres>,
    property_definition_id: Uuid,
) -> anyhow::Result<()> {
    sqlx::query!(
        "DELETE FROM property_definitions WHERE id = $1",
        property_definition_id
    )
    .execute(pool)
    .await?;

    Ok(())
}
