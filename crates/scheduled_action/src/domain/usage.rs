//! What a routine's runs spent on AI, read from `ai_usage` for the routine's
//! owner alone.
//!
//! A routine's spend arrives on two paths. Code steps, condition checks and
//! code rewrites are stamped with the routine, its root (the parent of a
//! sub-routine, else itself) and the run. Ask AI turns are not: they carry
//! the run's session id, which is the run's id, and are found through the
//! run's history record. A turn recorded more than [`FOLLOW_UP_AFTER`] after
//! its run ended is follow-up chat in the run's conversation: a run's
//! breakdown shows it apart, and a routine's totals leave it out. Drafting a
//! routine spends in a session of its own and is never counted here.
//!
//! A parent's numbers include its sub-routines: their stamped calls through
//! the root, their Ask AI turns through the runs of the sub-routines still
//! to run and of the newest finished one-time ones, which accumulate.
//!
//! Every read covers a bounded number of rows. A summary that runs out of
//! calls or runs shortens its window to the part read in full; one whose
//! routine has more sub-routines than a read covers is marked partial, as
//! is a list entry or a run that runs out. Partial totals are a lower
//! bound.
//!
//! Amounts are provider cost in micro-dollars, priced as billing prices them
//! (`ai_billing::FALLBACK_TOKEN_PRICES` for rows recorded before their model
//! had a price), so a share of the plan's allowance computed from
//! `counted_cost_micros` matches Settings › Usage.

#[cfg(test)]
mod test;

use std::collections::HashSet;
use std::sync::Arc;

use anyhow::{Result, bail};
use chrono::{DateTime, Duration, NaiveDate, Utc};
use entity_access::domain::models::{EntityAccessReceipt, OwnerAccessLevel};
use macro_user_id::user_id::MacroUserIdStr;
use macro_uuid::Uuid;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::ports::{RoutineUsageRepo, RoutineUsageService, ScheduledActionRepo};
use super::service::granted_action;

/// Ask AI turns recorded later than this after their run ended are follow-up
/// chat, not the run's work.
pub const FOLLOW_UP_AFTER: Duration = Duration::seconds(30);

/// Most runs one per-run read covers: a page of the run list.
pub const MAX_RUNS_PER_READ: usize = 100;

/// Most routines one list read covers.
pub const MAX_ROUTINES_PER_READ: usize = 50;

/// Longest window a list read covers.
pub const LIST_WINDOW: Duration = Duration::days(31);

/// Most runs a routine's summary lists, heaviest first.
pub const MAX_SUMMARY_RUNS: usize = 2000;

/// Longest window a summary covers. "All" asks for everything since the
/// routine was created, which this bounds for a routine older than it.
pub const MAX_WINDOW: Duration = Duration::days(400);

/// How many rows a usage read takes from each path, newest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UsageBudget {
    /// Calls stamped with the routine.
    pub calls: i32,
    /// Runs whose Ask AI sessions are read, shared evenly by the routine
    /// and its sub-routines still to run.
    pub runs: i32,
    /// Finished one-time sub-routines whose runs are read, newest first.
    pub finished_sub_routines: i32,
}

/// Runs read for each finished one-time sub-routine, which ran once.
pub const FINISHED_SUB_ROUTINE_RUNS: i32 = 4;

/// A summary's budget: a routine running every few minutes fills it in
/// about two weeks.
pub const SUMMARY_BUDGET: UsageBudget = UsageBudget {
    calls: 50_000,
    runs: 10_000,
    finished_sub_routines: 10_000,
};

/// Each listed routine's budget: a routine running hourly with a few calls
/// a run stays inside it for the list's window.
pub const LIST_BUDGET: UsageBudget = UsageBudget {
    calls: 5_000,
    runs: 1_000,
    finished_sub_routines: 100,
};

/// Most calls a run's breakdown reads on each path: its stamped calls and
/// its Ask AI session.
pub const RUN_CALL_BUDGET: i32 = 2_000;

