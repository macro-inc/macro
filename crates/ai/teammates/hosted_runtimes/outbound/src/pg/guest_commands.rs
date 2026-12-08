//! Postgres adapter for [`GuestCommandStore`]: `hosted_runtime_guest_command`,
//! and the presence row commands are routed by.

use chrono::{DateTime, Utc};
use teammate_guest_protocol::command::{Capability, GuestOutcome};
use uuid::Uuid;

use super::PgComputerError;
use super::guests::{PgGuests, wire_name};
use hosted_runtimes_core::guest::command::{
    GuestCommandRetention, GuestCommandStore, GuestPresence, RecordedFrame, RecordedOutcome, Sent,
    SentCommand,
};
use hosted_runtimes_core::guest::{GuestConnectionId, HarnessReplica};
use hosted_runtimes_core::ids::ComputerId;

/// A stored capability name.
fn stored_capability(name: String) -> Result<Capability, serde_json::Error> {
    serde_json::from_value(serde_json::Value::String(name))
}

/// An outcome the harness records itself, stored beside the guest's in
/// `outcome` under an `area` no [`GuestOutcome`] uses.
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(tag = "area", rename_all = "camelCase")]
enum HarnessOutcome {
    /// [`RecordedOutcome::Expired`].
    Expired {},
}

/// What `outcome` holds.
#[derive(serde::Deserialize)]
#[serde(untagged)]
enum StoredOutcome {
    Harness(HarnessOutcome),
    Guest(GuestOutcome),
}

/// A stored `outcome`.
fn recorded_outcome(outcome: serde_json::Value) -> Result<RecordedOutcome, serde_json::Error> {
    Ok(match serde_json::from_value(outcome)? {
        StoredOutcome::Harness(HarnessOutcome::Expired {}) => RecordedOutcome::Expired,
        StoredOutcome::Guest(outcome) => RecordedOutcome::Guest(outcome),
    })
}

impl GuestCommandStore for PgGuests {
    type Err = PgComputerError;

