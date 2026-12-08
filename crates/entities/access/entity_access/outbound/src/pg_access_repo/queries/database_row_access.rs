//! Query for database row access level.

use crate::pg_access_repo::queries::SourceIds;
use crate::sql_types::AccessLevel;
#[cfg(feature = "explain_binary")]
use entity_access_core::models::AccessGrant;
use entity_access_core::models::AccessLevel as DomainAccessLevel;
use sqlx::PgPool;
use std::collections::HashMap;
use uuid::Uuid;

#[cfg(test)]
mod test;

/// The highest access level `source_ids` hold on a database row: a row has
/// no grants of its own, so this is its database's access, including Edit
/// through a live form over that database, View through a live form that
/// shares its responses, and the database's live artifact's grants (see
/// `get_database_access`).
#[tracing::instrument(err, skip(pool, source_ids))]
pub async fn get_database_row_access(
    pool: &PgPool,
    row_id: &Uuid,
    source_ids: &SourceIds,
) -> Result<Option<DomainAccessLevel>, sqlx::Error> {
    if source_ids.0.is_empty() {
        return Ok(None);
    }

    let all_level_strings: Vec<Option<String>> = sqlx::query_scalar!(
        r#"
        SELECT ea.access_level::text
        FROM database_rows r
        JOIN database_tables t ON t.id = r.table_id
        JOIN database_entities d ON d.database_id = t.database_id
        JOIN entity_access ea ON ea.entity_id = d.database_id
        WHERE r.id = $1
        AND ea.entity_type = 'database'
        AND ea.source_id = ANY($2)

        UNION ALL

        SELECT 'edit'
        FROM database_rows r
        JOIN database_tables t ON t.id = r.table_id
        JOIN forms f ON f.database_id = t.database_id
        JOIN database_entities d ON d.database_id = f.database_id
        JOIN entity_access ea ON ea.entity_id = f.id AND ea.entity_type = 'form'
        WHERE r.id = $1
        AND f.trashed_at IS NULL
        AND ea.source_id = ANY($2)
        AND ea.access_level IN ('edit', 'owner')

        UNION ALL

        SELECT 'view'
        FROM database_rows r
        JOIN database_tables t ON t.id = r.table_id
        JOIN forms f ON f.database_id = t.database_id
        JOIN database_entities d ON d.database_id = f.database_id
        JOIN entity_access ea ON ea.entity_id = f.id AND ea.entity_type = 'form'
        WHERE r.id = $1
        AND f.trashed_at IS NULL
        AND f.responses_visible
        AND ea.source_id = ANY($2)
        AND ea.access_level = 'view'

        UNION ALL

        SELECT CASE WHEN ea.access_level IN ('edit', 'owner') THEN 'edit' ELSE 'view' END
        FROM database_rows r
        JOIN database_tables t ON t.id = r.table_id
        JOIN artifacts a ON a.database_id = t.database_id
        JOIN database_entities d ON d.database_id = a.database_id
        JOIN "Document" doc ON doc.id = a.document_id
        JOIN entity_access ea ON ea.entity_id::text = a.document_id AND ea.entity_type = 'document'
        WHERE r.id = $1
        AND doc."deletedAt" IS NULL
        AND ea.source_id = ANY($2)
        "#,
        row_id,
        &source_ids.0,
    )
    .fetch_all(pool)
    .await?;

    super::database_access::highest_access_level(&all_level_strings)
}

