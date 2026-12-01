//! Statements an import runs on its own Pending document copies inside the
//! import's transaction, so publishing a copy (or removing one it replaced)
//! commits together with the import's ledger change. The caller holds its
//! own locks first (the import locks its run, then its ledger row), so these
//! statements are always the last lock taken. Each takes the caller's open
//! transaction, the way `entity_access_db_utils` does.

use sqlx::{Postgres, Transaction};
use uuid::Uuid;

use crate::domain::content::{DocumentContent, DocumentContentLocation};

#[cfg(test)]
mod test;

#[cfg(feature = "import_copies_test_support")]
pub mod test_support;

/// Why a copy statement failed.
#[derive(Debug, thiserror::Error)]
pub enum ImportCopyError {
    /// The database refused or failed the statement.
    #[error(transparent)]
    Database(#[from] sqlx::Error),
    /// The removed document's entity registry row could not be removed.
    #[error("the entity registry row could not be removed: {0}")]
    Registry(String),
}

/// Publish `owner`'s Pending document `id` with its content at `location`:
/// mark it ready, only while it is theirs, not trashed and not ready yet.
/// Its `updatedAt` is left as created (an import's source date). Returns
/// whether it was published.
#[tracing::instrument(skip(transaction, owner), fields(document_id = %id), err)]
pub async fn publish_pending(
    transaction: &mut Transaction<'_, Postgres>,
    id: Uuid,
    owner: &str,
    location: DocumentContentLocation,
) -> Result<bool, ImportCopyError> {
    let content = DocumentContent::ready(location);
    let published = sqlx::query!(
        r#"
        UPDATE "Document"
        SET "uploaded" = TRUE, "contentState" = $3, "contentLocation" = $4
        WHERE id = $1 AND owner = $2 AND "deletedAt" IS NULL
          AND "contentState" IS DISTINCT FROM 'ready'
        "#,
        id.to_string(),
        owner,
        content.state_db_value(),
        content.location_db_value(),
    )
    .execute(&mut **transaction)
    .await?
    .rows_affected()
        == 1;
    Ok(published)
}

/// Whether `owner`'s document `id` is ready and not trashed, holding it
/// (`FOR SHARE`) until the caller's transaction ends.
#[tracing::instrument(skip(transaction, owner), fields(document_id = %id), err)]
pub async fn hold_ready(
    transaction: &mut Transaction<'_, Postgres>,
    id: Uuid,
    owner: &str,
) -> Result<bool, ImportCopyError> {
    let ready = sqlx::query_scalar!(
        r#"
        SELECT 1 AS "one!" FROM "Document"
        WHERE id = $1 AND owner = $2 AND "deletedAt" IS NULL AND "contentState" = 'ready'
        FOR SHARE
        "#,
        id.to_string(),
        owner,
    )
    .fetch_optional(&mut **transaction)
    .await?
    .is_some();
    Ok(ready)
}

/// Delete `owner`'s copy `id`, and its entity registry row, while it is
/// theirs and not trashed, whether Pending or Ready (an upload finalizer can
/// make a stale copy Ready). The caller decides it is a stale copy. Returns
/// whether it was deleted.
#[tracing::instrument(skip(transaction, owner), fields(document_id = %id), err)]
pub async fn delete_copy(
    transaction: &mut Transaction<'_, Postgres>,
    id: Uuid,
    owner: &str,
) -> Result<bool, ImportCopyError> {
    let deleted = sqlx::query!(
        r#"
        DELETE FROM "Document"
        WHERE id = $1 AND owner = $2 AND "deletedAt" IS NULL
        "#,
        id.to_string(),
        owner,
    )
    .execute(&mut **transaction)
    .await?
    .rows_affected()
        == 1;
    if deleted {
        entity_registry_db_utils::delete_entity(transaction, id)
            .await
            .map_err(|error| ImportCopyError::Registry(error.to_string()))?;
    }
    Ok(deleted)
}

/// Whether any document has id `id`.
#[tracing::instrument(skip(transaction), fields(document_id = %id), err)]
pub async fn exists(
    transaction: &mut Transaction<'_, Postgres>,
    id: Uuid,
) -> Result<bool, ImportCopyError> {
    Ok(sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM "Document" WHERE id = $1) AS "exists!""#,
        id.to_string(),
    )
    .fetch_one(&mut **transaction)
    .await?)
}
