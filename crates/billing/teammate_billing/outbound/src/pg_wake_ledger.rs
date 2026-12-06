//! The wake ledger in Postgres: `teammate_wake`.

#[cfg(test)]
mod test;

use agent_wake::WakeId;
use chrono::{DateTime, Utc};
use macro_user_id::user_id::MacroUserIdStr;
use sqlx::PgPool;

use teammate_billing_core::{
    models::{Wake, WakeStamp},
    ports::{FinishOutcome, StampOutcome, WakeLedger},
};

/// Errors of the Postgres wake ledger.
#[derive(Debug, thiserror::Error)]
pub enum PgWakeLedgerError {
    /// A query failed.
    #[error("wake ledger query failed: {0}")]
    Database(#[from] sqlx::Error),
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

impl WakeLedger for PgWakeLedger {
    type Err = PgWakeLedgerError;

    #[tracing::instrument(name = "teammate.wake.stamp_row", skip_all, err)]
    async fn stamp(&self, stamp: &WakeStamp, at: DateTime<Utc>) -> Result<StampOutcome, Self::Err> {
        // A finished wake, or one with this id that is another teammate's,
        // matches no row to update and returns nothing.
        let inserted = sqlx::query_scalar!(
            r#"
            INSERT INTO teammate_wake (id, agent_user_id, team_id, first_seen_at, last_seen_at)
            VALUES ($1, $2, $3, $4, $4)
            ON CONFLICT (id) DO UPDATE
            SET last_seen_at = GREATEST(teammate_wake.last_seen_at, EXCLUDED.last_seen_at)
            WHERE teammate_wake.agent_user_id = EXCLUDED.agent_user_id
              AND teammate_wake.finished_at IS NULL
            RETURNING (xmax = 0) AS "inserted!"
            "#,
            stamp.wake.0,
            stamp.agent.as_ref(),
            stamp.team_id,
            at,
        )
        .fetch_optional(&self.pool)
        .await?;
        Ok(match inserted {
            Some(true) => StampOutcome::Started,
            Some(false) => StampOutcome::Extended,
            None => StampOutcome::Ignored,
        })
    }

    #[tracing::instrument(name = "teammate.wake.finish_row", skip_all, err)]
    async fn finish(
        &self,
        agent: &MacroUserIdStr<'_>,
        wake: WakeId,
        at: DateTime<Utc>,
    ) -> Result<FinishOutcome, Self::Err> {
        let updated = sqlx::query!(
            r#"
            UPDATE teammate_wake
            SET finished_at = GREATEST($3, last_seen_at)
            WHERE id = $1 AND agent_user_id = $2 AND finished_at IS NULL
            "#,
            wake.0,
            agent.as_ref(),
            at,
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

    #[tracing::instrument(name = "teammate.wake.read_row", skip_all, err)]
    async fn wake(
        &self,
        agent: &MacroUserIdStr<'_>,
        wake: WakeId,
    ) -> Result<Option<Wake>, Self::Err> {
        let row = sqlx::query!(
            r#"
            SELECT first_seen_at, last_seen_at, finished_at
            FROM teammate_wake
            WHERE id = $1 AND agent_user_id = $2
            "#,
            wake.0,
            agent.as_ref(),
        )
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|row| Wake {
            id: wake,
            first_seen_at: row.first_seen_at,
            last_seen_at: row.last_seen_at,
            finished_at: row.finished_at,
        }))
    }
}
