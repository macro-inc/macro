//! Bounded framing budgets and consolidated turn-polling timing policy.

use std::num::NonZeroU32;
use std::time::Duration;

use super::ids::DomainError;

/// Default and maximum byte budget for a single JSONL transcript read (16 MiB).
pub const DEFAULT_BATCH_LIMIT_BYTES: u64 = 16 * 1024 * 1024;

/// Typed upper bound (`1..=16 MiB`) on a single JSONL transcript read batch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct TranscriptBatchLimit(u64);

impl TranscriptBatchLimit {
    pub const MAX: Self = Self(DEFAULT_BATCH_LIMIT_BYTES);

    /// Construct a bounded batch limit in `1..=16 MiB`.
    pub const fn try_new(bytes: u64) -> Result<Self, DomainError> {
        if bytes == 0 || bytes > DEFAULT_BATCH_LIMIT_BYTES {
            return Err(DomainError::InvalidBatchLimit {
                value: bytes,
                max: DEFAULT_BATCH_LIMIT_BYTES,
            });
        }
        Ok(Self(bytes))
    }

    #[must_use]
    pub const fn bytes(self) -> u64 {
        self.0
    }
}

impl Default for TranscriptBatchLimit {
    fn default() -> Self {
        Self::MAX
    }
}

/// Consolidated timing and retry thresholds shared across `herdr-acp`,
/// `AdoptedSessionManager`, and `AcpMux`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TurnPollingPolicy {
    pub poll_interval: Duration,
    pub status_every: NonZeroU32,
    pub settled_checks: NonZeroU32,
    pub settled_quiet: Duration,
    pub quiet_start: Duration,
    pub missing_target_checks: NonZeroU32,
    pub interrupt_presses: NonZeroU32,
    pub interrupt_checks: NonZeroU32,
    pub closed_check_every: NonZeroU32,
    pub closed_check_timeout: Duration,
    pub adopted_list_timeout: Duration,
    pub live_session_lookups: NonZeroU32,
}

impl TurnPollingPolicy {
    /// Production defaults matching the audited `herdr-acp` and adopted
    /// session timing contract.
    pub const DEFAULT: Self = Self {
        poll_interval: Duration::from_millis(250),
        status_every: NonZeroU32::new(4).unwrap(),
        settled_checks: NonZeroU32::new(3).unwrap(),
        settled_quiet: Duration::from_secs(3),
        quiet_start: Duration::from_secs(20),
        missing_target_checks: NonZeroU32::new(5).unwrap(),
        interrupt_presses: NonZeroU32::new(3).unwrap(),
        interrupt_checks: NonZeroU32::new(4).unwrap(),
        closed_check_every: NonZeroU32::new(20).unwrap(),
        closed_check_timeout: Duration::from_secs(2),
        adopted_list_timeout: Duration::from_secs(4),
        live_session_lookups: NonZeroU32::new(3).unwrap(),
    };
}

impl Default for TurnPollingPolicy {
    fn default() -> Self {
        Self::DEFAULT
    }
}