/// Where a call's spend came from.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Serialize,
    Deserialize,
    ToSchema,
    strum::EnumString,
    strum::AsRefStr,
)]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
pub enum UsageSource {
    /// An Ask AI step's session, its own code-mode calls included.
    AskAi,
    /// A code step's `macro.ai`, web search and image calls.
    Code,
    /// An event trigger's condition check.
    Condition,
    /// Macro rewriting the routine's code for a new SDK. Never billed.
    SdkUpgrade,
}

/// Spend and tokens summed over some calls.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct UsageTotals {
    pub calls: i64,
    /// Provider cost of every call, in micro-dollars.
    pub cost_micros: i64,
    /// The part that counts toward the plan's allowance.
    pub counted_cost_micros: i64,
    /// The part paid through an agent's own API key.
    pub own_key_cost_micros: i64,
    /// Calls recorded before their model had a price, priced at billing's
    /// fallback rate.
    pub unpriced_calls: i64,
    pub input_tokens: i64,
    pub output_tokens: i64,
    pub cache_read_tokens: i64,
    pub cache_write_tokens: i64,
}

impl UsageTotals {
    pub fn add(&mut self, other: &Self) {
        self.calls += other.calls;
        self.cost_micros += other.cost_micros;
        self.counted_cost_micros += other.counted_cost_micros;
        self.own_key_cost_micros += other.own_key_cost_micros;
        self.unpriced_calls += other.unpriced_calls;
        self.input_tokens += other.input_tokens;
        self.output_tokens += other.output_tokens;
        self.cache_read_tokens += other.cache_read_tokens;
        self.cache_write_tokens += other.cache_write_tokens;
    }
}

/// One run's calls of one source, feature, model and step.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RunUsagePart {
    pub source: UsageSource,
    /// The `ai_usage` feature the calls were recorded under.
    pub feature: String,
    pub model: String,
    /// The program step's index, for code calls.
    pub step: Option<u16>,
    #[serde(flatten)]
    pub totals: UsageTotals,
}

/// What one run spent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RunUsage {
    #[schema(value_type = String, format = Uuid)]
    pub run_id: Uuid,
    /// The run's own calls.
    pub total: UsageTotals,
    /// `total` by source, feature, model and step, dearest first.
    pub parts: Vec<RunUsagePart>,
    /// Chat in the run's conversation after it ended; not in `total`. A
    /// session is read in time order, so when it holds more than one read
    /// covers, this is what is cut: a lower bound.
    pub follow_up: UsageTotals,
    /// Whether the run made more calls on one path than one read covers:
    /// its totals are then a lower bound.
    pub partial: bool,
}

/// A row the repository returns for a run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunUsageRow {
    pub run_id: Uuid,
    pub source: UsageSource,
    pub feature: String,
    pub model: String,
    pub step: Option<u16>,
    pub follow_up: bool,
    pub totals: UsageTotals,
}

