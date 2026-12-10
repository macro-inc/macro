use email_types::service::settings::AliasSignature;
use email_types::{db, service};
use sqlx::PgPool;
use sqlx::types::Uuid;

/// The most alias signatures an inbox lists. An inbox's send-as aliases are a
/// short list; sending looks an alias up by its address, never through this.
pub const MAX_ALIAS_SIGNATURES: i64 = 100;

/// Applies a partial update to a user's settings. Fields left `None` in the
/// patch keep their existing value (COALESCE); on a fresh insert, an omitted
/// `signature_on_replies_forwards` is written as FALSE, an omitted
/// `read_receipts_enabled` as TRUE, and `signature` as NULL. Each patched
/// alias signature is stored, or removed when empty, in the same transaction.
// skip `patch` — it carries the user's signature HTML, which shouldn't hit traces.
#[tracing::instrument(skip(pool, patch), err)]
pub async fn patch_settings(
    pool: &PgPool,
    patch: service::settings::SettingsPatch,
) -> anyhow::Result<service::settings::Settings> {
    let mut tx = pool.begin().await?;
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
    .fetch_one(&mut *tx)
    .await?;

    if let Some(aliases) = patch.alias_signatures {
        let (removed, stored): (Vec<_>, Vec<_>) = aliases
            .into_iter()
            .partition(|alias| alias.signature.is_empty());
        let removed: Vec<String> = removed.into_iter().map(|a| a.email_address).collect();
        if !removed.is_empty() {
            sqlx::query!(
                "DELETE FROM email_alias_signatures WHERE link_id = $1 AND email_address = ANY($2)",
                patch.link_id,
                &removed,
            )
            .execute(&mut *tx)
            .await?;
        }
        if !stored.is_empty() {
            let (addresses, signatures): (Vec<String>, Vec<String>) = stored
                .into_iter()
                .map(|alias| (alias.email_address, alias.signature))
                .unzip();
            sqlx::query!(
                r#"
                INSERT INTO email_alias_signatures (link_id, email_address, signature)
                SELECT $1, alias.email_address, alias.signature
                FROM UNNEST($2::text[], $3::text[]) AS alias(email_address, signature)
                ON CONFLICT (link_id, email_address)
                DO UPDATE SET signature = EXCLUDED.signature, updated_at = NOW()
                "#,
                patch.link_id,
                &addresses,
                &signatures,
            )
            .execute(&mut *tx)
            .await?;
        }
    }

    let alias_signatures = fetch_alias_signatures(&mut *tx, patch.link_id).await?;
    tx.commit().await?;
    Ok(service::settings::Settings::new(result, alias_signatures))
}

/// Fetches a user's settings by link ID.
#[tracing::instrument(skip(pool), err)]
pub async fn fetch_settings(
    pool: &PgPool,
    link_id: Uuid,
) -> anyhow::Result<service::settings::Settings> {
    let result = sqlx::query_as!(
        db::settings::Settings,
        r#"
        SELECT link_id, signature_on_replies_forwards, signature, read_receipts_enabled
        FROM email_settings
        WHERE link_id = $1
        "#,
        link_id
    )
    .fetch_one(pool)
    .await?;
    let alias_signatures = fetch_alias_signatures(pool, link_id).await?;

    Ok(service::settings::Settings::new(result, alias_signatures))
}

async fn fetch_alias_signatures<'e>(
    executor: impl sqlx::PgExecutor<'e>,
    link_id: Uuid,
) -> Result<Vec<AliasSignature>, sqlx::Error> {
    sqlx::query_as!(
        AliasSignature,
        r#"
        SELECT email_address, signature
        FROM email_alias_signatures
        WHERE link_id = $1
        ORDER BY email_address
        LIMIT $2
        "#,
        link_id,
        MAX_ALIAS_SIGNATURES,
    )
    .fetch_all(executor)
    .await
}

#[cfg(test)]
mod test;
