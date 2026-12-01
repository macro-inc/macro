//! `crm_import_requests`: the receipts of another CRM's import create
//! requests (see [`crate::domain::import_requests`]), shared by the companies
//! and pipelines repositories. Every read and write is by primary key
//! `(team_id, request_id)`.

use crate::domain::import_requests::{ImportMark, ImportReceipt, ImportRecordKind, ImportRequest};
use uuid::Uuid;

/// A receipt as stored, before its kind is parsed.
struct StoredReceipt {
    kind: String,
    record_id: Uuid,
    made: bool,
    completed: bool,
}

impl StoredReceipt {
    fn receipt(self) -> sqlx::Result<ImportReceipt> {
        Ok(ImportReceipt {
            kind: self
                .kind
                .parse::<ImportRecordKind>()
                .map_err(|error| sqlx::Error::Decode(Box::new(error)))?,
            record_id: self.record_id,
            made: self.made,
            completed: self.completed,
        })
    }
}

/// Reserve `request` for a record of `kind` with a new record id, or read the
/// receipt it was reserved with before.
pub(crate) async fn reserve(
    pool: &sqlx::PgPool,
    request: &ImportRequest,
    kind: ImportRecordKind,
) -> sqlx::Result<ImportReceipt> {
    // A concurrent first reserve that commits while this one waits on the
    // conflict is in neither half of the statement's snapshot; the read
    // after it sees it.
    match try_reserve(pool, request, kind).await? {
        Some(stored) => stored.receipt(),
        None => read(pool, request).await?.ok_or(sqlx::Error::RowNotFound),
    }
}

async fn try_reserve(
    executor: impl sqlx::PgExecutor<'_>,
    request: &ImportRequest,
    kind: ImportRecordKind,
) -> sqlx::Result<Option<StoredReceipt>> {
    sqlx::query_as!(
        StoredReceipt,
        r#"
        WITH reserved AS (
            INSERT INTO crm_import_requests (team_id, request_id, kind, record_id)
            VALUES ($1, $2, $3, $4)
            ON CONFLICT (team_id, request_id) DO NOTHING
            RETURNING kind, record_id, made_at, completed_at
        )
        SELECT kind AS "kind!", record_id AS "record_id!",
               made_at IS NOT NULL AS "made!", completed_at IS NOT NULL AS "completed!"
        FROM reserved
        UNION ALL
        SELECT kind, record_id, made_at IS NOT NULL, completed_at IS NOT NULL
        FROM crm_import_requests
        WHERE team_id = $1 AND request_id = $2
        LIMIT 1
        "#,
        request.team_id,
        request.id,
        kind.as_ref(),
        Uuid::now_v7(),
    )
    .fetch_optional(executor)
    .await
}

/// The receipt `request` was reserved with, if it was; its stored kind is
/// returned as is.
pub(crate) async fn read(
    executor: impl sqlx::PgExecutor<'_>,
    request: &ImportRequest,
) -> sqlx::Result<Option<ImportReceipt>> {
    let stored = sqlx::query_as!(
        StoredReceipt,
        r#"
        SELECT kind, record_id, made_at IS NOT NULL AS "made!", completed_at IS NOT NULL AS "completed!"
        FROM crm_import_requests
        WHERE team_id = $1 AND request_id = $2
        "#,
        request.team_id,
        request.id,
    )
    .fetch_optional(executor)
    .await?;
    stored.map(StoredReceipt::receipt).transpose()
}

/// Stamp `import`'s receipt in the transaction that makes its record: made
/// now, and completed when that finishes the create. `false` when the request
/// was never reserved.
pub(crate) async fn mark(
    executor: impl sqlx::PgExecutor<'_>,
    import: &ImportMark,
) -> sqlx::Result<bool> {
    let marked = sqlx::query!(
        r#"
        UPDATE crm_import_requests
        SET made_at = COALESCE(made_at, now()),
            completed_at = CASE WHEN $3 THEN COALESCE(completed_at, now()) ELSE completed_at END
        WHERE team_id = $1 AND request_id = $2
        "#,
        import.request.team_id,
        import.request.id,
        import.completed,
    )
    .execute(executor)
    .await?;
    Ok(marked.rows_affected() == 1)
}