/// Group rows into one entry per run, in the order of `runs`. A run with no
/// calls is listed with nothing spent; one with more than `budget` rows read
/// on a path is partial, unless the rows past the budget were follow-up
/// chat: its session is read in time order, so then every turn of the run
/// itself was read.
pub fn group_runs(runs: &[Uuid], rows: Vec<RunUsageRow>, budget: i32) -> Vec<RunUsage> {
    let mut usage: Vec<RunUsage> = runs
        .iter()
        .map(|&run_id| RunUsage {
            run_id,
            total: UsageTotals::default(),
            parts: Vec::new(),
            follow_up: UsageTotals::default(),
            partial: false,
        })
        .collect();
    // Rows read per run on each path: its session, the follow-up chat in
    // it, and its stamped calls.
    let mut read = vec![(0_i64, 0_i64, 0_i64); runs.len()];
    for row in rows {
        let Some(index) = usage.iter().position(|run| run.run_id == row.run_id) else {
            continue;
        };
        let (session, follow_up, stamped) = &mut read[index];
        if row.source == UsageSource::AskAi {
            *session += row.totals.calls;
            if row.follow_up {
                *follow_up += row.totals.calls;
            }
        } else {
            *stamped += row.totals.calls;
        }
        let run = &mut usage[index];
        if row.follow_up {
            run.follow_up.add(&row.totals);
            continue;
        }
        run.total.add(&row.totals);
        run.parts.push(RunUsagePart {
            source: row.source,
            feature: row.feature,
            model: row.model,
            step: row.step,
            totals: row.totals,
        });
    }
    for (run, (session, follow_up, stamped)) in usage.iter_mut().zip(read) {
        let budget = i64::from(budget);
        run.partial = (session > budget && follow_up == 0) || stamped > budget;
        run.parts.sort_by(|a, b| {
            b.totals
                .cost_micros
                .cmp(&a.totals.cost_micros)
                .then_with(|| a.step.cmp(&b.step))
                .then_with(|| a.model.cmp(&b.model))
        });
    }
    usage
}

/// The window a summary covers: `[from, to)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UsageWindow {
    pub from: DateTime<Utc>,
    pub to: DateTime<Utc>,
}

/// One routine's spend: the routine itself or one of the routines it created.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoutineUsageTotal {
    #[schema(value_type = String, format = Uuid)]
    pub routine_id: Uuid,
    #[serde(flatten)]
    pub totals: UsageTotals,
}

/// A routine's spend of one source at one step.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct StepUsage {
    #[schema(value_type = String, format = Uuid)]
    pub routine_id: Uuid,
    pub source: UsageSource,
    /// The program step's index, for code calls.
    pub step: Option<u16>,
    /// Runs with at least one such call.
    pub runs: i64,
    #[serde(flatten)]
    pub totals: UsageTotals,
}

/// Spend on one model through one feature.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ModelUsage {
    pub model: String,
    pub feature: String,
    #[serde(flatten)]
    pub totals: UsageTotals,
}

/// One day's spend of one source, by the routine or the routines it created.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct DayUsage {
    /// The day in the summary's time zone.
    #[schema(value_type = String, format = Date)]
    pub day: NaiveDate,
    /// False for the routines it created.
    pub direct: bool,
    pub source: UsageSource,
    #[serde(flatten)]
    pub totals: UsageTotals,
}

/// One of the routine's own runs in the window.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RunTotal {
    #[schema(value_type = String, format = Uuid)]
    pub run_id: Uuid,
    #[serde(flatten)]
    pub totals: UsageTotals,
}

/// A routine's spend over a window, the routines it created included.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoutineUsageSummary {
    /// The window read, after clamping to the routine's life and, when
    /// `shortened`, to the part read in full.
    #[schema(value_type = String, format = DateTime)]
    pub from: DateTime<Utc>,
    #[schema(value_type = String, format = DateTime)]
    pub to: DateTime<Utc>,
    /// Everything, the routines it created included.
    pub total: UsageTotals,
    /// The routine and each routine it created that spent in the window,
    /// deleted ones included.
    pub routines: Vec<RoutineUsageTotal>,
    pub steps: Vec<StepUsage>,
    pub models: Vec<ModelUsage>,
    pub days: Vec<DayUsage>,
    /// The routine's own runs, heaviest first, at most [`MAX_SUMMARY_RUNS`].
    pub runs: Vec<RunTotal>,
    /// Whether lighter runs past [`MAX_SUMMARY_RUNS`] were left out.
    pub runs_truncated: bool,
    /// Whether the routine spent more in the window asked for than one read
    /// covers, so `from` starts later: at the local midnight from which
    /// every call was read.
    pub shortened: bool,
    /// Whether the routine has more sub-routines than one read covers, so
    /// some of their Ask AI turns may be missing: the totals are a lower
    /// bound.
    pub partial: bool,
}

