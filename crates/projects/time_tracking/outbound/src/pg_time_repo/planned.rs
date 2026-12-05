//! Postgres storage for planned sessions, `time_planned_session`.
//!
//! Sessions are never summed, so their writes take no task lock. Logging one
//! is an entry write: it deletes the session and inserts its entry under the
//! task's lock, then rewrites the task's Time logged, in one transaction.
//!
//! The lists read one person's rows, and a task's release reads its
//! sessions, so their cost grows with how much was planned: each runs under a
//! statement timeout.
//!
//! One session is found by its id alone and its owner compared here, never
//! in SQL: keyed on the person as well, statistics that have not seen how
//! much a person planned choose the person's index and read all of their
//! sessions to find one. A write whose returned owner is not the caller
//! returns before its commit, so it rolls back.

#[cfg(test)]
mod test;

use chrono::{DateTime, Utc};
use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};
use sqlx::{Postgres, Transaction};
use system_properties_core::model::{StatusOption, SystemPropertyKey};
use uuid::Uuid;

use crate::source::TimeEntrySource;

use super::{
    EntryRow, PgTimeTrackingError, PgTimeTrackingRepository, entries_from, insert_row,
    is_live_task, lock_task,
};
use time_tracking_core::{
    models::{LoggedTime, NewEntryRow, TimeEntry},
    planned::{
        DayRange, NewSessionRow, PlannedSession, PlannedSessionCursor, SessionRange, SessionSpan,
        earliest_start_ending_after,
    },
    ports::{
        InsertSessionOutcome, LogSessionOutcome, MoveSessionOutcome, PlannedSessionRepository,
        RemoveSessionOutcome,
    },
};

/// How a timed statement is planned.
#[derive(Clone, Copy)]
enum Plan {
    /// For the values given, as Postgres plans a statement's first runs.
    Custom,
    /// From the columns' average selectivity. A person's sessions on a task
    /// can be read through either index that leads with what the query
    /// filters on; planned for the values, statistics that have not seen
    /// how much a person planned choose the person's index and read every
    /// one of their sessions to find a task's. Averaged, the task narrows
    /// further and its index wins.
    Generic,
}

impl PgTimeTrackingRepository {
    async fn begin_timed(
        &self,
        plan: Plan,
    ) -> Result<Transaction<'static, Postgres>, PgTimeTrackingError> {
        let plan_cache_mode = match plan {
            Plan::Custom => "auto",
            Plan::Generic => "force_generic_plan",
        };
        let mut tx = self.pool.begin().await?;
        sqlx::query!(
            r#"
            SELECT set_config('statement_timeout', '5s', true) AS "statement_timeout",
                   set_config('plan_cache_mode', $1, true) AS "plan_cache_mode"
            "#,
            plan_cache_mode,
        )
        .fetch_one(&mut *tx)
        .await?;
        Ok(tx)
    }
}

struct SessionRow {
    id: Uuid,
    task_id: String,
    user_id: String,
    starts_at: DateTime<Utc>,
    ends_at: DateTime<Utc>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

impl TryFrom<SessionRow> for PlannedSession {
    type Error = PgTimeTrackingError;

