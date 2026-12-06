//! The process' recent public events, kept for streams that resume.
//!
//! Every public event this process consumes is kept for
//! [`FEED_RETENTION`], at most [`FEED_CAPACITY`] of them. A stream that asks
//! to `resume=true` with the broker id of the last event it saw replays the
//! ones minted or published from [`RESUME_LOOKBACK`] before that id on.
//! Events older than that, or consumed while this process was not running,
//! are missed: webhooks are the durable delivery.
//!
//! Each kept event gets a sequence number in consumption order, which is how
//! a stream's replay and its live deliveries meet without a gap or a repeat.
//!
//! A freshly started process fills its feed first: its consumer starts
//! [`FEED_RETENTION`] back and keeps what was published before it started
//! without delivering it live, so a client reconnecting to it after a deploy
//! still replays its last two minutes. Resuming streams wait for the fill, at
//! most [`FILL_WAIT`].

#[cfg(test)]
mod test;

use crate::domain::models::{NormalizedEvent, PublicStreamEvent};
use event_access::{Audience, Stage};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use tokio::sync::watch;
use uuid::Uuid;

/// How long the feed keeps an event: covers a reconnect's backoff, and the
/// gap between a runtime learning of a newly bound agent and its stream
/// covering that agent. Longer catch-up is what webhooks are for.
pub const FEED_RETENTION: Duration = Duration::from_secs(120);

/// Most events the feed keeps.
pub const FEED_CAPACITY: usize = 4_096;

/// How far before a resumed event id's mint time its replay starts: events
/// minted or published that close before it may be consumed after it, since
/// a process reads the partitions in its own order, and clocks differ.
pub const RESUME_LOOKBACK: Duration = Duration::from_secs(5);

/// Longest a resuming stream waits for a freshly started process to fill
/// its feed before it replays what is there.
pub const FILL_WAIT: Duration = Duration::from_secs(10);

/// An event's position in this process' feed: consumption order.
pub type FeedSeq = u64;

/// One public event as this process consumed it.
#[derive(Debug)]
pub struct FeedEntry {
    /// Its position in the feed.
    pub seq: FeedSeq,
    /// When this process consumed it, in Unix milliseconds.
    pub consumed_ms: u64,
    /// The broker record's timestamp (when it was published), in Unix
    /// milliseconds, when it had one.
    pub published_ms: Option<u64>,
    /// The event.
    pub event: Arc<NormalizedEvent>,
    /// Whose current access decides who receives it.
    pub audience: Audience,
    /// Rollout stage: `preview` events reach only flagged users.
    pub stage: Stage,
    /// The trace context of the broker record it came from, when the
    /// publisher sent one. Only an agent teammate's delivery continues it.
    pub trace: Option<opentelemetry::Context>,
}

impl FeedEntry {
    /// When the event was minted (its UUIDv7 id), or else consumed.
    fn minted_ms(&self) -> u64 {
        Uuid::parse_str(&self.event.event_id)
            .ok()
            .and_then(uuid_v7_ms)
            .unwrap_or(self.consumed_ms)
    }

    /// The later of when it was minted and when it was published: what a
    /// replay goes by. An outbox publishes some events long after it minted
    /// their ids; a client that saw an event published before them has not
    /// seen them.
    fn replay_ms(&self) -> u64 {
        self.minted_ms().max(self.published_ms.unwrap_or_default())
    }
}

/// What a resuming stream replays.
#[derive(Debug, Default)]
pub struct Replay {
    /// The kept events to replay, in consumption order.
    pub entries: Vec<Arc<FeedEntry>>,
    /// The last sequence the feed had handed out: live deliveries at or
    /// before it were already considered by the replay.
    pub through: FeedSeq,
}

/// The process' recent public events.
pub struct StreamFeed {
    inner: Mutex<FeedInner>,
    capacity: usize,
    retention: Duration,
    /// Whether the feed holds what was published in the retention before the
    /// process started (or its consumer gave up filling it).
    filled: watch::Sender<bool>,
}

struct FeedInner {
    last_seq: FeedSeq,
    recent: VecDeque<Arc<FeedEntry>>,
    /// Events dropped for capacity while younger than the retention.
    evicted_early: u64,
}

impl Default for StreamFeed {
    fn default() -> Self {
        Self::new(FEED_CAPACITY, FEED_RETENTION)
    }
}

impl StreamFeed {
    /// A feed keeping at most `capacity` events for at most `retention`,
    /// with nothing to fill.
    pub fn new(capacity: usize, retention: Duration) -> Self {
        let feed = Self::unfilled(capacity, retention);
        feed.filled();
        feed
    }

