use crate::cascade::{BlockReason, CascadeVia, CausedBy};
use anyhow::{Result, bail};
use bot_id::BotId;
use chrono::{DateTime, Duration, Utc};
use chrono_tz::Tz;
use cron::Schedule as CronSchedule;
use entity_kind::EntityAppearance;
use macro_user_id::user_id::MacroUserIdStr;
use macro_uuid::Uuid;
use model_owner::{Owner, OwnerType};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::str::FromStr;
use utoipa::ToSchema;

use agent_session_core::model::SessionVisibility;
use bots_core::models::AgentMcpServer;
use routine_program::{AgentStep, StepRecord};

use super::event_runs::ConfigurationRevision;
use super::event_trigger::ActionTrigger;
use super::routine_limit::RoutineLimit;

#[cfg(test)]
mod test;

pub const MAX_ACTION_TIME: Duration = Duration::minutes(20);

#[derive(Serialize, Debug, Clone, PartialEq, Eq, ToSchema)]
pub struct Schedule(String);

impl Schedule {
    /// Parse a cron expression in the 6-/7-field format required by the `cron`
    /// crate (`sec min hour dom mon dow [year]`).
    pub fn from_cron(cron: String) -> Result<Self> {
        let fields = cron.split_whitespace().count();
        if !(6..=7).contains(&fields) {
            bail!(
                "cron schedule `{cron}` has {fields} fields; use 6 or 7 \
                 (second minute hour day-of-month month day-of-week [year]), \
                 e.g. `0 */10 * * * *` for every ten minutes"
            );
        }
        if let Err(error) = CronSchedule::from_str(&cron) {
            bail!("invalid cron schedule `{cron}`: {error}");
        }
        Ok(Self(cron))
    }

    pub fn as_cron(&self) -> CronSchedule {
        CronSchedule::from_str(&self.0).expect("always valid schedule")
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Next firing time after "now" in the given timezone, expressed in UTC.
    pub fn next_run_after_now(&self, tz: Tz) -> Option<DateTime<Utc>> {
        self.as_cron()
            .upcoming(tz)
            .next()
            .map(|dt| dt.with_timezone(&Utc))
    }
}

impl<'de> Deserialize<'de> for Schedule {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let s = String::deserialize(deserializer)?;
        Schedule::from_cron(s).map_err(serde::de::Error::custom)
    }
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Eq, ToSchema)]
pub enum ActionKind {
    Agent,
}

/// Whether a routine's runs are listed in Home and the Agents list. Routines
/// that run often would bury the owner's own work, so runs start unlisted;
/// either way they stay in the routine's history. The string form is the
/// `scheduled_action.run_visibility` column's.
#[derive(
    Debug,
    Default,
    Serialize,
    Deserialize,
    Clone,
    Copy,
    PartialEq,
    Eq,
    ToSchema,
    strum::EnumString,
    strum::IntoStaticStr,
)]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
pub enum RunVisibility {
    /// Runs show up wherever the owner's sessions do.
    Listed,
    /// Runs stay out of Home and the default Agents list.
    #[default]
    Unlisted,
}

impl From<RunVisibility> for SessionVisibility {
    fn from(visibility: RunVisibility) -> Self {
        match visibility {
            RunVisibility::Listed => Self::Listed,
            RunVisibility::Unlisted => Self::Unlisted,
        }
    }
}

/// Validated execution choice. Callers must not fall back from an agent to a model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResolvedTaskTarget<'a> {
    Model {
        model: &'a str,
    },
    Agent {
        bot_id: BotId,
        /// None means use the selected persona's default at execution time.
        model: Option<&'a str>,
    },
}

impl<'a> ResolvedTaskTarget<'a> {
    /// Resolve an agent step's target once. A supplied model must be nonblank.
    pub fn of(step: &'a AgentStep) -> Result<Self, TaskTargetError> {
        let model = match step.model.as_deref() {
            Some(model) if model.trim().is_empty() => return Err(TaskTargetError::BlankModel),
            model => model,
        };
        match (step.agent, model) {
            (Some(agent), model) => Ok(Self::Agent {
                bot_id: BotId::new_from_uuid(agent.bot_id),
                model,
            }),
            (None, Some(model)) => Ok(Self::Model { model }),
            (None, None) => Err(TaskTargetError::MissingTarget),
        }
    }

