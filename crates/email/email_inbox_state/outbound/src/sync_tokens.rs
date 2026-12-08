//! The inbox's contacts sync tokens (`email_sync_tokens`).

use email_types::{db, service};
use sqlx::PgPool;
use sqlx::types::Uuid;

/// fetches the contacts sync tokens for a given link id
#[tracing::instrument(skip(pool), err)]
pub(crate) async fn get_sync_tokens_by_link_id(
    pool: &PgPool,
    link_id: Uuid,
) -> Result<Option<service::sync_token::SyncTokens>, sqlx::Error> {
    let db_sync_tokens: Option<db::sync_token::SyncTokens> = sqlx::query_as!(
        db::sync_token::SyncTokens,
        r#"
        SELECT link_id, contacts_sync_token, other_contacts_sync_token
        FROM email_sync_tokens
        WHERE link_id = $1
        "#,
        link_id
    )
    .fetch_optional(pool)
    .await?;

    Ok(db_sync_tokens.map(Into::into))
}

/// Inserts or updates the sync tokens for a given link id
#[tracing::instrument(skip_all, fields(link_id = %sync_tokens.link_id), err)]
pub(crate) async fn insert_sync_tokens(
    pool: &PgPool,
    sync_tokens: service::sync_token::SyncTokens,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        INSERT INTO email_sync_tokens (link_id, contacts_sync_token, other_contacts_sync_token)
        VALUES ($1, $2, $3)
        ON CONFLICT (link_id)
        DO UPDATE SET
            contacts_sync_token = $2,
            other_contacts_sync_token = $3
        "#,
        sync_tokens.link_id,
        sync_tokens.contacts_sync_token,
        sync_tokens.other_contacts_sync_token
    )
    .execute(pool)
    .await?;

    Ok(())
}
