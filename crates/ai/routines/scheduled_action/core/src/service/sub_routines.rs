//! Sub-routines: a routine one of another routine's runs created follows
//! that routine. It is listed under it, paused and deleted with it, and
//! capped per parent.

use std::collections::HashMap;

use chrono::SubsecRound;
use chrono_tz::Tz;
use routine_program::{SubRoutineDefinition, SubRoutineTrigger};
use serde_json::Value;
use tracing::Instrument;

use super::*;
use crate::models::{ActionExecutionRecord, ActionKind, CreatedRoutine, Schedule, SpawnSubRoutine};

/// What a sub-routine spawned from a definition starts with, beyond its
/// configuration: the definition's look, and its task as already checked
/// with its parent's code, when the parent's check stands, and whether the
/// spawn times a once sub-routine itself (no `at` or trigger given), so a
/// keyed retry keeps the firing it already has.
pub(super) struct Spawned {
    appearance: EntityAppearance,
    checked: Option<Value>,
    default_timed: bool,
}

impl<Rpo, Exe, Grants, Targets, Github, Code, Upgrades, Rollout, Plans>
    ScheduledActionServiceImpl<Rpo, Exe, Grants, Targets, Github, Code, Upgrades, Rollout, Plans>
where
    Rpo: ScheduledActionRepo + SubRoutines,
    Targets: TaskTargetValidator,
    Github: GithubInstallationClaims,
    Code: RoutineCode,
    Upgrades: CodeUpgrades,
    Rollout: EventRoutineRollout,
    Plans: RoutinePlans,
{
    /// The routine run in progress that a create comes from, when its
    /// credential proves one: a code step's token is signed for its routine,
    /// and an Ask AI step's session is the one its run opened. Only a run of
    /// the creator's own routine counts.
    pub(super) async fn creating_run(
        &self,
        principal: &CreationPrincipal,
        caller: RunCaller,
    ) -> Result<Option<RunningRun>> {
        let run = match (caller.routine, caller.correlation, &self.run_sessions) {
            (Some(routine), _, _) => self.repo.running_run(&routine).await?,
            (None, Some(correlation), Some(sessions)) => {
                match sessions.session_of(correlation).await? {
                    Some(session) => self.repo.running_run_of_session(&session).await?,
                    None => None,
                }
            }
            _ => None,
        };
        Ok(run.filter(|run| run.owner == principal.owner()))
    }

    /// Spawn one of the sub-routines the running routine's parent defines:
    /// its steps with the inputs given, its trigger unless `request` gives
    /// one, its name, description and look. A spawn comes only from a run,
    /// proven by `caller` as a create's is, and is capped and keyed as one.
    #[tracing::instrument(name = "routine.spawn", skip_all, fields(
        routine.sub_routine = tracing::field::Empty,
        routine.id = tracing::field::Empty,
        routine.parent_id = tracing::field::Empty,
        routine.created_by_run_id = tracing::field::Empty,
        routine.creating_routine_id = tracing::field::Empty,
        routine.keyed = request.key.is_some(),
        routine.spawn.outcome = tracing::field::Empty,
        otel.status_code = tracing::field::Empty,
    ))]
    pub(super) async fn spawn_from_definition(
        &self,
        principal: &CreationPrincipal,
        request: SpawnSubRoutine,
        caller: RunCaller,
    ) -> Result<SavedAction> {
        let result = self.spawn_definition(principal, request, caller).await;
        // Marked failed without the error's text: a refusal quotes the ids
        // and input names the caller sent, which may be anything. The
        // outcome field says which refusal it was.
        if result.is_err() {
            tracing::Span::current().record("otel.status_code", "ERROR");
        }
        result
    }

    async fn spawn_definition(
        &self,
        principal: &CreationPrincipal,
        request: SpawnSubRoutine,
        caller: RunCaller,
    ) -> Result<SavedAction> {
        let span = tracing::Span::current();
        let key = match request.key.as_deref().map(SubRoutineKey::new).transpose() {
            Ok(key) => key,
            Err(error) => {
                span.record("routine.spawn.outcome", "refused_key");
                return Err(error.into());
            }
        };
        let Some(run) = self.creating_run(principal, caller).await? else {
            span.record("routine.spawn.outcome", "refused_outside_run");
            return Err(ActionPolicyError::SpawnOutsideRun.into());
        };
        record_creating_run(&span, &run);
        // Definitions live on the top-level routine; a sub-routine's run
        // spawns its siblings from there.
        let parent_id = run.parent_id.unwrap_or(run.routine_id);
        let parent = self
            .repo
            .get_action(&parent_id)
            .await?
            .ok_or(ActionPolicyError::NotFound)?;
        let program = RoutineProgram::from_task(&parent.task)?;
        let definition = match program.sub_routine(&request.sub_routine) {
            Ok(definition) => definition,
            Err(error) => {
                span.record("routine.spawn.outcome", "refused_unknown_sub_routine");
                return Err(ActionPolicyError::Spawn(error).into());
            }
        };
        // Recorded only once it names a definition: the request's text is
        // the caller's, and may be anything.
        span.record("routine.sub_routine", definition.id.as_str());
        let mut spawned = match definition.spawn(&request.inputs) {
            Ok(spawned) => spawned,
            Err(error) => {
                span.record("routine.spawn.outcome", "refused_inputs");
                return Err(ActionPolicyError::Spawn(error).into());
            }
        };
        // A once sub-routine timed by the spawn keeps the firing a keyed
        // retry finds (`update_keyed`); any other trigger is as given.
        let default_timed = request.trigger.is_none()
            && request.at.is_none()
            && matches!(definition.trigger, SubRoutineTrigger::Once { .. });
        let trigger = match request.trigger {
            Some(trigger) => trigger,
            None => definition_trigger(definition, request.at, Utc::now())?,
        };
        // Its files are checked as they were inside the parent: the parent's
        // recorded check stands for them, and checked_task trusts it only
        // when it is the current version's.
        spawned.sdk = program.sdk.clone();
        let task = serde_json::to_value(&spawned)?;
        let checked = spawned.sdk.is_some().then(|| task.clone());
        let input = ActionConfiguration {
            name: request.name.unwrap_or_else(|| definition.name.clone()),
            trigger,
            kind: ActionKind::Agent,
            task,
            enabled: request.enabled.unwrap_or(true),
            run_visibility: parent.run_visibility,
            description: definition.description.clone(),
            appearance: None,
            automated_runs: None,
            armed_by: None,
        }
        .armed_for(caller.cascade);
        let spawned = Spawned {
            appearance: definition.appearance.clone().unwrap_or_default(),
            checked,
            default_timed,
        };
        let saved = self
            .create_sub_routine(principal, input, run, key, caller.requester, Some(spawned))
            .await;
        let outcome = match &saved {
            Ok(SavedAction::Created(_)) => "created",
            Ok(SavedAction::Updated(_)) => "updated",
            Err(error) => match error.downcast_ref::<crate::cascade::CascadeRefused>() {
                Some(refused) => match refused.reason {
                    crate::cascade::BlockReason::Cycle => "refused_cycle",
                    crate::cascade::BlockReason::Depth => "refused_depth",
                    crate::cascade::BlockReason::FanOut => "refused_fan_out",
                    crate::cascade::BlockReason::CascadeSize => "refused_cascade_size",
                    crate::cascade::BlockReason::AutomatedBudget => "refused_automated_budget",
                },
                None => match error.downcast_ref::<ActionPolicyError>() {
                    Some(ActionPolicyError::TooManySubRoutines) => "refused_cap",
                    Some(ActionPolicyError::RoutineLimitReached(_)) => "refused_limit",
                    Some(ActionPolicyError::NulCharacter(_)) => "refused_nul",
                    _ => "failed",
                },
            },
        };
        span.record("routine.spawn.outcome", outcome);
        if let Ok(SavedAction::Created(action) | SavedAction::Updated(action)) = &saved
            && let Some(id) = action.id
        {
            span.record("routine.id", tracing::field::display(id));
        }
        saved
    }

    /// Create `run`'s routine's sub-routine, or update the one its parent
    /// already has under `key`.
    pub(super) async fn create_sub_routine(
        &self,
        principal: &CreationPrincipal,
        mut input: ActionConfiguration,
        run: RunningRun,
        key: Option<SubRoutineKey>,
        requester: Requester,
        spawned: Option<Spawned>,
    ) -> Result<SavedAction> {
        // One level: a sub-routine's creations follow its own parent.
        let parent_id = run.parent_id.unwrap_or(run.routine_id);

        // A parent that is off keeps what its runs create or update off
        // with it.
        let parent = self
            .repo
            .get_action(&parent_id)
            .await?
            .ok_or(ActionPolicyError::NotFound)?;
        let paused_by_parent = input.enabled && !parent.enabled;
        if paused_by_parent {
            input.enabled = false;
        }
        // A repeated key keeps the look its sub-routine was created with, but
        // refuses a pick it couldn't save, as the first create does.
        if let Some(pick) = &input.appearance {
            check_pick(pick)?;
        }

        let respawn = spawned.as_ref().map(|spawned| spawned.default_timed);
        if let Some(key) = &key
            && let Some(existing) = self.repo.child_by_key(&parent_id, key).await?
        {
            return self
                .update_keyed(existing, input, &run, respawn, paused_by_parent)
                .await;
        }
        let link = SubRoutine {
            parent_id,
            created_by_run_id: run.run_id,
            key: key.clone(),
            paused_by_parent,
        };
        let (appearance, checked) = match spawned {
            Some(spawned) => (spawned.appearance, spawned.checked),
            None => (EntityAppearance::default(), None),
        };
        let created = self
            .create(
                principal,
                input.clone(),
                None,
                appearance,
                None,
                Some(link),
                requester,
                checked.as_ref(),
            )
            .await;

        match (created, &key) {
            (Ok(created), _) => Ok(SavedAction::Created(created)),
            // Another create took the key first: update what it made.
            (Err(error), Some(key)) if lost_key(&error) => {
                let existing = self
                    .repo
                    .child_by_key(&parent_id, key)
                    .await?
                    .ok_or(error)?;
                self.update_keyed(existing, input, &run, respawn, paused_by_parent)
                    .await
            }
            (Err(error), _) => Err(error),
        }
    }

    async fn update_keyed(
        &self,
        existing: ScheduledAction,
        mut input: ActionConfiguration,
        run: &RunningRun,
        respawn: Option<bool>,
        paused_by_parent: bool,
    ) -> Result<SavedAction> {
        if respawn == Some(true)
            && let Some(trigger) = retried_firing(&existing, run)
        {
            input.trigger = trigger;
        }
        // A spawn records its run, so that run's retry is known as one: with
        // the configuration it writes, in the same write, so a retry never
        // reads the new firing under another run, even one that recorded
        // itself since this one read the child. A spawn that changes nothing
        // else records it alone, writing no revision.
        let spawning = respawn.is_some().then_some(run.run_id);
        let spawned_before = spawning.is_some()
            && existing
                .sub_routine
                .as_ref()
                .is_some_and(|link| link.created_by_run_id != run.run_id);
        let revision = existing.configuration_revision;
        let mut updated = self
            .replace_one(existing, input, paused_by_parent, spawning)
            .await?;
        if spawned_before
            && updated.configuration_revision == revision
            && let Some(id) = updated.id
        {
            if self.repo.record_spawning_run(&updated, &run.run_id).await? {
                if let Some(link) = &mut updated.sub_routine {
                    link.created_by_run_id = run.run_id;
                }
            } else {
                // Changed since the replace (spawned again by another run,
                // detached or deleted): answer with the row as it is now.
                updated = self
                    .repo
                    .get_action(&id)
                    .await?
                    .ok_or(ActionPolicyError::NotFound)?;
            }
        }
        Ok(SavedAction::Updated(updated))
    }

    /// Make `parent`'s sub-routines follow it off or back on. Switching it
    /// off pauses the ones that are on; switching it on resumes only those.
    /// One sub-routine that can't follow doesn't stop the rest.
    /// A program switching the parent on leaves the sub-routines that write as
    /// their owner off: only a person switches those on.
    pub(super) async fn follow_parent(&self, parent: &ScheduledAction, requester: Requester) {
        let Some(parent_id) = parent.id else {
            return;
        };
        let span = tracing::info_span!(
            "routine.follow_parent",
            routine.parent_id = %parent_id,
            routine.enabled = parent.enabled,
            routine.sub_routines = tracing::field::Empty,
            routine.sub_routines.changed = tracing::field::Empty,
            routine.sub_routines.failed = tracing::field::Empty,
        );
        async {
            let children = match self.repo.active_children(&[parent_id]).await {
                Ok(children) => children,
                Err(error) => {
                    tracing::warn!(?error, "could not read a routine's sub-routines");
                    return;
                }
            };
            let (mut changed, mut failed) = (0u32, 0u32);
            let total = children.len();

            for child in children {
                let follows = match (&child.sub_routine, parent.enabled) {
                    (Some(link), true) => {
                        link.paused_by_parent
                            && (requester == Requester::Person || !writes_as_owner(&child.task))
                    }
                    (Some(_), false) => child.enabled,
                    (None, _) => false,
                };
                if !follows {
                    continue;
                }
                let input = ActionConfiguration {
                    name: child.name.clone(),
                    trigger: child.trigger.clone(),
                    kind: child.kind.clone(),
                    task: child.task.clone(),
                    enabled: parent.enabled,
                    run_visibility: child.run_visibility,
                    description: child.description.clone(),
                    appearance: None,
                    automated_runs: child.automated_runs,
                    // A parent's pause or resume keeps what armed it.
                    armed_by: child.armed_by,
                };
                let child_id = child.id;
                match self.replace_one(child, input, true, None).await {
                    Ok(_) => changed += 1,
                    Err(error) => {
                        failed += 1;
                        tracing::warn!(
                            ?error,
                            ?child_id,
                            "a sub-routine could not follow its parent"
                        );
                    }
                }
            }
            let span = tracing::Span::current();
            span.record("routine.sub_routines", total);
            span.record("routine.sub_routines.changed", changed);
            span.record("routine.sub_routines.failed", failed);
        }
        .instrument(span)
        .await
    }

    /// `user`'s routines within `scope`, each scope bounded: finished
    /// one-time sub-routines accumulate, so only one parent's list reads
    /// them, and only its newest.
    pub(super) async fn list_in<G: ScheduledActionGrants>(
        &self,
        grants: &G,
        user: &MacroUserIdStr<'static>,
        scope: ListScope,
    ) -> Result<Vec<ScheduledAction>> {
        if let ListScope::ChildrenOf(parent) = scope {
            let mut children = self.repo.children(&parent).await?;
            children.retain(|action| action.owner.is_user(user));
            return Ok(children);
        }
        let mut actions = list_accessible_actions(self.repo.as_ref(), grants, user).await?;

        if scope == ListScope::WithChildren {
            let parents: Vec<Uuid> = actions.iter().filter_map(|action| action.id).collect();
            let mut children = self.repo.active_children(&parents).await?;
            children.retain(|action| action.owner.is_user(user));
            actions.append(&mut children);
        }
        Ok(actions)
    }

    /// Make a sub-routine a top-level routine.
    #[tracing::instrument(name = "routine.detach", skip_all, fields(
        routine.id = tracing::field::Empty,
        routine.parent_id = tracing::field::Empty,
    ), err)]
    pub(super) async fn detach(&self, action: ScheduledAction) -> Result<ScheduledAction> {
        let (Some(id), Some(link)) = (action.id, &action.sub_routine) else {
            return Err(ActionPolicyError::NotSubRoutine.into());
        };
        let span = tracing::Span::current();
        span.record("routine.id", tracing::field::display(id));
        span.record("routine.parent_id", tracing::field::display(link.parent_id));

        // Detached by another request meanwhile: it is top-level already.
        match self.repo.detach(&id).await? {
            Some(detached) => Ok(detached),
            None => self
                .repo
                .get_action(&id)
                .await?
                .ok_or_else(|| ActionPolicyError::NotFound.into()),
        }
    }

    /// `action`'s runs, each with the routines it created that still follow
    /// `action` or its parent.
    pub(super) async fn with_created(
        &self,
        action: &ScheduledAction,
        records: Vec<ActionExecutionRecord>,
    ) -> Result<Vec<ListedRun>> {
        let runs: Vec<Uuid> = records.iter().filter_map(|record| record.id).collect();
        let mut created: HashMap<Uuid, Vec<CreatedRoutine>> = HashMap::new();
        let parent = action.parent_id().or(action.id);

        if let (Some(parent), false) = (parent, runs.is_empty()) {
            for (run, routine) in self.repo.created_by_runs(&parent, &runs).await? {
                created.entry(run).or_default().push(routine);
            }
        }
        Ok(records
            .into_iter()
            .map(|record| ListedRun {
                created: record
                    .id
                    .and_then(|id| created.remove(&id))
                    .unwrap_or_default(),
                record,
            })
            .collect())
    }
}