    /// Use the same Macro runtime as the new AI composer for model selections.
    /// Explicit agent selections keep their own runtime and optional model override.
    pub fn session_target(self) -> (BotId, Option<&'a str>) {
        match self {
            Self::Model { model } => (bot_id::MACRO_NEW_BOT_ID, Some(model)),
            Self::Agent { bot_id, model } => (bot_id, model),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum TaskTargetError {
    #[error("a supplied model must not be blank")]
    BlankModel,
    #[error("a task must select a model or an agent")]
    MissingTarget,
}

/// Longest description a routine or template can carry.
pub const MAX_DESCRIPTION_CHARS: usize = 1_000;

/// Client configuration, the create body. Ownership and execution state are
/// server-owned.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ActionConfiguration {
    pub name: String,
    pub trigger: ActionTrigger,
    pub kind: ActionKind,
    #[schema(value_type = routine_program::RoutineTask)]
    pub task: Value,
    pub enabled: bool,
    /// Omitted by clients that predate the setting; runs then start unlisted.
    #[serde(default)]
    pub run_visibility: RunVisibility,
    /// What the routine is for, in the owner's words; empty when unset.
    #[serde(default)]
    pub description: String,
    /// An icon and colour an agent picked for what the routine does. Saved
    /// unless the owner chose the routine's appearance, which only the
    /// appearance endpoint does; absent leaves the stored one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub appearance: Option<EntityAppearance>,
    /// How many runs agents, bots and other routines may start of it an
    /// hour; absent is the default, 20. A person's change always starts it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub automated_runs: Option<crate::cascade::AutomatedRuns>,
    /// The run whose request arms this once trigger, when another routine's
    /// run saves it: its firing continues that run's chain. Set from the
    /// request's signed credential only; never on the wire.
    #[serde(skip)]
    #[schema(ignore)]
    pub armed_by: Option<agent_attribution::Cascade>,
}

impl ActionConfiguration {
    /// Arm its once trigger for `cascade`'s run: a trigger that is not a
    /// once, or a save no run made, arms nothing.
    #[must_use]
    pub fn armed_for(mut self, cascade: Option<agent_attribution::Cascade>) -> Self {
        self.armed_by = cascade.filter(|_| matches!(self.trigger, ActionTrigger::Once { .. }));
        self
    }
}

/// What saving a routine would find wrong, without saving it: the answer to
/// `POST /scheduled-actions/check`.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoutineCheck {
    /// Whether saving it would succeed: no problems and no failing steps.
    pub ok: bool,
    /// Why saving it would fail, other than its code, for its author.
    pub problems: Vec<String>,
    /// Code steps that don't type-check against Macro's SDK.
    pub steps: Vec<CheckedStepProblems>,
    /// The routine as saving would store it: code steps named and the SDK
    /// their code checks against stamped.
    pub routine: ActionConfiguration,
    /// Apps the routine needs that its owner hasn't connected, as a routine
    /// draft's session named them (`missingApps`): the person connects each
    /// one before saving. Never ones the routine already requires.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub missing_apps: Vec<AgentMcpServer>,
}

/// Something a routine draft's session created for the routine to use, such
/// as the database it writes to: it exists whether or not the routine is
/// saved.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Hash, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CreatedItem {
    /// What kind of item.
    #[schema(inline)]
    pub entity_type: entity_kind::EntityType,
    /// Its id.
    pub entity_id: String,
}

/// A code step that doesn't type-check.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CheckedStepProblems {
    /// The sub-routine whose step it is, by id; absent for the routine's
    /// own steps.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub sub_routine: Option<String>,
    /// Its place among the steps of its routine or sub-routine, from zero.
    pub index: usize,
    /// Its title.
    pub title: String,
    /// What the type checker reports, first problems first.
    pub problems: Vec<String>,
}

/// Configuration replacement, the update body. Activation has its own endpoint, so
/// omitting `enabled` keeps the stored value; omitting `run_visibility` or
/// `description` keeps them too, so clients that predate them do not reset them.
#[derive(Serialize, Deserialize, Debug, Clone, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ActionConfigurationUpdate {
    pub name: String,
    pub trigger: ActionTrigger,
    pub kind: ActionKind,
    #[schema(value_type = routine_program::RoutineTask)]
    pub task: Value,
    /// Still sent by clients deployed before the activation endpoint.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(deprecated)]
    pub enabled: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_visibility: Option<RunVisibility>,
    /// An empty string clears it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// An icon and colour an agent picked, as on create. Saved only when the
    /// update is made for the routine's owner; skipped for anyone else.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub appearance: Option<EntityAppearance>,
    /// The routine's own limit on runs agents, bots and other routines
    /// start; absent keeps the stored one, `null` goes back to the default.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present_or_null"
    )]
    #[schema(value_type = Option<crate::cascade::AutomatedRuns>)]
    pub automated_runs: Option<Option<crate::cascade::AutomatedRuns>>,
    /// The run whose request makes this update, from its credential, when a
    /// routine run's work makes it: a once trigger it sets continues that
    /// run's chain. Never on the wire.
    #[serde(skip)]
    #[schema(ignore)]
    pub armed_by: Option<agent_attribution::Cascade>,
}

impl ActionConfigurationUpdate {
    /// The replacement configuration, keeping the stored values of fields
    /// the input omits.
    pub fn into_configuration(self, stored: &ScheduledAction) -> ActionConfiguration {
        ActionConfiguration {
            name: self.name,
            trigger: self.trigger,
            kind: self.kind,
            task: self.task,
            enabled: self.enabled.unwrap_or(stored.enabled),
            run_visibility: self.run_visibility.unwrap_or(stored.run_visibility),
            description: self
                .description
                .unwrap_or_else(|| stored.description.clone()),
            appearance: self.appearance,
            automated_runs: self.automated_runs.unwrap_or(stored.automated_runs),
            armed_by: None,
        }
        .armed_for(self.armed_by)
    }
}

