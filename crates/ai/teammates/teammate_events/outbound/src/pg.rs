//! The log in Postgres. [`PgTeammateEventWriter`] writes inside the
//! producer's transaction under the agent's head row lock, so seqs follow
//! commit order; [`PgTeammateEventLog`] reads and acks from a pool;
//! [`PgEventSignals`] hears commits.

#[cfg(test)]
mod test;

mod signals;
pub use signals::PgEventSignals;

use chrono::Utc;
use hosted_runtimes_core::overcommit::telemetry::WakeReason;
use hosted_runtimes_core::ports::{AgentWakeRequests, WakeRequest};
use macro_user_id::user_id::MacroUserIdStr;
use serde_json::{Value, json};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use teammate_events_core::error::TeammateEventError;
use teammate_events_core::event::{EventsOverflowed, TeammateEvent};
use teammate_events_core::models::{DedupeKey, Emitted, LoggedEvent};
use teammate_events_core::plan::{Plan, Unacked, plan};
use teammate_events_core::policy::Coalesce;
use teammate_events_core::ports::{TeammateEventLog, TeammateEventWriter};

/// `pg_notify` channel announcing a commit to an agent's log; the payload
/// is the agent's user id.
pub(crate) const EVENT_COMMITTED_CHANNEL: &str = "teammate_event_committed";

/// Emits inside the producer's transaction, asking `wakes` for the agent's
/// computer to wake in that same transaction.
#[derive(Debug, Clone)]
pub struct PgTeammateEventWriter<Wakes> {
    wakes: Wakes,
}

impl<Wakes> PgTeammateEventWriter<Wakes> {
    /// Ask `wakes` for wakes.
    pub fn new(wakes: Wakes) -> Self {
        Self { wakes }
    }
}

fn to_i64(value: u64) -> Result<i64, TeammateEventError> {
    i64::try_from(value).map_err(TeammateEventError::internal)
}

fn to_u64(value: i64) -> Result<u64, TeammateEventError> {
    u64::try_from(value).map_err(TeammateEventError::internal)
}

/// Append `event` at `seq`. The caller holds the head row lock.
async fn insert(
    connection: &mut PgConnection,
    agent: &MacroUserIdStr<'_>,
    seq: u64,
    event: &TeammateEvent,
    dedupe_key: &str,
    traceparent: Option<&str>,
) -> Result<(), TeammateEventError> {
    let coalesce_key = match event.policy().coalesce {
        Coalesce::Never => None,
        Coalesce::Latest(key) => Some(key),
    };
    let mut wire = serde_json::to_value(event).map_err(TeammateEventError::internal)?;
    let payload = wire
        .get_mut("payload")
        .map(Value::take)
        .unwrap_or(Value::Null);
    sqlx::query!(
        r#"
        INSERT INTO teammate_event
            (agent_user_id, seq, id, kind, dedupe_key, coalesce_key, payload, traceparent)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
        "#,
        agent.as_ref(),
        to_i64(seq)?,
        Uuid::now_v7(),
        event.kind(),
        dedupe_key,
        coalesce_key,
        payload,
        traceparent,
    )
    .execute(connection)
    .await
    .map_err(TeammateEventError::internal)?;
    Ok(())
}

