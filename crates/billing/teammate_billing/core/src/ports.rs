//! Ports of the teammate wake domain.

use chrono::{DateTime, Utc};
use macro_user_id::user_id::MacroUserIdStr;

use agent_wake::WakeId;

use super::models::{Wake, WakeStamp};

/// The server's clock.
pub trait Clock: Send + Sync + 'static {
    /// Now.
    fn now(&self) -> DateTime<Utc>;
}

/// The system clock.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> DateTime<Utc> {
        Utc::now()
    }
}

/// What a stamp did to its wake.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StampOutcome {
    /// The wake's first model call.
    Started,
    /// A later model call of an open wake.
    Extended,
    /// The wake is finished, or another teammate's: nothing changed.
    Ignored,
}

/// What a finish did to its wake.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FinishOutcome {
    /// The wake is marked finished.
    Finished,
    /// No open wake of the teammate has that id: it never called the model,
    /// or it already finished. Nothing changed.
    Unknown,
}

/// The wake ledger: wakes as model calls stamp them.
pub trait WakeLedger: Send + Sync + 'static {
    /// The storage error.
    type Err: std::error::Error + Send + Sync + 'static;

    /// Record a model call of the stamp's wake at `at`.
    fn stamp(
        &self,
        stamp: &WakeStamp,
        at: DateTime<Utc>,
    ) -> impl Future<Output = Result<StampOutcome, Self::Err>> + Send;

    /// Mark the teammate's open wake finished at `at`.
    fn finish(
        &self,
        agent: &MacroUserIdStr<'_>,
        wake: WakeId,
        at: DateTime<Utc>,
    ) -> impl Future<Output = Result<FinishOutcome, Self::Err>> + Send;

    /// The teammate's wake with that id, if it has one.
    fn wake(
        &self,
        agent: &MacroUserIdStr<'_>,
        wake: WakeId,
    ) -> impl Future<Output = Result<Option<Wake>, Self::Err>> + Send;
}