    fn try_from(row: SessionRow) -> Result<Self, Self::Error> {
        let user_id = MacroUserIdStr::parse_from_str(&row.user_id)
            .map_err(|_| PgTimeTrackingError::InvalidRow(format!("session {} user id", row.id)))?
            .into_owned();
        let minutes = u16::try_from((row.ends_at - row.starts_at).num_minutes())
            .map_err(|_| PgTimeTrackingError::InvalidRow(format!("session {} length", row.id)))?;
        Ok(PlannedSession {
            id: row.id,
            task_id: row.task_id,
            user_id,
            starts_at: row.starts_at,
            ends_at: row.ends_at,
            minutes,
            created_at: row.created_at,
            updated_at: row.updated_at,
        })
    }
}

fn sessions_from(rows: Vec<SessionRow>) -> Result<Vec<PlannedSession>, PgTimeTrackingError> {
    rows.into_iter().map(PlannedSession::try_from).collect()
}

async fn session_by_id<'e, E: sqlx::PgExecutor<'e>>(
    executor: E,
    id: Uuid,
) -> Result<Option<PlannedSession>, PgTimeTrackingError> {
    sqlx::query_as!(
        SessionRow,
        r#"
        SELECT id, task_id, user_id, starts_at, ends_at, created_at, updated_at
        FROM time_planned_session
        WHERE id = $1
        "#,
        id,
    )
    .fetch_optional(executor)
    .await?
    .map(PlannedSession::try_from)
    .transpose()
}

/// The task of `user_id`'s session `id`, when it exists.
async fn session_task<'e, E: sqlx::PgExecutor<'e>>(
    executor: E,
    id: Uuid,
    user_id: &MacroUserIdStr<'_>,
) -> Result<Option<String>, PgTimeTrackingError> {
    let session = sqlx::query!(
        "SELECT task_id, user_id FROM time_planned_session WHERE id = $1",
        id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(session
        .filter(|session| session.user_id == user_id.as_ref())
        .map(|session| session.task_id))
}

impl PlannedSessionRepository for PgTimeTrackingRepository {
    type Err = PgTimeTrackingError;

    #[tracing::instrument(name = "time.read_session_row", skip(self), err)]
    async fn session(&self, id: Uuid) -> Result<Option<PlannedSession>, Self::Err> {
        session_by_id(&self.pool, id).await
    }

    #[tracing::instrument(name = "time.read_task_sessions", skip(self, user_id), err)]
    async fn task_sessions(
        &self,
        task_id: &str,
        user_id: &MacroUserIdStr<'_>,
        limit: u16,
        after: Option<PlannedSessionCursor>,
        from: Option<DateTime<Utc>>,
    ) -> Result<Vec<PlannedSession>, Self::Err> {
        let limit = i64::from(limit);
        // A session ending after `from` started at most the longest session
        // before it: the start bounds the index range, the end is tested on
        // the rows it reaches. Without `from` both bounds are null and pass.
        let earliest_start = from.map(earliest_start_ending_after);
        let mut tx = self.begin_timed(Plan::Generic).await?;
        let rows = match after {
            None => {
                sqlx::query_as!(
                    SessionRow,
                    r#"
                    SELECT id, task_id, user_id, starts_at, ends_at, created_at, updated_at
                    FROM time_planned_session
                    WHERE task_id = $1 AND user_id = $2
                      AND starts_at >= COALESCE($3::timestamptz, '-infinity')
                      AND ends_at > COALESCE($4::timestamptz, '-infinity')
                    ORDER BY starts_at, id
                    LIMIT $5
                    "#,
                    task_id,
                    user_id.as_ref(),
                    earliest_start,
                    from,
                    limit,
                )
                .fetch_all(&mut *tx)
                .await?
            }
            Some(cursor) => {
                sqlx::query_as!(
                    SessionRow,
                    r#"
                    SELECT id, task_id, user_id, starts_at, ends_at, created_at, updated_at
                    FROM time_planned_session
                    WHERE task_id = $1 AND user_id = $2
                      AND (starts_at, id) > ($3, $4)
                      AND starts_at >= COALESCE($5::timestamptz, '-infinity')
                      AND ends_at > COALESCE($6::timestamptz, '-infinity')
                    ORDER BY starts_at, id
                    LIMIT $7
                    "#,
                    task_id,
                    user_id.as_ref(),
                    cursor.starts_at,
                    cursor.id,
                    earliest_start,
                    from,
                    limit,
                )
                .fetch_all(&mut *tx)
                .await?
            }
        };
        tx.commit().await?;
        sessions_from(rows)
    }

    #[tracing::instrument(
        name = "time.read_sessions_between",
        skip(self, user_id),
        fields(rows = tracing::field::Empty),
        err
    )]
    async fn sessions_between(
        &self,
        user_id: &MacroUserIdStr<'_>,
        range: SessionRange,
        limit: u16,
    ) -> Result<Vec<PlannedSession>, Self::Err> {
        // A session overlapping the span ends after it starts, so it started
        // at most the longest session before the span: the start bounds the
        // index range and the end test runs on the index's included column.
        let mut tx = self.begin_timed(Plan::Custom).await?;
        let rows = sqlx::query_as!(
            SessionRow,
            r#"
            SELECT s.id, s.task_id, s.user_id, s.starts_at, s.ends_at, s.created_at, s.updated_at
            FROM time_planned_session s
            JOIN "Document" d ON d.id = s.task_id
            WHERE s.user_id = $1
              AND s.starts_at >= $2
              AND s.starts_at < $3
              AND s.ends_at > $4
              AND d."deletedAt" IS NULL
            ORDER BY s.starts_at, s.id
            LIMIT $5
            "#,
            user_id.as_ref(),
            range.earliest_start(),
            range.to(),
            range.from(),
            i64::from(limit),
        )
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;
        tracing::Span::current().record("rows", rows.len());
        sessions_from(rows)
    }

