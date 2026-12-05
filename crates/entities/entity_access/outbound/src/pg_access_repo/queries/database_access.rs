//! Query for database access level.

use crate::pg_access_repo::queries::SourceIds;
#[cfg(feature = "explain_binary")]
use crate::pg_access_repo::queries::list_entity_access_grants;
use crate::sql_types::AccessLevel;
#[cfg(feature = "explain_binary")]
use entity_access_core::models::AccessGrant;
use entity_access_core::models::AccessLevel as DomainAccessLevel;
#[cfg(feature = "explain_binary")]
use entity_kind::EntityType;
use sqlx::PgPool;
use std::collections::{BTreeMap, HashMap};
use std::str::FromStr;
use uuid::Uuid;

#[cfg(test)]
mod test;

/// The highest access level `source_ids` hold on a database: its own grants,
/// Edit through edit or owner on any live form over it, so form editors
/// can read and change their responses, and View through view on a live form
/// that shares its responses. View on a form grants nothing here otherwise.
/// Databases have no share link, so there is no public-sharing arm; a team
/// share is a team-source grant like any other.
/// Both grant paths require an app entity; core storage alone is not shareable.
#[tracing::instrument(err, skip(pool, source_ids))]
pub async fn get_database_access(
    pool: &PgPool,
    database_id: &uuid::Uuid,
    source_ids: &SourceIds,
) -> Result<Option<DomainAccessLevel>, sqlx::Error> {
    if source_ids.0.is_empty() {
        return Ok(None);
    }

    let all_level_strings: Vec<Option<String>> = sqlx::query_scalar!(
        r#"
        SELECT access_level::text
        FROM entity_access
        JOIN database_entities d ON d.database_id = entity_access.entity_id
        WHERE entity_id = $1
        AND entity_type = 'database'
        AND source_id = ANY($2)

        UNION ALL

        SELECT 'edit'
        FROM forms f
        JOIN database_entities d ON d.database_id = f.database_id
        JOIN entity_access ea ON ea.entity_id = f.id AND ea.entity_type = 'form'
        WHERE f.database_id = $1
        AND f.trashed_at IS NULL
        AND ea.source_id = ANY($2)
        AND ea.access_level IN ('edit', 'owner')

        UNION ALL

        SELECT 'view'
        FROM forms f
        JOIN database_entities d ON d.database_id = f.database_id
        JOIN entity_access ea ON ea.entity_id = f.id AND ea.entity_type = 'form'
        WHERE f.database_id = $1
        AND f.trashed_at IS NULL
        AND f.responses_visible
        AND ea.source_id = ANY($2)
        AND ea.access_level = 'view'
        "#,
        database_id,
        &source_ids.0,
    )
    .fetch_all(pool)
    .await?;

    highest_access_level(&all_level_strings)
}

/// [`get_database_access`] for each of `database_ids` in one read. Databases
/// the sources reach no grant on are left out.
#[tracing::instrument(err, skip_all, fields(database_count = database_ids.len()))]
pub async fn get_databases_access(
    pool: &PgPool,
    database_ids: &[Uuid],
    source_ids: &SourceIds,
) -> Result<HashMap<Uuid, DomainAccessLevel>, sqlx::Error> {
    let mut highest: HashMap<Uuid, DomainAccessLevel> = HashMap::new();
    if database_ids.is_empty() || source_ids.0.is_empty() {
        return Ok(highest);
    }
    let rows = sqlx::query!(
        r#"
        SELECT d.database_id AS "id!", ea.access_level AS "access_level!: AccessLevel"
        FROM database_entities d
        JOIN entity_access ea ON ea.entity_id = d.database_id
        WHERE d.database_id = ANY($1)
        AND ea.entity_type = 'database'
        AND ea.source_id = ANY($2)

        UNION ALL

        SELECT f.database_id, 'edit'::"AccessLevel"
        FROM forms f
        JOIN database_entities d ON d.database_id = f.database_id
        JOIN entity_access ea ON ea.entity_id = f.id AND ea.entity_type = 'form'
        WHERE f.database_id = ANY($1)
        AND f.trashed_at IS NULL
        AND ea.source_id = ANY($2)
        AND ea.access_level IN ('edit', 'owner')

        UNION ALL

        SELECT f.database_id, 'view'::"AccessLevel"
        FROM forms f
        JOIN database_entities d ON d.database_id = f.database_id
        JOIN entity_access ea ON ea.entity_id = f.id AND ea.entity_type = 'form'
        WHERE f.database_id = ANY($1)
        AND f.trashed_at IS NULL
        AND f.responses_visible
        AND ea.source_id = ANY($2)
        AND ea.access_level = 'view'
        "#,
        database_ids,
        &source_ids.0,
    )
    .fetch_all(pool)
    .await?;
    for row in rows {
        let access_level = DomainAccessLevel::from(row.access_level);
        highest
            .entry(row.id)
            .and_modify(|level| *level = (*level).max(access_level))
            .or_insert(access_level);
    }
    Ok(highest)
}