/// Expected management failures; adapters map these without exposing internals.
#[derive(Debug, thiserror::Error)]
pub enum ActionPolicyError {
    #[error("scheduled action not found")]
    NotFound,
    #[error("schedule has no future firings")]
    NoFutureFirings,
    #[error("event-trigger management is not enabled")]
    EventManagementDisabled,
    #[error("email label triggers are not enabled")]
    EmailLabelsDisabled,
    #[error("task due and start triggers are not enabled")]
    TaskDatesDisabled,
    /// Saving a program that defines sub-routines, or a spawned routine's
    /// inputs, before their rollout reaches the owner.
    #[error(
        "sub-routines are not enabled for this routine's owner yet: start follow-up routines with `macro.routines.create` in a code step instead"
    )]
    SubRoutinesDisabled,
    #[error("trigger conditions are not enabled")]
    ConditionsDisabled,
    #[error("connect GitHub before enabling a GitHub trigger")]
    GithubNotLinked,
    #[error("pick only inboxes you have connected or that are shared with you")]
    UnknownInboxes,
    #[error("a routine description can be at most {MAX_DESCRIPTION_CHARS} characters")]
    DescriptionTooLong,
    #[error("scheduled action changed or is running; reload before updating")]
    UpdateConflict,
    #[error(
        "You've reached your plan's limit of {} active routines. Pause or delete a routine to activate another.",
        .0.max_active()
    )]
    RoutineLimitReached(RoutineLimit),
    #[error("{0}")]
    InvalidAppearance(String),
    #[error("only a routine suggestion session may suggest routines")]
    NotSuggesting,
    #[error(
        "this routine already has {MAX_ACTIVE_SUB_ROUTINES} active sub-routines; \
         delete or finish some before creating another"
    )]
    TooManySubRoutines,
    #[error("a key names a routine created by a routine's run; create it without a key here")]
    KeyOutsideRun,
    #[error("a routine key must be 1 to {MAX_KEY_CHARS} characters")]
    InvalidKey,
    #[error("this routine was not created by another routine")]
    NotSubRoutine,
    #[error(
        "Macro rewrote this routine's code and you haven't reviewed it yet: \
         edit its code before it can write as you"
    )]
    UnreviewedRewrite,
    #[error(
        "only you can make a routine write as you: an agent or a routine can't create or \
         change one to"
    )]
    OwnerIdentityNeedsPerson,
    #[error(
        "only a routine's run can spawn its sub-routines; create a routine with \
         `macro.routines.create` here"
    )]
    SpawnOutsideRun,
    #[error("{0}")]
    Spawn(#[from] routine_program::SpawnError),
    #[error("sub-routine `{id}`: {reason}")]
    InvalidSubRoutine {
        /// The definition.
        id: String,
        /// What is wrong.
        reason: String,
    },
    /// A NUL character in the routine, which the store can't hold
    /// (`nul_characters`). The place, for its author, is told to the caller
    /// alone ([`ActionPolicyError::for_caller`]): it can name a knob or key
    /// the author wrote, and this text is recorded on spans.
    #[error("the routine contains a NUL character (U+0000), which a routine can't store")]
    NulCharacter(String),
}

impl ActionPolicyError {
    /// What the caller is told: the error, and for a NUL character where it
    /// is and how to fix it.
    pub fn for_caller(&self) -> String {
        match self {
            Self::NulCharacter(place) => format!(
                "{place} contains a NUL character (U+0000), which a routine can't store: remove \
                 it, or where code needs one, write it as the six characters \\u0000 in the \
                 code's text"
            ),
            other => other.to_string(),
        }
    }
}

/// Most active sub-routines one routine can have; finished one-time ones
/// don't count.
pub const MAX_ACTIVE_SUB_ROUTINES: i64 = 50;

/// Longest key a run can name a sub-routine by.
pub const MAX_KEY_CHARS: usize = 200;

/// The name a run gives a routine it creates, so creating it again under the
/// same parent updates it instead of adding a duplicate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(transparent)]
pub struct SubRoutineKey(String);

impl SubRoutineKey {
    /// A key of 1 to [`MAX_KEY_CHARS`] characters, trimmed.
    pub fn new(key: &str) -> Result<Self, ActionPolicyError> {
        let key = key.trim();
        if key.is_empty() || key.chars().count() > MAX_KEY_CHARS {
            return Err(ActionPolicyError::InvalidKey);
        }
        super::nul_characters::refuse_nul_in_key(key)?;
        Ok(Self(key.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// A routine's run spawning one of the sub-routines its routine defines
/// (`routine_program::SubRoutineDefinition`): the answer to
/// `POST /scheduled-actions/spawn`. Which run and routine come from the
/// credential, as for a create.
#[derive(Deserialize, Debug, Clone, PartialEq, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SpawnSubRoutine {
    /// The definition's id, as the routine's `sub_routines` names it.
    pub sub_routine: String,
    /// A value for each of its inputs, by name; one with a default may be
    /// left out.
    #[serde(default)]
    #[schema(value_type = Object)]
    pub inputs: serde_json::Map<String, Value>,
    /// When a `once` definition runs; without it, `after_minutes` after now,
    /// or now. Kept to whole seconds.
    #[serde(default)]
    pub at: Option<DateTime<Utc>>,
    /// Names it among the parent's sub-routines: spawning with the same key
    /// again updates that one instead of adding another.
    #[serde(default)]
    pub key: Option<String>,
    /// A trigger to run on instead of the definition's.
    #[serde(default)]
    pub trigger: Option<ActionTrigger>,
    /// A name instead of the definition's.
    #[serde(default)]
    pub name: Option<String>,
    /// Whether it starts on; on unless false. A parent that is off keeps it
    /// off.
    #[serde(default)]
    pub enabled: Option<bool>,
}

/// How a routine created by a routine's run belongs to that routine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct SubRoutine {
    /// The top-level routine it follows: pausing that routine pauses it, and
    /// deleting that routine deletes it. A routine a sub-routine's run
    /// creates follows the same top-level routine.
    #[schema(value_type = String, format = Uuid)]
    pub parent_id: Uuid,
    /// The run that created it, or that last spawned it from a definition
    /// under its key: the id of that run's history record, which exists once
    /// the run ends.
    #[schema(value_type = String, format = Uuid)]
    pub created_by_run_id: Uuid,
    /// The name its creating code gave it, when it gave one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(value_type = Option<String>)]
    pub key: Option<SubRoutineKey>,
    /// It is off because its parent was switched off, and resumes with it.
    #[serde(default)]
    pub paused_by_parent: bool,
}

/// A routine's run that is in progress, as the caller of a create proves it:
/// who a new routine would belong to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunningRun {
    /// The routine that is running.
    pub routine_id: Uuid,
    /// The routine it follows, when it is a sub-routine itself.
    pub parent_id: Option<Uuid>,
    /// Who the running routine belongs to.
    pub owner: Owner,
    /// The run: its claim's token, which becomes its history record's id.
    pub run_id: Uuid,
}

/// How a create request says it comes from a routine's run. All of it comes
/// from the request's signed credential, never from its body.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RunCaller {
    /// The routine a code step's credential is signed for.
    pub routine: Option<Uuid>,
    /// The code-mode invocation of an agent session, validated against it.
    pub correlation: Option<Uuid>,
    /// Whether a person or a program sends the request.
    pub requester: Requester,
    /// The routine run's cascade the request is part of, from its signed
    /// credential: a once trigger it arms continues that run's chain.
    pub cascade: Option<agent_attribution::Cascade>,
}

