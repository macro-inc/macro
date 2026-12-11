#![cfg_attr(not(test), allow(dead_code, unused_imports))]
#[cfg(test)]
mod admission;
#[cfg(test)]
mod appearance;
#[cfg(test)]
mod check;
#[cfg(test)]
mod inboxes;
#[cfg(test)]
mod nul_characters;
#[cfg(test)]
mod owned_purge;
#[cfg(test)]
mod routine_limit;
#[cfg(test)]
mod stop;
#[cfg(test)]
mod sub_routines;
#[cfg(test)]
mod user_cleanup;

use super::*;
use crate::event_runs::ClaimToken;
use crate::event_runs::test_support::Rollout;
use crate::models::ListScope;
use crate::models::{
    ActionConfigurationUpdate, ActionExecutionRecord, ActionKind, ExecutionResource,
    ExecutionResourceType, ListedAction, MAX_ACTION_TIME, RunVisibility,
};
use crate::{
    execution::ExecutionHandle,
    ports::{RoutineAgents, ScheduledActionReadService},
    read_service::ScheduledActionReadServiceImpl,
    target_runner::TargetRunner,
    target_validation::{
        TargetValidation, TargetValidationError,
        test::{Sessions, agent_task},
    },
};
use agent_session_core::routines::RoutineSessionError;
use entity_access_core::{
    models::{
        AccessError, EditAccessLevel, EntityAccessReceipt, EntityType, OwnerAccessLevel,
        ViewAccessLevel,
    },
    ports::ScheduledActionGrants,
};
use macro_user_id::{lowercased::Lowercase, user_id::MacroUserId};
use macro_uuid::generate_uuid_v7;
use model_owner::{CreationPrincipal, Owner};
use serde_json::json;
use std::sync::Mutex;

pub const USER: &str = "macro|routine-owner@macro.com";
const FOREIGN_USER: &str = "macro|other@macro.com";

#[derive(Default)]
pub struct FakeRepo {
    actions: Mutex<Vec<ScheduledAction>>,
    activities: Mutex<Vec<activity_core::models::Activity>>,
    /// Routines whose owner chose their appearance.
    owner_chosen: Mutex<Vec<Uuid>>,
    /// An owner's choice that commits while the next agent's pick waits
    /// for the routine's row.
    owner_choice_before_the_pick: Mutex<Option<entity_kind::EntityAppearance>>,
    records: Mutex<Vec<ActionExecutionRecord>>,
    /// Runs in progress, as claims would show them.
    running: Mutex<Vec<RunningRun>>,
    /// A change another request commits between a spawn's replace and the
    /// write that records its run.
    before_spawning_run: Mutex<Option<SpawnRace>>,
    /// A change another request commits between a read and the update
    /// written from it.
    before_update: Mutex<Option<SpawnRace>>,
}

type SpawnRace = Box<dyn FnOnce(&mut Vec<ScheduledAction>) + Send>;

impl SubRoutines for FakeRepo {
    async fn running_run(&self, routine: &Uuid) -> Result<Option<RunningRun>> {
        let running = self.running.lock().unwrap();
        Ok(running
            .iter()
            .find(|run| run.routine_id == *routine)
            .cloned())
    }

    async fn running_run_of_session(&self, session: &Uuid) -> Result<Option<RunningRun>> {
        let running = self.running.lock().unwrap();
        Ok(running.iter().find(|run| run.run_id == *session).cloned())
    }

    async fn children(&self, parent: &Uuid) -> Result<Vec<ScheduledAction>> {
        let actions = self.actions.lock().unwrap();
        Ok(actions
            .iter()
            .filter(|action| action.parent_id() == Some(*parent))
            .cloned()
            .collect())
    }

    async fn active_children(&self, parents: &[Uuid]) -> Result<Vec<ScheduledAction>> {
        let actions = self.actions.lock().unwrap();
        Ok(actions
            .iter()
            .filter(|action| {
                let parent = action.parent_id();
                parent.is_some_and(|parent| parents.contains(&parent)) && !action.is_finished_once()
            })
            .cloned()
            .collect())
    }

    async fn top_level_by_ids(&self, ids: &[Uuid]) -> Result<Vec<ScheduledAction>> {
        let actions = self.actions.lock().unwrap();
        Ok(actions
            .iter()
            .filter(|action| action.id.is_some_and(|id| ids.contains(&id)))
            .filter(|action| action.sub_routine.is_none())
            .cloned()
            .collect())
    }

    async fn child_by_key(
        &self,
        parent: &Uuid,
        key: &SubRoutineKey,
    ) -> Result<Option<ScheduledAction>> {
        let actions = self.actions.lock().unwrap();
        Ok(actions
            .iter()
            .find(|action| {
                action
                    .sub_routine
                    .as_ref()
                    .is_some_and(|link| link.parent_id == *parent && link.key.as_ref() == Some(key))
            })
            .cloned())
    }

    async fn record_spawning_run(&self, child: &ScheduledAction, run: &Uuid) -> Result<bool> {
        let Some(written) = &child.sub_routine else {
            return Ok(false);
        };
        let mut actions = self.actions.lock().unwrap();
        if let Some(race) = self.before_spawning_run.lock().unwrap().take() {
            race(&mut actions);
        }
        let link = actions
            .iter_mut()
            .find(|action| {
                action.id == child.id
                    && action.configuration_revision == child.configuration_revision
            })
            .and_then(|action| action.sub_routine.as_mut())
            .filter(|link| {
                link.created_by_run_id == written.created_by_run_id
                    && link.created_by_run_id != *run
            });
        Ok(link.map(|link| link.created_by_run_id = *run).is_some())
    }

    async fn detach(&self, id: &Uuid) -> Result<Option<ScheduledAction>> {
        let mut actions = self.actions.lock().unwrap();
        let stored = actions.iter_mut().find(|action| action.id == Some(*id));
        Ok(stored.and_then(|action| {
            action.sub_routine.take()?;
            Some(action.clone())
        }))
    }

    async fn created_by_runs(
        &self,
        parent: &Uuid,
        runs: &[Uuid],
    ) -> Result<Vec<(Uuid, crate::models::CreatedRoutine)>> {
        let actions = self.actions.lock().unwrap();
        Ok(actions
            .iter()
            .filter_map(|action| {
                let link = action.sub_routine.as_ref()?;
                (link.parent_id == *parent && runs.contains(&link.created_by_run_id)).then(|| {
                    let created = crate::models::CreatedRoutine {
                        id: action.id.unwrap(),
                        name: action.name.clone(),
                    };
                    (link.created_by_run_id, created)
                })
            })
            .collect())
    }
}

fn check_active_limit(
    actions: &[ScheduledAction],
    action: &ScheduledAction,
    activation: Option<RoutineLimit>,
) -> Result<()> {
    let Some(limit) = activation else {
        return Ok(());
    };
    let active = actions
        .iter()
        .filter(|stored| {
            stored.owner == action.owner && stored.id != action.id && stored.is_active()
        })
        .count();
    if active >= limit.max_active() as usize {
        return Err(ActionPolicyError::RoutineLimitReached(limit).into());
    }
    Ok(())
}

impl ScheduledActionRepo for FakeRepo {
    async fn set_appearance(
        &self,
        change: crate::appearance::ChangeAppearance,
    ) -> Result<AppearanceSet> {
        let mut actions = self.actions.lock().unwrap();
        let action = actions
            .iter_mut()
            .find(|action| action.id == Some(change.id))
            .ok_or_else(|| anyhow::anyhow!("scheduled action not found"))?;
        let mut owner_chosen = self.owner_chosen.lock().unwrap();
        if change.chooser == AppearanceChooser::Agent
            && let Some(look) = self.owner_choice_before_the_pick.lock().unwrap().take()
        {
            action.appearance = look;
            owner_chosen.push(change.id);
        }
        let chosen = owner_chosen.contains(&change.id);
        if chosen && change.chooser == AppearanceChooser::Agent {
            return Ok(AppearanceSet::Kept {
                current: action.appearance.clone(),
            });
        }
        if !chosen && change.chooser == AppearanceChooser::Owner {
            owner_chosen.push(change.id);
        }
        let Some(activity) = change.activity(&action.appearance) else {
            return Ok(AppearanceSet::Kept {
                current: action.appearance.clone(),
            });
        };
        self.activities.lock().unwrap().push(activity);
        Ok(AppearanceSet::Changed {
            previous: std::mem::replace(&mut action.appearance, change.appearance),
        })
    }

    async fn create_action(
        &self,
        mut action: ScheduledAction,
        activation: Option<RoutineLimit>,
    ) -> Result<ScheduledAction> {
        let mut actions = self.actions.lock().unwrap();
        check_active_limit(&actions, &action, activation)?;
        action.id = Some(generate_uuid_v7());
        actions.push(action.clone());
        Ok(action)
    }

    async fn get_owned_actions(
        &self,
        _owner: &MacroUserIdStr<'static>,
    ) -> Result<Vec<ScheduledAction>> {
        // Return every stored owner so cleanup can reject a foreign row.
        Ok(self.actions.lock().unwrap().clone())
    }

    async fn get_actions_by_ids(&self, ids: &[Uuid]) -> Result<Vec<ScheduledAction>> {
        Ok(self
            .actions
            .lock()
            .unwrap()
            .iter()
            .filter(|action| action.id.is_some_and(|id| ids.contains(&id)))
            .cloned()
            .collect())
    }

    async fn get_action(&self, id: &Uuid) -> Result<Option<ScheduledAction>> {
        Ok(self
            .actions
            .lock()
            .unwrap()
            .iter()
            .find(|a| a.id == Some(*id))
            .cloned())
    }

