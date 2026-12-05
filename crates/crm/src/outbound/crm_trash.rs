//! The CRM Trash's expiry, for the deleted-item poller.

use chrono::{DateTime, Utc};

/// Delete removals whose time in the Trash is over, oldest first, at most
/// `limit` per call; their copies of the removed records go with them.
/// Returns how many removals went.
#[tracing::instrument(name = "crm.trash.purge", skip(pool), fields(purged = tracing::field::Empty), err)]
pub async fn purge_expired_removals(
    pool: &sqlx::PgPool,
    now: DateTime<Utc>,
    limit: i64,
) -> Result<u64, sqlx::Error> {
    let purged = sqlx::query!(
        r#"DELETE FROM crm_record_removals WHERE id IN (
               SELECT id FROM crm_record_removals WHERE purge_after <= $1
               ORDER BY purge_after LIMIT $2)"#,
        now,
        limit,
    )
    .execute(pool)
    .await?
    .rows_affected();
    tracing::Span::current().record("purged", purged);
    Ok(purged)
}
