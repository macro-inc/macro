//! Cross-database row search over a pre-authorized set of database ids.

use sqlx::PgPool;

use super::{PgDatabasesRepoError, uuids};
use databases_core::models::{DatabaseId, DatabaseRowSearchHit, RowId, TableId};

/// Hard cap on tables inspected per search request so a viewer with many
/// databases stays within bounded work.
const MAX_ACCESSIBLE_TABLES: i64 = 200;

/// Minimum per-definition candidate cap during title substring search.
const MIN_CANDIDATES_PER_DEFINITION: i64 = 200;

struct RowSearchRecord {
    row_id: uuid::Uuid,
    table_id: uuid::Uuid,
    database_id: uuid::Uuid,
    title: Option<String>,
    table_name: String,
    database_name: String,
    database_appearance: Option<sqlx::types::Json<entity_kind::EntityAppearance>>,
    updated_at: chrono::DateTime<chrono::Utc>,
}

impl From<RowSearchRecord> for DatabaseRowSearchHit {
    fn from(row: RowSearchRecord) -> Self {
        Self {
            row_id: RowId::from_uuid(row.row_id),
            table_id: TableId::from_uuid(row.table_id),
            database_id: DatabaseId::from_uuid(row.database_id),
            title: row.title.filter(|title| !title.trim().is_empty()),
            table_name: row.table_name,
            database_name: row.database_name,
            database_appearance: row.database_appearance.map(|value| value.0),
            updated_at: row.updated_at,
        }
    }
}

/// Escape LIKE metacharacters (`\`, `%`, `_`) so user input matches literally.
fn escape_like_pattern(query: &str) -> String {
    let mut pattern = String::with_capacity(query.len() + 2);
    pattern.push('%');
    for ch in query.chars() {
        if matches!(ch, '\\' | '%' | '_') {
            pattern.push('\\');
        }
        pattern.push(ch);
    }
    pattern.push('%');
    pattern
}

