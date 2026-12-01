//! Ports of the teammate billing domain.

use chrono::{DateTime, Utc};
use chrono_tz::Tz;
use macro_user_id::user_id::MacroUserIdStr;
use uuid::Uuid;

use super::{
    models::{PendingSegment, Stretch, WakeId, WakeStamp},
    settle::Settled,
};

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
    /// A call of the teammate's own wake after it settled, stamped on its
    /// continuation.
    Continued,
    /// The wake is settled, or another teammate's: nothing changed.
    Ignored,
}

/// What a finish did to its wake.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FinishOutcome {
    /// The wake is marked finished.
    Finished,
    /// No open wake of the teammate has that id: it never called the model,
    /// or it already settled. Nothing changed.
    Unknown,
}

/// The wake ledger: wakes as model calls stamp them, and the segments that
/// claim their time.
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
        time_zone: Option<Tz>,
        at: DateTime<Utc>,
    ) -> impl Future<Output = Result<FinishOutcome, Self::Err>> + Send;

    /// Set the task the teammate's replies go on.
    fn set_standing_task(
        &self,
        agent: &MacroUserIdStr<'_>,
        team_id: Uuid,
        task_id: &str,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// Teammates with a wake that has ended by `now` and is not settled,
    /// oldest first, at most `limit`.
    fn agents_to_settle(
        &self,
        now: DateTime<Utc>,
        limit: u16,
    ) -> impl Future<Output = Result<Vec<MacroUserIdStr<'static>>, Self::Err>> + Send;

    /// From the first unsettled wake of the teammate to `now`, when it has one.
    fn unsettled_range(
        &self,
        agent: &MacroUserIdStr<'_>,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<Option<Stretch>, Self::Err>> + Send;

    /// Settle the teammate's ended wakes with [`super::settle::settle`],
    /// in one transaction holding the teammate: store their segments and mark
    /// them settled. `held` is when a person drove the teammate's computer.
    fn settle_agent(
        &self,
        agent: &MacroUserIdStr<'_>,
        now: DateTime<Utc>,
        held: &[Stretch],
    ) -> impl Future<Output = Result<Vec<Settled>, Self::Err>> + Send;

    /// Segments with no time entry yet that can be written now (a task to go
    /// on, not waiting to retry), oldest first, at most `limit`.
    fn pending_segments(
        &self,
        limit: u16,
    ) -> impl Future<Output = Result<Vec<PendingSegment>, Self::Err>> + Send;

    /// The segment's time entry is written.
    fn segment_logged(
        &self,
        wake: WakeId,
        started_at: DateTime<Utc>,
        entry_id: Uuid,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// Writing the segment failed: try again after `retry_at`.
    fn segment_failed(
        &self,
        wake: WakeId,
        started_at: DateTime<Utc>,
        retry_at: DateTime<Utc>,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// Segments settled before `before` whose entries are still not written
    /// (waiting for a standing task, or failing): a monitor's count.
    fn stuck_segments(
        &self,
        before: DateTime<Utc>,
    ) -> impl Future<Output = Result<i64, Self::Err>> + Send;

    /// The segment's job task is gone or out of the teammate's reach: its
    /// time goes on the standing task instead.
    fn segment_to_standing(
        &self,
        wake: WakeId,
        started_at: DateTime<Utc>,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;
}

/// When a person drove a teammate's computer, so its brain was held.
pub trait HeldTime: Send + Sync + 'static {
    /// The take-overs of the teammate's computer that overlap `range`.
    fn held(
        &self,
        agent: &MacroUserIdStr<'_>,
        range: Stretch,
    ) -> impl Future<Output = Result<Vec<Stretch>, rootcause::Report>> + Send;
}

/// Whether a teammate may put time on a task.
pub trait TaskAccess: Send + Sync + 'static {
    /// Whether the teammate can edit the task.
    fn can_edit(
        &self,
        agent: &MacroUserIdStr<'_>,
        task_id: &str,
    ) -> impl Future<Output = Result<bool, rootcause::Report>> + Send;
}

/// What billing reads and keeps besides the ledger: prices, minutes,
/// budgets, and each day's reconciliation.
pub trait BillingStore: Send + Sync + 'static {
    /// The storage error.
    type Err: std::error::Error + Send + Sync + 'static;

    /// The teammate's team, when the account is a teammate.
    fn team_of(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Option<Uuid>, Self::Err>> + Send;

    /// The teammates with time on the team in `[from, to)`: those on it now,
    /// and those whose wakes or computers were the team's then, so a
    /// teammate that left mid-month still counts on its month.
    fn team_agents(
        &self,
        team_id: Uuid,
        from: chrono::NaiveDate,
        to: chrono::NaiveDate,
    ) -> impl Future<Output = Result<Vec<MacroUserIdStr<'static>>, Self::Err>> + Send;

    /// The person's role on the team: `owner`, `admin`, `member`; none when
    /// they are not on it.
    fn role_on(
        &self,
        person: &MacroUserIdStr<'_>,
        team_id: Uuid,
    ) -> impl Future<Output = Result<Option<String>, Self::Err>> + Send;

    /// The rates in effect at `at`: the team's own, else the list price;
    /// for computer time, a size's own rate, else one for every size.
    /// `None` when the agent or any size has none (prices are data; none is
    /// an error).
    fn prices(
        &self,
        team_id: Uuid,
        at: DateTime<Utc>,
    ) -> impl Future<Output = Result<Option<super::pricing::Prices>, Self::Err>> + Send;

    /// The teammate's runtime minutes per day in `[from, to)`.
    fn agent_minutes(
        &self,
        agent: &MacroUserIdStr<'_>,
        from: chrono::NaiveDate,
        to: chrono::NaiveDate,
    ) -> impl Future<Output = Result<Vec<(chrono::NaiveDate, i64)>, Self::Err>> + Send;

    /// Its Macro-hosted computers' awake minutes per UTC day and computer
    /// size in `[from, to)`.
    fn computer_minutes(
        &self,
        agent: &MacroUserIdStr<'_>,
        from: chrono::NaiveDate,
        to: chrono::NaiveDate,
    ) -> impl Future<
        Output = Result<
            Vec<(
                chrono::NaiveDate,
                hosted_runtimes::domain::size::ComputerSize,
                i64,
            )>,
            Self::Err,
        >,
    > + Send;

    /// Time its unsettled wakes, and settled time not written as entries
    /// yet, have run since `since` (a month's start) by `now`, in seconds.
    fn open_wake_seconds(
        &self,
        agent: &MacroUserIdStr<'_>,
        since: DateTime<Utc>,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<i64, Self::Err>> + Send;

    /// Its budget, if it has one.
    fn budget(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Option<super::pricing::Budget>, Self::Err>> + Send;

    /// Set or clear its budget.
    fn set_budget(
        &self,
        agent: &MacroUserIdStr<'_>,
        budget: Option<&super::pricing::Budget>,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// Mark the owner told the budget of `month` (its first day) was
    /// reached; `false` when they already were.
    fn mark_told(
        &self,
        agent: &MacroUserIdStr<'_>,
        month: chrono::NaiveDate,
    ) -> impl Future<Output = Result<bool, Self::Err>> + Send;

    /// Teammates with settled segments, entries or brain usage on `day`.
    fn agents_active_on(
        &self,
        day: chrono::NaiveDate,
    ) -> impl Future<Output = Result<Vec<MacroUserIdStr<'static>>, Self::Err>> + Send;

    /// Compute and keep the teammate's reconciliation of `day` (UTC).
    fn reconcile_day(
        &self,
        agent: &MacroUserIdStr<'_>,
        day: chrono::NaiveDate,
    ) -> impl Future<Output = Result<super::bills::DayReconciliation, Self::Err>> + Send;
}
