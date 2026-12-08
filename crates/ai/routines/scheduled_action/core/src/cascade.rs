//! Routine cascades: which run started a run, and the limits that keep a
//! chain of routines starting each other from cycling or running away.
//!
//! A run's work carries its [`Cascade`] stamp (signed token, task-local,
//! Kafka envelope, agent session source). Intake classifies an event's cause
//! once ([`EventCause`]), then [`judge`]s each candidate routine against it:
//! a pure function of the stamp and the routine, so redelivery and
//! concurrent intake give the same answer. The counted limits (fan-out per
//! run, runs per chain) are checked where the run is admitted, under the
//! chain's advisory lock.

use agent_attribution::{Cascade, CascadePath};
use macro_uuid::Uuid;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

mod view;
pub use view::reader_view;

#[cfg(test)]
mod test;

/// What caused an event, as far as starting routines goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EventCause {
    /// A person's own change, the clock, or something outside Macro.
    Root,
    /// A routine run's change, or an agent's working inside one.
    Run(Cascade),
    /// A routine's change from a producer older than the stamp: only its
    /// routine is known.
    LegacyRoutine(Uuid),
    /// An agent's or bot's change that names no run.
    Automated {
        /// The code-mode invocation it was made in, if any: resolved to its
        /// session's stored cascade when its agent acts for the candidate's
        /// owner.
        correlation: Option<Uuid>,
    },
}

impl EventCause {
    /// The name recorded on spans: `root | run | legacy_routine | automated`.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Root => "root",
            Self::Run(_) => "run",
            Self::LegacyRoutine(_) => "legacy_routine",
            Self::Automated { .. } => "automated",
        }
    }

    /// The stamp, when a run caused it.
    pub fn cascade(&self) -> Option<&Cascade> {
        match self {
            Self::Run(cascade) => Some(cascade),
            _ => None,
        }
    }
}

/// Why a trigger was kept from starting a run.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Serialize,
    Deserialize,
    ToSchema,
    strum::Display,
    strum::EnumString,
    strum::AsRefStr,
    strum::IntoStaticStr,
)]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
pub enum BlockReason {
    /// The routine was already part of the chain that triggered it.
    Cycle,
    /// The chain was already as deep as it may go.
    Depth,
    /// The run that triggered it had already started as many runs as one run
    /// may.
    FanOut,
    /// The chain had already run as many times as one chain may.
    CascadeSize,
    /// The routine had already been started as many times this hour by
    /// agents, bots and other routines as it allows.
    AutomatedBudget,
}

impl BlockReason {
    /// The limit's value for this reason under `limits`, for the history
    /// record's message; a cycle has none.
    pub fn limit(self, limits: &CascadeLimits, automated_runs: u16) -> Option<u32> {
        match self {
            Self::Cycle => None,
            Self::Depth => Some(u32::from(limits.max_depth)),
            Self::FanOut => Some(u32::from(limits.max_fan_out)),
            Self::CascadeSize => Some(u32::from(limits.max_runs)),
            Self::AutomatedBudget => Some(u32::from(automated_runs)),
        }
    }
}

/// How a run started by another run was launched.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Serialize,
    Deserialize,
    ToSchema,
    strum::Display,
    strum::EnumString,
    strum::AsRefStr,
    strum::IntoStaticStr,
)]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
pub enum CascadeVia {
    /// A change the run made matched the routine's event trigger.
    Event,
    /// The run started the routine with "run now".
    RunNow,
    /// The run armed the routine's once trigger, which fired.
    Once,
}

/// The run a candidate would continue: what the lineage row records.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CascadeAdmission {
    /// The chain: the id of its first run.
    pub cascade_id: Uuid,
    /// The run that caused this one.
    pub parent_run_id: Uuid,
    /// The parent run's routine.
    pub parent_action_id: Uuid,
    /// The chain's routines, first to the parent's.
    pub path: CascadePath,
}

impl CascadeAdmission {
    /// The admission of a run of a routine that `parent`'s run starts.
    pub fn of(parent: &Cascade) -> Self {
        Self {
            cascade_id: parent.id,
            parent_run_id: parent.run_id,
            parent_action_id: parent.routine_id(),
            path: parent.path,
        }
    }

    /// Hops from the chain's first run to the run it admits.
    pub fn depth(&self) -> u8 {
        // At most MAX_CASCADE_PATH.
        self.path.len() as u8
    }

    /// The stamp of the admitted run of `routine`, once it has id `run_id`.
    /// `None` when the path is full, which [`judge`] already refused.
    pub fn child(&self, run_id: Uuid, routine: Uuid) -> Option<Cascade> {
        Some(Cascade {
            id: self.cascade_id,
            run_id,
            path: self.path.push(routine)?,
        })
    }

