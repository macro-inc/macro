//! The wake ledger in Postgres: `teammate_wake`, `teammate_wake_segment` and
//! `teammate_standing_task`.
//!
//! Settling a teammate holds `pg_advisory_xact_lock` on the teammate, so two
//! workers never settle the same wakes; the segment table's exclusion
//! constraint keeps a teammate's segments from overlapping whatever happens.

#[cfg(test)]
mod test;

use chrono::{DateTime, NaiveDate, Utc};
use chrono_tz::Tz;
use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};
use sqlx::PgPool;
use uuid::Uuid;

use crate::domain::{
    models::{
        PendingSegment, Segment, SegmentTask, Stretch, WAKE_IDLE_CLOSE, Wake, WakeId, WakeStamp,
    },
    ports::{FinishOutcome, StampOutcome, WakeLedger},
    settle::{SettleInput, Settled, settle},
};

/// Errors of the Postgres wake ledger.
#[derive(Debug, thiserror::Error)]
pub enum PgWakeLedgerError {
    /// A query failed.
    #[error("wake ledger query failed: {0}")]
    Database(#[from] sqlx::Error),
    /// A stored row breaks the domain's types.
    #[error("invalid stored wake row: {0}")]
    InvalidRow(String),
}

/// Postgres implementation of [`WakeLedger`].
#[derive(Clone)]
pub struct PgWakeLedger {
    pool: PgPool,
}

impl PgWakeLedger {
    /// A ledger over the primary pool.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

fn agent_id(raw: &str) -> Result<MacroUserIdStr<'static>, PgWakeLedgerError> {
    MacroUserIdStr::parse_from_str(raw)
        .map(CowLike::into_owned)
        .map_err(|_| PgWakeLedgerError::InvalidRow("a stored agent id doesn't parse".to_string()))
}

fn zone(name: Option<String>) -> Option<Tz> {
    name.and_then(|name| name.parse().ok())
}

struct WakeRow {
    id: Uuid,
    task_id: Option<String>,
    time_zone: Option<String>,
    first_seen_at: DateTime<Utc>,
    last_seen_at: DateTime<Utc>,
    finished_at: Option<DateTime<Utc>>,
}

impl From<WakeRow> for Wake {
    fn from(row: WakeRow) -> Self {
        Self {
            id: WakeId(row.id),
            task_id: row.task_id,
            time_zone: zone(row.time_zone),
            first_seen_at: row.first_seen_at,
            last_seen_at: row.last_seen_at,
            finished_at: row.finished_at,
        }
    }
}

struct PendingRow {
    wake_id: Uuid,
    started_at: DateTime<Utc>,
    ended_at: DateTime<Utc>,
    agent_user_id: String,
    entry_date: NaiveDate,
    job_task_id: Option<String>,
    standing_task_id: Option<String>,
}

impl TryFrom<PendingRow> for PendingSegment {
    type Error = PgWakeLedgerError;

    fn try_from(row: PendingRow) -> Result<Self, Self::Error> {
        let stretch = Stretch::new(row.started_at, row.ended_at).ok_or_else(|| {
            PgWakeLedgerError::InvalidRow(format!("segment {} {}", row.wake_id, row.started_at))
        })?;
        let (task, task_id) = match row.job_task_id {
            Some(task_id) => (SegmentTask::Job(task_id.clone()), Some(task_id)),
            None => (SegmentTask::Standing, row.standing_task_id),
        };
        Ok(Self {
            segment: Segment {
                wake: WakeId(row.wake_id),
                task,
                stretch,
                date: row.entry_date,
            },
            agent: agent_id(&row.agent_user_id)?,
            task_id,
        })
    }
}

impl WakeLedger for PgWakeLedger {
    type Err = PgWakeLedgerError;

