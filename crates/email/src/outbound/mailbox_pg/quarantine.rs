use super::*;

#[derive(Clone, Copy, strum::AsRefStr)]
#[strum(serialize_all = "snake_case")]
pub(super) enum QuarantineReason {
    ProbeBudget,
    ProbeAccounting,
    MissingDisposition,
}

#[derive(Clone, Copy, strum::AsRefStr)]
#[strum(serialize_all = "snake_case")]
pub(super) enum QuarantinedWork {
    Commands,
    Drafts,
    Projection,
}

pub(super) async fn record_quarantine(
    tx: &mut sqlx::PgConnection,
    work: QuarantinedWork,
    work_id: Uuid,
    link_id: Uuid,
    reason: QuarantineReason,
) -> Result<(), MailboxError> {
    sqlx::query!(
        r#"
        INSERT INTO email_mailbox_work_quarantine (work,work_id,link_id,reason,cleanup_at)
        VALUES ($1,$2,$3,$4,CASE WHEN $1='commands' THEN now() END)
        ON CONFLICT (work,work_id) DO NOTHING
        "#,
        work.as_ref(),
        work_id,
        link_id,
        reason.as_ref(),
    )
    .execute(tx)
    .await
    .map_err(db_error)?;
    Ok(())
}

/// Longest wait between attempts at work this binary cannot decode.
const DECODE_RETRY_CAP_SECONDS: i64 = 3600;
/// First wait after a decode failure; it doubles per failure up to the cap.
const DECODE_RETRY_FIRST_SECONDS: i64 = 300;

/// The wait before the next attempt at work that failed to decode `deferrals`
/// times before this one.
pub(super) fn decode_retry_seconds(previous_deferrals: i32) -> i64 {
    let doublings = u32::try_from(previous_deferrals.clamp(0, 4)).unwrap_or(0);
    (DECODE_RETRY_FIRST_SECONDS << doublings).min(DECODE_RETRY_CAP_SECONDS)
}

/// The decode-deferral backlog after recording one more deferral.
pub(super) struct DecodeDeferral {
    pub deferrals: i32,
    pub backlog: i64,
    pub oldest_seconds: i64,
}

/// How many times this work already failed to decode.
pub(super) async fn previous_decode_deferrals(
    tx: &mut sqlx::PgConnection,
    work: QuarantinedWork,
    work_id: Uuid,
) -> Result<i32, MailboxError> {
    let deferrals = sqlx::query_scalar!(
        r#"
        SELECT
            deferrals
        FROM
            email_mailbox_work_decode_deferrals
        WHERE
            work = $1
            AND work_id = $2
        "#,
        work.as_ref(),
        work_id,
    )
    .fetch_optional(tx)
    .await
    .map_err(db_error)?;
    Ok(deferrals.unwrap_or(0))
}

/// Count a decode failure of work left unchanged for a binary that can read
/// it, and read the whole backlog for the claim's span.
pub(super) async fn record_decode_deferral(
    tx: &mut sqlx::PgConnection,
    work: QuarantinedWork,
    work_id: Uuid,
    link_id: Uuid,
) -> Result<DecodeDeferral, MailboxError> {
    let row = sqlx::query!(
        r#"
        WITH recorded AS (
            INSERT INTO email_mailbox_work_decode_deferrals (work, work_id, link_id)
            VALUES ($1, $2, $3)
            ON CONFLICT (work, work_id)
            DO UPDATE SET
                deferrals = email_mailbox_work_decode_deferrals.deferrals + 1,
                last_deferred_at = now()
            RETURNING
                deferrals,
                first_deferred_at
        ),
        others AS (
            SELECT
                count(*) AS backlog,
                min(first_deferred_at) AS oldest
            FROM
                email_mailbox_work_decode_deferrals
            WHERE
                NOT (work = $1 AND work_id = $2)
        )
        SELECT
            r.deferrals AS "deferrals!",
            o.backlog + 1 AS "backlog!",
            floor(extract(epoch FROM now() - LEAST(r.first_deferred_at, o.oldest)))::bigint AS "oldest_seconds!"
        FROM
            recorded r,
            others o
        "#,
        work.as_ref(),
        work_id,
        link_id,
    )
    .fetch_one(tx)
    .await
    .map_err(db_error)?;
    Ok(DecodeDeferral {
        deferrals: row.deferrals,
        backlog: row.backlog,
        oldest_seconds: row.oldest_seconds,
    })
}

/// Work that decoded after earlier failures leaves the backlog.
pub(super) async fn clear_decode_deferral(
    tx: &mut sqlx::PgConnection,
    work: QuarantinedWork,
    work_id: Uuid,
) -> Result<(), MailboxError> {
    sqlx::query!(
        r#"
        DELETE FROM email_mailbox_work_decode_deferrals
        WHERE work = $1
            AND work_id = $2
        "#,
        work.as_ref(),
        work_id,
    )
    .execute(tx)
    .await
    .map_err(db_error)?;
    Ok(())
}
