//! The rows whose cells reference an entity, read from the reference.

use databases_types::EntityKind;
use sqlx::PgPool;

use super::PgDatabasesRepoError;
use databases_core::models::{DatabaseId, ReferencingRow, RowId, TableId};

/// Starts from each id's references in `idx_ep_database_row_references_gin`,
/// which holds only database row cells whose value is an entity reference,
/// so the cost follows the cells naming the ids rather than the size of
/// `entity_properties`. The literal `entity_type` and `type` predicates are
/// what let the partial index apply; the probe is fenced so each id probes
/// it, and the row is joined by the guarded uuid cast, never by
/// `r.id::text`, which reads every row cell of every database. The CTE stays
/// materialized so the ranking and the title lookups run on the matches only,
/// and each match finds its database by key behind its own fence.
pub(super) async fn rows_referencing(
    pool: &PgPool,
    kind: EntityKind,
    entity_ids: &[String],
    limit: u16,
) -> Result<Vec<ReferencingRow>, PgDatabasesRepoError> {
    if entity_ids.is_empty() || limit == 0 {
        return Ok(Vec::new());
    }
    // Cells spell a reference's kind as ops do: `INITIATIVE`.
    let kind = kind.name();
    // The probe follows the cells naming the ids, which no caller bounds.
    let mut transaction = pool.begin().await?;
    sqlx::query!("SET LOCAL statement_timeout = '10s'")
        .execute(&mut *transaction)
        .await?;
    let rows = sqlx::query!(
        r#"
        WITH reference AS MATERIALIZED (
            SELECT DISTINCT referenced.id AS referenced_id, r.id AS row_id, r.table_id, r.position
            FROM UNNEST($2::text[]) AS referenced(id)
            CROSS JOIN LATERAL (
                SELECT ep.entity_id, ep.property_definition_id
                FROM entity_properties ep
                WHERE ep.entity_type = 'DATABASE_ROW'
                  AND ep.values ->> 'type' = 'EntityReference'
                  AND ep.values -> 'value' @> jsonb_build_array(
                      jsonb_build_object('entity_type', $1::text, 'entity_id', referenced.id)
                  )
                OFFSET 0
            ) AS cell
            -- A row cell's entity id is its row id's canonical text; anything
            -- else names no row, and must not abort the statement.
            JOIN database_rows r
              ON r.id = (CASE
                  WHEN cell.entity_id ~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'
                  THEN cell.entity_id
              END)::uuid
            -- A definition the table no longer places is not one of its cells.
            JOIN database_columns c
              ON c.table_id = r.table_id AND c.property_definition_id = cell.property_definition_id
        ),
        ranked AS (
            SELECT reference.referenced_id, reference.row_id, reference.table_id,
                   holder.database_id, holder.database_name,
                   row_number() OVER (
                       PARTITION BY reference.referenced_id
                       ORDER BY holder.database_name, holder.table_position,
                                reference.position, reference.row_id
                   ) AS rank
            FROM reference
            -- Fenced so each match looks its database up by key: joined
            -- plainly, a generic plan with stale statistics hashed every
            -- table and read every database to find the few holding a match.
            CROSS JOIN LATERAL (
                SELECT t.database_id, t.position AS table_position, de.name AS database_name
                FROM database_tables t
                JOIN database_entities de
                  ON de.database_id = t.database_id AND de.trashed_at IS NULL
                WHERE t.id = reference.table_id
                OFFSET 0
            ) AS holder
        )
        SELECT ranked.referenced_id AS "referenced_id!", ranked.row_id AS "row_id!",
               ranked.table_id AS "table_id!", ranked.database_id AS "database_id!",
               ranked.database_name AS "database_name!",
               title_cell.values ->> 'value' AS title
        FROM ranked
        -- A row's title is its first column's text.
        LEFT JOIN LATERAL (
            SELECT tc.property_definition_id
            FROM database_columns tc
            WHERE tc.table_id = ranked.table_id
            ORDER BY tc.position, tc.id
            LIMIT 1
        ) AS title_column ON TRUE
        LEFT JOIN entity_properties title_cell
          ON title_cell.entity_id = ranked.row_id::text
         AND title_cell.entity_type = 'DATABASE_ROW'
         AND title_cell.property_definition_id = title_column.property_definition_id
         AND title_cell.values ->> 'type' = 'String'
        WHERE ranked.rank <= $3
        ORDER BY ranked.referenced_id, ranked.rank
        "#,
        kind,
        entity_ids,
        i64::from(limit),
    )
    .fetch_all(&mut *transaction)
    .await?;
    transaction.commit().await?;
    Ok(rows
        .into_iter()
        .map(|row| ReferencingRow {
            referenced_id: row.referenced_id,
            row_id: RowId::from_uuid(row.row_id),
            table_id: TableId::from_uuid(row.table_id),
            database_id: DatabaseId::from_uuid(row.database_id),
            database_name: row.database_name,
            title: row.title.filter(|title| !title.trim().is_empty()),
        })
        .collect())
}