    #[tracing::instrument(name = "teammate.wake.stamp_row", skip_all, err)]
    async fn stamp(&self, stamp: &WakeStamp, at: DateTime<Utc>) -> Result<StampOutcome, Self::Err> {
        // A settled wake, or one with this id that is another teammate's,
        // matches no row to update and returns nothing.
        let inserted = sqlx::query_scalar!(
            r#"
            INSERT INTO teammate_wake
                (id, agent_user_id, team_id, task_id, time_zone, first_seen_at, last_seen_at)
            VALUES ($1, $2, $3, $4, $5, $6, $6)
            ON CONFLICT (id) DO UPDATE
            SET last_seen_at = GREATEST(teammate_wake.last_seen_at, EXCLUDED.last_seen_at),
                task_id = COALESCE(teammate_wake.task_id, EXCLUDED.task_id),
                time_zone = COALESCE(EXCLUDED.time_zone, teammate_wake.time_zone)
            WHERE teammate_wake.agent_user_id = EXCLUDED.agent_user_id
              AND teammate_wake.settled_at IS NULL
            RETURNING (xmax = 0) AS "inserted!"
            "#,
            stamp.wake.0,
            stamp.agent.as_ref(),
            stamp.team_id,
            stamp.task_id,
            stamp.time_zone.map(|zone| zone.name().to_string()),
            at,
        )
        .fetch_optional(&self.pool)
        .await?;
        match inserted {
            Some(true) => return Ok(StampOutcome::Started),
            Some(false) => return Ok(StampOutcome::Extended),
            None => {}
        }
        // The teammate's own wake already settled (a long tool run or stream
        // outlasted the idle allowance): its work goes on in a continuation.
        let own_settled = sqlx::query_scalar!(
            r#"SELECT EXISTS (SELECT 1 FROM teammate_wake WHERE id = $1 AND agent_user_id = $2) AS "own!""#,
            stamp.wake.0,
            stamp.agent.as_ref(),
        )
        .fetch_one(&self.pool)
        .await?;
        if !own_settled {
            return Ok(StampOutcome::Ignored);
        }
        let continued = WakeStamp {
            wake: stamp.wake.continuation(at),
            ..stamp.clone()
        };
        let inserted = sqlx::query_scalar!(
            r#"
            INSERT INTO teammate_wake
                (id, agent_user_id, team_id, task_id, time_zone, first_seen_at, last_seen_at)
            VALUES ($1, $2, $3, $4, $5, $6, $6)
            ON CONFLICT (id) DO UPDATE
            SET last_seen_at = GREATEST(teammate_wake.last_seen_at, EXCLUDED.last_seen_at)
            WHERE teammate_wake.agent_user_id = EXCLUDED.agent_user_id
              AND teammate_wake.settled_at IS NULL
            RETURNING id
            "#,
            continued.wake.0,
            continued.agent.as_ref(),
            continued.team_id,
            continued.task_id,
            continued.time_zone.map(|zone| zone.name().to_string()),
            at,
        )
        .fetch_optional(&self.pool)
        .await?;
        Ok(if inserted.is_some() {
            StampOutcome::Continued
        } else {
            StampOutcome::Ignored
        })
    }

    #[tracing::instrument(name = "teammate.wake.finish_row", skip_all, err)]
    async fn finish(
        &self,
        agent: &MacroUserIdStr<'_>,
        wake: WakeId,
        time_zone: Option<Tz>,
        at: DateTime<Utc>,
    ) -> Result<FinishOutcome, Self::Err> {
        let updated = sqlx::query!(
            r#"
            UPDATE teammate_wake
            SET finished_at = COALESCE(finished_at, $3),
                time_zone = COALESCE($4, time_zone)
            WHERE id = $1 AND agent_user_id = $2 AND settled_at IS NULL
            "#,
            wake.0,
            agent.as_ref(),
            at,
            time_zone.map(|zone| zone.name().to_string()),
        )
        .execute(&self.pool)
        .await?
        .rows_affected();
        Ok(if updated == 0 {
            FinishOutcome::Unknown
        } else {
            FinishOutcome::Finished
        })
    }

