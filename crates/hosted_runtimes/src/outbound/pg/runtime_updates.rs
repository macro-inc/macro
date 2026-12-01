//! Lease storage and the database fence shared by image and runtime updates.

use super::{PgComputerError, PgComputerRepo, Tx};
use crate::domain::ids::{ComputerId, HostId};
use crate::domain::runtime_update::{
    BACK_ONLINE_WINDOW, RuntimeBundle, RuntimeUpdate, RuntimeUpdateDowntime, RuntimeUpdateOutcome,
    RuntimeUpdateProgress, RuntimeUpdates,
};
use chrono::{DateTime, Duration, Utc};
use uuid::Uuid;

impl PgComputerRepo {
    pub(super) async fn runtime_update_pending(
        tx: &mut Tx<'_>,
        computer: ComputerId,
        allow_image_recovery: bool,
    ) -> Result<bool, PgComputerError> {
        Ok(sqlx::query_scalar!(
            r#"SELECT EXISTS (
                SELECT 1 FROM agent_runtime_update WHERE computer_id = $1
                AND (outcome IS NULL OR ($2 IS FALSE AND outcome = 'needs_operator' AND cleared_at IS NULL))
            ) AS "pending!""#,
            computer.as_uuid(),
            allow_image_recovery,
        )
        .fetch_one(&mut **tx)
        .await?)
    }
}

impl RuntimeUpdates for PgComputerRepo {
    type Err = PgComputerError;