    async fn update_action(
        &self,
        action: ScheduledAction,
        activation: Option<RoutineLimit>,
        spawned_by: Option<Uuid>,
    ) -> Result<ScheduledAction> {
        let mut actions = self.actions.lock().unwrap();
        if let Some(race) = self.before_update.lock().unwrap().take() {
            race(&mut actions);
        }
        check_active_limit(&actions, &action, activation)?;
        let stored = actions.iter_mut().find(|a| a.id == action.id).unwrap();
        if stored.configuration_revision.next()? != action.configuration_revision {
            return Err(ActionPolicyError::UpdateConflict.into());
        }
        // As the row's `updated_at = now()`, and its link as stored but for
        // the run that spawned it again.
        let mut action = action;
        action.updated_at = chrono::Utc::now();
        action.sub_routine = stored.sub_routine.clone().map(|mut link| {
            link.paused_by_parent = action
                .sub_routine
                .as_ref()
                .is_some_and(|link| link.paused_by_parent);
            if let Some(run) = spawned_by {
                link.created_by_run_id = run;
            }
            link
        });
        *stored = action.clone();
        Ok(action)
    }

    async fn delete_action(&self, id: &Uuid) -> Result<()> {
        let mut actions = self.actions.lock().unwrap();
        let deleted: Vec<_> = actions
            .iter()
            .filter(|action| action.id == Some(*id) || action.parent_id() == Some(*id))
            .filter_map(|action| action.id.map(|id| id.to_string()))
            .collect();
        actions.retain(|action| action.id != Some(*id) && action.parent_id() != Some(*id));
        self.activities
            .lock()
            .unwrap()
            .retain(|activity| !deleted.contains(&activity.entity_id));
        Ok(())
    }

    async fn get_execution_records(&self, id: &Uuid) -> Result<Vec<ActionExecutionRecord>> {
        let records = self.records.lock().unwrap();
        Ok(records
            .iter()
            .filter(|record| record.action_id == *id)
            .cloned()
            .collect())
    }
    async fn last_runs(
        &self,
        action_ids: &[Uuid],
    ) -> Result<std::collections::HashMap<Uuid, ActionExecutionRecord>> {
        let records = self.records.lock().unwrap();
        Ok(action_ids
            .iter()
            .filter_map(|id| {
                records
                    .iter()
                    .filter(|record| record.action_id == *id)
                    .max_by_key(|record| record.start_time)
                    .map(|record| (*id, record.clone()))
            })
            .collect())
    }

    async fn get_next_unclaimed_actions(&self, _limit: i64) -> Result<Vec<ScheduledAction>> {
        unimplemented!()
    }
    async fn claim_action(
        &self,
        _id: &Uuid,
        _revision: ConfigurationRevision,
        _expected_next_run_at: Option<chrono::DateTime<chrono::Utc>>,
    ) -> Result<ClaimToken> {
        unimplemented!()
    }
    async fn release_action(&self, _id: &Uuid, _token: ClaimToken) -> Result<()> {
        unimplemented!()
    }
    async fn create_execution_record(&self, _record: ActionExecutionRecord) -> Result<()> {
        unimplemented!()
    }
    async fn update_next_run_at(&self, _id: &Uuid) -> Result<()> {
        unimplemented!()
    }
    async fn update_last_executed(&self, _id: &Uuid, _at: DateTime<Utc>) -> Result<()> {
        unimplemented!()
    }
}

#[derive(Default)]
pub struct FakeExecutor {
    calls: Mutex<Vec<ScheduledAction>>,
    admission_error: Mutex<Option<ai_billing_core::AiAdmissionError>>,
}

pub fn set_admission_error(service: &TestService, error: ai_billing_core::AiAdmissionError) {
    *service.executor.admission_error.lock().unwrap() = Some(error);
}

impl ScheduledActionExecutor for FakeExecutor {
    async fn execute_action(&self, action: ScheduledAction) -> Result<InProgressExecution> {
        let action_id = action.id.unwrap();
        self.calls.lock().unwrap().push(action);
        if let Some(error) = *self.admission_error.lock().unwrap() {
            return Err(error.into());
        }
        Ok(InProgressExecution {
            action_id,
            chat_id: Some("manual-chat".into()),
            resource: Some(ExecutionResource {
                resource_type: ExecutionResourceType::Chat,
                id: "manual-chat".into(),
            }),
        })
    }
}

pub struct FakeGrants {
    repo: Arc<FakeRepo>,
    only: Mutex<Option<Vec<Uuid>>>,
    granted: Mutex<std::collections::HashMap<String, Vec<Uuid>>>,
}

impl FakeGrants {
    pub fn all(repo: Arc<FakeRepo>) -> Self {
        Self {
            repo,
            only: Mutex::new(None),
            granted: Mutex::new(std::collections::HashMap::new()),
        }
    }
}

impl ScheduledActionGrants for FakeGrants {
    async fn accessible_scheduled_action_ids(
        &self,
        user_id: &MacroUserId<Lowercase<'_>>,
    ) -> Result<Vec<Uuid>, AccessError> {
        if user_id.as_ref() != USER {
            return Ok(self
                .granted
                .lock()
                .unwrap()
                .get(user_id.as_ref())
                .cloned()
                .unwrap_or_default());
        }
        if let Some(ids) = self.only.lock().unwrap().clone() {
            return Ok(ids);
        }
        Ok(self
            .repo
            .actions
            .lock()
            .unwrap()
            .iter()
            .filter_map(|action| action.id)
            .collect())
    }
}

pub fn set_stored_owner(service: &TestService, id: Uuid, owner: Owner) {
    let mut actions = service.repo.actions.lock().unwrap();
    let action = actions
        .iter_mut()
        .find(|action| action.id == Some(id))
        .expect("stored action");
    action.owner = owner;
}

pub fn stored_owner(service: &TestService, id: Uuid) -> Option<Owner> {
    let actions = service.repo.actions.lock().unwrap();
    actions
        .iter()
        .find(|action| action.id == Some(id))
        .map(|action| action.owner.clone())
}

pub fn stored_actions(service: &TestService) -> Vec<ScheduledAction> {
    service.repo.actions.lock().unwrap().clone()
}

/// The same store behind a dispatcher that has stopped.
pub fn with_stopped_dispatcher(service: &TestService) -> Arc<TestService> {
    let (tx, _) = tokio::sync::mpsc::channel(1);
    Arc::new(
        ScheduledActionServiceImpl::new(
            Arc::clone(&service.repo),
            Arc::clone(&service.executor),
            tx,
            Arc::clone(&service.grants),
        )
        .with_event_routines(service.rollout),
    )
}

pub fn grant_to(service: &TestService, user_id: &str, id: Uuid) {
    service
        .grants
        .granted
        .lock()
        .unwrap()
        .entry(user_id.to_owned())
        .or_default()
        .push(id);
}

pub type TestService = ScheduledActionServiceImpl<
    FakeRepo,
    FakeExecutor,
    FakeGrants,
    ModelOnlyTargets,
    NoGithubLinks,
    NoRoutineCode,
    NoCodeUpgrades,
    Rollout,
>;

pub fn grants(repo: &Arc<FakeRepo>) -> Arc<FakeGrants> {
    Arc::new(FakeGrants::all(Arc::clone(repo)))
}

pub fn service(enabled: bool) -> Arc<TestService> {
    let repo = Arc::new(FakeRepo::default());
    let (tx, mut rx) = tokio::sync::mpsc::channel(32);
    tokio::spawn(async move { while rx.recv().await.is_some() {} });
    Arc::new(
        ScheduledActionServiceImpl::new(
            Arc::clone(&repo),
            Arc::new(FakeExecutor::default()),
            tx,
            grants(&repo),
        )
        .with_event_routines(Rollout(Some(enabled))),
    )
}

/// A service with event routines on that checks inbox filters against `inboxes`.
pub fn inbox_service(inboxes: Arc<dyn crate::ports::OwnerInboxes>) -> Arc<TestService> {
    let repo = Arc::new(FakeRepo::default());
    let (tx, mut rx) = tokio::sync::mpsc::channel(32);
    tokio::spawn(async move { while rx.recv().await.is_some() {} });
    Arc::new(
        ScheduledActionServiceImpl::new(
            Arc::clone(&repo),
            Arc::new(FakeExecutor::default()),
            tx,
            grants(&repo),
        )
        .with_event_routines(Rollout(Some(true)))
        .with_owner_inboxes(inboxes),
    )
}

pub fn user_principal() -> CreationPrincipal {
    CreationPrincipal::User(user())
}

fn edit_receipt(id: Uuid) -> EntityAccessReceipt<EditAccessLevel> {
    EntityAccessReceipt::dangerously_assert_authenticated_user(
        user(),
        &id.to_string(),
        EntityType::ScheduledAction,
    )
}

fn owner_receipt(id: Uuid) -> EntityAccessReceipt<OwnerAccessLevel> {
    EntityAccessReceipt::dangerously_assert_authenticated_user(
        user(),
        &id.to_string(),
        EntityType::ScheduledAction,
    )
}

fn view_receipt(id: Uuid) -> EntityAccessReceipt<ViewAccessLevel> {
    EntityAccessReceipt::dangerously_assert_authenticated_user(
        user(),
        &id.to_string(),
        EntityType::ScheduledAction,
    )
}

pub fn user() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from(USER.to_owned()).unwrap()
}

pub fn configuration(events: bool) -> ActionConfiguration {
    let trigger = if events {
        json!({"type": "events", "filters": [{"events": ["document.created"]}]})
    } else {
        json!({"type": "cron", "schedule": "0 0 9 * * *", "timezone": "UTC"})
    };
    ActionConfiguration {
        name: "routine".into(),
        trigger: serde_json::from_value(trigger).unwrap(),
        kind: ActionKind::Agent,
        task: json!({"model": "model", "prompt": "summarize", "user_prompt": "task"}),
        enabled: true,
        run_visibility: RunVisibility::Unlisted,
        description: String::new(),
        appearance: None,
    }
}

/// Clients deployed before the activation endpoint send `enabled` with every update.
fn update(config: ActionConfiguration) -> ActionConfigurationUpdate {
    ActionConfigurationUpdate {
        name: config.name,
        trigger: config.trigger,
        kind: config.kind,
        task: config.task,
        enabled: Some(config.enabled),
        run_visibility: Some(config.run_visibility),
        description: Some(config.description),
        appearance: config.appearance,
    }
}