    #[tracing::instrument(skip_all, fields(%computer_id), err)]
    async fn presence(
        &self,
        computer_id: ComputerId,
    ) -> Result<Option<GuestPresence>, PgComputerError> {
        let row = sqlx::query!(
            r#"
            SELECT replica_id, connection_id, capabilities
            FROM hosted_runtime_guest_connection
            WHERE computer_id = $1 AND lease_expires_at > now()
            "#,
            computer_id.as_uuid(),
        )
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|row| GuestPresence {
            replica: HarnessReplica::from_uuid(row.replica_id),
            connection: GuestConnectionId::from_uuid(row.connection_id),
            // A capability a newer replica's guest listed is one this
            // replica never sends.
            capabilities: row
                .capabilities
                .into_iter()
                .filter_map(|name| stored_capability(name).ok())
                .collect(),
        }))
    }

    #[tracing::instrument(skip_all, fields(command_id = %command.id), err)]
    async fn record_sent(&self, command: &SentCommand) -> Result<Sent, PgComputerError> {
        let capability = wire_name(command.capability)?;
        let deadline_ms = i64::try_from(command.deadline.as_millis())?;
        // A retry of the same command renews it until its outcome lands.
        let renewed = sqlx::query_scalar!(
            r#"
            INSERT INTO hosted_runtime_guest_command (id, computer_id, capability, deadline_ms, traceparent)
            VALUES ($1, $2, $3, $4, $5)
            ON CONFLICT (id) DO UPDATE SET
                sent_at = now(),
                deadline_ms = EXCLUDED.deadline_ms,
                traceparent = EXCLUDED.traceparent
            WHERE hosted_runtime_guest_command.outcome_at IS NULL
                AND hosted_runtime_guest_command.computer_id = EXCLUDED.computer_id
                AND hosted_runtime_guest_command.capability = EXCLUDED.capability
            RETURNING id
            "#,
            command.id,
            command.computer_id.as_uuid(),
            capability,
            deadline_ms,
            command.traceparent,
        )
        .fetch_optional(&self.pool)
        .await?;
        if renewed.is_some() {
            return Ok(Sent::Pending);
        }

        let existing = sqlx::query!(
            r#"
            SELECT computer_id, capability, outcome
            FROM hosted_runtime_guest_command
            WHERE id = $1
            "#,
            command.id,
        )
        .fetch_one(&self.pool)
        .await?;
        if existing.computer_id != command.computer_id.as_uuid()
            || existing.capability != capability
        {
            return Ok(Sent::Mismatch);
        }
        match existing.outcome {
            Some(outcome) => Ok(Sent::Finished(recorded_outcome(outcome)?)),
            // Not renewed, yet still pending: only a concurrent outcome
            // between the two statements gets here, and the caller's wait
            // reads it.
            None => Ok(Sent::Pending),
        }
    }

    #[tracing::instrument(skip_all, fields(command_id = %id), err)]
    async fn outcome(&self, id: Uuid) -> Result<Option<RecordedOutcome>, PgComputerError> {
        let outcome = sqlx::query_scalar!(
            "SELECT outcome FROM hosted_runtime_guest_command WHERE id = $1",
            id,
        )
        .fetch_optional(&self.pool)
        .await?
        .flatten();
        Ok(outcome.map(recorded_outcome).transpose()?)
    }

    #[tracing::instrument(skip_all, fields(%computer_id, command_id = %id), err)]
    async fn record_progress(
        &self,
        computer_id: ComputerId,
        id: Uuid,
    ) -> Result<Option<RecordedFrame>, PgComputerError> {
        let traceparent = sqlx::query_scalar!(
            r#"
            UPDATE hosted_runtime_guest_command SET last_progress_at = now()
            WHERE id = $1 AND computer_id = $2
            RETURNING traceparent
            "#,
            id,
            computer_id.as_uuid(),
        )
        .fetch_optional(&self.pool)
        .await?;
        Ok(traceparent.map(|traceparent| RecordedFrame {
            first: true,
            traceparent,
        }))
    }

    #[tracing::instrument(skip_all, fields(%computer_id, command_id = %id), err)]
    async fn record_outcome(
        &self,
        computer_id: ComputerId,
        id: Uuid,
        outcome: &GuestOutcome,
    ) -> Result<Option<RecordedFrame>, PgComputerError> {
        // The first outcome is kept; a replay only finds the row.
        let row = sqlx::query!(
            r#"
            WITH recorded AS (
                UPDATE hosted_runtime_guest_command
                SET outcome = $3, outcome_at = now()
                WHERE id = $1 AND computer_id = $2 AND outcome_at IS NULL
                RETURNING id
            )
            SELECT
                command.traceparent,
                EXISTS (SELECT 1 FROM recorded) AS "first!"
            FROM hosted_runtime_guest_command AS command
            WHERE command.id = $1 AND command.computer_id = $2
            "#,
            id,
            computer_id.as_uuid(),
            serde_json::to_value(outcome)?,
        )
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|row| RecordedFrame {
            first: row.first,
            traceparent: row.traceparent,
        }))
    }

    #[tracing::instrument(skip_all, fields(%computer_id, command_id = %id), err)]
    async fn record_ack(&self, computer_id: ComputerId, id: Uuid) -> Result<(), PgComputerError> {
        sqlx::query!(
            r#"
            UPDATE hosted_runtime_guest_command SET acked_at = now()
            WHERE id = $1 AND computer_id = $2 AND acked_at IS NULL
            "#,
            id,
            computer_id.as_uuid(),
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    #[tracing::instrument(skip_all, fields(%computer_id), err)]
    async fn unsettled(
        &self,
        computer_id: ComputerId,
        capabilities: &[Capability],
    ) -> Result<bool, PgComputerError> {
        let names = capabilities
            .iter()
            .map(|capability| wire_name(*capability))
            .collect::<Result<Vec<_>, _>>()?;
        let unsettled = sqlx::query_scalar!(
            r#"
            SELECT EXISTS (
                SELECT 1 FROM hosted_runtime_guest_command
                WHERE computer_id = $1 AND outcome_at IS NULL AND capability = ANY($2)
            ) AS "unsettled!"
            "#,
            computer_id.as_uuid(),
            &names,
        )
        .fetch_one(&self.pool)
        .await?;
        Ok(unsettled)
    }
}

impl GuestCommandRetention for PgGuests {
    type Err = PgComputerError;

    #[tracing::instrument(skip_all, fields(expired = tracing::field::Empty), err)]
    async fn expire_overdue(
        &self,
        deadline_before: DateTime<Utc>,
        limit: u32,
    ) -> Result<u64, PgComputerError> {
        let mut transaction = self.pool.begin().await?;
        sqlx::query!("SET LOCAL statement_timeout = '5s'")
            .execute(&mut *transaction)
            .await?;
        sqlx::query!("SET LOCAL lock_timeout = '1s'")
            .execute(&mut *transaction)
            .await?;

        // Commands without an outcome (`..._outcome_at_idx`, whose NULLs
        // are exactly those); `sent_at < $1` is implied by the deadline
        // check, as deadlines are never negative. An outcome recorded
        // concurrently wins: the row is locked, then rechecked.
        let expired = sqlx::query!(
            r#"
            WITH overdue AS (
                SELECT id
                FROM hosted_runtime_guest_command
                WHERE outcome_at IS NULL
                    AND sent_at < $1
                    AND sent_at + deadline_ms * interval '1 millisecond' < $1
                LIMIT $2
                FOR UPDATE SKIP LOCKED
            )
            UPDATE hosted_runtime_guest_command AS command
            SET outcome = $3, outcome_at = now()
            FROM overdue
            WHERE command.id = overdue.id AND command.outcome_at IS NULL
            "#,
            deadline_before,
            i64::from(limit),
            serde_json::to_value(HarnessOutcome::Expired {})?,
        )
        .execute(&mut *transaction)
        .await?
        .rows_affected();
        transaction.commit().await?;

        tracing::Span::current().record("expired", expired);
        Ok(expired)
    }

    #[tracing::instrument(skip_all, fields(deleted = tracing::field::Empty), err)]
    async fn delete_finished(
        &self,
        before: DateTime<Utc>,
        limit: u32,
    ) -> Result<u64, PgComputerError> {
        let mut transaction = self.pool.begin().await?;
        sqlx::query!("SET LOCAL statement_timeout = '5s'")
            .execute(&mut *transaction)
            .await?;
        sqlx::query!("SET LOCAL lock_timeout = '1s'")
            .execute(&mut *transaction)
            .await?;

        // Oldest outcomes first (`..._outcome_at_idx`). A command is its
        // computer's newest of its capability unless one was sent after it
        // (`..._kind_sent_idx`); that one, finished or not, is kept.
        let deleted = sqlx::query!(
            r#"
            WITH expired AS (
                SELECT command.id
                FROM hosted_runtime_guest_command AS command
                WHERE command.outcome_at < $1
                    AND EXISTS (
                        SELECT 1 FROM hosted_runtime_guest_command AS newer
                        WHERE newer.computer_id = command.computer_id
                            AND newer.capability = command.capability
                            AND (newer.sent_at, newer.id) > (command.sent_at, command.id)
                    )
                ORDER BY command.outcome_at
                LIMIT $2
                FOR UPDATE SKIP LOCKED
            )
            DELETE FROM hosted_runtime_guest_command AS command
            USING expired
            WHERE command.id = expired.id
            "#,
            before,
            i64::from(limit),
        )
        .execute(&mut *transaction)
        .await?
        .rows_affected();
        transaction.commit().await?;

        tracing::Span::current().record("deleted", deleted);
        Ok(deleted)
    }
}