/// Who sends a request, as far as a routine's identity goes: only a person
/// may make a routine write as them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Requester {
    /// The person in the app, with a credential signed for no program.
    Person,
    /// A program acting for them: an agent's or a routine's run
    /// (`macro_authorization_inbound::is_program_run`), or an internal caller.
    Program,
}

/// Which of a person's routines a list holds.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ListScope {
    /// Routines nobody's run created, as the main list shows them.
    #[default]
    TopLevel,
    /// One routine's sub-routines: the active ones and its newest finished
    /// one-time ones.
    ChildrenOf(Uuid),
    /// Top-level routines and their active sub-routines.
    WithChildren,
}

/// A routine a run created, as that run's history names it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct CreatedRoutine {
    #[schema(value_type = String, format = Uuid)]
    pub id: Uuid,
    pub name: String,
}

/// A finished run with the routines it created that still exist.
#[derive(Debug, Clone)]
pub struct ListedRun {
    pub record: ActionExecutionRecord,
    pub created: Vec<CreatedRoutine>,
}

/// A routine's finished runs, as code reads them: its last run and its last
/// successful one. Runs a trigger's condition skipped don't count.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RunHistory {
    /// When the last finished run started, and whether it succeeded.
    pub previous: Option<(DateTime<Utc>, bool)>,
    /// When the last successful run started.
    pub last_succeeded_at: Option<DateTime<Utc>>,
}

/// What started a run, for its page.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RunStart {
    /// One of its schedules came due.
    Schedule {
        /// The cron expression.
        schedule: String,
        /// Its IANA time zone.
        timezone: String,
        /// The run that armed it, for a once trigger another run set.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        caused_by: Option<CausedBy>,
    },
    /// An event it watches happened.
    Event {
        /// The event's name, e.g. `email.message_received`.
        event: String,
        /// The item the event is about.
        entity_id: Option<String>,
        /// The run whose change the event was, when another routine's run
        /// made it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        caused_by: Option<CausedBy>,
    },
    /// Its owner started it by hand.
    Manual {
        /// Who started it.
        by: String,
        /// The run that started it with "run now", when another routine's
        /// run did.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        caused_by: Option<CausedBy>,
    },
}

impl RunStart {
    /// The run that started this one, if another run did.
    pub fn caused_by(&self) -> Option<CausedBy> {
        match self {
            Self::Schedule { caused_by, .. }
            | Self::Event { caused_by, .. }
            | Self::Manual { caused_by, .. } => *caused_by,
        }
    }
}

/// A run's place in its chain of routines: the chain's id (its first run's
/// id) and how many hops from that run it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct RunCascade {
    /// The chain: the id of its first run.
    #[schema(value_type = String, format = Uuid)]
    pub id: Uuid,
    /// Hops from the chain's first run: 0 for the first.
    pub depth: u8,
}

impl From<agent_attribution::Cascade> for RunCascade {
    fn from(cascade: agent_attribution::Cascade) -> Self {
        Self {
            id: cascade.id,
            depth: cascade.depth(),
        }
    }
}

/// What the run page says about a run: what started it, when it counts as
/// happening, and since when.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct RunInfo {
    /// When the run counts as happening: its trigger's time.
    pub at: DateTime<Utc>,
    /// The IANA time zone code reads `at` in, when the run had one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timezone: Option<String>,
    /// What started it.
    pub started_by: RunStart,
    /// When the routine's previous finished run started.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous_at: Option<DateTime<Utc>>,
    /// Who its code steps' writes were attributed to; absent when it had no
    /// code steps, and on runs recorded before this was.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code_acts_as: Option<routine_program::CodeIdentity>,
    /// The run's chain of routines; absent on runs recorded before chains
    /// were.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cascade: Option<RunCascade>,
}

