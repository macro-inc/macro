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

/// What [`delete_copy`] did with a copy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CopyRemoval {
    /// The copy was as the import made it, and is gone.
    Deleted,
    /// The copy is there but not provably as the import made it (renamed,
    /// moved, trashed, another owner's, saved again, or a Doc): kept.
    Touched,
    /// No document has the id.
    Missing,
}

/// The digest a document's version records for `bytes`
/// (`DocumentInstance.sha`, as the file creator stores it): what
/// [`delete_copy`] compares a copy's only version against.
pub fn content_sha(bytes: &[u8]) -> String {
    use sha2::Digest as _;
    format!("{:x}", sha2::Sha256::digest(bytes))
}

/// Delete `owner`'s file copy `id`, and its entity registry row, only while
/// it is provably as the import made it: still named `name` and filed in
/// `folder` (`None`: at the top), not trashed, and with one version, the one
/// created from the bytes whose [`content_sha`] is `content`. Saving a file
/// (an editor's save, `save_document`) adds a version under the document's
/// row lock, which this takes first, so a save either lands before the
/// check (and keeps the copy) or waits and finds the copy gone. A Doc is
/// never deleted: its body lives in sync-service, which can be edited while
/// the row is Pending, and nothing here can prove it was not. A binary may
/// be Ready: the upload finalizer makes it so. The caller decides the copy
/// is stale.
#[tracing::instrument(skip(transaction, owner, name, content), fields(document_id = %id), err)]
pub async fn delete_copy(
    transaction: &mut Transaction<'_, Postgres>,
    id: Uuid,
    owner: &str,
    name: &str,
    folder: Option<Uuid>,
    content: &str,
) -> Result<CopyRemoval, ImportCopyError> {
    let key = id.to_string();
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
    let deleted = sqlx::query!(
        r#"
        DELETE FROM "Document" AS document
        WHERE document.id = $1 AND document.owner = $2 AND document."deletedAt" IS NULL
          AND document.name = $3 AND document."projectId" IS NOT DISTINCT FROM $4
          AND document."fileType" IS DISTINCT FROM 'md'
          AND NOT EXISTS (SELECT 1 FROM "DocumentBom" WHERE "documentId" = $1)
          AND (SELECT array_agg(instance.sha) FROM "DocumentInstance" AS instance
               WHERE instance."documentId" = $1) = ARRAY[$5::text]
        "#,
        key,
        owner,
        name,
        folder.map(|folder| folder.to_string()) as Option<String>,
        content,
    )
    .execute(&mut **transaction)
    .await?
    .rows_affected()
        == 1;
    if deleted {
        entity_registry_db_utils::delete_entity(transaction, id)
            .await
            .map_err(|error| ImportCopyError::Registry(error.to_string()))?;
        return Ok(CopyRemoval::Deleted);
    }
    Ok(CopyRemoval::Touched)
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
