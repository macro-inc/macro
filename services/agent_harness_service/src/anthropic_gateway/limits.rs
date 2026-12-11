//! Per-owner limits on the gateway's Anthropic calls, counted in this process.
//!
//! Admission checks the owner's allowance before each call, but a call's
//! usage is recorded only when its answer ends, so every call in flight
//! passes against the same unspent allowance (and a recorded call's usage
//! lands a moment later). [`CallLimits::start`] caps an owner's calls in
//! flight, bounding roughly how far they can overrun it and how much of
//! Macro's organisation-wide Anthropic rate limit one owner can hold.
//!
//! A call whose caller hung up is still read to its end, so it is billed: it
//! moves from the owner's live calls to their draining ones, which have their
//! own, looser cap. An interrupted answer so frees a live slot at once, while
//! an owner's upstream calls stay bounded by both caps together. A
//! `count_tokens` call records no usage, so its allowance never runs out:
//! [`CallLimits::pace_count_tokens`] also bounds how often an owner sends one.
//!
//! The counts are per replica, so the service-wide bound is the per-owner
//! limit times the replica count.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use macro_user_id::user_id::MacroUserIdStr;
use tokio::sync::watch;
use tokio::time::Instant;

#[cfg(test)]
mod test;

/// An owner's (session owner's or brain payer's) model calls in flight at
/// once, `count_tokens` included: enough for one runtime's parallel
/// subagents, or a few sessions or teammates at a time.
pub(super) const MAX_CALLS_IN_FLIGHT: u16 = 16;
/// An owner's calls still read after their callers hung up (an interrupted
/// answer, a cancelled wake). A drain lasts as long as the answer would have,
/// so this allows two caps' worth of interrupts before new calls wait.
pub(super) const MAX_CALLS_DRAINING: u16 = 32;
/// When a call refused for [`MAX_CALLS_IN_FLIGHT`] or [`MAX_CALLS_DRAINING`]
/// is retried. Answers run
/// for seconds to minutes, so an immediate retry would only be refused again.
pub(super) const IN_FLIGHT_RETRY_AFTER: Duration = Duration::from_secs(5);
/// `count_tokens` calls an owner may send back to back.
pub(super) const COUNT_TOKENS_BURST: u16 = 30;
/// How often an owner may send a `count_tokens` call, once its burst is spent.
pub(super) const COUNT_TOKENS_INTERVAL: Duration = Duration::from_secs(1);

type Owner = MacroUserIdStr<'static>;

/// One owner's calls upstream.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(super) struct Held {
    /// Calls whose caller is still reading the answer.
    pub(super) live: u16,
    /// Calls whose caller hung up, still read so they are billed.
    pub(super) draining: u16,
}

/// Every owner with a call upstream; a watch so a change can be awaited.
type HeldCalls = watch::Sender<HashMap<Owner, Held>>;

/// Calls in flight per owner, and when each owner may send its next
/// `count_tokens` call.
pub(super) struct CallLimits {
    in_flight: Arc<HeldCalls>,
    count_tokens: Mutex<HashMap<Owner, Instant>>,
    max_in_flight: u16,
    max_draining: u16,
    count_tokens_pace: Pace,
}

impl Default for CallLimits {
    fn default() -> Self {
        Self {
            in_flight: Arc::new(watch::Sender::new(HashMap::new())),
            count_tokens: Mutex::default(),
            max_in_flight: MAX_CALLS_IN_FLIGHT,
            max_draining: MAX_CALLS_DRAINING,
            count_tokens_pace: Pace {
                burst: COUNT_TOKENS_BURST,
                interval: COUNT_TOKENS_INTERVAL,
            },
        }
    }
}

/// One of an owner's calls in flight, given back when dropped.
pub(super) struct InFlightSlot {
    in_flight: Arc<HeldCalls>,
    owner: Owner,
    draining: bool,
    /// The owner's live calls, this one included, when it started.
    pub(super) held: u16,
}

impl InFlightSlot {
    /// The caller hung up: count the call as draining, freeing its live slot.
    pub(super) fn drain(&mut self) {
        if std::mem::replace(&mut self.draining, true) {
            return;
        }
        self.in_flight.send_modify(|in_flight| {
            if let Some(held) = in_flight.get_mut(&self.owner) {
                held.live = held.live.saturating_sub(1);
                held.draining = held.draining.saturating_add(1);
            }
        });
    }
}

impl Drop for InFlightSlot {
    fn drop(&mut self) {
        self.in_flight.send_modify(|in_flight| {
            if let Some(held) = in_flight.get_mut(&self.owner) {
                let count = if self.draining {
                    &mut held.draining
                } else {
                    &mut held.live
                };
                *count = count.saturating_sub(1);
                if *held == Held::default() {
                    in_flight.remove(&self.owner);
                }
            }
        });
    }
}

/// A burst of calls back to back, then one per interval (a token bucket,
/// kept as the time it is next full).
#[derive(Debug, Clone, Copy)]
struct Pace {
    burst: u16,
    interval: Duration,
}

impl Pace {
    /// Take one call from the bucket that is next full at `full_at` (in the
    /// past for a full bucket): the bucket's new `full_at`, or how long until
    /// it holds a call again.
    fn take(self, full_at: Instant, now: Instant) -> Result<Instant, Duration> {
        let full_at = full_at.max(now);
        let tolerance = self.interval * u32::from(self.burst.saturating_sub(1));
        match (full_at - now).checked_sub(tolerance) {
            Some(wait) if !wait.is_zero() => Err(wait),
            _ => Ok(full_at + self.interval),
        }
    }
}

impl CallLimits {
    /// Start one of `owner`'s calls, or `None` when it already has
    /// [`MAX_CALLS_IN_FLIGHT`] live or [`MAX_CALLS_DRAINING`] draining.
    pub(super) fn start(&self, owner: &Owner) -> Option<InFlightSlot> {
        let mut live = None;
        self.in_flight.send_if_modified(|in_flight| {
            let held = in_flight.get(owner).copied().unwrap_or_default();
            if held.live >= self.max_in_flight || held.draining >= self.max_draining {
                return false;
            }
            let held = Held {
                live: held.live + 1,
                ..held
            };
            in_flight.insert(owner.clone(), held);
            live = Some(held.live);
            true
        });
        let held = live?;
        Some(InFlightSlot {
            in_flight: Arc::clone(&self.in_flight),
            owner: owner.clone(),
            draining: false,
            held,
        })
    }

    /// Every owner's calls upstream, as they change.
    #[cfg(test)]
    pub(super) fn watch(&self) -> watch::Receiver<HashMap<Owner, Held>> {
        self.in_flight.subscribe()
    }

    /// Spend one of `owner`'s `count_tokens` calls, or say how long until it
    /// has one.
    pub(super) fn pace_count_tokens(&self, owner: &Owner) -> Result<(), Duration> {
        self.pace_count_tokens_at(owner, Instant::now())
    }

    fn pace_count_tokens_at(&self, owner: &Owner, now: Instant) -> Result<(), Duration> {
        let mut buckets = self
            .count_tokens
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        // A full bucket is the same as none.
        buckets.retain(|_, full_at| *full_at > now);
        let full_at = buckets.get(owner).copied().unwrap_or(now);
        let full_at = self.count_tokens_pace.take(full_at, now)?;
        buckets.insert(owner.clone(), full_at);
        Ok(())
    }
}
