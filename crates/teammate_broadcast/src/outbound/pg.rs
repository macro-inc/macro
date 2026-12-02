//! Broadcasts in MacroDB: `teammate_broadcast`, `teammate_broadcast_delivery`
//! and the `teammate_broadcast_target` / `teammate_broadcast_standing` views.

use chrono::{DateTime, Utc};
use sqlx::PgPool;
use uuid::Uuid;

use crate::domain::models::{
    Broadcast, BroadcastKind, Delivery, NewBroadcast, Receipt, Report, Sent, Targets,
};
use crate::domain::ports::{BroadcastRepo, Sending};

/// The channel a sent broadcast is announced on, so waiting pulls look again.
pub const SENT_CHANNEL: &str = "teammate_broadcast_sent";

/// [`BroadcastRepo`] on MacroDB.
#[derive(Clone)]
pub struct PgBroadcastRepo {
    pool: PgPool,
}

impl PgBroadcastRepo {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

fn kind_of(name: &str) -> Result<BroadcastKind, rootcause::Report> {
    BroadcastKind::parse(name).ok_or_else(|| rootcause::report!("unknown broadcast kind {name}"))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// A stored broadcast row, as the queries below select it.
struct Row {
    id: Uuid,
    seq: i64,
    kind: String,
    text: String,
    team_ids: Option<Vec<Uuid>>,
    channels: Option<Vec<String>>,
    runtime_versions: Option<Vec<String>>,
    sent_by: String,
    content_sha256: Vec<u8>,
    sent_at: DateTime<Utc>,
}

impl Row {
    fn into_broadcast(self) -> Result<Broadcast, rootcause::Report> {
        Ok(Broadcast {
            id: self.id,
            seq: self.seq,
            kind: kind_of(&self.kind)?,
            text: self.text,
            targets: Targets {
                teams: self.team_ids,
                channels: self.channels,
                runtime_versions: self.runtime_versions,
            },
            sent_by: self.sent_by,
            content_sha256: hex(&self.content_sha256),
            sent_at: self.sent_at,
        })
    }
}

impl BroadcastRepo for PgBroadcastRepo {
    #[tracing::instrument(name = "broadcast.insert", skip_all, fields(broadcast.id = %sent.id), err)]
    async fn insert(
        &self,
        broadcast: &NewBroadcast,
        sent: Sending<'_>,
    ) -> Result<Sent, rootcause::Report> {
        let mut tx = self.pool.begin().await?;
        let row = sqlx::query_as!(
            Row,
            r#"
            INSERT INTO teammate_broadcast
                (id, kind, text, team_ids, channels, runtime_versions, sent_by, content_sha256, traceparent)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
            RETURNING id, seq, kind, text, team_ids, channels, runtime_versions, sent_by,
                content_sha256, sent_at
            "#,
            sent.id,
            broadcast.kind.as_str(),
            broadcast.text,
            broadcast.targets.teams.as_deref(),
            broadcast.targets.channels.as_deref(),
            broadcast.targets.runtime_versions.as_deref(),
            sent.sent_by,
            sent.content_sha256.as_slice(),
            sent.traceparent,
        )
        .fetch_one(&mut *tx)
        .await?;

        // Every teammate it matches now gets a delivery. A stop or resume
        // also reaches teammates matched later, through `pending`.
        let matched = sqlx::query!(
            r#"
            INSERT INTO teammate_broadcast_delivery (broadcast_id, agent_user_id, seq)
            SELECT t.broadcast_id, t.agent_user_id, $2
            FROM teammate_broadcast_target t
            WHERE t.broadcast_id = $1
            "#,
            row.id,
            row.seq,
        )
        .execute(&mut *tx)
        .await?
        .rows_affected();

        sqlx::query!("SELECT pg_notify($1, '')", SENT_CHANNEL)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;

        Ok(Sent {
            broadcast: row.into_broadcast()?,
            matched,
        })
    }

    #[tracing::instrument(name = "broadcast.pending", skip_all, err)]
    async fn pending(
        &self,
        agent_user_id: &str,
        now: DateTime<Utc>,
    ) -> Result<Vec<Delivery>, rootcause::Report> {
        let mut tx = self.pool.begin().await?;

        // A teammate created or matched after a stop or resume was sent has
        // no delivery of it yet: give it one, so it learns why it is stopped.
        sqlx::query!(
            r#"
            INSERT INTO teammate_broadcast_delivery (broadcast_id, agent_user_id, seq)
            SELECT s.broadcast_id, s.agent_user_id, s.seq
            FROM teammate_broadcast_standing s
            WHERE s.agent_user_id = $1
            ON CONFLICT (broadcast_id, agent_user_id) DO NOTHING
            "#,
            agent_user_id,
        )
        .execute(&mut *tx)
        .await?;

        let rows = sqlx::query!(
            r#"
            UPDATE teammate_broadcast_delivery d
            SET delivered_at = COALESCE(d.delivered_at, $2)
            FROM teammate_broadcast b
            WHERE d.agent_user_id = $1 AND d.acked_at IS NULL AND b.id = d.broadcast_id
            RETURNING b.id, b.seq, b.kind, b.text, b.sent_at, b.traceparent
            "#,
            agent_user_id,
            now,
        )
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;

        let mut deliveries = rows
            .into_iter()
            .map(|row| {
                Ok(Delivery {
                    id: row.id,
                    seq: row.seq,
                    kind: kind_of(&row.kind)?,
                    text: row.text,
                    sent_at: row.sent_at,
                    traceparent: row.traceparent,
                })
            })
            .collect::<Result<Vec<_>, rootcause::Report>>()?;
        deliveries.sort_by_key(|delivery| delivery.seq);
        Ok(deliveries)
    }

    #[tracing::instrument(name = "broadcast.ack_rows", skip_all, err)]
    async fn ack(
        &self,
        agent_user_id: &str,
        ids: &[Uuid],
        now: DateTime<Utc>,
    ) -> Result<u64, rootcause::Report> {
        // Only what was delivered can be acknowledged: an id the teammate
        // never pulled is not its to ack.
        let acked = sqlx::query!(
            r#"
            UPDATE teammate_broadcast_delivery
            SET acked_at = $3
            WHERE agent_user_id = $1 AND broadcast_id = ANY ($2)
                AND acked_at IS NULL AND delivered_at IS NOT NULL
            "#,
            agent_user_id,
            ids,
            now,
        )
        .execute(&self.pool)
        .await?
        .rows_affected();
        Ok(acked)
    }

    #[tracing::instrument(name = "broadcast.standing_stop", skip_all, err)]
    async fn standing_stop(&self, agent_user_id: &str) -> Result<Option<Uuid>, rootcause::Report> {
        let stop = sqlx::query_scalar!(
            r#"
            SELECT broadcast_id AS "broadcast_id!"
            FROM teammate_broadcast_standing
            WHERE agent_user_id = $1 AND kind = 'stop'
            "#,
            agent_user_id,
        )
        .fetch_optional(&self.pool)
        .await?;
        Ok(stop)
    }

    #[tracing::instrument(name = "broadcast.unacked", skip_all, err)]
    async fn unacked(
        &self,
        before: DateTime<Utc>,
    ) -> Result<Vec<(BroadcastKind, u64)>, rootcause::Report> {
        sqlx::query!(
            r#"
            SELECT b.kind, count(*) AS "count!"
            FROM teammate_broadcast_delivery d
            JOIN teammate_broadcast b ON b.id = d.broadcast_id
            WHERE d.acked_at IS NULL AND d.created_at < $1
            GROUP BY b.kind
            "#,
            before,
        )
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(|row| Ok((kind_of(&row.kind)?, u64::try_from(row.count).unwrap_or(0))))
        .collect()
    }

    #[tracing::instrument(name = "broadcast.report_rows", skip_all, err)]
    async fn report(&self, id: Uuid) -> Result<Option<Report>, rootcause::Report> {
        let row = sqlx::query_as!(
            Row,
            r#"
            SELECT id, seq, kind, text, team_ids, channels, runtime_versions, sent_by,
                content_sha256, sent_at
            FROM teammate_broadcast WHERE id = $1
            "#,
            id,
        )
        .fetch_optional(&self.pool)
        .await?;
        let Some(row) = row else {
            return Ok(None);
        };

        let receipts = sqlx::query!(
            r#"
            SELECT agent_user_id, delivered_at, acked_at
            FROM teammate_broadcast_delivery
            WHERE broadcast_id = $1
            ORDER BY created_at, agent_user_id
            "#,
            id,
        )
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(|receipt| Receipt {
            agent: agent_credentials::telemetry_id(&receipt.agent_user_id),
            delivered_at: receipt.delivered_at,
            acked_at: receipt.acked_at,
        })
        .collect::<Vec<_>>();

        let count = |has: fn(&Receipt) -> bool| {
            u64::try_from(receipts.iter().filter(|receipt| has(receipt)).count())
                .unwrap_or(u64::MAX)
        };
        Ok(Some(Report {
            broadcast: row.into_broadcast()?,
            matched: count(|_| true),
            delivered: count(|receipt| receipt.delivered_at.is_some()),
            acked: count(|receipt| receipt.acked_at.is_some()),
            receipts,
        }))
    }
}

#[cfg(test)]
mod test;