/// Record the run a create or spawn comes from on its span, as soon as the
/// run is proven, so a refusal after it still names the run.
pub(super) fn record_creating_run(span: &tracing::Span, run: &RunningRun) {
    let parent_id = run.parent_id.unwrap_or(run.routine_id);
    span.record("routine.parent_id", tracing::field::display(parent_id));
    span.record(
        "routine.created_by_run_id",
        tracing::field::display(run.run_id),
    );
    span.record(
        "routine.creating_routine_id",
        tracing::field::display(run.routine_id),
    );
}

/// The firing a once sub-routine already has when a spawn earlier in `run`
/// gave it (the run a spawn records on it), so a retried step spawning it
/// again under its key neither pushes it later nor schedules it again after
/// it ran. Another run's spawn is timed afresh.
fn retried_firing(existing: &ScheduledAction, run: &RunningRun) -> Option<ActionTrigger> {
    let spawned_by = existing.sub_routine.as_ref()?.created_by_run_id;
    match existing.trigger {
        ActionTrigger::Once { at } if spawned_by == run.run_id => Some(ActionTrigger::Once { at }),
        _ => None,
    }
}

/// The trigger a routine spawned from `definition` runs on: once at `at`,
/// else `after_minutes` after `now`, else at `now`; or its schedule.
pub(super) fn definition_trigger(
    definition: &SubRoutineDefinition,
    at: Option<DateTime<Utc>>,
    now: DateTime<Utc>,
) -> Result<ActionTrigger> {
    Ok(match &definition.trigger {
        SubRoutineTrigger::Once { after_minutes } => ActionTrigger::Once {
            at: at
                .unwrap_or_else(|| {
                    now + chrono::Duration::minutes(i64::from(after_minutes.unwrap_or(0)))
                })
                .trunc_subsecs(0),
        },
        SubRoutineTrigger::Cron { schedule, timezone } => ActionTrigger::Cron {
            schedule: Schedule::from_cron(schedule.clone())?,
            timezone: timezone
                .parse::<Tz>()
                .map_err(|_| anyhow::anyhow!("unknown time zone `{timezone}`"))?,
        },
    })
}

