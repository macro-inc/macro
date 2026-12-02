//! Ports of the teammate wake domain.

use chrono::{DateTime, Utc};
use macro_user_id::user_id::MacroUserIdStr;

use agent_wake::WakeId;

use super::models::{TeamStanding, Wake, WakeStamp};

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

/// Teams and the people on them, as their owners (`crates/team_agents`,
/// `crates/teams`) answer: never read here from their tables.
pub trait Teams: Send + Sync + 'static {
    /// The teammate's team, when the account is a teammate.
    fn team_of(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Option<uuid::Uuid>, rootcause::Report>> + Send;

    /// Where the person stands on the team; none when they are not on it.
    fn standing(
        &self,
        person: &MacroUserIdStr<'_>,
        team_id: uuid::Uuid,
    ) -> impl Future<Output = Result<Option<TeamStanding>, rootcause::Report>> + Send;

    /// The teammates on the team now.
    fn teammates_of(
        &self,
        team_id: uuid::Uuid,
    ) -> impl Future<Output = Result<Vec<MacroUserIdStr<'static>>, rootcause::Report>> + Send;
}

/// What spending limits keep: the limits, when a teammate reached one, and
/// which teammates' wakes were on a team.
pub trait SpendingStore: Send + Sync + 'static {
    /// The storage error.
    type Err: std::error::Error + Send + Sync + 'static;

    /// The teammates whose wakes were on the team over `[from, to)`, removed
    /// ones included.
    fn wake_agents(
        &self,
        team_id: uuid::Uuid,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> impl Future<Output = Result<Vec<MacroUserIdStr<'static>>, Self::Err>> + Send;

    /// The teammate's own limit, if it has one.
    fn budget(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Option<super::spending::Budget>, Self::Err>> + Send;

    /// Set or clear the teammate's own limit.
    fn set_budget(
        &self,
        agent: &MacroUserIdStr<'_>,
        budget: Option<&super::spending::Budget>,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// The team's limit on all its teammates, if it has one.
    fn team_budget(
        &self,
        team_id: uuid::Uuid,
    ) -> impl Future<Output = Result<Option<super::spending::Budget>, Self::Err>> + Send;

    /// Set or clear the team's limit on all its teammates.
    fn set_team_budget(
        &self,
        team_id: uuid::Uuid,
        budget: Option<&super::spending::Budget>,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// Keep that the teammate reached a limit in `month` (its first day) at
    /// `at`, unless it already did: when it first did, and whether that is
    /// now.
    fn mark_reached(
        &self,
        agent: &MacroUserIdStr<'_>,
        month: chrono::NaiveDate,
        at: DateTime<Utc>,
    ) -> impl Future<Output = Result<(DateTime<Utc>, bool), Self::Err>> + Send;

    /// Forget that `agents` reached a limit in `month`.
    fn clear_reached(
        &self,
        agents: &[MacroUserIdStr<'_>],
        month: chrono::NaiveDate,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;
}

/// What teammates' usage cost at API prices, as `ai_billing` counts it for
/// charging (`UsageReader::usage_cost_cents_by_user`).
pub trait UsageCost: Send + Sync + 'static {
    /// Each of `agents`' usage in `[from, to)`, in cents; one that used
    /// nothing may be left out.
    fn cost_cents(
        &self,
        agents: &[MacroUserIdStr<'static>],
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> impl Future<Output = Result<Vec<(MacroUserIdStr<'static>, i64)>, rootcause::Report>> + Send;
}

/// Where the month's first refusal of a teammate's model call is told: its
/// work log, where its owner sees it.
pub trait ReachedLog: Send + Sync + 'static {
    /// The teammate reached a limit in `month` (its first day): `spent_minor`
    /// against `limit_minor` cents.
    fn reached(
        &self,
        agent: &MacroUserIdStr<'static>,
        team_id: uuid::Uuid,
        month: chrono::NaiveDate,
        spent_minor: i64,
        limit_minor: i64,
    ) -> impl Future<Output = Result<(), rootcause::Report>> + Send;
}

/// Why the spending cap refused a teammate's model call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CapRefusal {
    /// The teammate's month reached a spending limit its team set, and the
    /// call is not part of the work in hand.
    Reached,
    /// The limits could not be read: refused, briefly.
    Unavailable,
}

/// A teammate's model call, as the cap asks it.
#[derive(Debug, Clone, Copy)]
pub struct CapCall<'a> {
    /// The teammate.
    pub agent: &'a MacroUserIdStr<'static>,
    /// Its team.
    pub team_id: uuid::Uuid,
    /// The wake the call names, if any.
    pub wake: Option<WakeId>,
}

/// The monthly spending cap every brain route asks before forwarding a
/// teammate's model call: `/brain/anthropic`, `/brain/fireworks`, and the
/// OpenAI and Gemini routes of `crates/brain_gateway`. Object-safe: the
/// gateways hold an `Arc<dyn SpendingCap>`.
pub trait SpendingCap: Send + Sync + 'static {
    /// Whether the call may go ahead now. The call's wake is stamped first,
    /// so work its runtime started before a limit was reached finishes on
    /// any provider.
    fn check<'a>(
        &'a self,
        call: CapCall<'a>,
    ) -> std::pin::Pin<Box<dyn Future<Output = Result<(), CapRefusal>> + Send + 'a>>;
}
