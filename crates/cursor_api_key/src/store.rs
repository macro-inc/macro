//! Reading and writing the `cursor_configs` row.
//!
//! The row is a user's Cursor configuration: their encrypted API key, and the
//! model their `@cursor` sessions start on. Only ciphertext passes through
//! here — this module cannot decrypt anything and does not hold a KMS client.
//! That is deliberate: a caller that wants a usable key has to go through
//! [`crate::cipher`], which means every read of a plaintext key is an
//! IAM-gated, CloudTrail-recorded KMS call rather than a plain `SELECT`.

#[cfg(test)]
mod test;

use chrono::{DateTime, Utc};
use macro_kms::{KmsCiphertext, KmsKeyArn, SchemeVersion, SealedDirect};

/// A user's stored Cursor configuration, as the row holds it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StoredCursorConfig {
    /// The Macro user the configuration belongs to.
    pub user_id: String,
    /// The ciphertext and what is needed to decrypt it.
    pub encrypted: SealedDirect,
    /// The Cursor model id this user's sessions start on, when they have
    /// chosen one. `None` means "use the deployment's built-in default".
    pub default_model_id: Option<String>,
    /// The reasoning effort those sessions start on, as the value of
    /// [`Self::default_model_id`]'s effort parameter (e.g. `high`). `None`
    /// means the model's own default variant. Never set without a model.
    pub default_effort: Option<String>,
    /// When the key was first registered.
    pub created_at: DateTime<Utc>,
    /// When it was last replaced.
    pub updated_at: DateTime<Utc>,
}

/// Register or replace a user's key.
///
/// Replacing rather than erroring on a second write is the behaviour the
/// settings surface wants: a user pasting a new key after rotating it at Cursor
/// is updating, not conflicting. `created_at` survives the replacement so the
/// row still records when the user first connected, and the default model and
/// effort are deliberately left untouched — rotating a key must not silently reset the
/// model the user chose.
///
/// # Errors
/// If the row cannot be written — including because `user_id` is not a real
/// user, which the foreign key rejects.
pub async fn upsert_cursor_api_key(
    executor: impl sqlx::PgExecutor<'_>,
    user_id: &str,
    encrypted: &SealedDirect,
) -> anyhow::Result<StoredCursorConfig> {
    let row = sqlx::query!(
        r#"
        INSERT INTO cursor_configs (
            user_id,
            key_ciphertext,
            encryption_version,
            kms_key_id
        )
        VALUES ($1, $2, $3, $4)
        ON CONFLICT (user_id) DO UPDATE SET
            key_ciphertext       = EXCLUDED.key_ciphertext,
            encryption_version   = EXCLUDED.encryption_version,
            kms_key_id           = EXCLUDED.kms_key_id,
            updated_at           = NOW()
        RETURNING
            user_id,
            key_ciphertext AS "key_ciphertext: KmsCiphertext",
            encryption_version AS "encryption_version: SchemeVersion",
            kms_key_id AS "kms_key_id: KmsKeyArn",
            default_model_id,
            default_effort,
            created_at,
            updated_at
        "#,
        user_id,
        &encrypted.ciphertext as &KmsCiphertext,
        encrypted.version as SchemeVersion,
        &encrypted.kms_key_id as &KmsKeyArn,
    )
    .fetch_one(executor)
    .await?;

    Ok(StoredCursorConfig {
        user_id: row.user_id,
        encrypted: SealedDirect {
            ciphertext: row.key_ciphertext,
            kms_key_id: row.kms_key_id,
            version: row.encryption_version,
        },
        default_model_id: row.default_model_id,
        default_effort: row.default_effort,
        created_at: row.created_at,
        updated_at: row.updated_at,
    })
}

/// The user's configuration, or `None` if they have not registered a key.
///
/// `None` is the ordinary answer, not an error: it is what "this user has not
/// connected Cursor" looks like, and both the settings surface and the harness
/// have to handle it.
///
/// # Errors
/// If the row cannot be read.
pub async fn get_cursor_api_key(
    executor: impl sqlx::PgExecutor<'_>,
    user_id: &str,
) -> anyhow::Result<Option<StoredCursorConfig>> {
    let row = sqlx::query!(
        r#"
        SELECT
            user_id,
            key_ciphertext AS "key_ciphertext: KmsCiphertext",
            encryption_version AS "encryption_version: SchemeVersion",
            kms_key_id AS "kms_key_id: KmsKeyArn",
            default_model_id,
            default_effort,
            created_at,
            updated_at
        FROM cursor_configs
        WHERE user_id = $1
        "#,
        user_id,
    )
    .fetch_optional(executor)
    .await?;

    Ok(row.map(|row| StoredCursorConfig {
        user_id: row.user_id,
        encrypted: SealedDirect {
            ciphertext: row.key_ciphertext,
            kms_key_id: row.kms_key_id,
            version: row.encryption_version,
        },
        default_model_id: row.default_model_id,
        default_effort: row.default_effort,
        created_at: row.created_at,
        updated_at: row.updated_at,
    }))
}

/// Set (or clear, with `None`) the user's default model and its effort.
///
/// The two are written together because the effort belongs to the model:
/// Cursor offers different effort values per model, so choosing a model
/// without an effort clears the old one rather than carrying it to a model
/// that may not offer it. An effort with no model is not representable and is
/// dropped.
///
/// Returns whether a row was updated. `false` means the user has no
/// configuration row yet — i.e. has not connected Cursor — which the settings
/// surface treats as "connect first", never as an error: a model choice on a
/// row that must also hold a `NOT NULL` key is not representable, and would be
/// moot anyway since a user with no key starts no sessions.
///
/// # Errors
/// If the row cannot be updated.
pub async fn set_default_model(
    executor: impl sqlx::PgExecutor<'_>,
    user_id: &str,
    default_model_id: Option<&str>,
    default_effort: Option<&str>,
) -> anyhow::Result<bool> {
    let default_effort = default_model_id.and(default_effort);
    let result = sqlx::query!(
        r#"
        UPDATE cursor_configs
        SET default_model_id = $2,
            default_effort   = $3,
            updated_at       = NOW()
        WHERE user_id = $1
        "#,
        user_id,
        default_model_id,
        default_effort,
    )
    .execute(executor)
    .await?;
    Ok(result.rows_affected() > 0)
}

/// Forget a user's key, reporting whether there was one.
///
/// This does **not** revoke anything at Cursor — the key keeps working
/// everywhere else it is used. Any surface offering to "disconnect" has to say
/// so rather than implying otherwise.
///
/// # Errors
/// If the row cannot be deleted.
pub async fn delete_cursor_api_key(
    executor: impl sqlx::PgExecutor<'_>,
    user_id: &str,
) -> anyhow::Result<bool> {
    let result = sqlx::query!("DELETE FROM cursor_configs WHERE user_id = $1", user_id)
        .execute(executor)
        .await?;
    Ok(result.rows_affected() > 0)
}