/// Whether `task` holds what replicas older than sub-routines refuse: a
/// program's `sub_routines` or a spawned routine's `inputs`.
pub(super) fn uses_sub_routines(task: &Value) -> bool {
    ["sub_routines", "inputs"].iter().any(|field| {
        task.get(field)
            .and_then(Value::as_array)
            .is_some_and(|items| !items.is_empty())
    })
}

/// Whether a stored `task` already holds sub-routines or inputs, read as the
/// program it decodes to: a field some other task carries along unread (an
/// older replica keeps unknown fields of a single agent task) doesn't count.
pub(super) fn holds_sub_routines(task: &Value) -> bool {
    RoutineProgram::from_task(task)
        .is_ok_and(|program| !program.sub_routines.is_empty() || !program.inputs.is_empty())
}

/// What saving checks of each sub-routine `task` defines beyond the
/// program's own rules: that its schedule and look are ones a routine can
/// have, so spawning it can't fail on them.
pub(super) fn check_definitions(task: &Value) -> Result<(), ActionPolicyError> {
    let Ok(program) = RoutineProgram::from_task(task) else {
        return Ok(());
    };
    for definition in &program.sub_routines {
        let invalid = |reason: String| ActionPolicyError::InvalidSubRoutine {
            id: definition.id.to_string(),
            reason,
        };
        if matches!(definition.trigger, SubRoutineTrigger::Cron { .. }) {
            let now = Utc::now();
            let trigger = definition_trigger(definition, None, now)
                .map_err(|error| invalid(error.to_string()))?;
            if trigger.first_run_at(now, |_| false).is_none() {
                return Err(invalid("its schedule never runs again".to_owned()));
            }
        }
        if let Some(appearance) = &definition.appearance {
            appearance.validate().map_err(invalid)?;
        }
    }
    Ok(())
}

fn lost_key(error: &anyhow::Error) -> bool {
    matches!(
        error.downcast_ref::<ActionPolicyError>(),
        Some(ActionPolicyError::UpdateConflict)
    )
}