/// The rows a summary is built from.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RoutineUsageRows {
    /// Where the rows start, when the read ran out of budget and started
    /// later than the window.
    pub from: Option<DateTime<Utc>>,
    /// Whether the routine has more sub-routines than the read covered.
    pub partial: bool,
    pub routines: Vec<RoutineUsageTotal>,
    pub steps: Vec<StepUsage>,
    pub models: Vec<ModelUsage>,
    pub days: Vec<DayUsage>,
    /// Heaviest first, one past the cap when there are more.
    pub runs: Vec<RunTotal>,
}

impl RoutineUsageSummary {
    pub fn new(window: UsageWindow, rows: RoutineUsageRows) -> Self {
        let mut total = UsageTotals::default();
        for routine in &rows.routines {
            total.add(&routine.totals);
        }
        let mut runs = rows.runs;
        let runs_truncated = runs.len() > MAX_SUMMARY_RUNS;
        runs.truncate(MAX_SUMMARY_RUNS);
        let from = rows.from.map_or(window.from, |from| from.max(window.from));
        Self {
            from,
            to: window.to,
            shortened: from > window.from,
            partial: rows.partial,
            total,
            routines: rows.routines,
            steps: rows.steps,
            models: rows.models,
            days: rows.days,
            runs,
            runs_truncated,
        }
    }
}

/// One routine's spend in the routines list, the routines it created
/// included.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ListedRoutineUsage {
    #[schema(value_type = String, format = Uuid)]
    pub routine_id: Uuid,
    /// Whether the routine spent more, or has more sub-routines, than one
    /// list read covers: the totals are a lower bound.
    pub partial: bool,
    #[serde(flatten)]
    pub totals: UsageTotals,
}

/// What each of an owner's routines spent since a time, the routines each
/// created included.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoutinesUsage {
    /// The time asked for, no earlier than [`LIST_WINDOW`] ago.
    #[schema(value_type = String, format = DateTime)]
    pub since: DateTime<Utc>,
    /// Each asked-for routine the caller owns that spent; others are left out.
    pub routines: Vec<ListedRoutineUsage>,
}

/// A usage read asked for more than one read covers, or for nothing.
#[derive(Debug, Clone, Copy, thiserror::Error, PartialEq, Eq)]
pub enum UsageRequestError {
    #[error("ask for at most {MAX_RUNS_PER_READ} runs at once")]
    TooManyRuns,
    #[error("ask for at most {MAX_ROUTINES_PER_READ} routines at once")]
    TooManyRoutines,
    #[error("the window must end after it starts")]
    EmptyWindow,
    #[error("unknown time zone")]
    UnknownTimeZone,
}

/// Reads a routine's usage for its owner. A receipt or id for a routine the
/// caller doesn't own reads as not found, or is left out of a list.
pub struct RoutineUsageServiceImpl<Rpo, U> {
    repo: Arc<Rpo>,
    usage: Arc<U>,
}

impl<Rpo, U> RoutineUsageServiceImpl<Rpo, U> {
    pub fn new(repo: Arc<Rpo>, usage: Arc<U>) -> Self {
        Self { repo, usage }
    }
}