/// Search rows across live databases in `database_ids` inside a read-only
/// transaction with a 5 s statement timeout.
pub(super) async fn search_rows(
    pool: &PgPool,
    database_ids: &[DatabaseId],
    query: &str,
    limit: u16,
) -> Result<Vec<DatabaseRowSearchHit>, PgDatabasesRepoError> {
    if database_ids.is_empty() || limit == 0 {
        return Ok(Vec::new());
    }

    let db_ids = uuids(database_ids);
    let trimmed = query.trim();
    let limit_i64 = i64::from(limit);

    let mut tx = pool.begin().await?;
    sqlx::query!("SET TRANSACTION READ ONLY")
        .execute(&mut *tx)
        .await?;
    sqlx::query!("SET LOCAL statement_timeout = '5s'")
        .execute(&mut *tx)
        .await?;

    let rows = if trimmed.is_empty() {
        sqlx::query_as!(
            RowSearchRecord,
            r#"
            WITH accessible_tables AS MATERIALIZED (
                SELECT t.id AS table_id,
                       t.database_id,
                       t.name AS table_name,
                       de.name AS database_name,
                       de.appearance AS database_appearance
                FROM database_entities de
                JOIN database_tables t ON t.database_id = de.database_id
                WHERE de.database_id = ANY($1)
                  AND de.trashed_at IS NULL
                ORDER BY de.updated_at DESC, t.position, t.id
                LIMIT $3
            ),
            recent_rows AS MATERIALIZED (
                SELECT at.table_id,
                       at.database_id,
                       at.table_name,
                       at.database_name,
                       at.database_appearance,
                       r.id AS row_id,
                       r.updated_at
                FROM accessible_tables at
                CROSS JOIN LATERAL (
                    SELECT r.id, r.updated_at
                    FROM database_rows r
                    WHERE r.table_id = at.table_id
                    ORDER BY r.updated_at DESC, r.id DESC
                    LIMIT $2
                ) r
                ORDER BY r.updated_at DESC, r.id DESC
                LIMIT $2
            )
            SELECT rr.row_id AS "row_id!",
                   rr.table_id AS "table_id!",
                   rr.database_id AS "database_id!",
                   title_cell.values ->> 'value' AS title,
                   rr.table_name AS "table_name!",
                   rr.database_name AS "database_name!",
                   rr.database_appearance AS "database_appearance: _",
                   rr.updated_at AS "updated_at!"
            FROM recent_rows rr
            LEFT JOIN LATERAL (
                SELECT tc.property_definition_id
                FROM database_columns tc
                WHERE tc.table_id = rr.table_id
                ORDER BY tc.position, tc.id
                LIMIT 1
            ) AS title_column ON TRUE
            LEFT JOIN entity_properties title_cell
              ON title_cell.entity_id = rr.row_id::text
             AND title_cell.entity_type = 'DATABASE_ROW'
             AND title_cell.property_definition_id = title_column.property_definition_id
             AND title_cell.values ->> 'type' = 'String'
            ORDER BY rr.updated_at DESC, rr.row_id DESC
            "#,
            &db_ids,
            limit_i64,
            MAX_ACCESSIBLE_TABLES,
        )
        .fetch_all(&mut *tx)
        .await?
    } else {
        let pattern = escape_like_pattern(trimmed);
        let per_def_limit = limit_i64
            .saturating_mul(4)
            .max(MIN_CANDIDATES_PER_DEFINITION);

        sqlx::query_as!(
            RowSearchRecord,
            r#"
            WITH accessible_tables AS MATERIALIZED (
                SELECT t.id AS table_id,
                       t.database_id,
                       t.name AS table_name,
                       de.name AS database_name,
                       de.appearance AS database_appearance,
                       title_column.property_definition_id AS title_definition_id
                FROM database_entities de
                JOIN database_tables t ON t.database_id = de.database_id
                JOIN LATERAL (
                    SELECT tc.property_definition_id
                    FROM database_columns tc
                    WHERE tc.table_id = t.id
                    ORDER BY tc.position, tc.id
                    LIMIT 1
                ) AS title_column ON TRUE
                WHERE de.database_id = ANY($1)
                  AND de.trashed_at IS NULL
                ORDER BY de.updated_at DESC, t.position, t.id
                LIMIT $5
            ),
            title_definitions AS MATERIALIZED (
                SELECT DISTINCT title_definition_id
                FROM accessible_tables
            ),
            matched_cells AS MATERIALIZED (
                SELECT cell.entity_id,
                       td.title_definition_id,
                       cell.title
                FROM title_definitions td
                CROSS JOIN LATERAL (
                    SELECT ep.entity_id,
                           ep.values ->> 'value' AS title
                    FROM entity_properties ep
                    WHERE ep.entity_type = 'DATABASE_ROW'
                      AND (ep.values ->> 'type') = 'String'
                      AND ep.property_definition_id = td.title_definition_id
                      AND (ep.values ->> 'value') ILIKE $2 ESCAPE '\'
                    LIMIT $3
                ) AS cell
            )
            SELECT r.id AS "row_id!",
                   at.table_id AS "table_id!",
                   at.database_id AS "database_id!",
                   mc.title AS title,
                   at.table_name AS "table_name!",
                   at.database_name AS "database_name!",
                   at.database_appearance AS "database_appearance: _",
                   r.updated_at AS "updated_at!"
            FROM matched_cells mc
            JOIN database_rows r
              ON r.id = (CASE
                  WHEN mc.entity_id ~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'
                  THEN mc.entity_id
              END)::uuid
            JOIN accessible_tables at
              ON at.table_id = r.table_id
             AND at.title_definition_id = mc.title_definition_id
            ORDER BY r.updated_at DESC, r.id DESC
            LIMIT $4
            "#,
            &db_ids,
            pattern,
            per_def_limit,
            limit_i64,
            MAX_ACCESSIBLE_TABLES,
        )
        .fetch_all(&mut *tx)
        .await?
    };

    tx.commit().await?;
    Ok(rows.into_iter().map(DatabaseRowSearchHit::from).collect())
}

#[cfg(test)]
mod unit_tests {
    use super::escape_like_pattern;

    #[test]
    fn escapes_like_wildcards_and_backslashes() {
        assert_eq!(escape_like_pattern("plain"), "%plain%");
        assert_eq!(escape_like_pattern("100%"), r"%100\%%");
        assert_eq!(escape_like_pattern("foo_bar"), r"%foo\_bar%");
        assert_eq!(escape_like_pattern(r"a\b%c_d"), r"%a\\b\%c\_d%");
    }
}
