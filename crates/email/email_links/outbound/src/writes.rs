//! Writes to one link's credentials and lifecycle.

use sqlx::PgPool;
use sqlx::types::Uuid;

use crate::error::EmailLinksError;

#[cfg(test)]
mod test;

/// A CRM contact population share-locks a link row for its whole transaction.
/// A health write behind one gives up after 5 s (SQLSTATE 55P03) instead of
/// holding the token fetch, and its pooled connection, until it ends; the
/// next fetch writes it again.
async fn begin_health_write(
    pool: &PgPool,
) -> Result<sqlx::Transaction<'static, sqlx::Postgres>, sqlx::Error> {
    let mut tx = pool.begin().await?;
    sqlx::query!("SET LOCAL lock_timeout = '5s'")
        .execute(&mut *tx)
        .await?;
    Ok(tx)
}

/// Re-homes a link's `fusionauth_user_id`. Used after a shared mailbox's Google grant is
/// relocated onto a dedicated FusionAuth user so token resolution follows it there.
#[tracing::instrument(skip(pool), err)]
pub(crate) async fn update_link_fusionauth_user_id(
    pool: &PgPool,
    link_id: Uuid,
    fusionauth_user_id: &str,
) -> Result<(), EmailLinksError> {
    let result = sqlx::query!(
        r#"
        UPDATE email_links
        SET fusionauth_user_id = $2, updated_at = NOW()
        WHERE id = $1
        "#,
        link_id,
        fusionauth_user_id,
    )
    .execute(pool)
    .await?;

    if result.rows_affected() == 0 {
        return Err(EmailLinksError::NotFound(link_id));
    }

    Ok(())
}

/// Marks a link as needing reauth and records when the failure was observed.
/// Returns `true` only when this call flipped the link from healthy to
/// needs-reauth, letting callers fire a one-time notification on that edge.
/// Returns `false` when it was already flagged or no such link exists.
#[tracing::instrument(skip(pool), err)]
pub(crate) async fn set_link_needs_reauth(
    pool: &PgPool,
    link_id: Uuid,
) -> Result<bool, EmailLinksError> {
    let mut tx = begin_health_write(pool).await?;
    let row = sqlx::query!(
        r#"
        WITH prev AS (
            SELECT needs_reauth FROM email_links WHERE id = $1 FOR UPDATE
        )
        UPDATE email_links e
        SET needs_reauth = true,
            last_sync_error_at = NOW(),
            updated_at = NOW()
        FROM prev
        WHERE e.id = $1
        RETURNING (NOT prev.needs_reauth) AS "did_transition!"
        "#,
        link_id,
    )
    .fetch_optional(&mut *tx)
    .await?;
    tx.commit().await?;

    Ok(matches!(row, Some(r) if r.did_transition))
}

/// Clears a link's reauth flag once its token is healthy again. A no-op when the
/// flag isn't set, so it is cheap to call on every successful token fetch.
#[tracing::instrument(skip(pool), err)]
pub(crate) async fn clear_link_needs_reauth(
    pool: &PgPool,
    link_id: Uuid,
) -> Result<(), EmailLinksError> {
    let mut tx = begin_health_write(pool).await?;
    sqlx::query!(
        r#"
        UPDATE email_links
        SET needs_reauth = false,
            last_sync_error_at = NULL,
            updated_at = NOW()
        WHERE id = $1 AND needs_reauth = true
        "#,
        link_id,
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;

    Ok(())
}

/// Marks a link as being deleted and stops its sync. A marked link never resumes syncing:
/// reconnecting the same mailbox refuses it until the purge has removed the row.
///
/// Idempotent and cheap to repeat: an already-marked link keeps its original `deleting_at`
/// and the row is not rewritten. A no-op for a missing link.
#[tracing::instrument(skip(pool), err)]
pub(crate) async fn mark_link_deleting(
    pool: &PgPool,
    link_id: Uuid,
) -> Result<(), EmailLinksError> {
    sqlx::query!(
        r#"
        UPDATE email_links
        SET deleting_at = COALESCE(deleting_at, NOW()),
            is_sync_active = false,
            updated_at = NOW()
        WHERE id = $1 AND (deleting_at IS NULL OR is_sync_active)
        "#,
        link_id
    )
    .execute(pool)
    .await?;

    Ok(())
}

/// Deletes the link once the purge has removed everything under it, in the purge's
/// transaction, and only when it is marked as being deleted. Returns the rows removed.
pub async fn delete_marked_link(
    conn: &mut sqlx::PgConnection,
    link_id: Uuid,
) -> Result<u64, EmailLinksError> {
    Ok(sqlx::query!(
        "DELETE FROM email_links WHERE id = $1 AND deleting_at IS NOT NULL",
        link_id
    )
    .execute(conn)
    .await?
    .rows_affected())
}