#[derive(Serialize, Deserialize, Debug, Clone, ToSchema)]
pub struct ScheduledAction {
    #[schema(value_type = Option<String>, format = Uuid)]
    pub id: Option<Uuid>,
    /// Who the action belongs to. Every action is user-owned today, but the
    /// type no longer says so: the principal string on the wire and in the
    /// `owner` column is the same, and a bot- or team-owned row decodes
    /// rather than failing to parse.
    #[schema(value_type = String)]
    pub owner: Owner,
    pub name: String,
    pub trigger: ActionTrigger,
    pub kind: ActionKind,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    /// Independent of execution bookkeeping in `updated_at`.
    #[schema(value_type = i64)]
    pub configuration_revision: ConfigurationRevision,
    /// Event publication boundary; absent for cron actions.
    pub event_activated_at: Option<DateTime<Utc>>,
    #[schema(value_type = routine_program::RoutineTask)]
    pub task: Value,
    pub claimed: Option<DateTime<Utc>>,
    /// Next cron firing, absent for event-triggered actions.
    pub next_run_at: Option<DateTime<Utc>>,
    /// When false, automatic dispatch skips this action. `run_now` remains
    /// available regardless.
    pub enabled: bool,
    /// Whether the action's runs are listed in Home and the Agents list.
    pub run_visibility: RunVisibility,
    /// The shared template this routine was activated from, if any.
    #[serde(default)]
    #[schema(value_type = Option<String>, format = Uuid)]
    pub template_id: Option<Uuid>,
    /// Optional presentation overrides; absent values use routine defaults.
    #[serde(default)]
    pub appearance: EntityAppearance,
    /// The routine suggestion it was saved from, if any: a plain pointer
    /// that stays after the suggestion is replaced.
    #[serde(default)]
    #[schema(value_type = Option<String>, format = Uuid)]
    pub suggestion_id: Option<Uuid>,
    /// What the routine is for, in the owner's words; empty when unset.
    #[serde(default)]
    pub description: String,
    /// Set on a routine one of another routine's runs created: the routine
    /// it follows and the run that created it.
    #[serde(default)]
    pub sub_routine: Option<SubRoutine>,
    /// How many runs agents, bots and other routines may start of it an
    /// hour; absent is the default, 20.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub automated_runs: Option<crate::cascade::AutomatedRuns>,
    /// The run that armed its once trigger, when another routine's run did:
    /// the firing continues that run's chain. Internal; never on the wire.
    #[serde(skip)]
    #[schema(ignore)]
    pub armed_by: Option<agent_attribution::Cascade>,
}

impl ScheduledAction {
    /// The routine this one follows, when a routine's run created it.
    pub fn parent_id(&self) -> Option<Uuid> {
        self.sub_routine.as_ref().map(|link| link.parent_id)
    }

    /// What the AI spent for `run`, or for upkeep outside any run, is
    /// recorded against: this routine, totalled under its parent when it
    /// is a sub-routine. `None` for an unsaved routine.
    pub fn usage(&self, run_id: Option<Uuid>) -> Option<ai_usage_core::RoutineUsage> {
        let routine_id = self.id?;
        Some(ai_usage_core::RoutineUsage {
            routine_id,
            root_id: self.parent_id().unwrap_or(routine_id),
            run_id,
            step: None,
        })
    }

    /// Whether it ran its single time and has nothing left to run: a `once`
    /// routine with no next run. A finished sub-routine leaves its parent's
    /// active list and stops counting toward the parent's cap.
    pub fn is_finished_once(&self) -> bool {
        matches!(self.trigger, ActionTrigger::Once { .. }) && self.next_run_at.is_none()
    }

    /// The user this action runs as.
    ///
    /// For every path that acts as the owner rather than merely naming them:
    /// creating a chat in their account, reading their memory, spending their
    /// AI budget, notifying them. Asking here fails typed for a bot or team
    /// instead of treating one as a person.
    pub fn owner_user(&self) -> Result<&MacroUserIdStr<'static>, OwnerNotUserError> {
        self.owner.as_user().ok_or(OwnerNotUserError {
            owner_type: self.owner.owner_type(),
        })
    }

    pub fn claim_expires_at(&self) -> Option<DateTime<Utc>> {
        self.claimed.map(|claimed| claimed + MAX_ACTION_TIME)
    }
}

/// Transcript resource created by a run. Never infer this from current task configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct ExecutionResource {
    #[serde(rename = "type")]
    pub resource_type: ExecutionResourceType,
    pub id: String,
}

/// Closed set of transcript destinations understood by routine clients.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ExecutionResourceType {
    Chat,
    Agent,
}

impl ExecutionResource {
    /// Compatibility field for old clients; agent session IDs are never chat IDs.
    pub fn chat_id(&self) -> Option<String> {
        match self.resource_type {
            ExecutionResourceType::Chat => Some(self.id.clone()),
            ExecutionResourceType::Agent => None,
        }
    }
}

