//! Sending broadcasts, and each teammate reading and acknowledging its own.

use chrono::Utc;
use tracing::{Span, field::Empty};
use uuid::Uuid;

use crate::domain::models::{
    BroadcastError, BroadcastKind, NewBroadcast, Pending, Received, Report, Sent,
};
use crate::domain::ports::{BroadcastRepo, Sending};

/// The most broadcast ids one acknowledgement may carry.
pub const MAX_ACK_IDS: usize = 100;

/// Broadcasts: CI sends each message once, by its id, through the internal
/// key; each teammate reads and acknowledges only its own deliveries.
pub struct Broadcasts<R> {
    repo: R,
}

impl<R: BroadcastRepo> Broadcasts<R> {
    /// The service over `repo`.
    pub fn new(repo: R) -> Self {
        Self { repo }
    }

    /// Sends `broadcast`, once: the same id with the same content again is
    /// a replay (nothing new is sent), with different content a conflict.
    /// The span records the kind, the message id, how many teammates got a
    /// delivery and the outcome, never the text.
    #[tracing::instrument(
        name = "broadcast.send",
        skip_all,
        fields(
            broadcast.kind = broadcast.kind.as_str(),
            broadcast.message_id = %broadcast.id,
            broadcast.id = Empty,
            broadcast.seq = Empty,
            broadcast.deliveries = Empty,
            broadcast.outcome = Empty,
        ),
        err
    )]
    pub async fn send(
        &self,
        broadcast: NewBroadcast,
        traceparent: Option<&str>,
    ) -> Result<Sent, BroadcastError> {
        let span = Span::current();
        if let Some(reason) = broadcast.invalid() {
            span.record("broadcast.outcome", "invalid");
            return Err(BroadcastError::Invalid(reason));
        }

        let sha = broadcast.content_sha256()?;
        let sent = self
            .repo
            .insert(
                &broadcast,
                Sending {
                    id: Uuid::now_v7(),
                    content_sha256: &sha,
                    traceparent,
                },
            )
            .await
            .map_err(|report| {
                span.record("broadcast.outcome", "storage_failed");
                BroadcastError::Storage(report)
            })?;
        let Some(sent) = sent else {
            span.record("broadcast.outcome", "conflict");
            return Err(BroadcastError::Conflict(broadcast.id));
        };
        span.record("broadcast.id", tracing::field::display(sent.broadcast.id));
        span.record("broadcast.seq", sent.broadcast.seq);
        span.record("broadcast.deliveries", sent.deliveries);
        span.record(
            "broadcast.outcome",
            if sent.replayed { "replayed" } else { "sent" },
        );
        Ok(sent)
    }

    /// The broadcast `id` and who has it.
    #[tracing::instrument(
        name = "broadcast.report",
        skip_all,
        fields(broadcast.id = %id, broadcast.outcome = Empty),
        err
    )]
    pub async fn report(&self, id: Uuid) -> Result<Option<Report>, BroadcastError> {
        let report = self
            .repo
            .report(id)
            .await
            .map_err(BroadcastError::Storage)?;
        Span::current().record(
            "broadcast.outcome",
            if report.is_some() {
                "found"
            } else {
                "not_found"
            },
        );
        Ok(report)
    }

    /// The agent's broadcasts it hasn't acknowledged, oldest first.
    pub async fn pending(&self, agent_user_id: &str) -> Result<Pending, BroadcastError> {
        self.repo
            .pending(agent_user_id, Utc::now())
            .await
            .map_err(BroadcastError::Storage)
    }

    /// Acknowledges the agent's deliveries of `ids`; how many changed.
    pub async fn ack(&self, agent_user_id: &str, ids: &[Uuid]) -> Result<u64, BroadcastError> {
        if ids.len() > MAX_ACK_IDS {
            return Err(BroadcastError::Invalid("more than 100 ids"));
        }
        self.repo
            .ack(agent_user_id, ids, Utc::now())
            .await
            .map_err(BroadcastError::Storage)
    }

    /// Records `teammate_broadcast.unacked`: deliveries older than `age`
    /// still unacknowledged, by kind, for a monitor. Every kind is recorded,
    /// zero included, so a cleared backlog reads as zero.
    pub async fn record_unacked(&self, age: chrono::Duration) -> Result<(), BroadcastError> {
        let counts = self
            .repo
            .unacked(Utc::now() - age)
            .await
            .map_err(BroadcastError::Storage)?;
        let gauge = opentelemetry::global::meter("teammate_broadcast")
            .u64_gauge("teammate_broadcast.unacked")
            .build();
        for kind in [
            BroadcastKind::Notice,
            BroadcastKind::Stop,
            BroadcastKind::Resume,
        ] {
            let count = counts
                .iter()
                .find(|(counted, _)| *counted == kind)
                .map_or(0, |(_, count)| *count);
            gauge.record(
                count,
                &[opentelemetry::KeyValue::new("kind", kind.as_str())],
            );
        }
        Ok(())
    }

    /// The broadcasts the agent received, newest first, for its owner's
    /// Activity; `None` unless it is `team_id`'s teammate. The caller checks
    /// that its caller is an owner or admin of `team_id`.
    pub async fn received(
        &self,
        team_id: Uuid,
        agent_user_id: &str,
        since: chrono::DateTime<Utc>,
        before_seq: Option<i64>,
        limit: u16,
    ) -> Result<Option<Vec<Received>>, BroadcastError> {
        self.repo
            .received(team_id, agent_user_id, since, before_seq, limit)
            .await
            .map_err(BroadcastError::Storage)
    }

    /// The stop standing for the agent, if one does.
    pub async fn standing_stop(&self, agent_user_id: &str) -> Result<Option<Uuid>, BroadcastError> {
        self.repo
            .standing_stop(agent_user_id)
            .await
            .map_err(BroadcastError::Storage)
    }
}
