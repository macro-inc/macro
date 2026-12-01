//! Wakes, and the rules they follow.

#[cfg(test)]
mod test;

use chrono::{DateTime, DurationRound, TimeDelta, Utc};
use macro_user_id::user_id::MacroUserIdStr;
use uuid::Uuid;

/// The header a teammate's runtime names its wake in: the same UUIDv7 the
/// vault takes.
pub const WAKE_HEADER: &str = "x-macro-agent-session-id";

/// A wake with no model call for this long, and no finish, has ended.
pub const WAKE_IDLE_CLOSE: TimeDelta = TimeDelta::minutes(15);

/// The longest a wake runs, however long it stays open.
pub const WAKE_MAX: TimeDelta = TimeDelta::hours(8);

/// How old a wake id may be, by the server's clock.
const WAKE_PAST: TimeDelta = TimeDelta::hours(24);

/// How far ahead of the server's clock a wake id may be.
const WAKE_FUTURE: TimeDelta = TimeDelta::minutes(5);

/// The namespace of ids this crate derives (synthetic wakes).
const NAMESPACE: Uuid = Uuid::from_u128(0x6a1e_51c2_0b7d_4f0e_9a8b_7c3d_2e1f_0a5b);

/// One run of a teammate's brain, named by its runtime.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct WakeId(pub Uuid);

impl WakeId {
    /// The wake a header names: a UUIDv7 from the last day, at most five
    /// minutes ahead of `now`. Anything else names no wake.
    pub fn parse(header: &str, now: DateTime<Utc>) -> Option<Self> {
        let id = Uuid::parse_str(header.trim()).ok()?;
        if id.get_version_num() != 7 {
            return None;
        }
        let (seconds, nanos) = id.get_timestamp()?.to_unix();
        let at = DateTime::from_timestamp(i64::try_from(seconds).ok()?, nanos)?;
        (at >= now - WAKE_PAST && at <= now + WAKE_FUTURE).then_some(Self(id))
    }

    /// The wake model calls that name none belong to: one per teammate per
    /// clock hour.
    pub fn unattributed(agent: &MacroUserIdStr<'_>, at: DateTime<Utc>) -> Self {
        let hour = at
            .duration_trunc(TimeDelta::hours(1))
            .unwrap_or(at)
            .timestamp();
        let name = format!("unattributed:{}:{hour}", agent.as_ref());
        Self(Uuid::new_v5(&NAMESPACE, name.as_bytes()))
    }
}

impl std::fmt::Display for WakeId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

/// What one model call tells the ledger about its wake.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WakeStamp {
    /// The wake.
    pub wake: WakeId,
    /// The teammate's account.
    pub agent: MacroUserIdStr<'static>,
    /// The teammate's team.
    pub team_id: Uuid,
}

/// A wake as the ledger holds it, by the server's clock only.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wake {
    /// The wake.
    pub id: WakeId,
    /// The first model call.
    pub first_seen_at: DateTime<Utc>,
    /// The end of the latest model call.
    pub last_seen_at: DateTime<Utc>,
    /// When the runtime said the wake finished.
    pub finished_at: Option<DateTime<Utc>>,
}

impl Wake {
    /// Whether the wake is still running at `now`: not finished, a model
    /// call within [`WAKE_IDLE_CLOSE`], and under [`WAKE_MAX`] old.
    pub fn is_running(&self, now: DateTime<Utc>) -> bool {
        self.finished_at.is_none()
            && now < self.last_seen_at + WAKE_IDLE_CLOSE
            && now < self.first_seen_at + WAKE_MAX
    }
}

/// Errors of the teammate wake domain.
#[derive(Debug, thiserror::Error)]
pub enum BillingError {
    /// The request breaks a rule.
    #[error("{0}")]
    InvalidInput(String),
    /// The wake or teammate does not exist or is not the caller's.
    #[error("{0} not found")]
    NotFound(&'static str),
    /// The caller may see it but not change it.
    #[error("{0}")]
    Forbidden(&'static str),
    /// Storage or another dependency failed.
    #[error("internal teammate billing error")]
    Internal(rootcause::Report),
}

impl From<rootcause::Report> for BillingError {
    fn from(report: rootcause::Report) -> Self {
        Self::Internal(report)
    }
}
