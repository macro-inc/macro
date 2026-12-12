//! Whether an index a read walks is ready, for reads a deploy can run ahead
//! of the migration that builds their index.

use sqlx::PgPool;

/// Whether `index` exists and is valid and ready. A concurrent build that
/// failed leaves it invalid; one still running leaves it not ready.
#[tracing::instrument(skip(pool), err)]
pub async fn index_ready(pool: &PgPool, index: &str) -> anyhow::Result<bool> {
    let ready = sqlx::query_scalar!(
        r#"
        SELECT COALESCE(
            (SELECT i.indisvalid AND i.indisready
             FROM pg_index i
             WHERE i.indexrelid = to_regclass($1)),
            FALSE
        ) AS "ready!"
        "#,
        index,
    )
    .fetch_one(pool)
    .await?;
    Ok(ready)
}
