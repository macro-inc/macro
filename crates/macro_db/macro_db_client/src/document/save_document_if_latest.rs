//! A new version of a single-file document, stored only on top of the
//! version the writer read, so concurrent writers cannot overwrite each other.

use model_owner::Owner;
use sqlx::PgPool;

/// What became of [`save_document_if_latest`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConditionalSave {
    /// A version was recorded; its file still has to be uploaded.
    Saved {
        /// The new version's id.
        document_version_id: i64,
        /// The document's owner, which names the file's storage key.
        owner: Owner,
    },
    /// The latest version is not the expected one; nothing was recorded.
    Conflict {
        /// The latest version's id.
        latest: i64,
    },
}

/// Records a new version (`DocumentInstance`) of `document_id` if
/// `expected_version` is still its latest version.
///
/// The first statement row-locks the document, so saves of one document run
/// one after another (as [`super::save_document`]'s update of the row does).
/// The check and the insert are then one statement, which under read
/// committed reads the versions committed before the lock was granted: no
/// other save can come between them. (A single statement that also took the
/// lock would read a snapshot from before it waited for the lock and could
/// miss a version.)
///
/// The new version's `createdAt` is taken after the lock, and after the
/// latest version's, because readers order versions by it: the column's
/// default is the transaction's start time, which is older than a version
/// committed while this save waited. The document's `updatedAt` is touched
/// only once a version was recorded, so a refused save writes nothing.
#[tracing::instrument(skip(db), err)]
pub async fn save_document_if_latest(
    db: &PgPool,
    document_id: &str,
    expected_version: i64,
) -> anyhow::Result<ConditionalSave> {
    let mut transaction = db.begin().await?;
    let owner = sqlx::query_scalar!(
        r#"SELECT owner FROM "Document" WHERE id = $1 FOR UPDATE"#,
        document_id
    )
    .fetch_one(&mut *transaction)
    .await?;
    let saved = sqlx::query!(
        r#"
        WITH latest AS (
            SELECT id, "createdAt" AS created_at FROM "DocumentInstance"
            WHERE "documentId" = $1
            ORDER BY "createdAt" DESC, id DESC
            LIMIT 1
        ), inserted AS (
            INSERT INTO "DocumentInstance" ("documentId", "sha", "createdAt", "updatedAt")
            SELECT
                $1,
                '',
                GREATEST(clock_timestamp()::timestamp, latest.created_at + interval '1 millisecond'),
                GREATEST(clock_timestamp()::timestamp, latest.created_at + interval '1 millisecond')
            FROM latest WHERE latest.id = $2
            RETURNING id
        )
        SELECT
            (SELECT id FROM inserted) AS "inserted?",
            (SELECT id FROM latest) AS "latest?"
        "#,
        document_id,
        expected_version
    )
    .fetch_one(&mut *transaction)
    .await?;
    match (saved.inserted, saved.latest) {
        (Some(document_version_id), _) => {
            sqlx::query!(
                r#"UPDATE "Document" SET "updatedAt" = NOW() WHERE id = $1"#,
                document_id
            )
            .execute(&mut *transaction)
            .await?;
            transaction.commit().await?;
            Ok(ConditionalSave::Saved {
                document_version_id,
                owner: Owner::from_principal_str(&owner)?,
            })
        }
        (None, Some(latest)) => Ok(ConditionalSave::Conflict { latest }),
        (None, None) => anyhow::bail!("the document has no versions"),
    }
}

#[cfg(test)]
mod test;
