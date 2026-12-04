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

#[cfg(any(test, feature = "import_copies_test_support"))]
pub mod test_support;

/// Why a copy statement failed.
#[derive(Debug, thiserror::Error)]
pub enum ImportCopyError {
    /// The database refused or failed the statement.
    #[error(transparent)]
    Database(#[from] sqlx::Error),
    /// The copy's entity registry row could not be updated.
    #[error("the entity registry row could not be updated: {0}")]
    Registry(String),
}

/// Publish `owner`'s Pending document `id` with its content at `location`:
/// mark it ready, only while it is theirs, not trashed and still Pending (or
/// Unknown, a state an older row may carry). A copy whose content failed for
/// good is never published: it keeps its failure and the caller writes a new
/// copy. Its `updatedAt` is left as created (an import's source date).
/// Returns whether it was published.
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
        SET "uploaded" = TRUE, "contentState" = $3, "contentLocation" = $4,
            "contentFailure" = NULL
        WHERE id = $1 AND owner = $2 AND "deletedAt" IS NULL
          AND "contentState" IN ('pending', 'unknown')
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

/// What [`trash_copy`] did with a copy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CopyRemoval {
    /// The copy was as the import made it, and is in its owner's trash.
    Trashed,
    /// The copy is there but not as the import made it (renamed, moved,
    /// already trashed, another owner's, saved again, or a Doc): left as it
    /// is.
    Touched,
    /// No document has the id.
    Missing,
}

/// The digest a document's version records for `bytes`
/// (`DocumentInstance.sha`, as the file creator stores it): what
/// [`trash_copy`] compares a copy's only version against.
pub fn content_sha(bytes: &[u8]) -> String {
    use sha2::Digest as _;
    format!("{:x}", sha2::Sha256::digest(bytes))
}

/// Move `owner`'s file copy `id` to their trash, as their own delete does
/// (`PgDocumentRepo::soft_delete_document`: `"deletedAt"`, the registry's
/// deleted mark, pins and history entries gone), only while it is as the
/// import made it: still named `name` and filed in `folder` (`None`: at the
/// top), not trashed, and with one version, the one created from the bytes
/// whose [`content_sha`] is `content`. Nothing else of it changes: its
/// versions, annotations, comments and stored content stay, so the owner
/// can restore it whole, and the trash's expiry purges it like any trashed
/// document. It locks the copy's pins and history entries, then the
/// document row, the order the owner's own delete writes them in, so the
/// two never deadlock: whichever goes second finds the copy trashed (and
/// this leaves it alone). Saving a file (`save_document`) adds a version
/// under the document's row lock, so a save either lands before the check
/// (and keeps the copy) or waits and saves into the trashed copy. A Doc is never trashed: its body lives in sync-service,
/// which can be edited while the row is Pending. A binary may be Ready: the
/// upload finalizer makes it so. The caller decides the copy is stale.
#[tracing::instrument(skip(transaction, owner, name, content), fields(document_id = %id), err)]
pub async fn trash_copy(
    transaction: &mut Transaction<'_, Postgres>,
    id: Uuid,
    owner: &str,
    name: &str,
    folder: Option<Uuid>,
    content: &str,
) -> Result<CopyRemoval, ImportCopyError> {
    let key = id.to_string();
    // The owner's own delete changes the pins, then the history, then the
    // document: lock in that order, so the two never wait on each other.
    sqlx::query!(
        r#"SELECT 1 AS "one!" FROM "Pin" WHERE "pinnedItemId" = $1 AND "pinnedItemType" = 'document' FOR UPDATE"#,
        key,
    )
    .fetch_all(&mut **transaction)
    .await?;
    sqlx::query!(
        r#"SELECT 1 AS "one!" FROM "UserHistory" WHERE "itemId" = $1 AND "itemType" = 'document' FOR UPDATE"#,
        key,
    )
    .fetch_all(&mut **transaction)
    .await?;
    let locked = sqlx::query_scalar!(
        r#"SELECT 1 AS "one!" FROM "Document" WHERE id = $1 FOR UPDATE"#,
        key,
    )
    .fetch_optional(&mut **transaction)
    .await?
    .is_some();
    if !locked {
        return Ok(CopyRemoval::Missing);
    }
    // A new statement under the row lock: it sees every version committed
    // before the lock was granted.
    let trashed_at = sqlx::query_scalar!(
        r#"
        UPDATE "Document" AS document SET "deletedAt" = NOW()
        WHERE document.id = $1 AND document.owner = $2 AND document."deletedAt" IS NULL
          AND document.name = $3 AND document."projectId" IS NOT DISTINCT FROM $4
          AND document."fileType" IS DISTINCT FROM 'md'
          AND NOT EXISTS (SELECT 1 FROM "DocumentBom" WHERE "documentId" = $1)
          AND (SELECT array_agg(instance.sha) FROM "DocumentInstance" AS instance
               WHERE instance."documentId" = $1) = ARRAY[$5::text]
        RETURNING NOW() AS "trashed_at!"
        "#,
        key,
        owner,
        name,
        folder.map(|folder| folder.to_string()) as Option<String>,
        content,
    )
    .fetch_optional(&mut **transaction)
    .await?;
    let Some(trashed_at) = trashed_at else {
        return Ok(CopyRemoval::Touched);
    };
    sqlx::query!(
        r#"DELETE FROM "Pin" WHERE "pinnedItemId" = $1 AND "pinnedItemType" = 'document'"#,
        key,
    )
    .execute(&mut **transaction)
    .await?;
    sqlx::query!(
        r#"DELETE FROM "UserHistory" WHERE "itemId" = $1 AND "itemType" = 'document'"#,
        key,
    )
    .execute(&mut **transaction)
    .await?;
    entity_registry_db_utils::mark_deleted(transaction, id, trashed_at)
        .await
        .map_err(|error| ImportCopyError::Registry(error.to_string()))?;
    Ok(CopyRemoval::Trashed)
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

/// Which of `ids` some document has, in no particular order.
#[tracing::instrument(skip_all, fields(ids = ids.len()), err)]
pub async fn existing(
    transaction: &mut Transaction<'_, Postgres>,
    ids: &[Uuid],
) -> Result<Vec<Uuid>, ImportCopyError> {
    let keys: Vec<String> = ids.iter().map(Uuid::to_string).collect();
    let found = sqlx::query_scalar!(
        r#"SELECT id FROM "Document" WHERE id = ANY($1::text[])"#,
        &keys,
    )
    .fetch_all(&mut **transaction)
    .await?;
    Ok(found
        .iter()
        .filter_map(|id| Uuid::parse_str(id).ok())
        .collect())
}