    #[tracing::instrument(name = "teammate.standing_task.set_row", skip_all, err)]
    async fn set_standing_task(
        &self,
        agent: &MacroUserIdStr<'_>,
        team_id: Uuid,
        task_id: &str,
    ) -> Result<(), Self::Err> {
        sqlx::query!(
            r#"
            INSERT INTO teammate_standing_task (agent_user_id, team_id, task_id)
            VALUES ($1, $2, $3)
            ON CONFLICT (agent_user_id) DO UPDATE
            SET team_id = EXCLUDED.team_id, task_id = EXCLUDED.task_id, updated_at = now()
            "#,
            agent.as_ref(),
            team_id,
            task_id,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    #[tracing::instrument(name = "teammate.billing.agents_to_settle", skip(self), err)]
    async fn agents_to_settle(
        &self,
        now: DateTime<Utc>,
        limit: u16,
    ) -> Result<Vec<MacroUserIdStr<'static>>, Self::Err> {
        let rows = sqlx::query_scalar!(
            r#"
            SELECT agent_user_id AS "agent_user_id!"
            FROM teammate_wake
            WHERE settled_at IS NULL
              AND (finished_at IS NOT NULL OR last_seen_at <= $1)
            GROUP BY agent_user_id
            ORDER BY min(last_seen_at)
            LIMIT $2
            "#,
            now - WAKE_IDLE_CLOSE,
            i64::from(limit),
        )
        .fetch_all(&self.pool)
        .await?;
        rows.iter().map(|raw| agent_id(raw)).collect()
    }

    async fn unsettled_range(
        &self,
        agent: &MacroUserIdStr<'_>,
        now: DateTime<Utc>,
    ) -> Result<Option<Stretch>, Self::Err> {
        let first = sqlx::query_scalar!(
            r#"
            SELECT min(first_seen_at) AS first
            FROM teammate_wake
            WHERE agent_user_id = $1 AND settled_at IS NULL
            "#,
            agent.as_ref(),
        )
        .fetch_one(&self.pool)
        .await?;
        Ok(first
            .and_then(|first| Stretch::new(first, now.max(first + chrono::TimeDelta::seconds(1)))))
    }

    #[tracing::instrument(name = "teammate.billing.settle_rows", skip_all, err)]
    async fn settle_agent(
        &self,
        agent: &MacroUserIdStr<'_>,
        now: DateTime<Utc>,
        held: &[Stretch],
    ) -> Result<Vec<Settled>, Self::Err> {
        let mut tx = self.pool.begin().await?;
        sqlx::query!("SET LOCAL lock_timeout = '5s'")
            .execute(&mut *tx)
            .await?;
        sqlx::query!(
            "SELECT pg_advisory_xact_lock(hashtextextended('teammate_wake:' || $1, 0))",
            agent.as_ref(),
        )
        .execute(&mut *tx)
        .await?;

        let unsettled: Vec<Wake> = sqlx::query_as!(
            WakeRow,
            r#"
            SELECT id, task_id, time_zone, first_seen_at, last_seen_at, finished_at
            FROM teammate_wake
            WHERE agent_user_id = $1 AND settled_at IS NULL
            ORDER BY first_seen_at
            "#,
            agent.as_ref(),
        )
        .fetch_all(&mut *tx)
        .await?
        .into_iter()
        .map(Wake::from)
        .collect();
        let Some(first) = unsettled.iter().map(|wake| wake.first_seen_at).min() else {
            return Ok(Vec::new());
        };

        let claimed: Vec<Stretch> = sqlx::query!(
            r#"
            SELECT started_at, ended_at
            FROM teammate_wake_segment
            WHERE agent_user_id = $1
              AND tstzrange(started_at, ended_at) && tstzrange($2, $3)
            "#,
            agent.as_ref(),
            first,
            now,
        )
        .fetch_all(&mut *tx)
        .await?
        .into_iter()
        .filter_map(|row| Stretch::new(row.started_at, row.ended_at))
        .collect();

        let settled = settle(SettleInput {
            now,
            unsettled: &unsettled,
            claimed: &claimed,
            held,
        });
        if settled.is_empty() {
            return Ok(settled);
        }

        let segments: Vec<&Segment> = settled.iter().flat_map(|wake| &wake.segments).collect();
        let wake_ids: Vec<Uuid> = segments.iter().map(|segment| segment.wake.0).collect();
        let starts: Vec<DateTime<Utc>> = segments
            .iter()
            .map(|segment| segment.stretch.start)
            .collect();
        let ends: Vec<DateTime<Utc>> = segments.iter().map(|segment| segment.stretch.end).collect();
        let dates: Vec<NaiveDate> = segments.iter().map(|segment| segment.date).collect();
        let job_tasks: Vec<Option<String>> = segments
            .iter()
            .map(|segment| match &segment.task {
                SegmentTask::Job(task_id) => Some(task_id.clone()),
                SegmentTask::Standing => None,
            })
            .collect();
        let entry_ids: Vec<Uuid> = segments.iter().map(|segment| segment.entry_id()).collect();
        sqlx::query!(
            r#"
            INSERT INTO teammate_wake_segment
                (wake_id, started_at, ended_at, agent_user_id, entry_date, job_task_id, entry_id)
            SELECT wake_id, started_at, ended_at, $1, entry_date, job_task_id, entry_id
            FROM UNNEST($2::uuid[], $3::timestamptz[], $4::timestamptz[], $5::date[], $6::text[], $7::uuid[])
                AS s(wake_id, started_at, ended_at, entry_date, job_task_id, entry_id)
            "#,
            agent.as_ref(),
            &wake_ids,
            &starts,
            &ends,
            &dates,
            &job_tasks as &[Option<String>],
            &entry_ids,
        )
        .execute(&mut *tx)
        .await?;

        // A wake a stamp extended since it was read stays open: its claimed
        // segments are taken away when it settles again, so only the
        // extension is billed then.
        let settled_ids: Vec<Uuid> = settled.iter().map(|wake| wake.wake.0).collect();
        let read_last_seen: Vec<DateTime<Utc>> = settled
            .iter()
            .map(|wake| {
                unsettled
                    .iter()
                    .find(|read| read.id == wake.wake)
                    .map_or(now, |read| read.last_seen_at)
            })
            .collect();
        sqlx::query!(
            r#"
            UPDATE teammate_wake w
            SET settled_at = $4
            FROM UNNEST($2::uuid[], $3::timestamptz[]) AS read(id, last_seen_at)
            WHERE w.agent_user_id = $1 AND w.id = read.id AND w.last_seen_at = read.last_seen_at
            "#,
            agent.as_ref(),
            &settled_ids,
            &read_last_seen,
            now,
        )
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(settled)
    }

    #[tracing::instrument(name = "teammate.billing.pending_segments", skip(self), err)]
    async fn pending_segments(&self, limit: u16) -> Result<Vec<PendingSegment>, Self::Err> {
        sqlx::query_as!(
            PendingRow,
            r#"
            SELECT s.wake_id, s.started_at, s.ended_at, s.agent_user_id, s.entry_date,
                   s.job_task_id, st.task_id AS "standing_task_id?"
            FROM teammate_wake_segment s
            LEFT JOIN teammate_standing_task st ON st.agent_user_id = s.agent_user_id
            WHERE s.logged_at IS NULL
              AND (s.next_try_at IS NULL OR s.next_try_at <= now())
              AND (s.job_task_id IS NOT NULL OR st.task_id IS NOT NULL)
            ORDER BY s.started_at
            LIMIT $1
            "#,
            i64::from(limit),
        )
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(PendingSegment::try_from)
        .collect()
    }

    async fn segment_logged(
        &self,
        wake: WakeId,
        started_at: DateTime<Utc>,
        entry_id: Uuid,
    ) -> Result<(), Self::Err> {
        sqlx::query!(
            r#"
            UPDATE teammate_wake_segment
            SET logged_at = now(), entry_id = $3
            WHERE wake_id = $1 AND started_at = $2
            "#,
            wake.0,
            started_at,
            entry_id,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn segment_failed(
        &self,
        wake: WakeId,
        started_at: DateTime<Utc>,
        retry_at: DateTime<Utc>,
    ) -> Result<(), Self::Err> {
        sqlx::query!(
            "UPDATE teammate_wake_segment SET next_try_at = $3 WHERE wake_id = $1 AND started_at = $2",
            wake.0,
            started_at,
            retry_at,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn stuck_segments(&self, before: DateTime<Utc>) -> Result<i64, Self::Err> {
        Ok(sqlx::query_scalar!(
            r#"SELECT count(*) AS "stuck!" FROM teammate_wake_segment WHERE logged_at IS NULL AND started_at < $1"#,
            before,
        )
        .fetch_one(&self.pool)
        .await?)
    }

    async fn segment_to_standing(
        &self,
        wake: WakeId,
        started_at: DateTime<Utc>,
    ) -> Result<(), Self::Err> {
        sqlx::query!(
            r#"
            UPDATE teammate_wake_segment
            SET job_task_id = NULL, next_try_at = NULL
            WHERE wake_id = $1 AND started_at = $2 AND logged_at IS NULL
            "#,
            wake.0,
            started_at,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }
}
