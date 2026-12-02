//! Wakes, and the rules they follow.

#[cfg(test)]
mod test;

use agent_wake::WakeId;
use chrono::{DateTime, TimeDelta, Utc};
use macro_user_id::user_id::MacroUserIdStr;
use uuid::Uuid;

/// A wake with no model call for this long, and no finish, has ended.
pub const WAKE_IDLE_CLOSE: TimeDelta = TimeDelta::minutes(15);

/// The longest a wake runs, however long it stays open.
pub const WAKE_MAX: TimeDelta = TimeDelta::hours(8);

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

/// Where a person stands on a teammate's team, as the limits ask it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TeamStanding {
    /// Its owner or an admin: sets limits.
    Admin,
    /// Any other member: reads the team's month.
    Member,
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

impl BillingError {
    /// A storage or dependency error, as [`Self::Internal`].
    pub fn internal<E: std::error::Error + Send + Sync + 'static>(error: E) -> Self {
        Self::Internal(rootcause::Report::new(error).into_dynamic())
    }
}

impl From<rootcause::Report> for BillingError {
    fn from(report: rootcause::Report) -> Self {
        Self::Internal(report)
    }
}
