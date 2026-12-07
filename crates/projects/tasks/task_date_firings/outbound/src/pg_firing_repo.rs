//! The schedule in `task_date_firings`.

use std::str::FromStr as _;

use chrono::{DateTime, Utc};
use rootcause::Report;
use sqlx::PgPool;
use uuid::Uuid;

use task_date_firings_core::models::{ClaimedFiring, ScheduledDate, TaskDate, TaskDateKind};
use task_date_firings_core::ports::FiringRepo;

#[cfg(test)]
mod test;

/// [`FiringRepo`] over MacroDB.
#[derive(Debug, Clone)]
pub struct PgFiringRepo {
    pool: PgPool,
}

impl PgFiringRepo {
    /// A repository on `pool`.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

struct ClaimedRow {
    task_id: Uuid,
    date_kind: String,
    minutes_before: i32,
    date_at: DateTime<Utc>,
    has_time: bool,
    set_at: DateTime<Utc>,
    wake_at: DateTime<Utc>,
    retry: bool,
}

impl ClaimedRow {
    fn claimed(self, claim: Uuid) -> Result<ClaimedFiring, Report> {
        Ok(ClaimedFiring {
            task_id: self.task_id,
            kind: TaskDateKind::from_str(&self.date_kind)
                .map_err(|_| rootcause::report!("unknown task date kind in task_date_firings"))?,
            minutes_before: u32::try_from(self.minutes_before)
                .map_err(|_| rootcause::report!("negative minutes_before in task_date_firings"))?,
            date: TaskDate::new(self.date_at, self.has_time),
            set_at: self.set_at,
            wake_at: self.wake_at,
            retry: self.retry,
            claim,
        })
    }
}

fn minutes(firing: &ClaimedFiring) -> Result<i32, Report> {
    i32::try_from(firing.minutes_before)
        .map_err(|_| rootcause::report!("minutes_before out of range"))
}

impl FiringRepo for PgFiringRepo {
    #[tracing::instrument(err, skip_all)]
    async fn upsert(&self, date: &ScheduledDate) -> Result<bool, Report> {
        let written = sqlx::query_scalar!(
            r#"
            INSERT INTO task_date_firings (task_id, date_kind, date_at, has_time, set_at, wake_at)
            VALUES ($1, $2, $3, $4, $5, $6)
            ON CONFLICT (task_id, date_kind, minutes_before) DO UPDATE
            SET date_at = EXCLUDED.date_at,
                has_time = EXCLUDED.has_time,
                set_at = EXCLUDED.set_at,
                wake_at = EXCLUDED.wake_at,
                claim_token = NULL,
                claimed_at = NULL
            WHERE task_date_firings.set_at < EXCLUDED.set_at
            RETURNING true AS "written!"
            "#,
            date.task_id,
            date.kind.as_ref(),
            date.date.at(),
            date.date.has_time(),
            date.set_at,
            date.date.wake_at(),
        )
        .fetch_optional(&self.pool)
        .await?;
        Ok(written.is_some())
    }

