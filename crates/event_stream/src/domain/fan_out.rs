//! Fan-out: every public event this process consumes, once, to its matching
//! streams.
//!
//! Per consumed record: evict what it invalidates, keep its public event in
//! the [`StreamFeed`] for resuming streams, find the streams whose filters
//! accept it (one hash lookup when none do), resolve its audience once for
//! all of them, and hand it to each admitted stream's buffer. A record read
//! while a fresh process fills its feed is only kept.
//!
//! The consumer calls [`FanOut::heartbeat`] every heartbeat interval while it
//! is making progress: a heartbeat in every stream's buffer, after the events
//! before it. While it is not, streams hear none and their clients can
//! reconnect.

#[cfg(test)]
mod bench;
#[cfg(test)]
mod test;

use crate::domain::access::{AudienceResolver, Candidate, audience_class};
use crate::domain::feed::StreamFeed;
use crate::domain::models::{CloseReason, Invalidation, StreamRecord};
use crate::domain::ports::{AccessDirectory, ContactDirectory, GithubClaims, TeamDirectory};
use crate::domain::registry::{Delivery, Registry};
use std::sync::Arc;
use tracing::Instrument as _;
use tracing_opentelemetry::OpenTelemetrySpanExt as _;

/// Longest fan-out waits to resolve one event's audience, retries included.
/// The consumer waits on it, so every stream in the process (and its
/// heartbeats) waits too; past it the lookup counts as a transient failure.
pub const RESOLVE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(2);

/// One broker record as the consumer hands it to fan-out.
#[derive(Debug, Clone)]
pub struct Consumed {
    /// What the record means for streams.
    pub record: StreamRecord,
    /// The publisher's trace context from the record's headers, when it
    /// carried one.
    pub trace: Option<opentelemetry::Context>,
    /// The record's broker timestamp, in Unix milliseconds.
    pub published_ms: Option<u64>,
    /// Published before this process' consumer started: read while it fills
    /// the feed, kept for resuming streams but delivered to no stream live.
    pub backfill: bool,
}

/// Fans consumed events out to the registry's streams.
pub struct FanOut<A, T, C, G> {
    registry: Arc<Registry>,
    resolver: Arc<AudienceResolver<A, T, C, G>>,
    feed: Arc<StreamFeed>,
}

impl<A, T, C, G> Clone for FanOut<A, T, C, G> {
    fn clone(&self) -> Self {
        Self {
            registry: self.registry.clone(),
            resolver: self.resolver.clone(),
            feed: self.feed.clone(),
        }
    }
}

impl<A, T, C, G> FanOut<A, T, C, G>
where
    A: AccessDirectory,
    T: TeamDirectory,
    C: ContactDirectory,
    G: GithubClaims,
{
    /// Fan out to `registry`, resolving audiences with `resolver` and keeping
    /// events in `feed`.
    pub fn new(
        registry: Arc<Registry>,
        resolver: Arc<AudienceResolver<A, T, C, G>>,
        feed: Arc<StreamFeed>,
    ) -> Self {
        Self {
            registry,
            resolver,
            feed,
        }
    }

    /// The feed resuming streams replay from.
    pub fn feed(&self) -> &StreamFeed {
        &self.feed
    }

    /// Hand every stream a heartbeat: the consumer is making progress.
    pub fn heartbeat(&self) {
        self.registry.heartbeat();
    }

    /// Close every stream, at shutdown.
    pub fn close_all(&self, reason: CloseReason) {
        self.registry.close_all(reason);
    }

    /// Fan one consumed record out.
    pub async fn publish(&self, consumed: Consumed) {
        let Consumed {
            record,
            trace,
            published_ms,
            backfill,
        } = consumed;

        for invalidation in &record.invalidations {
            self.resolver.caches().invalidate(invalidation);
            if let Invalidation::BotDeleted { bot_id } = invalidation {
                self.registry.close_bot(*bot_id, CloseReason::BotDeleted);
            }
        }
        let Some(public) = record.event else {
            return;
        };
        let now_ms = u64::try_from(chrono::Utc::now().timestamp_millis()).unwrap_or_default();
        let entry = self.feed.keep(public, trace, published_ms, now_ms);
        // Published before the process started: no open stream was waiting
        // for it live, and a resuming one replays it from the feed.
        if backfill {
            return;
        }
        if let Some(published_ms) = published_ms {
            crate::metrics::metrics()
                .fan_out_lag_ms
                .record(now_ms.saturating_sub(published_ms), &[]);
        }

        // Most events reach no stream in this process: they cost one lookup
        // and no span.
        let matches = self.registry.matching(&entry.event, entry.stage);
        if matches.is_empty() {
            return;
        }

        let fan_out_span = tracing::info_span!(
            "events.stream.fan_out",
            event.id = %entry.event.event_id,
            event.name = %entry.event.event_name,
            entity.type = %entry.event.entity_type,
            entity.id = %entry.event.entity_id,
            audience.class = audience_class(&entry.audience),
            matched_streams = matches.len(),
            accessor_count = tracing::field::Empty,
            cache_hit = tracing::field::Empty,
            delivered = tracing::field::Empty,
        );
        // Before the span is entered or read, or it keeps an empty parent.
        if let Some(parent) = &entry.trace {
            let _ = fan_out_span.set_parent(parent.clone());
        }
        async {
            let span = tracing::Span::current();
            let candidates: Vec<Candidate<'_>> = matches
                .iter()
                .map(|matched| Candidate {
                    principal: &matched.principal,
                    scope: matched.scope,
                    preview: matched.preview,
                })
                .collect();
            let resolved = tokio::time::timeout(
                RESOLVE_TIMEOUT,
                self.resolver.resolve_retrying(&entry.audience, &candidates),
            )
            .await
            .unwrap_or_else(|_| {
                Err(rootcause::report!(
                    "resolving the audience took longer than {RESOLVE_TIMEOUT:?}"
                ))
            });
            let admitted = match resolved {
                Ok(resolution) => {
                    if let Some(count) = resolution.accessor_count {
                        span.record("accessor_count", count);
                    }
                    if let Some(hit) = resolution.cache_hit {
                        span.record("cache_hit", hit);
                    }
                    resolution.admitted
                }
                Err(error) => {
                    // Nobody can be shown to be in the audience, or out of
                    // it. A stream never stays open past an event it may have
                    // missed: each one that could have received it closes as
                    // lagged, and a resuming client replays it, with access
                    // resolved again then.
                    tracing::error!(
                        error = ?error,
                        streams = matches.len(),
                        "failed to resolve an event's audience; closing the streams it may reach"
                    );
                    for matched in &matches {
                        self.registry.close(matched.id, CloseReason::Lagged);
                    }
                    span.record("delivered", 0);
                    return;
                }
            };

            // Only an agent teammate's delivery opens a span under it, and
            // only when the record carried the publisher's trace.
            let trace = entry
                .trace
                .as_ref()
                .map(|_| span.context())
                .filter(crate::domain::stream::has_span);
            let mut delivered = 0_usize;
            for (matched, admitted) in matches.iter().zip(admitted) {
                if !admitted {
                    continue;
                }
                let delivery = Delivery {
                    seq: entry.seq,
                    event: entry.event.clone(),
                    trace: trace.clone(),
                };
                if self.registry.deliver(matched.id, delivery) {
                    delivered += 1;
                }
            }
            span.record("delivered", delivered);
        }
        .instrument(fan_out_span)
        .await;
    }
}