/// Version 1 execution metadata stored in the existing JSON result column.
/// Null/string column values predate this envelope and refer to legacy chats.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ExecutionResult {
    pub version: u8,
    pub resource: Option<ExecutionResource>,
    pub error: Option<String>,
    /// Present when an event trigger's condition stopped the run from starting.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub condition: Option<ConditionResult>,
    /// What each step that ran did, in order: decisions, tool calls, the agent.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schema(value_type = Vec<Object>)]
    pub steps: Vec<StepRecord>,
    /// The routine configuration the run used. Step paths only name the same
    /// steps in that configuration; a later edit can put another step there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(value_type = Option<i64>)]
    pub configuration_revision: Option<ConfigurationRevision>,
    /// What started the run and when, for runs of programs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<RunInfo>,
    /// The owner stopped the run before it finished. Older records, and
    /// replicas built before it, leave it out.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub stopped: bool,
    /// Present when a cycle or a limit kept a trigger from starting a run.
    /// No step ran; `error` says why for clients that predate this.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blocked: Option<BlockedRun>,
}

impl ExecutionResult {
    pub fn new(resource: Option<ExecutionResource>, error: Option<String>) -> Self {
        Self {
            version: 1,
            resource,
            error,
            condition: None,
            steps: Vec::new(),
            configuration_revision: None,
            run: None,
            stopped: false,
            blocked: None,
        }
    }

    pub fn with_steps(mut self, steps: Vec<StepRecord>, revision: ConfigurationRevision) -> Self {
        self.steps = steps;
        self.configuration_revision = Some(revision);
        self
    }

    /// What started the run and when.
    pub fn with_run(mut self, run: Option<RunInfo>) -> Self {
        self.run = run;
        self
    }

    /// Whether the owner stopped the run.
    pub fn with_stopped(mut self, stopped: bool) -> Self {
        self.stopped = stopped;
        self
    }

    /// A run its trigger's condition kept from starting. No agent ran.
    pub fn skipped(condition: ConditionResult) -> Self {
        let error = match condition {
            ConditionResult::NotMet { .. } => None,
            ConditionResult::Unavailable => Some(CONDITION_UNAVAILABLE_ERROR.to_owned()),
        };
        Self {
            condition: Some(condition),
            ..Self::new(None, error)
        }
    }
}

/// A trigger that a cycle or a limit kept from starting a run. No agent ran.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct BlockedRun {
    /// Why it was kept from starting.
    pub reason: BlockReason,
    /// The run whose change was the trigger; absent for an agent's or a
    /// bot's change that named no run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caused_by: Option<CausedBy>,
    /// The chain's routines, first to the run that triggered it, for the
    /// loop's message. Empty when no run triggered it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schema(value_type = Vec<String>)]
    pub path: Vec<Uuid>,
    /// How the trigger came: an event, run now, or a once trigger.
    pub via: CascadeVia,
    /// The event's name, for an event trigger.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub event: Option<String>,
    /// The item the event was about.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entity_id: Option<String>,
    /// The limit that was reached; absent for a cycle.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
    /// Triggers folded into this record: 1 for the first.
    pub count: u32,
}

impl BlockedRun {
    /// What the record says for clients that read only `error`.
    pub fn message(&self) -> String {
        match self.reason {
            BlockReason::Cycle => "Not started: this routine was already part of the chain of \
                routines that triggered it."
                .to_owned(),
            BlockReason::Depth => format!(
                "Not started: the chain of routines that triggered it was already {} deep.",
                self.limit.unwrap_or_default()
            ),
            BlockReason::FanOut => format!(
                "Not started: the run that triggered it had already started {} runs.",
                self.limit.unwrap_or_default()
            ),
            BlockReason::CascadeSize => format!(
                "Not started: the chain of routines that triggered it had already run {} times.",
                self.limit.unwrap_or_default()
            ),
            BlockReason::AutomatedBudget => format!(
                "Not started: {} runs in the last hour were started by agents or other \
                 routines. People's changes still start it.",
                self.limit.unwrap_or_default()
            ),
        }
    }
}

impl ExecutionResult {
    /// A trigger a cycle or a limit kept from starting a run.
    pub fn blocked(blocked: BlockedRun) -> Self {
        Self {
            error: Some(blocked.message()),
            blocked: Some(blocked),
            ..Self::new(None, None)
        }
    }
}

impl ActionExecutionRecord {
    /// History for a trigger refused at `at`, with id `id`.
    pub fn blocked(id: Uuid, action_id: Uuid, at: DateTime<Utc>, blocked: BlockedRun) -> Self {
        Self {
            id: Some(id),
            action_id,
            resource_id: None,
            start_time: at,
            end_time: at,
            is_success: false,
            result: serde_json::to_value(ExecutionResult::blocked(blocked))
                .expect("execution results serialize"),
            created_at: at,
        }
    }
}

const CONDITION_UNAVAILABLE_ERROR: &str =
    "The trigger's condition couldn't be checked, so this run was skipped.";

/// Why an event-triggered run was skipped before it started.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum ConditionResult {
    /// The triggering content answered the condition with no.
    NotMet {
        /// The classifier's probability, from 0 to 1, that the answer was yes.
        probability: f32,
    },
    /// The condition could not be checked before the retry window closed.
    Unavailable,
}