    /// A feed a consumer fills before resuming streams replay from it, and
    /// says when it is done ([`Self::filled`]).
    pub fn unfilled(capacity: usize, retention: Duration) -> Self {
        Self {
            inner: Mutex::new(FeedInner {
                last_seq: 0,
                recent: VecDeque::with_capacity(capacity),
                evicted_early: 0,
            }),
            capacity,
            retention,
            filled: watch::Sender::new(false),
        }
    }

    /// The feed is filled, or its consumer gave up: resuming streams replay.
    pub fn filled(&self) {
        self.filled.send_replace(true);
    }

    /// Wait until the feed is filled, at most `timeout`. Returns whether it
    /// is.
    pub async fn wait_filled(&self, timeout: Duration) -> bool {
        let mut filled = self.filled.subscribe();
        tokio::time::timeout(timeout, filled.wait_for(|filled| *filled))
            .await
            .is_ok_and(|filled| filled.is_ok())
    }

    fn lock(&self) -> MutexGuard<'_, FeedInner> {
        // Every mutation under the lock is a single push or pop.
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn retention_ms(&self) -> u64 {
        u64::try_from(self.retention.as_millis()).unwrap_or(u64::MAX)
    }

    /// Keep one consumed event, dropping what is past the retention or the
    /// capacity, and return it with its sequence number. Dropping one for
    /// capacity before its retention counts as an early eviction
    /// (`events.stream.feed_evicted_early`): resuming streams then replay
    /// less than [`FEED_RETENTION`].
    pub fn keep(
        &self,
        event: PublicStreamEvent,
        trace: Option<opentelemetry::Context>,
        published_ms: Option<u64>,
        consumed_ms: u64,
    ) -> Arc<FeedEntry> {
        let oldest_kept = consumed_ms.saturating_sub(self.retention_ms());
        let mut inner = self.lock();
        inner.last_seq += 1;
        let entry = Arc::new(FeedEntry {
            seq: inner.last_seq,
            consumed_ms,
            published_ms,
            event: Arc::new(event.event),
            audience: event.audience,
            stage: event.stage,
            trace,
        });
        let mut evicted_early = 0;
        while let Some(oldest) = inner.recent.front() {
            if oldest.consumed_ms < oldest_kept {
                inner.recent.pop_front();
            } else if inner.recent.len() >= self.capacity {
                inner.recent.pop_front();
                evicted_early += 1;
            } else {
                break;
            }
        }
        if self.capacity > 0 {
            inner.recent.push_back(entry.clone());
        }
        inner.evicted_early += evicted_early;
        let window_ms = inner.recent.front().map(|oldest| {
            consumed_ms.saturating_sub(oldest.published_ms.unwrap_or(oldest.consumed_ms))
        });
        drop(inner);
        let metrics = crate::metrics::metrics();
        if evicted_early > 0 {
            metrics.feed_evicted_early.add(evicted_early, &[]);
        }
        if let Some(window_ms) = window_ms {
            metrics.feed_window_ms.record(window_ms, &[]);
        }
        entry
    }

    /// Events dropped for capacity while younger than the retention, since
    /// the process started.
    pub fn evicted_early(&self) -> u64 {
        self.lock().evicted_early
    }

    /// The kept events minted or published at or after `since_ms`, except
    /// `event_id` (the one the client named), and where the replay leaves
    /// off.
    ///
    /// By time, not where each event sits here: processes
    /// consume the topics in their own order, so the events after an id on
    /// one can sit before it on another. Looking back a little more repeats
    /// some the client saw, which it drops by id.
    pub fn since(&self, since_ms: u64, event_id: &str, now_ms: u64) -> Replay {
        // Pruning happens on keep, so a quiet feed can still hold events past
        // the retention; never replay those.
        let oldest_kept = now_ms.saturating_sub(self.retention_ms());
        let inner = self.lock();
        let entries = inner
            .recent
            .iter()
            .filter(|entry| entry.consumed_ms >= oldest_kept)
            .filter(|entry| entry.event.event_id != event_id)
            .filter(|entry| entry.replay_ms() >= since_ms)
            .cloned()
            .collect();
        Replay {
            entries,
            through: inner.last_seq,
        }
    }
}

/// When a UUIDv7 was minted, in Unix milliseconds; `None` for any other id.
pub fn uuid_v7_ms(id: Uuid) -> Option<u64> {
    if id.get_version_num() != 7 {
        return None;
    }
    let (seconds, nanos) = id.get_timestamp()?.to_unix();
    Some(seconds.saturating_mul(1_000) + u64::from(nanos / 1_000_000))
}