    #[tracing::instrument(
        name = "time.read_entries_between",
        skip(self, user_id),
        fields(rows = tracing::field::Empty),
        err
    )]
    async fn entries_between(
        &self,
        user_id: &MacroUserIdStr<'_>,
        days: DayRange,
        limit: u16,
    ) -> Result<Vec<TimeEntry>, Self::Err> {
        let mut tx = self.begin_timed(Plan::Custom).await?;
        let rows = sqlx::query_as!(
            EntryRow,
            r#"
            SELECT e.id, e.task_id, e.user_id, e.entry_date, e.minutes, e.note, e.started_at,
                   e.ended_at, e.source AS "source: TimeEntrySource", e.created_at, e.updated_at
            FROM time_entry e
            JOIN "Document" d ON d.id = e.task_id
            WHERE e.user_id = $1
              AND e.entry_date >= $2
              AND e.entry_date <= $3
              AND d."deletedAt" IS NULL
            ORDER BY e.entry_date, e.id
            LIMIT $4
            "#,
            user_id.as_ref(),
            days.from(),
            days.to(),
            i64::from(limit),
        )
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;
        tracing::Span::current().record("rows", rows.len());
        entries_from(rows)
    }

    #[tracing::instrument(
        name = "time.insert_session",
        skip_all,
        fields(task_id = %row.task_id, session_id = %row.id),
        err
    )]
    async fn insert_session(&self, row: &NewSessionRow) -> Result<InsertSessionOutcome, Self::Err> {
        let mut tx = self.begin().await?;
        if !is_live_task(&mut tx, &row.task_id).await? {
            return Ok(InsertSessionOutcome::TaskUnavailable);
        }

        let inserted = sqlx::query_as!(
            SessionRow,
            r#"
            INSERT INTO time_planned_session (id, task_id, user_id, starts_at, ends_at)
            VALUES ($1, $2, $3, $4, $5)
            ON CONFLICT (id) DO NOTHING
            RETURNING id, task_id, user_id, starts_at, ends_at, created_at, updated_at
            "#,
            row.id,
            row.task_id,
            row.user_id.as_ref(),
            row.span.starts_at(),
            row.span.ends_at(),
        )
        .fetch_optional(&mut *tx)
        .await?;
        let Some(inserted) = inserted else {
            let stored = session_by_id(&mut *tx, row.id).await?.ok_or_else(|| {
                PgTimeTrackingError::InvalidRow(format!("session {} vanished", row.id))
            })?;
            return Ok(InsertSessionOutcome::Existing(stored));
        };
        // Checked after the insert, which waits for a log deleting a session
        // under this id to commit, so that log's entry is seen here.
        let logged = sqlx::query_scalar!(
            r#"SELECT EXISTS (SELECT 1 FROM time_entry WHERE id = $1) AS "logged!""#,
            row.id,
        )
        .fetch_one(&mut *tx)
        .await?;
        if logged {
            return Ok(InsertSessionOutcome::Logged);
        }
        tx.commit().await?;
        Ok(InsertSessionOutcome::Inserted(inserted.try_into()?))
    }

    #[tracing::instrument(name = "time.move_session_row", skip(self, user_id), err)]
    async fn move_session(
        &self,
        id: Uuid,
        user_id: &MacroUserIdStr<'_>,
        span: SessionSpan,
    ) -> Result<MoveSessionOutcome, Self::Err> {
        let mut tx = self.begin().await?;
        let Some(task_id) = session_task(&mut *tx, id, user_id).await? else {
            return Ok(MoveSessionOutcome::SessionMissing);
        };
        if !is_live_task(&mut tx, &task_id).await? {
            return Ok(MoveSessionOutcome::TaskUnavailable);
        }

        let moved = sqlx::query_as!(
            SessionRow,
            r#"
            UPDATE time_planned_session
            SET starts_at = $2, ends_at = $3, updated_at = now()
            WHERE id = $1
            RETURNING id, task_id, user_id, starts_at, ends_at, created_at, updated_at
            "#,
            id,
            span.starts_at(),
            span.ends_at(),
        )
        .fetch_optional(&mut *tx)
        .await?;
        let Some(moved) = moved.filter(|moved| moved.user_id == user_id.as_ref()) else {
            return Ok(MoveSessionOutcome::SessionMissing);
        };
        tx.commit().await?;
        Ok(MoveSessionOutcome::Moved(moved.try_into()?))
    }

    #[tracing::instrument(name = "time.remove_session_row", skip(self, user_id), err)]
    async fn remove_session(
        &self,
        id: Uuid,
        user_id: &MacroUserIdStr<'_>,
    ) -> Result<RemoveSessionOutcome, Self::Err> {
        let mut tx = self.begin().await?;
        let Some(task_id) = session_task(&mut *tx, id, user_id).await? else {
            return Ok(RemoveSessionOutcome::SessionMissing);
        };
        if !is_live_task(&mut tx, &task_id).await? {
            return Ok(RemoveSessionOutcome::TaskUnavailable);
        }

        let removed_from = sqlx::query_scalar!(
            "DELETE FROM time_planned_session WHERE id = $1 RETURNING user_id",
            id,
        )
        .fetch_optional(&mut *tx)
        .await?;
        if removed_from.as_deref() != Some(user_id.as_ref()) {
            return Ok(RemoveSessionOutcome::SessionMissing);
        }
        tx.commit().await?;
        Ok(RemoveSessionOutcome::Removed)
    }

    #[tracing::instrument(
        name = "time.log_session_row",
        skip_all,
        fields(task_id = %session.task_id, session_id = %session.id),
        err
    )]
    async fn log_session(
        &self,
        session: &PlannedSession,
        row: &NewEntryRow,
    ) -> Result<LogSessionOutcome, Self::Err> {
        let mut tx = self.begin().await?;
        if !is_live_task(&mut tx, &session.task_id).await? {
            return Ok(LogSessionOutcome::TaskUnavailable);
        }

        lock_task(&mut tx, &session.task_id).await?;
        let removed_from = sqlx::query_scalar!(
            r#"
            DELETE FROM time_planned_session
            WHERE id = $1 AND updated_at = $2
            RETURNING user_id
            "#,
            session.id,
            session.updated_at,
        )
        .fetch_optional(&mut *tx)
        .await?;
        if removed_from.as_deref() != Some(session.user_id.as_ref()) {
            let still_there = session_task(&mut *tx, session.id, &session.user_id).await?;
            return Ok(match still_there {
                Some(_) => LogSessionOutcome::Changed,
                None => LogSessionOutcome::SessionMissing,
            });
        }

        let Some(entry) = insert_row(&mut tx, row).await? else {
            return Ok(LogSessionOutcome::IdTaken);
        };
        let total_minutes = self.rewrite_total(&mut tx, &session.task_id).await?;
        tx.commit().await?;
        Ok(LogSessionOutcome::Logged(LoggedTime {
            entry,
            total_minutes,
        }))
    }

    #[tracing::instrument(
        name = "time.release_session_rows",
        skip(self),
        fields(still_closed = tracing::field::Empty, released = tracing::field::Empty),
        err
    )]
    async fn release_sessions(
        &self,
        task_id: &str,
        after: DateTime<Utc>,
    ) -> Result<Vec<MacroUserIdStr<'static>>, Self::Err> {
        let mut tx = self.begin_timed(Plan::Custom).await?;
        // A stop locks its timer, then deletes the timer's session; the
        // delete below locks sessions, then clears their timers' links.
        // Locking the task's timers first gives both the same order, so a
        // stop committing meanwhile waits instead of deadlocking.
        sqlx::query_scalar!(
            "SELECT user_id FROM time_timer WHERE task_id = $1 FOR UPDATE",
            task_id,
        )
        .fetch_all(&mut *tx)
        .await?;
        // A close event read late (the consumer behind, or reading it again
        // after a restart) must not take sessions planned after the task was
        // reopened, nor ones already under way when it closed again. So the
        // release happens only while Status is closed, counts from that
        // Status's last change, and holds the row until it commits.
        let closed_since = sqlx::query_scalar!(
            r#"
            SELECT updated_at
            FROM entity_properties
            WHERE entity_id = $1
              AND entity_type = 'TASK'
              AND property_definition_id = $2
              AND values->'value' ?| $3::text[]
            FOR SHARE
            "#,
            task_id,
            SystemPropertyKey::STATUS_UUID,
            &[
                StatusOption::COMPLETED_UUID.to_string(),
                StatusOption::CANCELED_UUID.to_string(),
            ],
        )
        .fetch_optional(&mut *tx)
        .await?;
        let current = tracing::Span::current();
        current.record("still_closed", closed_since.is_some());
        let Some(closed_since) = closed_since else {
            tx.commit().await?;
            current.record("released", 0);
            return Ok(Vec::new());
        };
        let owners = sqlx::query_scalar!(
            "DELETE FROM time_planned_session WHERE task_id = $1 AND starts_at > $2 RETURNING user_id",
            task_id,
            after.max(closed_since),
        )
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;
        current.record("released", owners.len());
        let mut people = owners;
        people.sort_unstable();
        people.dedup();
        people
            .into_iter()
            .map(|person| {
                MacroUserIdStr::parse_from_str(&person)
                    .map(|person| person.into_owned())
                    .map_err(|_| {
                        PgTimeTrackingError::InvalidRow("released session user id".to_owned())
                    })
            })
            .collect()
    }
}
