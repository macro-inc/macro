//! Broadcasts in MacroDB: `teammate_broadcast`, `teammate_broadcast_delivery`
//! and the `teammate_broadcast_target` / `teammate_broadcast_standing` views.

use chrono::{DateTime, Utc};
use sqlx::PgPool;
use uuid::Uuid;

use crate::domain::models::{
    Broadcast, BroadcastKind, Delivery, MessageId, NewBroadcast, Pending, Receipt, Received,
    Report, Sent, Source, Standing, Targets,
};
use crate::domain::ports::{BroadcastRepo, Sending};

/// The channel a sent broadcast is announced on, so waiting pulls look again.
pub const SENT_CHANNEL: &str = "teammate_broadcast_sent";

/// The advisory lock sends hold until they commit, so `seq` order is commit
/// order: a teammate that has applied seq 12 never later sees an 11 commit.
const SEND_LOCK: i64 = 0x7465_616d_6d61_7465;

/// [`BroadcastRepo`] on MacroDB.
#[derive(Clone)]
pub struct PgBroadcastRepo {
    pool: PgPool,
}

impl PgBroadcastRepo {
    /// The repository on `pool`.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

fn kind_of(name: &str) -> Result<BroadcastKind, rootcause::Report> {
    name.parse()
        .map_err(|error: crate::domain::models::UnknownKind| rootcause::report!("{error}"))
}

/// A `count(*)`, which is never negative.
fn count_of(count: i64) -> Result<u64, rootcause::Report> {
    u64::try_from(count).map_err(|_| rootcause::report!("a negative count {count}"))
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
    message_id: String,
    source_commit: String,
    source_pr: Option<i32>,
    source_author: String,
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
            message_id: MessageId::try_from(self.message_id)
                .map_err(|error| rootcause::report!("{error}"))?,
            source: Source {
                commit: self.source_commit,
                pr: self
                    .source_pr
                    .map(u32::try_from)
                    .transpose()
                    .map_err(|_| rootcause::report!("a negative source_pr"))?,
                author: self.source_author,
            },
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
    ) -> Result<Option<Sent>, rootcause::Report> {
        let mut tx = self.pool.begin().await?;
        sqlx::query!("SELECT pg_advisory_xact_lock($1)", SEND_LOCK)
            .execute(&mut *tx)
            .await?;

        // CI may send a message again (a rerun, the break-glass dispatch):
        // the same content is the same broadcast, different content is refused.
        let earlier = sqlx::query_as!(
            Row,
            r#"
            SELECT id, seq, kind, text, team_ids, channels, runtime_versions, message_id,
                source_commit, source_pr, source_author, content_sha256, sent_at
            FROM teammate_broadcast WHERE message_id = $1
            "#,
            broadcast.id.as_str(),
        )
        .fetch_optional(&mut *tx)
        .await?;
        if let Some(earlier) = earlier {
            if earlier.content_sha256.as_slice() != sent.content_sha256.as_slice() {
                return Ok(None);
            }
            let deliveries = sqlx::query_scalar!(
                r#"SELECT count(*) AS "count!" FROM teammate_broadcast_delivery WHERE broadcast_id = $1"#,
                earlier.id,
            )
            .fetch_one(&mut *tx)
            .await?;
            return Ok(Some(Sent {
                broadcast: earlier.into_broadcast()?,
                deliveries: count_of(deliveries)?,
                replayed: true,
            }));
        }

        let row = sqlx::query_as!(
            Row,
            r#"
            INSERT INTO teammate_broadcast
                (id, kind, text, team_ids, channels, runtime_versions, message_id, source_commit,
                 source_pr, source_author, content_sha256, traceparent)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)
            RETURNING id, seq, kind, text, team_ids, channels, runtime_versions, message_id,
                source_commit, source_pr, source_author, content_sha256, sent_at
            "#,
            sent.id,
            broadcast.kind.as_str(),
            broadcast.text,
            broadcast.targets.teams.as_deref(),
            broadcast.targets.channels.as_deref(),
            broadcast.targets.runtime_versions.as_deref(),
            broadcast.id.as_str(),
            broadcast.source.commit.to_ascii_lowercase(),
            broadcast
                .source
                .pr
                .map(i32::try_from)
                .transpose()
                .map_err(|_| rootcause::report!("a pull request number past i32"))?,
            broadcast.source.author,
            sent.content_sha256.as_slice(),
            sent.traceparent,
        )
        .fetch_one(&mut *tx)
        .await?;

        // Every teammate it matches now gets a delivery. A stop or resume
        // also reaches teammates matched later, through `pending`.
        let deliveries = sqlx::query!(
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

        Ok(Some(Sent {
            broadcast: row.into_broadcast()?,
            deliveries,
            replayed: false,
        }))
    }