impl ActionExecutionRecord {
    /// History for a run that was skipped at `at` without starting an agent.
    pub fn skipped(action_id: Uuid, at: DateTime<Utc>, condition: ConditionResult) -> Self {
        let is_success = matches!(condition, ConditionResult::NotMet { .. });
        Self {
            id: None,
            action_id,
            resource_id: None,
            start_time: at,
            end_time: at,
            is_success,
            result: serde_json::to_value(ExecutionResult::skipped(condition))
                .expect("execution results serialize"),
            created_at: at,
        }
    }
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct InProgressExecution {
    #[schema(value_type = String, format = Uuid)]
    pub action_id: Uuid,
    pub chat_id: Option<String>,
    /// Absent only in responses from legacy workers.
    #[serde(default)]
    pub resource: Option<ExecutionResource>,
}

/// A routine as its list shows it.
#[derive(Debug, Clone)]
pub struct ListedAction {
    pub action: ScheduledAction,
    /// Its latest finished run, so lists can flag failures and say what it
    /// did; None until it has finished one.
    pub last_run: Option<ActionExecutionRecord>,
}

#[derive(Serialize, Deserialize, Debug, Clone, ToSchema)]
pub struct ActionExecutionRecord {
    #[schema(value_type = Option<String>, format = Uuid)]
    pub id: Option<Uuid>,
    #[schema(value_type = String, format = Uuid)]
    pub action_id: Uuid,
    /// ID of the primary resource produced by this run. Its type is recorded in
    /// `result`, independently of the routine's current configuration.
    pub resource_id: Option<String>,
    pub start_time: DateTime<Utc>,
    pub end_time: DateTime<Utc>,
    pub is_success: bool,
    #[schema(value_type = Object)]
    pub result: Value,
    pub created_at: DateTime<Utc>,
}

impl ActionExecutionRecord {
    /// Decode typed metadata, falling back to chat only for genuinely legacy rows.
    pub fn execution_resource(&self) -> Result<Option<ExecutionResource>> {
        if self.result.is_null() || self.result.is_string() {
            return Ok(self.resource_id.clone().map(|id| ExecutionResource {
                resource_type: ExecutionResourceType::Chat,
                id,
            }));
        }
        let result: ExecutionResult = serde_json::from_value(self.result.clone())?;
        anyhow::ensure!(result.version == 1, "unsupported execution result version");
        anyhow::ensure!(
            result.resource.as_ref().map(|resource| &resource.id) == self.resource_id.as_ref(),
            "execution resource does not match history ID"
        );
        Ok(result.resource)
    }
}

#[derive(Debug)]
pub enum DispatchEvent {
    Create(ScheduledAction),
    Update(ScheduledAction),
    Delete(ScheduledAction),
}

/// Live status update for a scheduled-action run, broadcast via the connection
/// gateway to the owner. Clients use the typed resource to navigate to the run
/// transcript and the variant tag to toggle the running indicator. `chat_id`
/// remains populated only for chat runs, for older clients.
///
/// Serialized with a `type` tag (`started`/`stopped`) and delivered over the
/// single `scheduled_action_update` message type on the gateway.
#[derive(Serialize, Deserialize, Debug, Clone, ToSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ScheduledActionUpdate {
    Started {
        #[schema(value_type = String)]
        owner: MacroUserIdStr<'static>,
        #[schema(value_type = String, format = Uuid)]
        action_id: Uuid,
        chat_id: Option<String>,
        #[serde(default)]
        resource: Option<ExecutionResource>,
    },
    Stopped {
        #[schema(value_type = String)]
        owner: MacroUserIdStr<'static>,
        #[schema(value_type = String, format = Uuid)]
        action_id: Uuid,
        chat_id: Option<String>,
        #[serde(default)]
        resource: Option<ExecutionResource>,
        is_success: bool,
    },
}

impl ScheduledActionUpdate {
    pub fn owner(&self) -> &MacroUserIdStr<'static> {
        match self {
            ScheduledActionUpdate::Started { owner, .. } => owner,
            ScheduledActionUpdate::Stopped { owner, .. } => owner,
        }
    }
}

/// Message type on connection_gateway for live scheduled-action updates. The
/// payload is a serialized [`ScheduledActionUpdate`]; the variant tag lives
/// inside the payload so the wire surface stays as one message type.
pub const SCHEDULED_ACTION_UPDATE_MESSAGE_TYPE: &str = "scheduled_action_update";

/// Returned by the executor when a run cannot start because the action is
/// already claimed by another in-flight execution, or its configuration changed
/// after the caller read it. Callers at the HTTP boundary map this to 409
/// Conflict; the polling dispatcher treats it as benign and polls again.
#[derive(Debug)]
pub struct AlreadyRunningError {
    pub action_id: Uuid,
}

impl std::fmt::Display for AlreadyRunningError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "scheduled action {} is already running", self.action_id)
    }
}

impl std::error::Error for AlreadyRunningError {}

/// Returned when a path that must run as a person meets an action owned by a
/// bot or a team. Callers at the HTTP boundary map this to 400 Bad Request;
/// the polling dispatcher logs it and leaves the action alone.
#[derive(Debug)]
pub struct OwnerNotUserError {
    pub owner_type: OwnerType,
}

impl std::fmt::Display for OwnerNotUserError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "this path needs a user-owned scheduled action, but the owner is a {}",
            self.owner_type
        )
    }
}

impl std::error::Error for OwnerNotUserError {}

/// A run refused over the apps its routine requires. It names them, so the
/// run's history and the person starting the run are told which to fix.
/// Callers at the HTTP boundary map this to 422 with the apps.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RoutineAppsError {
    /// The owner hasn't connected every one of these apps.
    #[error("{}", not_connected(.0))]
    NotConnected(Vec<String>),
    /// The routine's agent can't use apps added to a routine.
    #[error("{}", unsupported(.0))]
    Unsupported(Vec<String>),
}