/// Highest database grant for each requested row, using the caller's shared
/// sources, including Edit through a live form over the row's database, View
/// through a live form that shares its responses, and the database's live
/// artifact's grants.
#[tracing::instrument(err, skip_all, fields(row_count = row_ids.len()))]
pub async fn get_database_rows_access(
    pool: &PgPool,
    row_ids: &[Uuid],
    source_ids: &SourceIds,
) -> Result<HashMap<Uuid, DomainAccessLevel>, sqlx::Error> {
    let mut highest: HashMap<Uuid, DomainAccessLevel> = HashMap::new();
    if row_ids.is_empty() || source_ids.0.is_empty() {
        return Ok(highest);
    }
    let mut tx = Box::pin(pool.begin()).await?;
    sqlx::query!("SET LOCAL statement_timeout = '15s'")
        .execute(&mut *tx)
        .await?;
    let rows = sqlx::query!(
        r#"
        SELECT r.id AS "id!", ea.access_level AS "access_level!: AccessLevel"
        FROM database_rows r
        JOIN database_tables t ON t.id = r.table_id
        JOIN database_entities d ON d.database_id = t.database_id
        JOIN entity_access ea ON ea.entity_id = d.database_id
        WHERE r.id = ANY($1)
        AND ea.entity_type = 'database'
        AND ea.source_id = ANY($2)

        UNION ALL

        SELECT r.id, 'edit'::"AccessLevel"
        FROM database_rows r
        JOIN database_tables t ON t.id = r.table_id
        JOIN forms f ON f.database_id = t.database_id
        JOIN database_entities d ON d.database_id = f.database_id
        JOIN entity_access ea ON ea.entity_id = f.id AND ea.entity_type = 'form'
        WHERE r.id = ANY($1)
        AND f.trashed_at IS NULL
        AND ea.source_id = ANY($2)
        AND ea.access_level IN ('edit', 'owner')

        UNION ALL

        SELECT r.id, 'view'::"AccessLevel"
        FROM database_rows r
        JOIN database_tables t ON t.id = r.table_id
        JOIN forms f ON f.database_id = t.database_id
        JOIN database_entities d ON d.database_id = f.database_id
        JOIN entity_access ea ON ea.entity_id = f.id AND ea.entity_type = 'form'
        WHERE r.id = ANY($1)
        AND f.trashed_at IS NULL
        AND f.responses_visible
        AND ea.source_id = ANY($2)
        AND ea.access_level = 'view'

        UNION ALL

        SELECT r.id,
            CASE WHEN ea.access_level IN ('edit', 'owner') THEN 'edit' ELSE 'view' END::"AccessLevel"
        FROM database_rows r
        JOIN database_tables t ON t.id = r.table_id
        JOIN artifacts a ON a.database_id = t.database_id
        JOIN database_entities d ON d.database_id = a.database_id
        JOIN "Document" doc ON doc.id = a.document_id
        CROSS JOIN LATERAL (
            SELECT ea.access_level
            FROM entity_access ea
            WHERE ea.entity_id::text = a.document_id
            AND ea.entity_type = 'document'
            AND ea.source_id = ANY($2)
            -- Keep grant lookups bounded by the requested rows.
            OFFSET 0
        ) ea
        WHERE r.id = ANY($1)
        AND doc."deletedAt" IS NULL
        "#,
        row_ids,
        &source_ids.0,
    )
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    for row in rows {
        let access_level: DomainAccessLevel = row.access_level.into();
        highest
            .entry(row.id)
            .and_modify(|level| *level = (*level).max(access_level))
            .or_insert(access_level);
    }
    Ok(highest)
}

/// The database a row's table belongs to.
#[tracing::instrument(err, skip(pool))]
pub async fn get_database_row_database(
    pool: &PgPool,
    row_id: &Uuid,
) -> Result<Option<Uuid>, sqlx::Error> {
    sqlx::query_scalar!(
        r#"
        SELECT t.database_id
        FROM database_rows r
        JOIN database_tables t ON t.id = r.table_id
        JOIN database_entities d ON d.database_id = t.database_id
        WHERE r.id = $1
        "#,
        row_id,
    )
    .fetch_optional(pool)
    .await
}

/// List the grants behind a database row's access: those of its database.
#[cfg(feature = "explain_binary")]
#[tracing::instrument(err, skip(pool, source_ids))]
pub async fn explain_database_row_access(
    pool: &PgPool,
    row_id: &Uuid,
    source_ids: &SourceIds,
) -> Result<Vec<AccessGrant>, sqlx::Error> {
    let Some(database_id) = get_database_row_database(pool, row_id).await? else {
        return Ok(vec![]);
    };
    super::database_access::explain_database_access(pool, &database_id, source_ids).await
}