    #[tracing::instrument(err, skip_all)]
    async fn remove(
        &self,
        task_id: Uuid,
        kind: TaskDateKind,
        set_before: DateTime<Utc>,
    ) -> Result<(), Report> {
        sqlx::query!(
            r#"
            DELETE FROM task_date_firings
            WHERE task_id = $1
              AND date_kind = $2
              AND set_at <= $3
            "#,
            task_id,
            kind.as_ref(),
            set_before,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    #[tracing::instrument(err, skip_all)]
    async fn recheck(
        &self,
        task_id: Uuid,
        kind: Option<TaskDateKind>,
        now: DateTime<Utc>,
    ) -> Result<(), Report> {
        sqlx::query!(
            r#"
            UPDATE task_date_firings
            SET wake_at = $3
            WHERE task_id = $1
              AND ($2::text IS NULL OR date_kind = $2)
              AND wake_at > $3
            "#,
            task_id,
            kind.as_ref().map(AsRef::<str>::as_ref),
            now,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    #[tracing::instrument(err, skip_all, fields(claimed = tracing::field::Empty))]
    async fn claim_due(
        &self,
        now: DateTime<Utc>,
        limit: u16,
        lease_expired_before: DateTime<Utc>,
    ) -> Result<Vec<ClaimedFiring>, Report> {
        let claim = Uuid::now_v7();
        // SKIP LOCKED lets every instance sweep at once without two claiming
        // the same row; the claim columns keep it theirs after the commit. A
        // claim still on the row is one no write released: a retry.
        let rows = sqlx::query_as!(
            ClaimedRow,
            r#"
            UPDATE task_date_firings AS firing
            SET claim_token = $1,
                claimed_at = $2
            FROM (
                SELECT task_id, date_kind, minutes_before, claimed_at
                FROM task_date_firings
                WHERE wake_at <= $2
                  AND (claimed_at IS NULL OR claimed_at < $3)
                ORDER BY wake_at
                LIMIT $4
                FOR UPDATE SKIP LOCKED
            ) AS due
            WHERE firing.task_id = due.task_id
              AND firing.date_kind = due.date_kind
              AND firing.minutes_before = due.minutes_before
            RETURNING firing.task_id, firing.date_kind, firing.minutes_before,
                      firing.date_at, firing.has_time, firing.set_at, firing.wake_at,
                      due.claimed_at IS NOT NULL AS "retry!"
            "#,
            claim,
            now,
            lease_expired_before,
            i64::from(limit),
        )
        .fetch_all(&self.pool)
        .await?;
        tracing::Span::current().record("claimed", rows.len());
        rows.into_iter().map(|row| row.claimed(claim)).collect()
    }

    #[tracing::instrument(err, skip_all)]
    async fn reschedule(
        &self,
        firing: &ClaimedFiring,
        date: TaskDate,
        set_at: DateTime<Utc>,
        wake_at: DateTime<Utc>,
    ) -> Result<(), Report> {
        sqlx::query!(
            r#"
            UPDATE task_date_firings
            SET date_at = $5,
                has_time = $6,
                set_at = $7,
                wake_at = $8,
                claim_token = NULL,
                claimed_at = NULL
            WHERE task_id = $1
              AND date_kind = $2
              AND minutes_before = $3
              AND claim_token = $4
            "#,
            firing.task_id,
            firing.kind.as_ref(),
            minutes(firing)?,
            firing.claim,
            date.at(),
            date.has_time(),
            set_at,
            wake_at,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    #[tracing::instrument(err, skip_all)]
    async fn hold(&self, firing: &ClaimedFiring, claimed_at: DateTime<Utc>) -> Result<(), Report> {
        sqlx::query!(
            r#"
            UPDATE task_date_firings
            SET claimed_at = $5
            WHERE task_id = $1
              AND date_kind = $2
              AND minutes_before = $3
              AND claim_token = $4
            "#,
            firing.task_id,
            firing.kind.as_ref(),
            minutes(firing)?,
            firing.claim,
            claimed_at,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    #[tracing::instrument(err, skip_all)]
    async fn pin(&self, firing: &ClaimedFiring, wake_at: DateTime<Utc>) -> Result<bool, Report> {
        let pinned = sqlx::query!(
            r#"
            UPDATE task_date_firings
            SET wake_at = $5
            WHERE task_id = $1
              AND date_kind = $2
              AND minutes_before = $3
              AND claim_token = $4
            "#,
            firing.task_id,
            firing.kind.as_ref(),
            minutes(firing)?,
            firing.claim,
            wake_at,
        )
        .execute(&self.pool)
        .await?;
        Ok(pinned.rows_affected() == 1)
    }

    #[tracing::instrument(err, skip_all)]
    async fn finish(&self, firing: &ClaimedFiring) -> Result<(), Report> {
        sqlx::query!(
            r#"
            DELETE FROM task_date_firings
            WHERE task_id = $1
              AND date_kind = $2
              AND minutes_before = $3
              AND claim_token = $4
            "#,
            firing.task_id,
            firing.kind.as_ref(),
            minutes(firing)?,
            firing.claim,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    #[tracing::instrument(err, skip_all)]
    async fn next_wake(&self) -> Result<Option<DateTime<Utc>>, Report> {
        Ok(sqlx::query_scalar!(
            r#"
            SELECT wake_at
            FROM task_date_firings
            WHERE claim_token IS NULL
            ORDER BY wake_at
            LIMIT 1
            "#
        )
        .fetch_optional(&self.pool)
        .await?)
    }
}