    #[tracing::instrument(name = "broadcast.pending", skip_all, err)]
    async fn pending(
        &self,
        agent_user_id: &str,
        now: DateTime<Utc>,
    ) -> Result<Pending, rootcause::Report> {
        let mut tx = self.pool.begin().await?;

        // The stop or resume standing for it now. The teammate is stopped by
        // this, not by the deliveries it has seen: a stop that came to match
        // it later, or one it stopped matching, is only known here.
        let standing = sqlx::query!(
            r#"
            SELECT s.broadcast_id AS "broadcast_id!", s.seq AS "seq!", s.kind AS "kind!"
            FROM teammate_broadcast_standing s
            WHERE s.agent_user_id = $1
            "#,
            agent_user_id,
        )
        .fetch_optional(&mut *tx)
        .await?;

        // A teammate created or matched after that stop or resume was sent
        // has no delivery of it yet: give it one, for the audit.
        if let Some(standing) = &standing {
            sqlx::query!(
                r#"
                INSERT INTO teammate_broadcast_delivery (broadcast_id, agent_user_id, seq)
                VALUES ($1, $2, $3)
                ON CONFLICT (broadcast_id, agent_user_id) DO NOTHING
                "#,
                standing.broadcast_id,
                agent_user_id,
                standing.seq,
            )
            .execute(&mut *tx)
            .await?;
        }

        // The first pull that returns a delivery stamps it; later pulls only
        // read. One statement, so it returns exactly the rows it could stamp:
        // a delivery committed between two statements would come back
        // unstamped, and its ack would be refused.
        let rows = sqlx::query!(
            r#"
            WITH stamped AS (
                UPDATE teammate_broadcast_delivery
                SET delivered_at = $2
                WHERE agent_user_id = $1 AND acked_at IS NULL AND delivered_at IS NULL
            )
            SELECT b.id, b.seq, b.kind, b.text, b.sent_at, b.traceparent
            FROM teammate_broadcast_delivery d
            JOIN teammate_broadcast b ON b.id = d.broadcast_id
            WHERE d.agent_user_id = $1 AND d.acked_at IS NULL
            ORDER BY d.seq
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
        Ok(Pending {
            deliveries,
            standing: standing
                .map(|standing| {
                    Ok::<_, rootcause::Report>(Standing {
                        kind: kind_of(&standing.kind)?,
                        seq: standing.seq,
                    })
                })
                .transpose()?,
        })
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
            -- Only teammates that are up: a hibernated or deleted one reads
            -- its broadcasts when it next wakes, if ever.
            JOIN hosted_runtime r
                ON r.agent_user_id = d.agent_user_id AND r.hibernated_at IS NULL
            WHERE d.acked_at IS NULL AND d.created_at < $1
            GROUP BY b.kind
            "#,
            before,
        )
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(|row| Ok((kind_of(&row.kind)?, count_of(row.count)?)))
        .collect()
    }

    #[tracing::instrument(name = "broadcast.received", skip_all, err)]
    async fn received(
        &self,
        team_id: Uuid,
        agent_user_id: &str,
        since: DateTime<Utc>,
        before_seq: Option<i64>,
        limit: u16,
    ) -> Result<Option<Vec<Received>>, rootcause::Report> {
        let teammate = sqlx::query_scalar!(
            r#"SELECT EXISTS (SELECT 1 FROM team_agents WHERE user_id = $1 AND team_id = $2) AS "teammate!""#,
            agent_user_id,
            team_id,
        )
        .fetch_one(&self.pool)
        .await?;
        if !teammate {
            return Ok(None);
        }

        let received = sqlx::query!(
            r#"
            SELECT b.id, b.seq, b.kind, b.text, b.sent_at, d.delivered_at, d.acked_at
            FROM teammate_broadcast_delivery d
            JOIN teammate_broadcast b ON b.id = d.broadcast_id
            WHERE d.agent_user_id = $1 AND b.sent_at >= $2
                AND ($3::BIGINT IS NULL OR d.seq < $3)
            ORDER BY d.seq DESC
            LIMIT $4
            "#,
            agent_user_id,
            since,
            before_seq,
            i64::from(limit),
        )
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(|row| {
            Ok(Received {
                broadcast_id: row.id,
                seq: row.seq,
                kind: kind_of(&row.kind)?,
                text: row.text,
                sent_at: row.sent_at,
                delivered_at: row.delivered_at,
                acked_at: row.acked_at,
            })
        })
        .collect::<Result<Vec<_>, rootcause::Report>>()?;
        Ok(Some(received))
    }

    #[tracing::instrument(name = "broadcast.report_rows", skip_all, err)]
    async fn report(&self, id: Uuid) -> Result<Option<Report>, rootcause::Report> {
        let row = sqlx::query_as!(
            Row,
            r#"
            SELECT id, seq, kind, text, team_ids, channels, runtime_versions, message_id,
                source_commit, source_pr, source_author, content_sha256, sent_at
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

        let count =
            |has: fn(&Receipt) -> bool| receipts.iter().filter(|receipt| has(receipt)).count();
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