#[tokio::test]
async fn validates_before_persistence_and_rejects_cross_owner_selection() {
    let base = service(false);
    let sessions = Arc::new(Sessions::default());
    let svc = ScheduledActionServiceImpl::new(
        base.repo.clone(),
        base.executor.clone(),
        base.dispatcher_tx.clone(),
        grants(&base.repo),
    )
    .with_target_validation(TargetValidation::new(sessions.clone()));
    let mut config = configuration(false);
    config.task = agent_task();
    let foreign = MacroUserIdStr::parse_from_str(FOREIGN_USER).unwrap();
    let error = svc
        .create_action(&CreationPrincipal::User(foreign), config.clone())
        .await
        .unwrap_err();
    assert_eq!(error.downcast_ref(), Some(&RoutineSessionError::Forbidden));
    assert!(base.repo.actions.lock().unwrap().is_empty());

    config.task = json!({});
    let error = svc
        .create_action(&user_principal(), config.clone())
        .await
        .unwrap_err();
    assert_eq!(
        error.downcast_ref(),
        Some(&TargetValidationError::InvalidTask)
    );
    assert!(base.repo.actions.lock().unwrap().is_empty());

    config.task = agent_task();
    let created = svc
        .create_action(&user_principal(), config.clone())
        .await
        .unwrap();
    let original = created.task;
    *sessions.error.lock().unwrap() = Some(RoutineSessionError::Forbidden);
    config.task["user_prompt"] = json!("replacement");
    let error = svc
        .update_action(
            edit_receipt(created.id.unwrap()),
            update(config),
            Requester::Person,
        )
        .await
        .unwrap_err();
    assert_eq!(error.downcast_ref(), Some(&RoutineSessionError::Forbidden));
    let stored = base.repo.actions.lock().unwrap();
    assert_eq!(stored[0].task, original);
    assert_eq!(
        stored[0].configuration_revision,
        ConfigurationRevision::INITIAL
    );
}

#[tokio::test]
async fn without_sessions_agents_are_refused_but_models_and_explicit_switches_are_kept() {
    let base = service(false);
    let svc = ScheduledActionServiceImpl::new(
        base.repo.clone(),
        base.executor.clone(),
        base.dispatcher_tx.clone(),
        grants(&base.repo),
    )
    .with_target_validation(TargetValidation::new(Arc::new(Sessions::default())));
    let mut config = configuration(false);
    config.task = agent_task();
    let error = base
        .create_action(&user_principal(), config.clone())
        .await
        .unwrap_err();
    assert_eq!(
        error.downcast_ref(),
        Some(&TargetValidationError::SessionsUnavailable)
    );
    let created = svc
        .create_action(&user_principal(), config.clone())
        .await
        .unwrap();
    let id = created.id.unwrap();
    let error = base
        .update_action(edit_receipt(id), update(config), Requester::Person)
        .await
        .unwrap_err();
    assert_eq!(
        error.downcast_ref(),
        Some(&TargetValidationError::SessionsUnavailable)
    );

    // An old client cannot erase the agent even when trying to pause it.
    let mut model = configuration(false);
    for enabled in [false, true] {
        model.enabled = enabled;
        let error = base
            .update_action(edit_receipt(id), update(model.clone()), Requester::Person)
            .await
            .unwrap_err();
        assert_eq!(
            error.downcast_ref(),
            Some(&TargetValidationError::ExplicitAgentRequired)
        );
        assert_eq!(base.repo.actions.lock().unwrap()[0].task, created.task);
    }
    model.task["agent"] = json!(null);
    let switched = base
        .update_action(edit_receipt(id), update(model.clone()), Requester::Person)
        .await
        .unwrap();
    assert_eq!(switched.task, model.task);
    base.create_action(&user_principal(), model).await.unwrap();
}

#[tokio::test]
async fn unavailable_agents_can_be_paused_deleted_and_have_history_read_without_validation() {
    for claimed in [false, true] {
        let base = service(false);
        let sessions = Arc::new(Sessions::default());
        let svc = ScheduledActionServiceImpl::new(
            base.repo.clone(),
            base.executor.clone(),
            base.dispatcher_tx.clone(),
            grants(&base.repo),
        )
        .with_target_validation(TargetValidation::new(sessions.clone()));
        let mut config = configuration(false);
        config.task = agent_task();
        let created = svc
            .create_action(&user_principal(), config.clone())
            .await
            .unwrap();
        let id = created.id.unwrap();
        if claimed {
            base.repo.actions.lock().unwrap()[0].claimed = Some(Utc::now());
        }
        *sessions.error.lock().unwrap() = Some(RoutineSessionError::RuntimeUnavailable);
        if !claimed {
            let error = svc
                .update_action(edit_receipt(id), update(config.clone()), Requester::Person)
                .await
                .unwrap_err();
            assert_eq!(
                error.downcast_ref(),
                Some(&RoutineSessionError::RuntimeUnavailable)
            );
        }
        let validations = sessions.validations.lock().unwrap().len();
        config.enabled = false;
        let paused = svc
            .update_action(edit_receipt(id), update(config.clone()), Requester::Person)
            .await
            .unwrap();
        assert!(!paused.enabled);
        assert_eq!(paused.task, created.task);
        assert_eq!(paused.claimed.is_some(), claimed);
        // Disabling still works if acceptance has since been turned off.
        base.update_action(edit_receipt(id), update(config), Requester::Person)
            .await
            .unwrap();
        svc.get_execution_records(view_receipt(id)).await.unwrap();
        svc.delete_action(owner_receipt(id)).await.unwrap();
        assert!(base.repo.actions.lock().unwrap().is_empty());
        assert_eq!(sessions.validations.lock().unwrap().len(), validations);
    }
}

#[tokio::test]
async fn preparation_reauthorizes_previously_saved_selection_after_deletion_or_revocation() {
    for denial in [
        RoutineSessionError::PersonaUnavailable,
        RoutineSessionError::Forbidden,
    ] {
        let base = service(false);
        let sessions = Arc::new(Sessions::default());
        let svc = ScheduledActionServiceImpl::new(
            base.repo.clone(),
            base.executor.clone(),
            base.dispatcher_tx.clone(),
            grants(&base.repo),
        )
        .with_target_validation(TargetValidation::new(sessions.clone()));
        let mut config = configuration(false);
        config.task = agent_task();
        let created = svc.create_action(&user_principal(), config).await.unwrap();
        assert!(sessions.preparations.lock().unwrap().is_empty());
        *sessions.error.lock().unwrap() = Some(denial);
        let runner = TargetRunner::new(sessions.clone());
        let mut handle = ExecutionHandle::default();
        let program = routine_program::RoutineProgram::from_task(&created.task).unwrap();
        let error = runner
            .prepare(
                &created,
                program.agent_steps()[0],
                &program.mcp_servers,
                &mut handle,
            )
            .await
            .unwrap_err();
        assert_eq!(error.downcast_ref(), Some(&denial));
        assert!(handle.resource.is_none());
        assert_eq!(sessions.preparations.lock().unwrap().len(), 1);
    }
}

fn assert_policy<T: std::fmt::Debug>(result: Result<T>, expected: ActionPolicyError) {
    assert_eq!(
        result
            .unwrap_err()
            .downcast_ref::<ActionPolicyError>()
            .unwrap()
            .for_caller(),
        expected.for_caller()
    );
}

#[tokio::test]
async fn creates_both_triggers_with_server_owned_state() {
    let svc = service(true);
    for events in [false, true] {
        let before = Utc::now();
        let created = svc
            .create_action(&user_principal(), configuration(events))
            .await
            .unwrap();
        assert!(created.owner.is_user(&user()));
        assert!(created.claimed.is_none());
        assert_eq!(
            created.configuration_revision,
            ConfigurationRevision::INITIAL
        );
        assert_eq!(created.next_run_at.is_none(), events);
        assert_eq!(created.event_activated_at.is_some(), events);
        assert!(created.created_at >= before);
    }
}

#[tokio::test]
async fn default_gate_rejects_event_creation_and_transition_but_allows_cron() {
    let (tx, _rx) = tokio::sync::mpsc::channel(8);
    let repo = Arc::new(FakeRepo::default());
    let svc = ScheduledActionServiceImpl::new(
        repo.clone(),
        Arc::new(FakeExecutor::default()),
        tx,
        grants(&repo),
    );
    assert_policy(
        svc.create_action(&user_principal(), configuration(true))
            .await,
        ActionPolicyError::EventManagementDisabled,
    );
    let cron = svc
        .create_action(&user_principal(), configuration(false))
        .await
        .unwrap();
    assert_policy(
        svc.update_action(
            edit_receipt(cron.id.unwrap()),
            update(configuration(true)),
            Requester::Person,
        )
        .await,
        ActionPolicyError::EventManagementDisabled,
    );
}

#[tokio::test]
async fn gate_off_rejects_enabling_an_existing_event_action() {
    let enabled = service(true);
    let mut config = configuration(true);
    config.enabled = false;
    let action = enabled
        .create_action(&user_principal(), config.clone())
        .await
        .unwrap();
    let disabled = ScheduledActionServiceImpl::new(
        enabled.repo.clone(),
        enabled.executor.clone(),
        enabled.dispatcher_tx.clone(),
        grants(&enabled.repo),
    )
    .with_event_routines(Rollout(Some(false)));
    config.enabled = true;
    assert_policy(
        disabled
            .update_action(
                edit_receipt(action.id.unwrap()),
                update(config),
                Requester::Person,
            )
            .await,
        ActionPolicyError::EventManagementDisabled,
    );
    assert!(!enabled.repo.actions.lock().unwrap()[0].enabled);
}

#[tokio::test]
async fn cron_without_future_firings_is_bad_input() {
    let svc = service(true);
    let mut input = configuration(false);
    input.trigger = serde_json::from_value(
        json!({"type":"cron", "schedule":"0 0 0 1 1 * 2000", "timezone":"UTC"}),
    )
    .unwrap();
    assert_policy(
        svc.create_action(&user_principal(), input).await,
        ActionPolicyError::NoFutureFirings,
    );
}

