//! `crm_import_requests`: the receipts of another CRM's import create
//! requests (see [`crm_core::import_requests`]), shared by the companies
//! and pipelines repositories. Every read and write is by primary key
//! `(team_id, request_id)`.

use crm_core::import_requests::{ImportMark, ImportReceipt, ImportRecordKind, ImportRequest};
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
/// receipt it was reserved with before; `None` once the request's team is
/// gone (deleted before the reservation, or after it with its receipts).
pub(crate) async fn reserve(
    pool: &sqlx::PgPool,
    request: &ImportRequest,
    kind: ImportRecordKind,
) -> sqlx::Result<Option<ImportReceipt>> {
    // A concurrent first reserve that commits while this one waits on the
    // conflict is in neither half of the statement's snapshot; the read
    // after it sees it.
    match try_reserve(pool, request, kind).await {
        Ok(Some(stored)) => stored.receipt().map(Some),
        Ok(None) => read(pool, request).await,
        // The team is the table's only foreign key.
        Err(sqlx::Error::Database(error)) if error.is_foreign_key_violation() => Ok(None),
        Err(error) => Err(error),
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

/// The receipt `request` was reserved with, locked until `executor`'s
/// transaction ends, so a write deciding on it cannot race another.
pub(crate) async fn read_for_update(
    executor: impl sqlx::PgExecutor<'_>,
    request: &ImportRequest,
) -> sqlx::Result<Option<ImportReceipt>> {
    let stored = sqlx::query_as!(
        StoredReceipt,
        r#"
        SELECT kind, record_id, made_at IS NOT NULL AS "made!", completed_at IS NOT NULL AS "completed!"
        FROM crm_import_requests
        WHERE team_id = $1 AND request_id = $2
        FOR UPDATE
        "#,
        request.team_id,
        request.id,
    )
    .fetch_optional(executor)
    .await?;
    stored.map(StoredReceipt::receipt).transpose()
}

/// A member's current team, CRM access, and archive privilege under a `FOR SHARE` lock.
pub(crate) struct LockedMembership {
    pub(crate) team_id: Uuid,
    pub(crate) crm_allowed: bool,
    pub(crate) archive_allowed: bool,
}

/// What the import's member is now (including archive role), read with a share
/// lock held until the caller's transaction ends, so a membership removal, role
/// demotion, or CRM access change waits for the write instead of slipping past
/// its check.
pub(crate) async fn lock_member_roles(
    executor: impl sqlx::PgExecutor<'_>,
    user_id: &str,
) -> sqlx::Result<Vec<LockedMembership>> {
    let rows = sqlx::query!(
        r#"
        SELECT team_id,
               (crm_access OR team_role <> 'member') AS "crm_allowed!",
               (team_role <> 'member') AS "archive_allowed!"
        FROM team_user
        WHERE user_id = $1
        FOR SHARE
        "#,
        user_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| LockedMembership {
            team_id: row.team_id,
            crm_allowed: row.crm_allowed,
            archive_allowed: row.archive_allowed,
        })
        .collect())
}

/// What the import's member is now, read with a share lock held until the
/// caller's transaction ends, so a membership removal or CRM access change
/// waits for the write instead of slipping past its check. Taken after the
/// write's domain and record locks: a shared member lock after a domain lock
/// is allowed (only exclusive member locks may not follow one).
pub(crate) async fn lock_member(
    executor: impl sqlx::PgExecutor<'_>,
    user_id: &str,
) -> sqlx::Result<Vec<(Uuid, bool)>> {
    Ok(lock_member_roles(executor, user_id)
        .await?
        .into_iter()
        .map(|row| (row.team_id, row.crm_allowed))
        .collect())
}

/// Stamp `import`'s receipt in the transaction that makes its record: made
/// now, and completed when that finishes the create. Only the first stamp of
/// the reserved record takes: `false` when another write made it first (or
/// the request was never reserved for that record), so this one must roll
/// back.
pub(crate) async fn mark(
    executor: impl sqlx::PgExecutor<'_>,
    import: &ImportMark,
) -> sqlx::Result<bool> {
    let marked = sqlx::query!(
        r#"
        UPDATE crm_import_requests
        SET made_at = now(),
            completed_at = CASE WHEN $4 THEN now() END
        WHERE team_id = $1 AND request_id = $2 AND record_id = $3 AND made_at IS NULL
        "#,
        import.request.team_id,
        import.request.id,
        import.record_id,
        import.completed,
    )
    .execute(executor)
    .await?;
    Ok(marked.rows_affected() == 1)
}

/// Finish a made contact's create, once its further addresses were added.
/// `false` when the request has no made, unfinished contact receipt for
/// `record_id`.
pub(crate) async fn complete_contact(
    executor: impl sqlx::PgExecutor<'_>,
    request: &ImportRequest,
    record_id: Uuid,
) -> sqlx::Result<bool> {
    let completed = sqlx::query!(
        r#"
        UPDATE crm_import_requests
        SET completed_at = now()
        WHERE team_id = $1 AND request_id = $2 AND record_id = $3
          AND kind = 'contact' AND made_at IS NOT NULL AND completed_at IS NULL
        "#,
        request.team_id,
        request.id,
        record_id,
    )
    .execute(executor)
    .await?;
    Ok(completed.rows_affected() == 1)
}
