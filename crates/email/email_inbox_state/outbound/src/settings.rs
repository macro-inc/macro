//! The inbox's email settings row (`email_settings`).

use email_types::{db, service};
use sqlx::PgPool;

/// Applies a partial update to a user's settings. Fields left `None` in the
/// patch keep their existing value (COALESCE); on a fresh insert, an omitted
/// `signature_on_replies_forwards` is written as FALSE, an omitted
/// `read_receipts_enabled` as TRUE, and `signature` as NULL.
// skip `patch` — it carries the user's signature HTML, which shouldn't hit traces.
#[tracing::instrument(skip(pool, patch), err)]
pub(crate) async fn patch_settings(
    pool: &PgPool,
    patch: service::settings::SettingsPatch,
) -> Result<service::settings::Settings, sqlx::Error> {
    let result = sqlx::query_as!(
        db::settings::Settings,
        r#"
        INSERT INTO email_settings (link_id, signature_on_replies_forwards, signature, read_receipts_enabled)
        VALUES ($1, COALESCE($2, FALSE), $3, COALESCE($4, TRUE))
        ON CONFLICT (link_id)
        DO UPDATE SET
            signature_on_replies_forwards = COALESCE($2, email_settings.signature_on_replies_forwards),
            signature = COALESCE($3, email_settings.signature),
            read_receipts_enabled = COALESCE($4, email_settings.read_receipts_enabled),
            updated_at = NOW()
        RETURNING link_id, signature_on_replies_forwards, signature, read_receipts_enabled
        "#,
        patch.link_id,
        patch.signature_on_replies_forwards,
        patch.signature,
        patch.read_receipts_enabled,
    )
    .fetch_one(pool)
    .await?;

    Ok(service::settings::Settings::from(result))
}

#[cfg(test)]
mod test;