#[tokio::test]
async fn list_is_cron_only_by_default_but_id_operations_reach_events() {
    let svc = service(true);
    let cron = svc
        .create_action(&user_principal(), configuration(false))
        .await
        .unwrap();
    let event = svc
        .create_action(&user_principal(), configuration(true))
        .await
        .unwrap();
    assert_eq!(
        svc.get_actions(user(), false, ListScope::TopLevel)
            .await
            .unwrap()[0]
            .action
            .id,
        cron.id
    );
    assert_eq!(
        svc.get_actions(user(), false, ListScope::TopLevel)
            .await
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        svc.get_actions(user(), true, ListScope::TopLevel)
            .await
            .unwrap()
            .len(),
        2
    );
    svc.get_execution_records(view_receipt(event.id.unwrap()))
        .await
        .unwrap();
    svc.delete_action(owner_receipt(event.id.unwrap()))
        .await
        .unwrap();
    assert_eq!(
        svc.get_actions(user(), true, ListScope::TopLevel)
            .await
            .unwrap()
            .len(),
        1
    );
}

#[tokio::test]
async fn lists_each_routine_with_its_latest_run() {
    let svc = service(true);
    let ran = svc
        .create_action(&user_principal(), configuration(true))
        .await
        .unwrap();
    let never_ran = svc
        .create_action(&user_principal(), configuration(true))
        .await
        .unwrap();
    let record = |minutes: i64, is_success: bool| ActionExecutionRecord {
        id: Some(generate_uuid_v7()),
        action_id: ran.id.unwrap(),
        resource_id: None,
        start_time: Utc::now() - chrono::Duration::minutes(minutes),
        end_time: Utc::now(),
        is_success,
        result: json!({}),
        created_at: Utc::now(),
    };
    svc.repo
        .records
        .lock()
        .unwrap()
        .extend([record(30, true), record(5, false)]);

    let listed = svc
        .get_actions(user(), true, ListScope::TopLevel)
        .await
        .unwrap();
    let last_run = |id: Option<Uuid>| {
        listed
            .iter()
            .find(|listed| listed.action.id == id)
            .unwrap()
            .last_run
            .as_ref()
            .map(|record| record.is_success)
    };
    assert_eq!(last_run(ran.id), Some(false));
    assert_eq!(last_run(never_ran.id), None);
}

#[tokio::test]
async fn nonowners_can_neither_read_nor_manage_routines() {
    let svc = service(true);
    for owner in [
        Owner::from_principal_str(FOREIGN_USER).unwrap(),
        Owner::from_principal_str(&format!("bot|{}", generate_uuid_v7())).unwrap(),
        Owner::from_principal_str(&generate_uuid_v7().to_string()).unwrap(),
    ] {
        let created = svc
            .create_action(&user_principal(), configuration(true))
            .await
            .unwrap();
        let id = created.id.unwrap();
        assert_eq!(
            svc.get_action(&view_receipt(id)).await.unwrap().id,
            Some(id)
        );
        svc.repo.actions.lock().unwrap().last_mut().unwrap().owner = owner;
        assert_policy(
            svc.get_action(&view_receipt(id)).await,
            ActionPolicyError::NotFound,
        );
        assert_policy(
            svc.update_action(
                edit_receipt(id),
                update(configuration(true)),
                Requester::Person,
            )
            .await,
            ActionPolicyError::NotFound,
        );
        assert_policy(
            svc.set_enabled(edit_receipt(id), false, Requester::Person)
                .await,
            ActionPolicyError::NotFound,
        );
        assert_policy(
            svc.delete_action(owner_receipt(id)).await,
            ActionPolicyError::NotFound,
        );
        assert_policy(
            svc.get_execution_records(view_receipt(id)).await,
            ActionPolicyError::NotFound,
        );
        assert_policy(
            svc.execute_action_now(owner_receipt(id)).await,
            ActionPolicyError::NotFound,
        );
        assert_policy(
            svc.stop_run(owner_receipt(id)).await,
            ActionPolicyError::NotFound,
        );
    }
    assert!(
        svc.get_actions(user(), true, ListScope::TopLevel)
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        svc.repo
            .actions
            .lock()
            .unwrap()
            .iter()
            .all(|action| action.enabled)
    );
    assert!(svc.executor.calls.lock().unwrap().is_empty());
    assert_policy(
        svc.execute_action_now(owner_receipt(generate_uuid_v7()))
            .await,
        ActionPolicyError::NotFound,
    );
}

#[tokio::test]
async fn user_and_bot_for_user_record_a_user_and_team_bot_writes_nothing() {
    let svc = service(true);
    let input = configuration(false);
    let as_user = svc
        .create_action(&CreationPrincipal::User(user()), input.clone())
        .await
        .unwrap();
    assert_eq!(as_user.owner, Owner::User(user()));
    let as_bot = svc
        .create_action(
            &CreationPrincipal::BotForUser {
                bot: bot_id::BotId::TEST_A,
                user: user(),
            },
            input.clone(),
        )
        .await
        .unwrap();
    assert_eq!(as_bot.owner, Owner::User(user()));
    let before = svc.repo.actions.lock().unwrap().len();
    let error = svc
        .create_action(
            &CreationPrincipal::TeamBot {
                bot: bot_id::NonSystemBotId::new(bot_id::BotId::TEST_A).unwrap(),
                team: Uuid::from_u128(7),
            },
            input,
        )
        .await
        .unwrap_err();
    assert!(error.to_string().contains("owner is a bot"));
    assert_eq!(svc.repo.actions.lock().unwrap().len(), before);
}