    #[tracing::instrument(name = "computer.runtime_update.request", skip_all, fields(%computer), err)]
    async fn request_runtime_update(
        &self,
        computer: ComputerId,
        bundle: &RuntimeBundle,
    ) -> Result<Option<Uuid>, PgComputerError> {
        if !bundle.valid() {
            return Ok(None);
        }
        let mut tx = self.pool.begin().await?;
        // The row lock is shared with move creation and the image pass's
        // transition into its held phase. Read competing operations in the
        // next statement to see commits from other holders of that lock.
        let eligible = sqlx::query_scalar!(
            r#"
            SELECT computer.id FROM hosted_runtime computer
            JOIN hosted_runtime_host host ON host.id = computer.host_id
            WHERE computer.id = $1 AND computer.agent_user_id IS NOT NULL
              AND computer.hibernated_at IS NULL AND host.endpoint IS NOT NULL
              AND computer.state->'phase'->>'phase' = 'running'
            FOR UPDATE OF computer
            "#,
            computer.as_uuid(),
        )
        .fetch_optional(&mut *tx)
        .await?;
        if eligible.is_none() {
            return Ok(None);
        }
        let id = sqlx::query_scalar!(
            r#"
            INSERT INTO agent_runtime_update (computer_id, version, digest, source_url, id, kind)
            SELECT $1, $2, $3, $4, $5, $6
            WHERE NOT EXISTS (
                SELECT 1 FROM computer_move WHERE computer_id = $1
                  AND stage IN ('seeding', 'cutting_over', 'verifying', 'rolling_back')
            ) AND NOT EXISTS (
                SELECT 1 FROM image_upgrade_computer plan
                JOIN image_upgrade batch ON batch.id = plan.upgrade_id
                WHERE plan.computer_id = $1 AND batch.finished_at IS NULL
                  AND plan.state IN ('replacing', 'verifying', 'rolling_back')
            )
            ON CONFLICT (computer_id)
            WHERE outcome IS NULL OR (outcome = 'needs_operator' AND cleared_at IS NULL)
            DO NOTHING
            RETURNING id
            "#,
            computer.as_uuid(),
            bundle.version,
            bundle.digest,
            bundle.url,
            Uuid::now_v7(),
            bundle.kind.as_ref(),
        )
        .fetch_optional(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(id)
    }

    async fn runtime_update_outcome(
        &self,
        id: Uuid,
    ) -> Result<Option<RuntimeUpdateOutcome>, PgComputerError> {
        let outcome =
            sqlx::query_scalar!("SELECT outcome FROM agent_runtime_update WHERE id = $1", id,)
                .fetch_one(&self.pool)
                .await?;
        outcome
            .map(|outcome| {
                outcome.parse().map_err(|_| {
                    PgComputerError::Corrupt("invalid runtime update outcome".to_owned())
                })
            })
            .transpose()
    }

    async fn claim_runtime_update(
        &self,
        holder: Uuid,
        lease: Duration,
        hosts: &[HostId],
    ) -> Result<Option<RuntimeUpdate>, PgComputerError> {
        let host_ids: Vec<_> = hosts.iter().copied().map(HostId::into_inner).collect();
        let row = sqlx::query!(
            r#"
            WITH candidate AS (
                SELECT request.id, request.lease_holder IS NOT NULL AS attempted
                FROM agent_runtime_update request
                JOIN hosted_runtime computer ON computer.id = request.computer_id
                WHERE request.outcome IS NULL AND request.lease_until <= now()
                  AND computer.host_id = ANY($3)
                ORDER BY request.lease_until, request.id LIMIT 1
                FOR UPDATE OF request SKIP LOCKED
            )
            UPDATE agent_runtime_update item
            SET lease_holder = $1, lease_until = now() + $2::bigint * interval '1 second'
            FROM candidate WHERE item.id = candidate.id
            RETURNING item.id, item.computer_id, item.version, item.digest,
                      item.source_url AS "source_url!", item.kind, item.deadline_at,
                      candidate.attempted AS "attempted!"
            "#,
            holder,
            lease.num_seconds(),
            &host_ids,
        )
        .fetch_optional(&self.pool)
        .await?;
        row.map(|row| {
            Ok(RuntimeUpdate {
                id: row.id,
                computer: ComputerId::new_from_uuid(row.computer_id),
                bundle: RuntimeBundle {
                    version: row.version,
                    digest: row.digest,
                    url: row.source_url,
                    kind: row.kind.parse().map_err(|_| {
                        PgComputerError::Corrupt("invalid runtime update kind".to_owned())
                    })?,
                },
                deadline: row.deadline_at,
                attempted: row.attempted,
            })
        })
        .transpose()
    }

    async fn defer_runtime_update_settlement(
        &self,
        holder: Uuid,
        id: Uuid,
    ) -> Result<bool, PgComputerError> {
        let terminal = sqlx::query_scalar!(
            r#"
            UPDATE agent_runtime_update
            SET settle_failures = settle_failures + 1,
                lease_until = now() + interval '1 minute',
                outcome = CASE WHEN settle_failures >= 2 THEN 'needs_operator' END,
                source_url = CASE WHEN settle_failures < 2 THEN source_url END
            WHERE id = $1 AND lease_holder = $2 AND lease_until > now() AND outcome IS NULL
              AND deadline_at <= now()
            RETURNING (outcome = 'needs_operator') AS terminal
            "#,
            id,
            holder,
        )
        .fetch_optional(&self.pool)
        .await?;
        Ok(terminal.flatten().unwrap_or(false))
    }

    async fn record_runtime_update_progress(
        &self,
        holder: Uuid,
        id: Uuid,
        progress: &RuntimeUpdateProgress,
        at: DateTime<Utc>,
    ) -> Result<bool, PgComputerError> {
        // A retried attempt fences and restarts again: its stamps replace
        // the earlier attempt's, so an online report pairs with this one.
        // The first reported source version stays: a retry after a finished
        // swap reads the target as the current selection.
        let updated = match progress {
            RuntimeUpdateProgress::Replacing(version) => sqlx::query!(
                r#"
                UPDATE agent_runtime_update SET from_version = COALESCE(from_version, $3)
                WHERE id = $1 AND lease_holder = $2 AND lease_until > now() AND outcome IS NULL
                "#,
                id,
                holder,
                version,
            )
            .execute(&self.pool)
            .await?
            .rows_affected(),
            RuntimeUpdateProgress::Fenced => sqlx::query!(
                r#"
                UPDATE agent_runtime_update
                SET fenced_at = $3, restarted_at = NULL, back_online_at = NULL
                WHERE id = $1 AND lease_holder = $2 AND lease_until > now() AND outcome IS NULL
                "#,
                id,
                holder,
                at,
            )
            .execute(&self.pool)
            .await?
            .rows_affected(),
            RuntimeUpdateProgress::Restarted => sqlx::query!(
                r#"
                UPDATE agent_runtime_update SET restarted_at = $3, back_online_at = NULL
                WHERE id = $1 AND lease_holder = $2 AND lease_until > now() AND outcome IS NULL
                "#,
                id,
                holder,
                at,
            )
            .execute(&self.pool)
            .await?
            .rows_affected(),
        };
        Ok(updated == 1)
    }

    async fn runtime_update_back_online(
        &self,
        computer: ComputerId,
        at: DateTime<Utc>,
    ) -> Result<Option<RuntimeUpdateDowntime>, PgComputerError> {
        // Only the newest update counts: an older one the agent never
        // reported back from must not pair with a later, unrelated start.
        // Ids are UUIDv7, so the largest is the newest; a computer's update
        // history is a few rows, which `agent_runtime_update_computer` bounds.
        let row = sqlx::query!(
            r#"
            UPDATE agent_runtime_update item SET back_online_at = $2
            FROM (
                SELECT id FROM agent_runtime_update
                WHERE computer_id = $1 ORDER BY id DESC LIMIT 1
            ) newest
            WHERE item.id = newest.id AND item.restarted_at <= $2
              AND item.restarted_at > $3
              AND item.back_online_at IS NULL
            RETURNING item.id, item.version, item.from_version, item.outcome,
                      item.fenced_at, item.restarted_at AS "restarted_at!",
                      item.back_online_at AS "back_online_at!"
            "#,
            computer.as_uuid(),
            at,
            at - BACK_ONLINE_WINDOW,
        )
        .fetch_optional(&self.pool)
        .await?;
        row.map(|row| {
            let outcome = row
                .outcome
                .map(|outcome| {
                    outcome.parse().map_err(|_| {
                        PgComputerError::Corrupt("invalid runtime update outcome".to_owned())
                    })
                })
                .transpose()?;
            Ok(RuntimeUpdateDowntime {
                id: row.id,
                to_version: row.version,
                from_version: row.from_version,
                outcome,
                fenced_at: row.fenced_at,
                restarted_at: row.restarted_at,
                back_online_at: row.back_online_at,
            })
        })
        .transpose()
    }

    async fn finish_runtime_update(
        &self,
        holder: Uuid,
        id: Uuid,
        outcome: RuntimeUpdateOutcome,
    ) -> Result<bool, PgComputerError> {
        let updated = sqlx::query!(
            r#"
            UPDATE agent_runtime_update SET outcome = $3, source_url = NULL, lease_holder = NULL
            WHERE id = $1 AND lease_holder = $2 AND lease_until > now() AND outcome IS NULL
            "#,
            id,
            holder,
            outcome.as_ref(),
        )
        .execute(&self.pool)
        .await?;
        Ok(updated.rows_affected() == 1)
    }
}
