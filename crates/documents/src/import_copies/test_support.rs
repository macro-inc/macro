//! Document rows for other crates' tests of an import's copies: what the
//! importer's own creator would leave, and how a test reads them back,
//! without those crates writing the documents table themselves.

use sqlx::PgPool;
use uuid::Uuid;

/// A document row as a test reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CopyRow {
    /// Its owner.
    pub owner: String,
    /// Whether it is in the trash.
    pub trashed: bool,
    /// Whether its content is ready (published).
    pub ready: bool,
}

/// Insert `owner`'s Pending document `id`, as an import's pending create does.
pub async fn insert_pending(
    pool: &PgPool,
    id: Uuid,
    name: &str,
    owner: &str,
    file_type: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"INSERT INTO "Document" (id, name, owner, "fileType", "contentState") VALUES ($1, $2, $3, $4, 'pending')"#,
        id.to_string(),
        name,
        owner,
        file_type,
    )
    .execute(pool)
    .await?;
    Ok(())
}

/// Document `id` as it is now; `None` when no document has the id.
pub async fn read(pool: &PgPool, id: Uuid) -> Result<Option<CopyRow>, sqlx::Error> {
    Ok(sqlx::query!(
        r#"SELECT owner, "deletedAt" IS NOT NULL AS "trashed!", "contentState" AS "state?" FROM "Document" WHERE id = $1"#,
        id.to_string(),
    )
    .fetch_optional(pool)
    .await?
    .map(|row| CopyRow {
        owner: row.owner,
        trashed: row.trashed,
        ready: row.state.as_deref() == Some("ready"),
    }))
}

/// Remove document `id`'s row, as a creator's cleanup after a failed create
/// would, leaving whatever content was stored under it.
pub async fn remove_row(pool: &PgPool, id: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query!(r#"DELETE FROM "Document" WHERE id = $1"#, id.to_string())
        .execute(pool)
        .await?;
    Ok(())
}

/// Mark document `id` Ready with its content in object storage, as the
/// upload finalizer does when an object lands under its ordinary key.
pub async fn finalize_upload(pool: &PgPool, id: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"UPDATE "Document" SET uploaded = TRUE, "contentState" = 'ready', "contentLocation" = 'object_storage' WHERE id = $1"#,
        id.to_string(),
    )
    .execute(pool)
    .await?;
    Ok(())
}