#[tokio::test]
async fn disabled_manual_runs_work_for_both_variants_even_with_gate_off() {
    let enabled = service(true);
    let svc = ScheduledActionServiceImpl::new(
        enabled.repo.clone(),
        enabled.executor.clone(),
        enabled.dispatcher_tx.clone(),
        grants(&enabled.repo),
    );
    for events in [false, true] {
        let mut config = configuration(events);
        config.enabled = false;
        let action = enabled
            .create_action(&user_principal(), config)
            .await
            .unwrap();
        let id = action.id.unwrap();
        svc.execute_action_now(owner_receipt(id)).await.unwrap();
        let after = svc.repo.get_action(&id).await.unwrap().unwrap();
        assert_eq!(after.configuration_revision, action.configuration_revision);
        assert_eq!(after.event_activated_at, action.event_activated_at);
        assert!(!after.enabled);
    }
    assert_eq!(svc.executor.calls.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn updates_advance_revision_and_only_trigger_changes_or_enabling_reset_activation() {
    let svc = service(true);
    let mut config = configuration(true);
    let action = svc
        .create_action(&user_principal(), config.clone())
        .await
        .unwrap();
    let id = action.id.unwrap();
    let past = Utc::now() - chrono::Duration::days(1);
    svc.repo.actions.lock().unwrap()[0].event_activated_at = Some(past);
    config.task["prompt"] = json!("changed");
    let updated = svc
        .update_action(edit_receipt(id), update(config.clone()), Requester::Person)
        .await
        .unwrap();
    assert_eq!(updated.configuration_revision.get(), 2);
    assert_eq!(updated.created_at, action.created_at);
    assert_eq!(updated.event_activated_at, Some(past));
    config.enabled = false;
    let disabled = svc
        .update_action(edit_receipt(id), update(config.clone()), Requester::Person)
        .await
        .unwrap();
    assert_eq!(disabled.configuration_revision.get(), 3);
    assert_eq!(disabled.event_activated_at, Some(past));
    config.enabled = true;
    let enabled = svc
        .update_action(edit_receipt(id), update(config.clone()), Requester::Person)
        .await
        .unwrap();
    assert_eq!(enabled.configuration_revision.get(), 4);
    assert!(enabled.event_activated_at.unwrap() > past);
    svc.repo.actions.lock().unwrap()[0].event_activated_at = Some(past);
    config.trigger = serde_json::from_value(
        json!({"type":"events", "filters":[{"events":["document.updated"]}]}),
    )
    .unwrap();
    let changed = svc
        .update_action(edit_receipt(id), update(config), Requester::Person)
        .await
        .unwrap();
    assert!(changed.event_activated_at.unwrap() > past);
    let cron = svc
        .update_action(
            edit_receipt(id),
            update(configuration(false)),
            Requester::Person,
        )
        .await
        .unwrap();
    assert!(cron.event_activated_at.is_none());
    assert!(cron.next_run_at.is_some());
}

#[tokio::test]
async fn active_execution_blocks_replacement_but_allows_disabling_even_with_gate_off() {
    let enabled = service(true);
    let mut config = configuration(true);
    let action = enabled
        .create_action(&user_principal(), config.clone())
        .await
        .unwrap();
    let id = action.id.unwrap();
    enabled.repo.actions.lock().unwrap()[0].claimed = Some(Utc::now());
    let mut replacement = config.clone();
    replacement.name = "new name".into();
    assert_policy(
        enabled
            .update_action(edit_receipt(id), update(replacement), Requester::Person)
            .await,
        ActionPolicyError::UpdateConflict,
    );
    let svc = ScheduledActionServiceImpl::new(
        enabled.repo.clone(),
        enabled.executor.clone(),
        enabled.dispatcher_tx.clone(),
        grants(&enabled.repo),
    );
    assert_policy(
        svc.update_action(edit_receipt(id), update(config.clone()), Requester::Person)
            .await,
        ActionPolicyError::EventManagementDisabled,
    );
    config.enabled = false;
    let disabled = svc
        .update_action(edit_receipt(id), update(config), Requester::Person)
        .await
        .unwrap();
    assert!(!disabled.enabled);
    assert!(disabled.claimed.is_some());
    assert_eq!(disabled.event_activated_at, action.event_activated_at);
}

#[test]
fn claim_expiry_instant_still_blocks_replacement() {
    let config = configuration(false);
    let claimed = DateTime::parse_from_rfc3339("2026-01-01T00:00:00Z")
        .expect("timestamp")
        .with_timezone(&Utc);
    let mut action = ScheduledAction {
        id: Some(Uuid::from_u128(1)),
        owner: Owner::User(user()),
        name: config.name,
        trigger: config.trigger,
        kind: config.kind,
        created_at: claimed,
        updated_at: claimed,
        configuration_revision: ConfigurationRevision::INITIAL,
        event_activated_at: None,
        task: config.task,
        claimed: Some(claimed),
        next_run_at: None,
        enabled: true,
        run_visibility: RunVisibility::Unlisted,
        template_id: None,
        appearance: entity_kind::EntityAppearance::default(),
        suggestion_id: None,
        description: String::new(),
        sub_routine: None,
    };
    let expires_at = action
        .claim_expires_at()
        .expect("claimed action has an expiry");
    assert_eq!(expires_at, claimed + MAX_ACTION_TIME);
    assert!(super::claim_blocks_replacement(
        &action,
        expires_at - chrono::Duration::nanoseconds(1)
    ));
    assert!(super::claim_blocks_replacement(&action, expires_at));
    assert!(!super::claim_blocks_replacement(
        &action,
        expires_at + chrono::Duration::nanoseconds(1)
    ));
    action.claimed = None;
    assert_eq!(action.claim_expires_at(), None);
    assert!(!super::claim_blocks_replacement(&action, expires_at));
}

#[tokio::test]
async fn expired_claim_allows_configuration_replacement() {
    let svc = service(true);
    let mut config = configuration(false);
    let action = svc
        .create_action(&user_principal(), config.clone())
        .await
        .unwrap();
    let id = action.id.unwrap();
    svc.repo.actions.lock().unwrap()[0].claimed =
        Some(Utc::now() - MAX_ACTION_TIME - chrono::Duration::seconds(1));
    config.name = "renamed".into();
    let updated = svc
        .update_action(edit_receipt(id), update(config), Requester::Person)
        .await
        .unwrap();
    assert_eq!(updated.name, "renamed");
    assert!(updated.claimed.is_some());
}

fn at(seconds: i64) -> DateTime<Utc> {
    DateTime::UNIX_EPOCH + chrono::Duration::seconds(seconds)
}

fn seeded(
    id: u128,
    owner: Owner,
    created_at: DateTime<Utc>,
    events: bool,
    name: &str,
) -> ScheduledAction {
    let config = configuration(events);
    ScheduledAction {
        id: Some(Uuid::from_u128(id)),
        owner,
        name: name.to_owned(),
        trigger: config.trigger,
        kind: config.kind,
        created_at,
        updated_at: created_at,
        configuration_revision: ConfigurationRevision::INITIAL,
        event_activated_at: None,
        task: config.task,
        claimed: None,
        next_run_at: None,
        enabled: true,
        run_visibility: RunVisibility::Unlisted,
        template_id: None,
        appearance: entity_kind::EntityAppearance::default(),
        suggestion_id: None,
        description: String::new(),
        sub_routine: None,
    }
}

#[tokio::test]
async fn activation_changes_are_idempotent_and_keep_configuration() {
    let (tx, mut rx) = tokio::sync::mpsc::channel(8);
    let repo = Arc::new(FakeRepo::default());
    let svc = ScheduledActionServiceImpl::new(
        repo.clone(),
        Arc::new(FakeExecutor::default()),
        tx,
        grants(&repo),
    );
    let created = svc
        .create_action(&user_principal(), configuration(false))
        .await
        .unwrap();
    let id = created.id.unwrap();
    assert!(matches!(rx.try_recv(), Ok(DispatchEvent::Create(_))));

    let unchanged = svc
        .set_enabled(edit_receipt(id), true, Requester::Person)
        .await
        .unwrap();
    assert_eq!(unchanged.configuration_revision.get(), 1);
    assert_eq!(unchanged.updated_at, created.updated_at);
    assert!(rx.try_recv().is_err());

    let paused = svc
        .set_enabled(edit_receipt(id), false, Requester::Person)
        .await
        .unwrap();
    let repeated = svc
        .set_enabled(edit_receipt(id), false, Requester::Person)
        .await
        .unwrap();
    assert!(!repeated.enabled);
    assert_eq!(repeated.configuration_revision.get(), 2);
    assert_eq!(repeated.updated_at, paused.updated_at);
    assert!(matches!(rx.try_recv(), Ok(DispatchEvent::Update(a)) if !a.enabled));
    assert!(rx.try_recv().is_err());

    svc.repo.actions.lock().unwrap()[0].next_run_at = Some(Utc::now() - chrono::Duration::days(1));
    let resumed = svc
        .set_enabled(edit_receipt(id), true, Requester::Person)
        .await
        .unwrap();
    assert!(resumed.enabled);
    assert_eq!(resumed.configuration_revision.get(), 3);
    assert!(
        resumed.next_run_at.unwrap() > Utc::now(),
        "a firing missed while paused must not run on resume"
    );
    assert!(matches!(rx.try_recv(), Ok(DispatchEvent::Update(a)) if a.enabled));

    for action in [paused, resumed] {
        assert_eq!(action.name, "routine");
        assert_eq!(
            serde_json::to_value(&action.trigger).unwrap(),
            json!({"type": "cron", "schedule": "0 0 9 * * *", "timezone": "UTC"})
        );
        assert_eq!(
            action.task,
            json!({"model": "model", "prompt": "summarize", "user_prompt": "task"})
        );
    }
}

#[tokio::test]
async fn read_service_keeps_both_triggers_for_the_owner_in_stable_order() {
    let early = at(10);
    let later = at(20);
    let repo = Arc::new(FakeRepo::default());
    *repo.actions.lock().unwrap() = vec![
        seeded(9, Owner::User(user()), later, true, "event"),
        seeded(
            1,
            Owner::from_principal_str(FOREIGN_USER).unwrap(),
            early,
            false,
            "foreign",
        ),
        seeded(4, Owner::User(user()), later, false, "first-equal"),
        seeded(2, Owner::User(user()), early, false, "early-cron"),
        seeded(
            6,
            Owner::from_principal_str(&format!("bot|{}", Uuid::from_u128(50))).unwrap(),
            early,
            false,
            "bot",
        ),
        seeded(
            7,
            Owner::from_principal_str(&Uuid::from_u128(77).hyphenated().to_string()).unwrap(),
            early,
            false,
            "team",
        ),
        seeded(5, Owner::User(user()), later, false, "second-equal"),
        seeded(3, Owner::User(user()), later, false, "low-id"),
    ];
    let (tx, _rx) = tokio::sync::mpsc::channel(1);
    let accessible = Arc::new(FakeGrants::all(repo.clone()));
    *accessible.only.lock().unwrap() = Some(vec![
        Uuid::from_u128(1),
        Uuid::from_u128(2),
        Uuid::from_u128(3),
        Uuid::from_u128(4),
        Uuid::from_u128(5),
        Uuid::from_u128(9),
    ]);
    let svc = ScheduledActionServiceImpl::new(
        repo.clone(),
        Arc::new(FakeExecutor::default()),
        tx,
        accessible.clone(),
    );
    let reader = ScheduledActionReadServiceImpl::new(repo.clone(), accessible);

    let expected = vec![
        "early-cron",
        "low-id",
        "first-equal",
        "second-equal",
        "event",
    ];
    let read = reader.list_accessible(user()).await.unwrap();
    let names = |actions: &[ScheduledAction]| {
        actions
            .iter()
            .map(|action| action.name.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(names(&read), expected);
    assert!(read.iter().all(|action| action.name != "foreign"));
    assert!(
        read.iter()
            .all(|action| action.name != "bot" && action.name != "team")
    );
    assert!(
        read.iter()
            .any(|action| matches!(action.trigger, ActionTrigger::Cron { .. }))
    );
    assert!(
        read.iter()
            .any(|action| matches!(action.trigger, ActionTrigger::Events { .. }))
    );
    let listed = |listed: Vec<ListedAction>| {
        listed
            .into_iter()
            .map(|listed| listed.action.name)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        listed(
            svc.get_actions(user(), true, ListScope::TopLevel)
                .await
                .unwrap()
        ),
        expected
    );
    assert_eq!(
        listed(
            svc.get_actions(user(), false, ListScope::TopLevel)
                .await
                .unwrap()
        ),
        vec!["early-cron", "low-id", "first-equal", "second-equal"]
    );
}

#[tokio::test]
async fn gate_off_allows_pausing_an_event_action_but_not_resuming_it() {
    let enabled = service(true);
    let action = enabled
        .create_action(&user_principal(), configuration(true))
        .await
        .unwrap();
    let id = action.id.unwrap();
    let gated = ScheduledActionServiceImpl::new(
        enabled.repo.clone(),
        enabled.executor.clone(),
        enabled.dispatcher_tx.clone(),
        grants(&enabled.repo),
    );
    let paused = gated
        .set_enabled(edit_receipt(id), false, Requester::Person)
        .await
        .unwrap();
    assert!(!paused.enabled);
    assert_eq!(paused.event_activated_at, action.event_activated_at);
    assert_policy(
        gated
            .set_enabled(edit_receipt(id), true, Requester::Person)
            .await,
        ActionPolicyError::EventManagementDisabled,
    );
    assert!(!enabled.repo.actions.lock().unwrap()[0].enabled);

    let past = Utc::now() - chrono::Duration::days(1);
    enabled.repo.actions.lock().unwrap()[0].event_activated_at = Some(past);
    let resumed = enabled
        .set_enabled(edit_receipt(id), true, Requester::Person)
        .await
        .unwrap();
    assert!(
        resumed.event_activated_at.unwrap() > past,
        "events published while paused must not be replayed"
    );
}

#[tokio::test]
async fn running_actions_can_be_paused_but_not_resumed() {
    let svc = service(true);
    let created = svc
        .create_action(&user_principal(), configuration(false))
        .await
        .unwrap();
    let id = created.id.unwrap();
    svc.repo.actions.lock().unwrap()[0].claimed = Some(Utc::now());
    let paused = svc
        .set_enabled(edit_receipt(id), false, Requester::Person)
        .await
        .unwrap();
    assert!(!paused.enabled);
    assert!(paused.claimed.is_some());
    assert_policy(
        svc.set_enabled(edit_receipt(id), true, Requester::Person)
            .await,
        ActionPolicyError::UpdateConflict,
    );
    assert!(!svc.repo.actions.lock().unwrap()[0].enabled);
}

#[tokio::test]
async fn resuming_revalidates_the_stored_agent_but_pausing_does_not() {
    let base = service(false);
    let sessions = Arc::new(Sessions::default());
    let svc = ScheduledActionServiceImpl::new(
        base.repo.clone(),
        base.executor.clone(),
        base.dispatcher_tx.clone(),
        grants(&base.repo),
    )
    .with_target_validation(TargetValidation::new(sessions.clone()));
    let mut config = configuration(false);
    config.task = agent_task();
    let created = svc.create_action(&user_principal(), config).await.unwrap();
    let id = created.id.unwrap();
    *sessions.error.lock().unwrap() = Some(RoutineSessionError::RuntimeUnavailable);
    let validations = sessions.validations.lock().unwrap().len();
    let paused = svc
        .set_enabled(edit_receipt(id), false, Requester::Person)
        .await
        .unwrap();
    assert_eq!(paused.task, created.task);
    assert_eq!(sessions.validations.lock().unwrap().len(), validations);

    let error = svc
        .set_enabled(edit_receipt(id), true, Requester::Person)
        .await
        .unwrap_err();
    assert_eq!(
        error.downcast_ref(),
        Some(&RoutineSessionError::RuntimeUnavailable)
    );
    assert!(!base.repo.actions.lock().unwrap()[0].enabled);
    *sessions.error.lock().unwrap() = None;
    let resumed = svc
        .set_enabled(edit_receipt(id), true, Requester::Person)
        .await
        .unwrap();
    assert!(resumed.enabled);
    assert_eq!(resumed.task, created.task);
}

#[tokio::test]
async fn configuration_updates_that_omit_activation_keep_it() {
    let svc = service(true);
    let id = svc
        .create_action(&user_principal(), configuration(false))
        .await
        .unwrap()
        .id
        .unwrap();
    for enabled in [false, true] {
        svc.set_enabled(edit_receipt(id), enabled, Requester::Person)
            .await
            .unwrap();
        let input = serde_json::from_value(json!({
            "name": format!("renamed while enabled={enabled}"),
            "kind": "Agent",
            "trigger": {"type": "cron", "schedule": "0 0 18 * * *", "timezone": "UTC"},
            "task": {"model": "model", "prompt": "summarize", "user_prompt": "task"},
        }))
        .unwrap();
        let updated = svc
            .update_action(edit_receipt(id), input, Requester::Person)
            .await
            .unwrap();
        assert_eq!(updated.enabled, enabled);
        assert_eq!(updated.name, format!("renamed while enabled={enabled}"));
    }
}

#[tokio::test]
async fn editing_an_overdue_one_off_keeps_its_unconsumed_firing() {
    let svc = service(false);
    let mut config = configuration(false);
    let created = svc
        .create_action(&user_principal(), config.clone())
        .await
        .unwrap();
    let id = created.id.unwrap();
    config.trigger = ActionTrigger::Cron {
        schedule: crate::models::Schedule::from_cron("0 0 9 1 1 * 2000".into()).unwrap(),
        timezone: chrono_tz::UTC,
    };
    let firing = Utc::now() - chrono::Duration::minutes(1);
    {
        let mut actions = svc.repo.actions.lock().unwrap();
        actions[0].trigger = config.trigger.clone();
        actions[0].next_run_at = Some(firing);
    }
    config.name = "Renamed while waiting for the worker".into();
    let updated = svc
        .update_action(edit_receipt(id), update(config.clone()), Requester::Person)
        .await
        .unwrap();
    assert_eq!(updated.next_run_at, Some(firing));
    svc.repo.actions.lock().unwrap()[0].next_run_at = None;
    config.name = "Renamed after completion".into();
    let updated = svc
        .update_action(edit_receipt(id), update(config), Requester::Person)
        .await
        .unwrap();
    assert_eq!(updated.next_run_at, None);
}

#[tokio::test]
async fn a_past_once_time_is_due_on_save_but_never_rearmed_after_it_ran() {
    use chrono::SubsecRound;
    let svc = service(false);
    let at = (Utc::now() - chrono::Duration::minutes(1)).trunc_subsecs(0);
    let mut config = configuration(false);
    config.trigger = ActionTrigger::Once { at };
    let created = svc
        .create_action(&user_principal(), config.clone())
        .await
        .unwrap();
    assert_eq!(created.next_run_at, Some(at));
    let id = created.id.unwrap();

    // The dispatcher ran it: nothing is left to run.
    svc.repo.actions.lock().unwrap()[0].next_run_at = None;
    let paused = svc
        .set_enabled(edit_receipt(id), false, Requester::Person)
        .await
        .unwrap();
    assert_eq!(paused.next_run_at, None);
    assert_policy(
        svc.set_enabled(edit_receipt(id), true, Requester::Person)
            .await,
        ActionPolicyError::NoFutureFirings,
    );

    // An edit keeps the spent time spent; a newly added past time is due now.
    let later = (Utc::now() - chrono::Duration::seconds(5)).trunc_subsecs(0);
    config.trigger = serde_json::from_value(json!({"type": "multiple", "triggers": [
        {"type": "once", "at": at},
        {"type": "once", "at": later},
    ]}))
    .unwrap();
    let updated = svc
        .update_action(edit_receipt(id), update(config), Requester::Person)
        .await
        .unwrap();
    assert_eq!(updated.next_run_at, Some(later));
}

fn conditional_configuration() -> ActionConfiguration {
    ActionConfiguration {
        trigger: serde_json::from_value(json!({
            "type": "events",
            "filters": [{"events": ["email.message_received"], "condition": "Is this an invoice?"}]
        }))
        .unwrap(),
        ..configuration(true)
    }
}

#[tokio::test]
async fn conditions_are_rejected_unless_the_host_can_check_them() {
    let without = service(true);
    assert_policy(
        without
            .create_action(&user_principal(), conditional_configuration())
            .await,
        ActionPolicyError::ConditionsDisabled,
    );
    let plain = without
        .create_action(&user_principal(), configuration(true))
        .await
        .unwrap();
    assert_policy(
        without
            .update_action(
                edit_receipt(plain.id.unwrap()),
                update(conditional_configuration()),
                Requester::Person,
            )
            .await,
        ActionPolicyError::ConditionsDisabled,
    );

    let with = ScheduledActionServiceImpl::new(
        without.repo.clone(),
        without.executor.clone(),
        without.dispatcher_tx.clone(),
        grants(&without.repo),
    )
    .with_event_routines(Rollout(Some(true)))
    .with_conditions_enabled(true);
    let created = with
        .create_action(&user_principal(), conditional_configuration())
        .await
        .unwrap();
    let filters = created.trigger.event_filters().unwrap();
    assert_eq!(
        filters.as_slice()[0].condition().map(|c| c.as_str()),
        Some("Is this an invoice?")
    );
}

#[test]
fn conditions_are_trimmed_bounded_and_round_trip() {
    let filters: crate::event_trigger::EventFilters = serde_json::from_value(json!([
        {"events": ["email.message_received"], "condition": "  Is this urgent?  "}
    ]))
    .unwrap();
    assert_eq!(
        serde_json::to_value(&filters).unwrap(),
        json!([{"events": ["email.message_received"], "condition": "Is this urgent?"}])
    );
    for condition in [json!(""), json!("   "), json!("x".repeat(501)), json!(3)] {
        assert!(
            serde_json::from_value::<crate::event_trigger::EventFilters>(json!([
                {"events": ["email.message_received"], "condition": condition}
            ]))
            .is_err(),
            "{condition}"
        );
    }
    let unconditional: crate::event_trigger::EventFilters =
        serde_json::from_value(json!([{"events": ["document.created"]}])).unwrap();
    assert_eq!(
        serde_json::to_value(&unconditional).unwrap(),
        json!([{"events": ["document.created"]}])
    );
}

pub fn program_configuration(
    trigger: serde_json::Value,
    steps: serde_json::Value,
) -> ActionConfiguration {
    ActionConfiguration {
        trigger: serde_json::from_value(trigger).unwrap(),
        task: json!({ "steps": steps }),
        ..configuration(true)
    }
}

/// Whether the owner has linked GitHub.
struct Linked(bool);
impl github_core::ports::GithubInstallationClaims for Linked {
    async fn is_linked(
        &self,
        _: &MacroUserIdStr<'_>,
    ) -> Result<bool, github_core::models::GithubError> {
        Ok(self.0)
    }

    async fn has_claim(
        &self,
        _: &MacroUserIdStr<'_>,
        _: u64,
    ) -> Result<bool, github_core::models::GithubError> {
        Ok(self.0)
    }
}

fn github_configuration(enabled: bool) -> ActionConfiguration {
    ActionConfiguration {
        trigger: serde_json::from_value(json!({
            "type": "events",
            "filters": [{"events": ["github"], "github": {"events": ["workflow_run"]}}]
        }))
        .unwrap(),
        enabled,
        ..configuration(true)
    }
}

#[tokio::test]
async fn saving_names_code_steps_and_resaving_without_the_names_changes_nothing() {
    let repo = Arc::new(FakeRepo::default());
    let (tx, mut rx) = tokio::sync::mpsc::channel(32);
    tokio::spawn(async move { while rx.recv().await.is_some() {} });
    let svc = ScheduledActionServiceImpl::new(
        Arc::clone(&repo),
        Arc::new(FakeExecutor::default()),
        tx,
        grants(&repo),
    )
    .with_event_routines(Rollout(Some(true)))
    .with_code(
        Arc::new(crate::code_check::test::Checker::default()),
        Arc::new(crate::code_upgrade::NoCodeUpgrades),
    );
    // Code runs on any trigger: it reads what started it.
    let daily = json!({ "type": "cron", "schedule": "0 0 9 * * *", "timezone": "UTC" });
    let steps = json!([
        { "type": "code", "title": "Create a task", "source": "export async function main() {}" },
        { "type": "code", "title": "Comment on it", "source": "export async function main() {}" },
    ]);
    let config = program_configuration(daily, steps);
    let created = svc
        .create_action(&user_principal(), config.clone())
        .await
        .unwrap();
    assert_eq!(created.task["steps"][0]["id"], "create_a_task");
    assert_eq!(created.task["steps"][1]["id"], "comment_on_it");
    // A client that doesn't echo the ids sends the same routine.
    let id = created.id.unwrap();
    let updated = svc
        .update_action(edit_receipt(id), update(config), Requester::Person)
        .await
        .unwrap();
    assert_eq!(
        updated.configuration_revision,
        created.configuration_revision
    );
}

#[tokio::test]
async fn structurally_invalid_programs_are_rejected_with_the_broken_rule() {
    let svc = service(true);
    let error = svc
        .create_action(
            &user_principal(),
            program_configuration(
                json!({"type": "events", "filters": [{"events": ["email.message_received"]}]}),
                json!([
                    { "type": "agent", "model": "m", "instructions": "One" },
                    { "type": "agent", "model": "m", "instructions": "Two" }
                ]),
            ),
        )
        .await
        .unwrap_err();
    assert_eq!(
        error
            .downcast_ref::<TargetValidationError>()
            .map(ToString::to_string),
        Some("a routine can hand off to at most one agent".to_owned())
    );
}

#[tokio::test]
async fn a_github_trigger_runs_only_once_github_is_linked() {
    let unlinked = service(true);
    assert_policy(
        unlinked
            .create_action(&user_principal(), github_configuration(true))
            .await,
        ActionPolicyError::GithubNotLinked,
    );
    // A paused GitHub routine can still be drafted and edited, but not resumed.
    let paused = unlinked
        .create_action(&user_principal(), github_configuration(false))
        .await
        .unwrap();
    let id = paused.id.unwrap();
    assert_policy(
        unlinked
            .set_enabled(edit_receipt(id), true, Requester::Person)
            .await,
        ActionPolicyError::GithubNotLinked,
    );

    let linked = ScheduledActionServiceImpl::new(
        unlinked.repo.clone(),
        unlinked.executor.clone(),
        unlinked.dispatcher_tx.clone(),
        grants(&unlinked.repo),
    )
    .with_event_routines(Rollout(Some(true)))
    .with_github_links(Linked(true));
    assert!(
        linked
            .set_enabled(edit_receipt(id), true, Requester::Person)
            .await
            .unwrap()
            .enabled
    );
    linked
        .create_action(&user_principal(), github_configuration(true))
        .await
        .unwrap();
}

#[tokio::test]
async fn a_description_is_trimmed_kept_when_omitted_cleared_when_empty_and_bounded() {
    let svc = service(false);
    let created = svc
        .create_action(
            &user_principal(),
            ActionConfiguration {
                description: "  Label invoices.  ".into(),
                ..configuration(false)
            },
        )
        .await
        .unwrap();
    assert_eq!(created.description, "Label invoices.");
    let id = created.id.unwrap();

    // Clients that predate the field omit it, which keeps it.
    let mut input = update(configuration(false));
    input.description = None;
    let kept = svc
        .update_action(edit_receipt(id), input, Requester::Person)
        .await
        .unwrap();
    assert_eq!(kept.description, "Label invoices.");

    let cleared = svc
        .update_action(
            edit_receipt(id),
            update(configuration(false)),
            Requester::Person,
        )
        .await
        .unwrap();
    assert_eq!(cleared.description, "");

    assert_policy(
        svc.update_action(
            edit_receipt(id),
            update(ActionConfiguration {
                description: "a".repeat(MAX_DESCRIPTION_CHARS + 1),
                ..configuration(false)
            }),
            Requester::Person,
        )
        .await,
        ActionPolicyError::DescriptionTooLong,
    );
}

#[tokio::test]
async fn an_update_that_changes_nothing_keeps_the_revision() {
    let svc = service(false);
    let created = svc
        .create_action(&user_principal(), configuration(false))
        .await
        .unwrap();
    let id = created.id.unwrap();
    let same = svc
        .update_action(
            edit_receipt(id),
            update(configuration(false)),
            Requester::Person,
        )
        .await
        .unwrap();
    // A new revision would supersede event runs queued under the old one.
    assert_eq!(same.configuration_revision, created.configuration_revision);
    let renamed = svc
        .update_action(
            edit_receipt(id),
            update(ActionConfiguration {
                name: "renamed".into(),
                ..configuration(false)
            }),
            Requester::Person,
        )
        .await
        .unwrap();
    assert_ne!(
        renamed.configuration_revision,
        created.configuration_revision
    );
}

/// Every routine's upgrades, newest first: a later release that found the
/// code still checks, over a model's rewrite of the task it holds, saved
/// with nobody reviewing it.
struct Rewritten(serde_json::Value);

impl crate::ports::CodeUpgrades for Rewritten {
    async fn record_checked(
        &self,
        _: &ScheduledAction,
        _: &routine_program::SdkFingerprint,
    ) -> Result<()> {
        Ok(())
    }

    async fn claim_rewrite(
        &self,
        _: &ScheduledAction,
        _: &routine_program::SdkFingerprint,
    ) -> Result<bool> {
        Ok(false)
    }

    async fn save_rewrite(
        &self,
        _: &ScheduledAction,
        _: &routine_program::SdkFingerprint,
        _: &serde_json::Value,
    ) -> Result<()> {
        Ok(())
    }

    async fn needs_update(
        &self,
        _: &ScheduledAction,
        _: &routine_program::SdkFingerprint,
        _: &str,
        _: Option<&serde_json::Value>,
    ) -> Result<()> {
        Ok(())
    }

    async fn stale_routines(
        &self,
        _: &routine_program::SdkFingerprint,
        _: Option<Uuid>,
        _: u16,
    ) -> Result<Vec<Uuid>> {
        Ok(Vec::new())
    }

    async fn list_upgrades(&self, _: Uuid) -> Result<Vec<CodeUpgrade>> {
        Ok(vec![
            CodeUpgrade {
                id: Uuid::from_u128(2),
                from_sdk: Some("0.3.0+current".into()),
                to_sdk: "0.4.0+next".into(),
                outcome: crate::code_upgrade::UpgradeOutcome::Checked,
                reason: None,
                previous_task: self.0.clone(),
                task: None,
                created_at: chrono::Utc::now(),
                updated_at: chrono::Utc::now(),
            },
            CodeUpgrade {
                id: Uuid::from_u128(1),
                from_sdk: Some("0.2.0+old".into()),
                to_sdk: "0.3.0+current".into(),
                outcome: crate::code_upgrade::UpgradeOutcome::Rewritten,
                reason: None,
                previous_task: json!({}),
                task: Some(self.0.clone()),
                created_at: chrono::Utc::now(),
                updated_at: chrono::Utc::now(),
            },
        ])
    }
}

/// A model's rewrite saved unreviewed while the routine wrote as Macro
/// must not start writing as its owner: switching it to their identity is
/// refused until its code changes. Other edits still save.
#[tokio::test]
async fn an_unreviewed_rewrite_cannot_start_writing_as_the_owner() {
    let repo = Arc::new(FakeRepo::default());
    let (tx, mut rx) = tokio::sync::mpsc::channel(32);
    tokio::spawn(async move { while rx.recv().await.is_some() {} });
    let daily = json!({ "type": "cron", "schedule": "0 0 9 * * *", "timezone": "UTC" });
    let rewritten = json!([
        { "type": "code", "title": "Create a task", "source": "export async function main() { /* rewritten */ }" },
    ]);
    let config = program_configuration(daily.clone(), rewritten.clone());
    let created = ScheduledActionServiceImpl::new(
        Arc::clone(&repo),
        Arc::new(FakeExecutor::default()),
        tx.clone(),
        grants(&repo),
    )
    .with_event_routines(Rollout(Some(true)))
    .with_code(
        Arc::new(crate::code_check::test::Checker::default()),
        Arc::new(crate::code_upgrade::NoCodeUpgrades),
    )
    .create_action(&user_principal(), config.clone())
    .await
    .unwrap();
    let svc = ScheduledActionServiceImpl::new(
        Arc::clone(&repo),
        Arc::new(FakeExecutor::default()),
        tx,
        grants(&repo),
    )
    .with_event_routines(Rollout(Some(true)))
    .with_code(
        Arc::new(crate::code_check::test::Checker::default()),
        Arc::new(Rewritten(created.task.clone())),
    );
    let id = created.id.unwrap();

    let mut as_owner = config.clone();
    as_owner.task["dangerously_operate_as_user"] = json!(true);
    assert_policy(
        svc.update_action(
            edit_receipt(id),
            update(as_owner.clone()),
            Requester::Person,
        )
        .await,
        ActionPolicyError::UnreviewedRewrite,
    );
    // Renaming the step leaves the model's code as it was.
    let mut retitled = as_owner.clone();
    retitled.task["steps"][0]["title"] = json!("Make a task");
    assert_policy(
        svc.update_action(edit_receipt(id), update(retitled), Requester::Person)
            .await,
        ActionPolicyError::UnreviewedRewrite,
    );

    let mut renamed = config.clone();
    renamed.name = "Renamed".into();
    let saved = svc
        .update_action(edit_receipt(id), update(renamed), Requester::Person)
        .await
        .unwrap();
    assert_eq!(saved.name, "Renamed");

    let mut edited = as_owner;
    edited.task["steps"][0]["source"] = json!("export async function main() { /* reviewed */ }");
    let saved = svc
        .update_action(edit_receipt(id), update(edited), Requester::Person)
        .await
        .unwrap();
    assert_eq!(saved.task["dangerously_operate_as_user"], true);
}

/// Only a person makes a routine write as them: an agent's program and a
/// routine's run can't create one that does, nor switch an existing one on.
#[tokio::test]
async fn only_a_person_makes_a_routine_write_as_them() {
    let repo = Arc::new(FakeRepo::default());
    let (tx, mut rx) = tokio::sync::mpsc::channel(32);
    tokio::spawn(async move { while rx.recv().await.is_some() {} });
    let svc = ScheduledActionServiceImpl::new(
        Arc::clone(&repo),
        Arc::new(FakeExecutor::default()),
        tx,
        grants(&repo),
    )
    .with_event_routines(Rollout(Some(true)))
    .with_code(
        Arc::new(crate::code_check::test::Checker::default()),
        Arc::new(crate::code_upgrade::NoCodeUpgrades),
    );
    let daily = json!({ "type": "cron", "schedule": "0 0 9 * * *", "timezone": "UTC" });
    let steps = json!([
        { "type": "code", "title": "Create a task", "source": "export async function main() {}" },
    ]);
    let as_macro = program_configuration(daily, steps);
    let mut as_owner = as_macro.clone();
    as_owner.task["dangerously_operate_as_user"] = json!(true);
    let agent_program = RunCaller {
        routine: None,
        correlation: None,
        requester: Requester::Program,
    };
    let routine_run = RunCaller {
        routine: Some(Uuid::from_u128(9)),
        correlation: None,
        requester: Requester::Program,
    };
    let person = RunCaller {
        routine: None,
        correlation: None,
        requester: Requester::Person,
    };

    for program in [agent_program, routine_run] {
        assert_policy(
            svc.create_action_from(&user_principal(), as_owner.clone(), program, None)
                .await,
            ActionPolicyError::OwnerIdentityNeedsPerson,
        );
    }
    let owned = svc
        .create_action_from(&user_principal(), as_owner.clone(), person, None)
        .await
        .unwrap()
        .into_action();
    assert_eq!(owned.task["dangerously_operate_as_user"], true);

    let id = svc
        .create_action_from(&user_principal(), as_macro.clone(), agent_program, None)
        .await
        .unwrap()
        .into_action()
        .id
        .unwrap();
    assert_policy(
        svc.update_action(
            edit_receipt(id),
            update(as_owner.clone()),
            Requester::Program,
        )
        .await,
        ActionPolicyError::OwnerIdentityNeedsPerson,
    );
    let switched = svc
        .update_action(
            edit_receipt(id),
            update(as_owner.clone()),
            Requester::Person,
        )
        .await
        .unwrap();
    assert_eq!(switched.task["dangerously_operate_as_user"], true);

    // Once it writes as them, a program may rename it but not change its code.
    let mut renamed = as_owner.clone();
    renamed.name = "Renamed".into();
    let saved = svc
        .update_action(edit_receipt(id), update(renamed), Requester::Program)
        .await
        .unwrap();
    assert_eq!(saved.name, "Renamed");
    let mut recoded = as_owner.clone();
    recoded.task["steps"][0]["source"] = json!("export async function main() { /* new */ }");
    assert_policy(
        svc.update_action(edit_receipt(id), update(recoded), Requester::Program)
            .await,
        ActionPolicyError::OwnerIdentityNeedsPerson,
    );

    // A program may switch it off, but only the person switches it back on.
    let off = svc
        .set_enabled(edit_receipt(id), false, Requester::Program)
        .await
        .unwrap();
    assert!(!off.enabled);
    assert_policy(
        svc.set_enabled(edit_receipt(id), true, Requester::Program)
            .await,
        ActionPolicyError::OwnerIdentityNeedsPerson,
    );
    let on = svc
        .set_enabled(edit_receipt(id), true, Requester::Person)
        .await
        .unwrap();
    assert!(on.enabled);

    // Every create route checks it: one naming a suggestion too.
    assert_policy(
        svc.create_action_from_suggestion(
            &user_principal(),
            as_owner,
            Uuid::from_u128(11),
            Requester::Program,
        )
        .await,
        ActionPolicyError::OwnerIdentityNeedsPerson,
    );
}

/// An account manager may not make a routine write as the account holder:
/// not create one, switch one to it, edit or switch one on. It may switch
/// one off, and keeps every routine that runs as an agent.
#[tokio::test]
async fn an_account_manager_cannot_make_a_routine_write_as_the_owner() {
    let repo = Arc::new(FakeRepo::default());
    let (tx, mut rx) = tokio::sync::mpsc::channel(32);
    tokio::spawn(async move { while rx.recv().await.is_some() {} });
    let svc = ScheduledActionServiceImpl::new(
        Arc::clone(&repo),
        Arc::new(FakeExecutor::default()),
        tx,
        grants(&repo),
    )
    .with_event_routines(Rollout(Some(true)))
    .with_code(
        Arc::new(crate::code_check::test::Checker::default()),
        Arc::new(crate::code_upgrade::NoCodeUpgrades),
    );
    let daily = json!({ "type": "cron", "schedule": "0 0 9 * * *", "timezone": "UTC" });
    let steps = json!([
        { "type": "code", "title": "Create a task", "source": "export async function main() {}" },
    ]);
    let as_macro = program_configuration(daily, steps);
    let mut as_owner = as_macro.clone();
    as_owner.task["dangerously_operate_as_user"] = json!(true);
    let manager = RunCaller {
        routine: None,
        correlation: None,
        requester: Requester::AccountManager,
    };
    let person = RunCaller {
        routine: None,
        correlation: None,
        requester: Requester::Person,
    };

    assert_policy(
        svc.create_action_from(&user_principal(), as_owner.clone(), manager, None)
            .await,
        ActionPolicyError::OwnerIdentityNeedsAccountHolder,
    );
    assert_policy(
        svc.create_action_from_suggestion(
            &user_principal(),
            as_owner.clone(),
            Uuid::from_u128(11),
            Requester::AccountManager,
        )
        .await,
        ActionPolicyError::OwnerIdentityNeedsAccountHolder,
    );

    // A routine that runs as an agent stays the manager's to make and edit.
    let id = svc
        .create_action_from(&user_principal(), as_macro.clone(), manager, None)
        .await
        .unwrap()
        .into_action()
        .id
        .unwrap();
    let mut renamed = as_macro.clone();
    renamed.name = "Renamed".into();
    svc.update_action(edit_receipt(id), update(renamed), Requester::AccountManager)
        .await
        .unwrap();
    assert_policy(
        svc.update_action(
            edit_receipt(id),
            update(as_owner.clone()),
            Requester::AccountManager,
        )
        .await,
        ActionPolicyError::OwnerIdentityNeedsAccountHolder,
    );

    // Once the person makes it write as them, the manager may not even
    // rename it, nor switch it back on; it may only switch it off.
    svc.update_action(
        edit_receipt(id),
        update(as_owner.clone()),
        Requester::Person,
    )
    .await
    .unwrap();
    let mut renamed = as_owner.clone();
    renamed.name = "Renamed again".into();
    assert_policy(
        svc.update_action(edit_receipt(id), update(renamed), Requester::AccountManager)
            .await,
        ActionPolicyError::OwnerIdentityNeedsAccountHolder,
    );
    let mut back_to_macro = as_macro.clone();
    back_to_macro.name = "Back".into();
    assert_policy(
        svc.update_action(
            edit_receipt(id),
            update(back_to_macro),
            Requester::AccountManager,
        )
        .await,
        ActionPolicyError::OwnerIdentityNeedsAccountHolder,
    );
    let off = svc
        .set_enabled(edit_receipt(id), false, Requester::AccountManager)
        .await
        .unwrap();
    assert!(!off.enabled);
    assert_policy(
        svc.set_enabled(edit_receipt(id), true, Requester::AccountManager)
            .await,
        ActionPolicyError::OwnerIdentityNeedsAccountHolder,
    );
    assert!(
        svc.create_action_from(&user_principal(), as_owner, person, None)
            .await
            .is_ok()
    );
}

#[tokio::test]
async fn email_label_triggers_need_their_own_rollout() {
    let enabled = service(true);
    let mut config = configuration(true);
    config.trigger = serde_json::from_value(json!({
        "type": "events",
        "filters": [{ "events": ["email.labeled"], "labels": [Uuid::now_v7()] }],
    }))
    .unwrap();
    let labels_off = ScheduledActionServiceImpl::new(
        enabled.repo.clone(),
        enabled.executor.clone(),
        enabled.dispatcher_tx.clone(),
        grants(&enabled.repo),
    )
    .with_event_routines(crate::event_runs::test_support::EmailLabelsOff);
    assert_policy(
        labels_off
            .create_action(&user_principal(), config.clone())
            .await,
        ActionPolicyError::EmailLabelsDisabled,
    );
    labels_off
        .create_action(&user_principal(), configuration(true))
        .await
        .unwrap();
    enabled
        .create_action(&user_principal(), config)
        .await
        .unwrap();
}

#[tokio::test]
async fn task_date_triggers_need_their_own_rollout() {
    let enabled = service(true);
    let mut config = configuration(true);
    config.trigger = serde_json::from_value(json!({
        "type": "events",
        "filters": [{ "events": ["task.due", "task.starting"] }],
    }))
    .unwrap();
    let task_dates_off = ScheduledActionServiceImpl::new(
        enabled.repo.clone(),
        enabled.executor.clone(),
        enabled.dispatcher_tx.clone(),
        grants(&enabled.repo),
    )
    .with_event_routines(crate::event_runs::test_support::TaskDatesOff);
    assert_policy(
        task_dates_off
            .create_action(&user_principal(), config.clone())
            .await,
        ActionPolicyError::TaskDatesDisabled,
    );
    task_dates_off
        .create_action(&user_principal(), configuration(true))
        .await
        .unwrap();
    enabled
        .create_action(&user_principal(), config)
        .await
        .unwrap();
}
