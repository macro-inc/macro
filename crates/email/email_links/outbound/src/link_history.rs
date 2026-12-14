//! `email_links_history`: which mailboxes were connected, kept after they go.

use doppleganger::Mirror;
use sqlx::PgPool;
use sqlx::types::Uuid;

use crate::error::EmailLinksError;
use crate::types::DbUserProvider;

#[tracing::instrument(skip(pool, email_address), err)]
pub(crate) async fn insert_email_link_history(
    pool: &PgPool,
    link_id: Uuid,
    fusionauth_user_id: &str,
    email_address: &str,
    provider: email_types::service::link::UserProvider,
) -> Result<(), EmailLinksError> {
    let id = macro_uuid::generate_uuid_v7();
    let db_provider = DbUserProvider::mirror(provider);

    sqlx::query!(
        r#"
        INSERT INTO email_links_history (id, link_id, fusionauth_user_id, email_address, provider, created_at)
        VALUES ($1, $2, $3, $4, $5, NOW())
        "#,
        id,
        link_id,
        fusionauth_user_id,
        email_address,
        db_provider as _,
    )
    .execute(pool)
    .await?;

    Ok(())
}

#[tracing::instrument(skip(pool), err)]
pub(crate) async fn set_deleted_at(
    pool: &PgPool,
    link_id: Uuid,
    deletion_reason: &str,
) -> Result<(), EmailLinksError> {
    sqlx::query!(
        r#"
        UPDATE email_links_history
        SET deleted_at = NOW(),
            deletion_reason = $2
        WHERE link_id = $1
          AND deleted_at IS NULL
        "#,
        link_id,
        deletion_reason,
    )
    .execute(pool)
    .await?;

    Ok(())
}