    /// The run that started the admitted one, for its history.
    pub fn caused_by(&self) -> CausedBy {
        CausedBy {
            routine_id: self.parent_action_id,
            run_id: self.parent_run_id,
        }
    }
}

/// Which run started a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct CausedBy {
    /// The routine whose run it was.
    #[schema(value_type = String, format = Uuid)]
    pub routine_id: Uuid,
    /// The run: its history record's id.
    #[schema(value_type = String, format = Uuid)]
    pub run_id: Uuid,
}

/// What [`judge`] makes of an event's cause for one candidate routine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CascadeVerdict {
    /// Starts a new chain when it runs.
    Root,
    /// The run's own routine: ignored, no record.
    OwnWrite,
    /// Continue the chain; the counted limits are checked where the run is
    /// admitted.
    Continue(CascadeAdmission),
    /// Refused, with a record.
    Block(BlockReason),
}

/// The limits on chains. Safety limits, the same for every routine; only the
/// automated budget can be changed per routine ([`AutomatedRuns`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CascadeLimits {
    /// Hops from a chain's first run: a run at this depth starts nothing.
    pub max_depth: u8,
    /// Runs one run may start, across all routines, pending ones included.
    pub max_fan_out: u16,
    /// Runs in one chain, its first included.
    pub max_runs: u16,
    /// Runs of one routine per window that agents, bots and routines may
    /// start.
    pub automated: AutomatedRunBudget,
}

impl CascadeLimits {
    /// Depth 5 (six routines in a line), 25 runs started by one run, 100
    /// runs per chain, 20 automated runs per routine per hour.
    pub const DEFAULT: Self = Self {
        max_depth: 5,
        max_fan_out: 25,
        max_runs: 100,
        automated: AutomatedRunBudget::DEFAULT,
    };

    /// The automated budget for a routine with `setting`: its own, else the
    /// default. `None` when it takes no automated runs at all.
    pub fn automated_for(&self, setting: Option<AutomatedRuns>) -> Option<AutomatedRunBudget> {
        match setting {
            None => Some(self.automated),
            Some(AutomatedRuns::Never) => None,
            Some(AutomatedRuns::PerHour { runs }) => Some(AutomatedRunBudget {
                runs: runs.get(),
                window: chrono::Duration::hours(1),
            }),
        }
    }
}

impl Default for CascadeLimits {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// The loop guard that catches what the stamp can't: a change an agent, a
/// bot or a routine made starts a routine only while that routine has had
/// fewer than `runs` runs for events published in the last `window`,
/// whatever started them. A person's change always starts the routine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AutomatedRunBudget {
    /// Runs allowed in the window.
    pub runs: u16,
    /// The window.
    pub window: chrono::Duration,
}

impl AutomatedRunBudget {
    /// 20 runs an hour: well above what one person's work or a channel's
    /// agents set off, well below a cycle running unattended.
    pub const DEFAULT: Self = Self {
        runs: 20,
        window: chrono::Duration::hours(1),
    };
}

/// Most automated runs an hour a routine may allow itself.
pub const MAX_AUTOMATED_RUNS_PER_HOUR: u16 = 120;

/// Automated runs an hour a routine allows: 1 to
/// [`MAX_AUTOMATED_RUNS_PER_HOUR`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct RunsPerHour(u16);

impl RunsPerHour {
    /// `runs`, when within 1 to [`MAX_AUTOMATED_RUNS_PER_HOUR`].
    pub fn new(runs: u16) -> Option<Self> {
        (1..=MAX_AUTOMATED_RUNS_PER_HOUR)
            .contains(&runs)
            .then_some(Self(runs))
    }

    /// The count.
    pub fn get(self) -> u16 {
        self.0
    }
}

impl<'de> Deserialize<'de> for RunsPerHour {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let runs = u16::deserialize(deserializer)?;
        Self::new(runs).ok_or_else(|| {
            serde::de::Error::custom(format!(
                "automated runs per hour must be 1 to {MAX_AUTOMATED_RUNS_PER_HOUR}, not {runs}"
            ))
        })
    }
}

/// How many runs agents, bots and other routines may start of a routine. A
/// person's change always starts it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AutomatedRuns {
    /// Up to `runs` an hour.
    PerHour {
        /// Runs an hour, 1 to 120.
        #[schema(value_type = u16, minimum = 1, maximum = 120)]
        runs: RunsPerHour,
    },
    /// None: only people's changes start it.
    Never,
}

/// Judge one candidate routine against an event's cause. Pure: the same
/// answer on every delivery. Checks, in order: the run's own routine
/// (silent), a cycle, the depth. The automated budget and the counted limits
/// are the caller's, after this.
pub fn judge(cause: &EventCause, routine: Uuid, limits: &CascadeLimits) -> CascadeVerdict {
    match cause {
        EventCause::Root | EventCause::Automated { .. } => CascadeVerdict::Root,
        EventCause::LegacyRoutine(writer) if *writer == routine => CascadeVerdict::OwnWrite,
        EventCause::LegacyRoutine(_) => CascadeVerdict::Root,
        EventCause::Run(cascade) => judge_run(cascade, routine, limits),
    }
}