impl<Wakes: AgentWakeRequests<PgConnection>> TeammateEventWriter<PgConnection>
    for PgTeammateEventWriter<Wakes>
{
    #[tracing::instrument(
        name = "teammate.event.emit",
        skip_all,
        fields(
            kind = event.kind(),
            seq = tracing::field::Empty,
            outcome = tracing::field::Empty,
            coalesced = tracing::field::Empty,
            wake = tracing::field::Empty,
        ),
        err
    )]
    async fn emit(
        &self,
        transaction: &mut PgConnection,
        agent: &MacroUserIdStr<'_>,
        event: &TeammateEvent,
        dedupe_key: &DedupeKey,
        traceparent: Option<&str>,
    ) -> Result<Emitted, TeammateEventError> {
        // The head row lock serializes this agent's emits until commit, so
        // seqs are handed out in commit order and a cursor never passes a
        // row that commits late.
        sqlx::query!(
            r#"
            INSERT INTO teammate_event_head (agent_user_id) VALUES ($1)
            ON CONFLICT (agent_user_id) DO NOTHING
            "#,
            agent.as_ref(),
        )
        .execute(&mut *transaction)
        .await
        .map_err(TeammateEventError::internal)?;
        let head = sqlx::query!(
            r#"
            SELECT next_seq, acked_seq FROM teammate_event_head
            WHERE agent_user_id = $1
            FOR UPDATE
            "#,
            agent.as_ref(),
        )
        .fetch_one(&mut *transaction)
        .await
        .map_err(TeammateEventError::internal)?;
        let seq = to_u64(head.next_seq)?;

        let duplicate = sqlx::query_scalar!(
            r#"
            SELECT EXISTS (
                SELECT 1 FROM teammate_event WHERE agent_user_id = $1 AND dedupe_key = $2
            ) AS "duplicate!"
            "#,
            agent.as_ref(),
            dedupe_key.as_str(),
        )
        .fetch_one(&mut *transaction)
        .await
        .map_err(TeammateEventError::internal)?;
        let span = tracing::Span::current();
        if duplicate {
            span.record("outcome", <&'static str>::from(Emitted::Duplicate));
            return Ok(Emitted::Duplicate);
        }

        // Bounded by the pending cap: at most a few thousand rows of one
        // agent's primary key range.
        let policy = event.policy();
        let coalesce_key = match &policy.coalesce {
            Coalesce::Never => None,
            Coalesce::Latest(key) => Some(key.as_str()),
        };
        let unacked = sqlx::query!(
            r#"
            SELECT count(*) AS "count!",
                   max(seq) FILTER (WHERE coalesce_key = $3) AS same_coalesce_key,
                   COALESCE(bool_or(kind = 'events.overflowed'), false) AS "overflowed!"
            FROM teammate_event
            WHERE agent_user_id = $1 AND seq > $2
            "#,
            agent.as_ref(),
            head.acked_seq,
            coalesce_key,
        )
        .fetch_one(&mut *transaction)
        .await
        .map_err(TeammateEventError::internal)?;
        let unacked = Unacked {
            count: u32::try_from(unacked.count).map_err(TeammateEventError::internal)?,
            same_coalesce_key: unacked.same_coalesce_key.map(to_u64).transpose()?,
            overflowed: unacked.overflowed,
        };

        let (emitted, written) = match plan(&policy, &unacked) {
            Plan::Drop => {
                span.record("outcome", <&'static str>::from(Emitted::Dropped));
                tracing::warn!(
                    kind = event.kind(),
                    "teammate event dropped: the agent's log is full"
                );
                return Ok(Emitted::Dropped);
            }
            Plan::Insert => {
                insert(
                    transaction,
                    agent,
                    seq,
                    event,
                    dedupe_key.as_str(),
                    traceparent,
                )
                .await?;
                (Emitted::Inserted { seq }, event.clone())
            }
            Plan::Replace(replaced) => {
                sqlx::query!(
                    "DELETE FROM teammate_event WHERE agent_user_id = $1 AND seq = $2",
                    agent.as_ref(),
                    to_i64(replaced)?,
                )
                .execute(&mut *transaction)
                .await
                .map_err(TeammateEventError::internal)?;
                insert(
                    transaction,
                    agent,
                    seq,
                    event,
                    dedupe_key.as_str(),
                    traceparent,
                )
                .await?;
                (Emitted::Coalesced { seq, replaced }, event.clone())
            }
            Plan::Overflow => {
                let marker = TeammateEvent::EventsOverflowed(EventsOverflowed { from_seq: seq });
                let marker_key = format!("events.overflowed:{seq}");
                insert(transaction, agent, seq, &marker, &marker_key, traceparent).await?;
                tracing::warn!(
                    kind = event.kind(),
                    "teammate event log full: wrote an overflow marker"
                );
                (Emitted::Overflowed { seq }, marker)
            }
        };
        sqlx::query!(
            "UPDATE teammate_event_head SET next_seq = next_seq + 1 WHERE agent_user_id = $1",
            agent.as_ref(),
        )
        .execute(&mut *transaction)
        .await
        .map_err(TeammateEventError::internal)?;
        // Delivered at commit, to long polls waiting on this agent's log.
        sqlx::query!(
            "SELECT pg_notify($1, $2)",
            EVENT_COMMITTED_CHANNEL,
            agent.as_ref(),
        )
        .execute(&mut *transaction)
        .await
        .map_err(TeammateEventError::internal)?;
        span.record("seq", seq);
        span.record("outcome", <&'static str>::from(emitted));
        span.record("coalesced", matches!(emitted, Emitted::Coalesced { .. }));

        if written.policy().wakes {
            let request = WakeRequest {
                cause: WakeReason::Event,
                traceparent: traceparent.map(str::to_owned),
            };
            let wake = self
                .wakes
                .request_agent_wake_in(transaction, agent, &request, Utc::now())
                .await
                .map_err(TeammateEventError::internal)?;
            span.record("wake", <&'static str>::from(wake));
        }
        Ok(emitted)
    }
}

/// Reads and acks agents' logs from a pool.
#[derive(Debug, Clone)]
pub struct PgTeammateEventLog {
    pool: PgPool,
}

impl PgTeammateEventLog {
    /// Read from `pool`.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

impl TeammateEventLog for PgTeammateEventLog {
    async fn acked_seq(&self, agent: &MacroUserIdStr<'_>) -> Result<u64, TeammateEventError> {
        let acked = sqlx::query_scalar!(
            "SELECT acked_seq FROM teammate_event_head WHERE agent_user_id = $1",
            agent.as_ref(),
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(TeammateEventError::internal)?;
        acked.map(to_u64).transpose().map(Option::unwrap_or_default)
    }

    async fn list_after(
        &self,
        agent: &MacroUserIdStr<'_>,
        after: u64,
        limit: u16,
    ) -> Result<Vec<LoggedEvent>, TeammateEventError> {
        let rows = sqlx::query!(
            r#"
            SELECT seq, id, kind, payload, traceparent, occurred_at
            FROM teammate_event
            WHERE agent_user_id = $1 AND seq > $2
            ORDER BY seq
            LIMIT $3
            "#,
            agent.as_ref(),
            to_i64(after)?,
            i64::from(limit),
        )
        .fetch_all(&self.pool)
        .await
        .map_err(TeammateEventError::internal)?;
        rows.into_iter()
            .map(|row| {
                // A kind this build doesn't know (written by a newer one
                // mid-deploy) fails the read rather than being skipped and
                // acked past.
                let event = serde_json::from_value(json!({
                    "kind": row.kind,
                    "payload": row.payload,
                }))
                .map_err(TeammateEventError::internal)?;
                Ok(LoggedEvent {
                    id: row.id,
                    seq: to_u64(row.seq)?,
                    event,
                    traceparent: row.traceparent,
                    occurred_at: row.occurred_at,
                })
            })
            .collect()
    }

    async fn ack(
        &self,
        agent: &MacroUserIdStr<'_>,
        seq: u64,
    ) -> Result<Option<u64>, TeammateEventError> {
        let acked = sqlx::query_scalar!(
            r#"
            UPDATE teammate_event_head
            SET acked_at = CASE WHEN $2 > acked_seq THEN now() ELSE acked_at END,
                acked_seq = GREATEST(acked_seq, $2)
            WHERE agent_user_id = $1 AND $2 < next_seq
            RETURNING acked_seq
            "#,
            agent.as_ref(),
            to_i64(seq)?,
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(TeammateEventError::internal)?;
        acked.map(to_u64).transpose()
    }
}