impl<Rpo, U> RoutineUsageService for RoutineUsageServiceImpl<Rpo, U>
where
    Rpo: ScheduledActionRepo,
    U: RoutineUsageRepo,
{
    #[tracing::instrument(
        name = "routine.usage.runs",
        err,
        skip_all,
        fields(routine_id = %receipt.entity().entity_id, runs = runs.len())
    )]
    async fn run_usage(
        &self,
        receipt: EntityAccessReceipt<OwnerAccessLevel>,
        runs: Vec<Uuid>,
    ) -> Result<Vec<RunUsage>> {
        let runs = distinct(runs);
        if runs.len() > MAX_RUNS_PER_READ {
            bail!(UsageRequestError::TooManyRuns);
        }
        let (routine, _) = owned_routine(self.repo.as_ref(), &receipt).await?;
        if runs.is_empty() {
            return Ok(Vec::new());
        }
        let rows = self
            .usage
            .run_usage(routine, &runs, RUN_CALL_BUDGET)
            .await?;
        Ok(group_runs(&runs, rows, RUN_CALL_BUDGET))
    }

    #[tracing::instrument(
        name = "routine.usage.summary",
        err,
        skip_all,
        fields(
            routine_id = %receipt.entity().entity_id,
            window_days = tracing::field::Empty,
            runs = tracing::field::Empty,
            shortened = tracing::field::Empty,
            partial = tracing::field::Empty,
        )
    )]
    async fn routine_usage(
        &self,
        receipt: EntityAccessReceipt<OwnerAccessLevel>,
        window: UsageWindow,
        time_zone: chrono_tz::Tz,
    ) -> Result<RoutineUsageSummary> {
        if window.from >= window.to {
            bail!(UsageRequestError::EmptyWindow);
        }
        let (routine, created_at) = owned_routine(self.repo.as_ref(), &receipt).await?;
        // Nothing ran before the routine existed or runs in the future.
        let to = window.to.min(Utc::now());
        let window = UsageWindow {
            from: window.from.max(created_at).max(
                to.checked_sub_signed(MAX_WINDOW)
                    .unwrap_or(DateTime::<Utc>::MIN_UTC),
            ),
            to,
        };
        let span = tracing::Span::current();
        span.record("window_days", (window.to - window.from).num_days());
        if window.from >= window.to {
            // Nothing of the window is left: answer the empty range at its
            // end, never bounds that run backwards.
            span.record("runs", 0);
            return Ok(RoutineUsageSummary::new(
                UsageWindow {
                    from: window.to,
                    to: window.to,
                },
                RoutineUsageRows::default(),
            ));
        }
        let rows = self
            .usage
            .routine_usage(
                routine,
                window,
                time_zone,
                MAX_SUMMARY_RUNS + 1,
                SUMMARY_BUDGET,
            )
            .await?;
        span.record("runs", rows.runs.len());
        let summary = RoutineUsageSummary::new(window, rows);
        span.record("shortened", summary.shortened);
        span.record("partial", summary.partial);
        Ok(summary)
    }

    #[tracing::instrument(
        name = "routine.usage.list",
        err,
        skip_all,
        fields(routines = routines.len())
    )]
    async fn routines_usage(
        &self,
        owner: &MacroUserIdStr<'_>,
        routines: Vec<Uuid>,
        since: DateTime<Utc>,
    ) -> Result<RoutinesUsage> {
        let routines = distinct(routines);
        if routines.len() > MAX_ROUTINES_PER_READ {
            bail!(UsageRequestError::TooManyRoutines);
        }
        let since = since.max(Utc::now() - LIST_WINDOW);
        let routines = if routines.is_empty() {
            Vec::new()
        } else {
            self.usage
                .routines_usage(owner, &routines, since, LIST_BUDGET)
                .await?
        };
        Ok(RoutinesUsage { since, routines })
    }
}

/// The receipt's routine and when it was created, while the receipt's user
/// owns it.
async fn owned_routine<Rpo: ScheduledActionRepo>(
    repo: &Rpo,
    receipt: &EntityAccessReceipt<OwnerAccessLevel>,
) -> Result<(Uuid, DateTime<Utc>)> {
    let action = granted_action(repo, receipt).await?;
    let Some(id) = action.id else {
        bail!("stored scheduled action has no id");
    };
    Ok((id, action.created_at))
}

fn distinct(ids: Vec<Uuid>) -> Vec<Uuid> {
    let mut seen = HashSet::with_capacity(ids.len());
    ids.into_iter().filter(|id| seen.insert(*id)).collect()
}