/// [`judge`] for a run's change.
fn judge_run(cascade: &Cascade, routine: Uuid, limits: &CascadeLimits) -> CascadeVerdict {
    if cascade.routine_id() == routine {
        return CascadeVerdict::OwnWrite;
    }
    if cascade.contains(routine) {
        return CascadeVerdict::Block(BlockReason::Cycle);
    }
    if cascade.depth() >= limits.max_depth || cascade.path.push(routine).is_none() {
        return CascadeVerdict::Block(BlockReason::Depth);
    }
    CascadeVerdict::Continue(CascadeAdmission::of(cascade))
}

/// Judge a run's launch of `routine` (run now, or arming its once trigger):
/// like [`judge`], but the run's own routine is a cycle too, since nothing
/// else would stop a run re-arming itself.
pub fn judge_launch(cascade: &Cascade, routine: Uuid, limits: &CascadeLimits) -> CascadeVerdict {
    if cascade.contains(routine) {
        return CascadeVerdict::Block(BlockReason::Cycle);
    }
    judge_run(cascade, routine, limits)
}

/// Whether a chain with `children` admitted runs started by the parent and
/// `runs` admitted runs past its first can admit one more, else why not.
pub fn counted(children: u16, runs: u16, limits: &CascadeLimits) -> Result<(), BlockReason> {
    if children >= limits.max_fan_out {
        return Err(BlockReason::FanOut);
    }
    // The chain's first run has no lineage row.
    if runs.saturating_add(1) >= limits.max_runs {
        return Err(BlockReason::CascadeSize);
    }
    Ok(())
}

/// A refusal its routine's owner is told about: the first record of a
/// refusal, at most once per routine a day.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefusalNotice {
    /// The routine kept from starting.
    pub routine_id: Uuid,
    /// Its name.
    pub routine_name: String,
    /// Its owner's principal id.
    pub owner: String,
    /// Why.
    pub reason: BlockReason,
    /// The "Not started" history record.
    pub record_id: Uuid,
}

/// A run's launch of a routine (run now, or arming its once trigger) that a
/// cycle or a limit refused. Answered 409 with `code` `cascade_cycle` or
/// `cascade_limit`, so the calling step's code or agent can read why.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{}", self.message())]
pub struct CascadeRefused {
    /// Why.
    pub reason: BlockReason,
    /// The chain's routines, first to the launching run's.
    pub path: Vec<Uuid>,
}

impl CascadeRefused {
    /// `cascade_cycle` for a cycle, `cascade_limit` for any limit.
    pub fn code(&self) -> &'static str {
        match self.reason {
            BlockReason::Cycle => "cascade_cycle",
            _ => "cascade_limit",
        }
    }

    fn message(&self) -> String {
        match self.reason {
            BlockReason::Cycle => {
                "this routine is already part of the chain of routines this run belongs to, \
                 so this run can't start it"
                    .to_owned()
            }
            reason => format!(
                "this run's chain of routines reached its limit ({reason}), so it can't start \
                 another run"
            ),
        }
    }
}

/// One run in a chain: a run another run started, or a trigger a cycle or a
/// limit kept from starting one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChainRun {
    /// Its lineage row's id; a refused trigger's history record has it too.
    pub id: Uuid,
    /// The run that started it, and that run's routine.
    pub caused_by: CausedBy,
    /// The routine started, or kept from starting.
    pub action_id: Uuid,
    /// Hops from the chain's first run.
    pub depth: u8,
    /// How it was launched.
    pub via: CascadeVia,
    /// The event, for an event trigger.
    pub event_id: Option<Uuid>,
    /// `None` when it was admitted, else why it was refused.
    pub blocked: Option<BlockReason>,
    /// Further refusals folded into it.
    pub blocked_count: u32,
    /// The started run's id, once claimed.
    pub run_id: Option<Uuid>,
    /// When it was admitted or first refused.
    pub created_at: chrono::DateTime<chrono::Utc>,
}

/// A run's whole chain: its first run's routine and every run started (or
/// refused) since.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunChain {
    /// The chain: its first run's id.
    pub cascade_id: Uuid,
    /// The routine of the chain's first run.
    pub root_routine_id: Uuid,
    /// The runs other runs started or were kept from starting, oldest first.
    pub runs: Vec<ChainRun>,
}

/// A routine named in a chain, as its reader may see it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChainRoutine {
    /// Its owner's principal id.
    pub owner: String,
    /// Its name.
    pub name: String,
}
