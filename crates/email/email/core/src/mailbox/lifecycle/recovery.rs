//! Keeps an inbox removal from stalling. A Microsoft subscription cleanup that
//! keeps failing stops holding the teardown back, and a teardown whose delete
//! message was lost is sent again. Both follow the host's switch; off, a
//! removal runs as it did before it existed.

use super::{InboxLifecycleEffect, InboxLifecycleLease};
use chrono::{DateTime, Utc};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use uuid::Uuid;

/// How long a failing subscription cleanup holds the rest of a removal back.
/// Microsoft drops a subscription at its configured expiry, and the webhook
/// ignores notifications for a link that is not syncing, so a subscription left
/// behind does not resume ingestion.
pub const CLEANUP_GIVE_UP_AFTER: Duration = Duration::from_secs(30 * 60);

/// How long one Microsoft subscription cleanup attempt may run while recovery
/// is enabled. Kept well below the outbox claim's three-minute lease so a slow
/// or stalled provider call fails in time for `finish_effect(Done)` to settle
/// `LeftToExpire` while the lease is still valid.
pub const CLEANUP_ATTEMPT_TIMEOUT: Duration = Duration::from_secs(2 * 60);

/// How long after a delete message is sent it is sent again if the inbox is
/// still there. This gives ordinary purges time to finish; very large or slow
/// purges can overlap a resend and rely on the purge's per-batch lock.
pub const FIRST_RESEND_AFTER: Duration = Duration::from_secs(60 * 60);

/// The longest wait between two resends of one inbox's delete message.
pub const MAX_RESEND_AFTER: Duration = Duration::from_secs(24 * 60 * 60);

/// How long after its removal started an inbox with no removal work queued
/// counts as stalled.
pub const STALLED_AFTER: Duration = FIRST_RESEND_AFTER;

/// The most stalled removals one sweep resumes.
pub const STALLED_LIMIT: u32 = 100;

/// Last inbox inspected by a bounded removal sweep.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RemovalCursor {
    /// When removal was requested, the leading ordering key.
    pub requested_at: DateTime<Utc>,
    /// Breaks ties between removals requested at the same time.
    pub link_id: Uuid,
}

/// A committed recovery page and where the next sweep continues.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct RemovalSweep {
    /// Inboxes whose delete was queued by this sweep.
    pub resumed: Vec<Uuid>,
    /// Next page boundary, or `None` to start over after the end.
    pub next: Option<RemovalCursor>,
}

/// Turns removal recovery on. The host sets it from its feature flag.
#[derive(Debug, Clone, Default)]
pub struct RemovalRecovery(Arc<AtomicBool>);

impl RemovalRecovery {
    pub fn enabled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }

    /// Returns whether it was on before.
    pub fn set(&self, enabled: bool) -> bool {
        self.0.swap(enabled, Ordering::Relaxed)
    }
}

/// What becomes of a claimed effect's outbox row once the effect ran.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EffectOutcome {
    /// The row is deleted.
    Done,
    /// The effect failed and runs again after a backoff that grows with its
    /// attempts.
    Retry,
    /// The effect ran, and runs again after `after` unless the work it started
    /// removes the row first.
    Resend { after: Duration },
}

/// How a run ended, as its span and logs name it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Disposition {
    Done,
    Retry,
    Resend {
        after: Duration,
    },
    /// A failing subscription cleanup that gave up and lets the removal go on.
    LeftToExpire,
}

impl Disposition {
    pub(super) fn outcome(self) -> EffectOutcome {
        match self {
            Self::Done | Self::LeftToExpire => EffectOutcome::Done,
            Self::Retry => EffectOutcome::Retry,
            Self::Resend { after } => EffectOutcome::Resend { after },
        }
    }

    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Done => "done",
            Self::Retry => "retry",
            Self::Resend { .. } => "resend",
            Self::LeftToExpire => "left_to_expire",
        }
    }
}

/// Decides whether an attempt is bounded by a timeout. Off, or for any other
/// effect, attempts keep their existing unbounded behavior.
pub(super) fn attempt_timeout(recovery: bool, effect: &InboxLifecycleEffect) -> Option<Duration> {
    (recovery && matches!(effect, InboxLifecycleEffect::CleanupMicrosoftWatches { .. }))
        .then_some(CLEANUP_ATTEMPT_TIMEOUT)
}

/// Decides a run's disposition. Off, an effect that succeeded is done and one
/// that failed is retried, as before recovery existed.
pub(super) fn disposition(
    recovery: bool,
    lease: &InboxLifecycleLease,
    succeeded: bool,
) -> Disposition {
    match (&lease.effect, succeeded) {
        (InboxLifecycleEffect::DeleteMailbox { .. }, true) if recovery => Disposition::Resend {
            after: resend_after(lease.attempts),
        },
        (_, true) => Disposition::Done,
        (InboxLifecycleEffect::CleanupMicrosoftWatches { .. }, false)
            if recovery && lease.queued_for >= CLEANUP_GIVE_UP_AFTER =>
        {
            Disposition::LeftToExpire
        }
        (_, false) => Disposition::Retry,
    }
}

/// Doubles from [`FIRST_RESEND_AFTER`] with each send, up to
/// [`MAX_RESEND_AFTER`], so a mailbox whose purge keeps failing is not purged
/// over and over.
fn resend_after(attempts: i32) -> Duration {
    let doublings = u32::try_from(attempts.saturating_sub(1))
        .unwrap_or(0)
        .min(31);
    FIRST_RESEND_AFTER
        .saturating_mul(1 << doublings)
        .min(MAX_RESEND_AFTER)
}