impl RoutineAppsError {
    /// The routine's apps by name, each once.
    pub fn apps(&self) -> &[String] {
        match self {
            Self::NotConnected(apps) | Self::Unsupported(apps) => apps,
        }
    }

    /// Which refusal, for logs. The names are the routine's configuration,
    /// shown to its owner, so logs carry this and the count instead.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::NotConnected(_) => "apps_not_connected",
            Self::Unsupported(_) => "apps_unsupported",
        }
    }
}

/// The agent session names no app, so every app the routine requires is
/// named: when it requires one, that is the one to connect. The routine's
/// own Connections section connects each of them; Settings → Integrations
/// doesn't list some (Google Sheets, for one).
fn not_connected(apps: &[String]) -> String {
    match apps {
        [] => "Under Connections on the routine's page, connect every app it requires, then run it again."
            .to_owned(),
        [app] => format!(
            "This routine needs {app} connected. Connect it under Connections on the routine's page, then run it again."
        ),
        _ => format!(
            "This routine needs {} connected. Under Connections on the routine's page, connect any that aren't, then run it again.",
            app_list(apps)
        ),
    }
}

fn unsupported(apps: &[String]) -> String {
    let apps = match apps {
        [] => "its apps".to_owned(),
        _ => app_list(apps),
    };
    format!(
        "The agent this routine runs on can't use apps. Remove {apps} from the routine or pick another agent, then run it again."
    )
}

/// "Linear", "Linear and Slack", "Linear, Notion and Slack".
fn app_list(apps: &[String]) -> String {
    match apps {
        [] => String::new(),
        [app] => app.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// A run's chain of routines, for its page, as its reader may see it: the
/// reader's own runs, the runs that started them and the runs they started.
/// Other runs are only counted; another person's routine is never named.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct RunCascadeResponse {
    /// The chain: the id of its first run.
    #[schema(value_type = String, format = Uuid)]
    pub cascade_id: Uuid,
    /// The chain's first run: nothing started it. Without its `run_id` when
    /// it is someone else's and didn't start one of the reader's runs.
    pub root: CascadeRunRoutine,
    /// Runs other runs started, or were kept from starting, oldest first.
    pub runs: Vec<CascadeRunResponse>,
    /// Further runs in the chain the reader isn't shown.
    pub hidden_runs: u32,
}

/// A routine as a chain shows it to its reader.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct CascadeRunRoutine {
    /// The routine, when the reader owns it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(value_type = Option<String>, format = Uuid)]
    pub routine_id: Option<Uuid>,
    /// Its name, when the reader owns it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub routine_name: Option<String>,
    /// Whether someone else owns it: shown without its name, owner or id.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub others: bool,
    /// Whether it was deleted since.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub deleted: bool,
    /// The run, when it started and is shown: its history record's id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(value_type = Option<String>, format = Uuid)]
    pub run_id: Option<Uuid>,
}

/// What became of a trigger in a chain.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum CascadeRunOutcome {
    /// The run was admitted (and runs, or ran, once claimed).
    Admitted,
    /// The routine was already part of the chain.
    Cycle,
    /// The chain was as deep as it may go.
    Depth,
    /// The parent run had started as many runs as one run may.
    FanOut,
    /// The chain had run as many times as one chain may.
    CascadeSize,
    /// The routine's hourly limit for agents and routines was used.
    AutomatedBudget,
}

impl From<Option<BlockReason>> for CascadeRunOutcome {
    fn from(blocked: Option<BlockReason>) -> Self {
        match blocked {
            None => Self::Admitted,
            Some(BlockReason::Cycle) => Self::Cycle,
            Some(BlockReason::Depth) => Self::Depth,
            Some(BlockReason::FanOut) => Self::FanOut,
            Some(BlockReason::CascadeSize) => Self::CascadeSize,
            Some(BlockReason::AutomatedBudget) => Self::AutomatedBudget,
        }
    }
}

/// One run in a chain: started by another run, or kept from starting.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct CascadeRunResponse {
    /// The lineage row's id; a refused trigger's history record has it too.
    #[schema(value_type = String, format = Uuid)]
    pub id: Uuid,
    /// The routine started, or kept from starting, and its run.
    #[serde(flatten)]
    pub routine: CascadeRunRoutine,
    /// The run that started it, when that run is shown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(value_type = Option<String>, format = Uuid)]
    pub parent_run_id: Option<Uuid>,
    /// That run's routine, when the reader owns it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(value_type = Option<String>, format = Uuid)]
    pub parent_routine_id: Option<Uuid>,
    /// Hops from the chain's first run.
    pub depth: u8,
    /// How it was launched: an event, run now, or a once trigger.
    pub via: CascadeVia,
    /// The event, for an event trigger of the reader's own routine.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(value_type = Option<String>, format = Uuid)]
    pub event_id: Option<Uuid>,
    /// Admitted, or why not.
    pub outcome: CascadeRunOutcome,
    /// Further refused triggers folded into this one.
    pub blocked_count: u32,
    /// When it was admitted or first refused.
    pub created_at: DateTime<Utc>,
}

/// A field that may be absent (`None`: keep the stored value) or `null`
/// (`Some(None)`: clear it).
fn present_or_null<'de, T, D>(deserializer: D) -> std::result::Result<Option<Option<T>>, D::Error>
where
    T: Deserialize<'de>,
    D: serde::Deserializer<'de>,
{
    Option::<T>::deserialize(deserializer).map(Some)
}
