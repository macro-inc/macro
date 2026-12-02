//! Sending broadcasts, and each teammate reading and acknowledging its own.

use chrono::Utc;
use macro_user_id::user_id::MacroUserIdStr;
use tracing::{Span, field::Empty};
use uuid::Uuid;

use crate::domain::models::{
    BroadcastError, BroadcastKind, Delivery, NewBroadcast, Report, Senders, Sent,
};
use crate::domain::ports::{BroadcastRepo, Sending};

/// The most broadcast ids one acknowledgement may carry.
pub const MAX_ACK_IDS: usize = 100;

/// Broadcasts: only the configured senders send or read the audit; each
/// teammate reads and acknowledges only its own deliveries.
pub struct Broadcasts<R> {
    repo: R,
    senders: Senders,
}

impl<R: BroadcastRepo> Broadcasts<R> {
    pub fn new(repo: R, senders: Senders) -> Self {
        Self { repo, senders }
    }

    /// Sends `broadcast` from `sender`. The span records the kind, the
    /// sender's telemetry id, how many teammates matched and the outcome,
    /// never the text; a refusal is recorded the same way.
    #[tracing::instrument(
        name = "broadcast.send",
        skip_all,
        fields(
            broadcast.kind = broadcast.kind.as_str(),
            broadcast.sender = agent_credentials::telemetry_id(sender.as_ref()),
            broadcast.id = Empty,
            broadcast.seq = Empty,
            broadcast.matched = Empty,
            broadcast.outcome = Empty,
        ),
        err
    )]
    pub async fn send(
        &self,
        sender: &MacroUserIdStr<'_>,
        broadcast: NewBroadcast,
        traceparent: Option<&str>,
    ) -> Result<Sent, BroadcastError> {
        let span = Span::current();
        if !self.senders.allows(sender) {
            span.record("broadcast.outcome", "not_allowed");
            return Err(BroadcastError::NotAllowed);
        }

        if let Some(reason) = broadcast.invalid() {
            span.record("broadcast.outcome", "invalid");
            return Err(BroadcastError::Invalid(reason));
        }

        let id = Uuid::now_v7();
        let sha = broadcast.content_sha256();
        let sent = self
            .repo
            .insert(
                &broadcast,
                Sending {
                    id,
                    sent_by: sender.as_ref(),
                    content_sha256: &sha,
                    traceparent,
                },
            )
            .await
            .map_err(|report| {
                span.record("broadcast.outcome", "storage_failed");
                BroadcastError::Storage(report)
            })?;
        span.record("broadcast.id", tracing::field::display(sent.broadcast.id));
        span.record("broadcast.seq", sent.broadcast.seq);
        span.record("broadcast.matched", sent.matched);
        span.record("broadcast.outcome", "sent");
        Ok(sent)
    }

    /// The broadcast `id` and who has it, for a sender.
    #[tracing::instrument(
        name = "broadcast.report",
        skip_all,
        fields(broadcast.id = %id, broadcast.outcome = Empty),
        err
    )]
    pub async fn report(
        &self,
        caller: &MacroUserIdStr<'_>,
        id: Uuid,
    ) -> Result<Option<Report>, BroadcastError> {
        if !self.senders.allows(caller) {
            Span::current().record("broadcast.outcome", "not_allowed");
            return Err(BroadcastError::NotAllowed);
        }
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
    pub async fn pending(&self, agent_user_id: &str) -> Result<Vec<Delivery>, BroadcastError> {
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

    /// The stop standing for the agent, if one does.
    pub async fn standing_stop(&self, agent_user_id: &str) -> Result<Option<Uuid>, BroadcastError> {
        self.repo
            .standing_stop(agent_user_id)
            .await
            .map_err(BroadcastError::Storage)
    }
}