/// The highest of a set of `access_level::text` values; an unknown level is a decode error.
pub(super) fn highest_access_level(
    levels: &[Option<String>],
) -> Result<Option<DomainAccessLevel>, sqlx::Error> {
    levels
        .iter()
        .flatten()
        .map(|level| {
            DomainAccessLevel::from_str(level).map_err(|error| sqlx::Error::Decode(error.into()))
        })
        .try_fold(None, |highest: Option<DomainAccessLevel>, level| {
            Ok(highest.max(Some(level?)))
        })
}

/// The highest access level a user has on every database their source ids
/// reach, directly, as Edit through a live form they edit, or as View through
/// a live form that shares its responses, ordered by database id. Trash is
/// the databases domain's concern: a trashed database's grants are still listed.
#[tracing::instrument(err, skip(pool, source_ids))]
pub async fn list_database_access(
    pool: &PgPool,
    source_ids: &SourceIds,
) -> Result<Vec<(Uuid, DomainAccessLevel)>, sqlx::Error> {
    if source_ids.0.is_empty() {
        return Ok(Vec::new());
    }

    let rows = sqlx::query!(
        r#"
        SELECT entity_id AS "entity_id!", access_level AS "access_level!: AccessLevel"
        FROM entity_access
        JOIN database_entities d ON d.database_id = entity_access.entity_id
        WHERE entity_type = 'database'
        AND source_id = ANY($1)

        UNION ALL

        SELECT f.database_id, 'edit'::"AccessLevel"
        FROM entity_access ea
        JOIN forms f ON f.id = ea.entity_id
        JOIN database_entities d ON d.database_id = f.database_id
        WHERE ea.entity_type = 'form'
        AND ea.source_id = ANY($1)
        AND ea.access_level IN ('edit', 'owner')
        AND f.trashed_at IS NULL

        UNION ALL

        SELECT f.database_id, 'view'::"AccessLevel"
        FROM entity_access ea
        JOIN forms f ON f.id = ea.entity_id
        JOIN database_entities d ON d.database_id = f.database_id
        WHERE ea.entity_type = 'form'
        AND ea.source_id = ANY($1)
        AND ea.access_level = 'view'
        AND f.responses_visible
        AND f.trashed_at IS NULL
        "#,
        &source_ids.0,
    )
    .fetch_all(pool)
    .await?;

    let mut highest: BTreeMap<Uuid, DomainAccessLevel> = BTreeMap::new();
    for row in rows {
        let access_level: DomainAccessLevel = row.access_level.into();
        highest
            .entry(row.entity_id)
            .and_modify(|level| *level = (*level).max(access_level))
            .or_insert(access_level);
    }
    Ok(highest.into_iter().collect())
}

/// List the grants behind a database's access: its own `entity_access` rows,
/// then a [`AccessGrant::ViaForm`] for each live form over it the caller
/// edits, in form id order.
#[cfg(feature = "explain_binary")]
#[tracing::instrument(err, skip(pool, source_ids))]
pub async fn explain_database_access(
    pool: &PgPool,
    database_id: &Uuid,
    source_ids: &SourceIds,
) -> Result<Vec<AccessGrant>, sqlx::Error> {
    let mut grants =
        list_entity_access_grants(pool, database_id, EntityType::Database, source_ids).await?;
    if source_ids.0.is_empty() {
        return Ok(grants);
    }
    let form_ids = sqlx::query_scalar!(
        r#"
        SELECT DISTINCT f.id
        FROM forms f
        JOIN database_entities d ON d.database_id = f.database_id
        JOIN entity_access ea ON ea.entity_id = f.id AND ea.entity_type = 'form'
        WHERE f.database_id = $1
        AND f.trashed_at IS NULL
        AND ea.source_id = ANY($2)
        AND (
            ea.access_level IN ('edit', 'owner')
            OR (ea.access_level = 'view' AND f.responses_visible)
        )
        ORDER BY f.id
        "#,
        database_id,
        &source_ids.0,
    )
    .fetch_all(pool)
    .await?;
    grants.extend(
        form_ids
            .into_iter()
            .map(|form_id| AccessGrant::ViaForm { form_id }),
    );
    Ok(grants)
}
