use super::super::*;
use super::{configuration, user};
use crate::domain::event_runs::ClaimToken;
use crate::domain::models::ActionExecutionRecord;
use entity_access::domain::{models::AccessError, ports::ScheduledActionGrants};
use macro_user_id::{lowercased::Lowercase, user_id::MacroUserId};
use macro_uuid::Uuid;
use model_owner::Owner;
use std::sync::Mutex;

struct UnusedGrants;
impl ScheduledActionGrants for UnusedGrants {
    async fn accessible_scheduled_action_ids(
        &self,
        _user_id: &MacroUserId<Lowercase<'_>>,
    ) -> Result<Vec<Uuid>, AccessError> {
        Ok(Vec::new())
    }
}

#[derive(Default)]
struct FakeRepo {
    actions: Mutex<Vec<ScheduledAction>>,
    fail_delete: Mutex<bool>,
}

impl SubRoutines for FakeRepo {
    async fn running_run(&self, _: &Uuid) -> Result<Option<RunningRun>> {
        unreachable!()
    }
    async fn running_run_of_session(&self, _: &Uuid) -> Result<Option<RunningRun>> {
        unreachable!()
    }
    async fn children(&self, _: &Uuid) -> Result<Vec<ScheduledAction>> {
        Ok(Vec::new())
    }
    async fn active_children(&self, _: &[Uuid]) -> Result<Vec<ScheduledAction>> {
        unreachable!()
    }
    async fn top_level_by_ids(&self, _: &[Uuid]) -> Result<Vec<ScheduledAction>> {
        unreachable!()
    }
    async fn child_by_key(&self, _: &Uuid, _: &SubRoutineKey) -> Result<Option<ScheduledAction>> {
        unreachable!()
    }
    async fn record_spawning_run(&self, _: &ScheduledAction, _: &Uuid) -> Result<bool> {
        unreachable!()
    }
    async fn detach(&self, _: &Uuid) -> Result<Option<ScheduledAction>> {
        unreachable!()
    }
    async fn created_by_runs(
        &self,
        _: &Uuid,
        _: &[Uuid],
    ) -> Result<Vec<(Uuid, crate::domain::models::CreatedRoutine)>> {
        unreachable!()
    }
}

impl ScheduledActionRepo for FakeRepo {
    async fn set_appearance(
        &self,
        _change: crate::domain::appearance::ChangeAppearance,
    ) -> Result<crate::domain::appearance::AppearanceSet> {
        anyhow::bail!("appearance writes are not supported by this cleanup-only adapter")
    }

    async fn get_owned_actions(
        &self,
        owner: &MacroUserIdStr<'static>,
    ) -> Result<Vec<ScheduledAction>> {
        Ok(self
            .actions
            .lock()
            .unwrap()
            .iter()
            .filter(|a| a.owner.is_user(owner))
            .cloned()
            .collect())
    }
    async fn get_actions_by_ids(&self, _: &[Uuid]) -> Result<Vec<ScheduledAction>> {
        unreachable!()
    }
    async fn delete_action(&self, id: &Uuid) -> Result<()> {
        if *self.fail_delete.lock().unwrap() {
            bail!("injected deletion failure");
        }
        self.actions.lock().unwrap().retain(|a| a.id != Some(*id));
        Ok(())
    }
    async fn create_action(
        &self,
        _: ScheduledAction,
        _: Option<RoutineLimit>,
        _: Option<i64>,
    ) -> Result<ScheduledAction> {
        unreachable!()
    }
    async fn get_action(&self, _: &Uuid) -> Result<Option<ScheduledAction>> {
        unreachable!()
    }
    async fn get_next_unclaimed_actions(&self, _: i64) -> Result<Vec<ScheduledAction>> {
        unreachable!()
    }
    async fn update_action(
        &self,
        _: ScheduledAction,
        _: Option<RoutineLimit>,
        _: Option<Uuid>,
        _: Option<i64>,
    ) -> Result<ScheduledAction> {
        unreachable!()
    }

    async fn accept_template_version(&self, _: &Uuid, _: i64) -> Result<()> {
        unreachable!()
    }
    async fn claim_action(
        &self,
        _: &Uuid,
        _: ConfigurationRevision,
        _expected_next_run_at: Option<chrono::DateTime<chrono::Utc>>,
    ) -> Result<ClaimToken> {
        unreachable!()
    }
    async fn release_action(&self, _: &Uuid, _: ClaimToken) -> Result<()> {
        unreachable!()
    }
    async fn create_execution_record(&self, _: ActionExecutionRecord) -> Result<()> {
        unreachable!()
    }
    async fn get_execution_records(&self, _: &Uuid) -> Result<Vec<ActionExecutionRecord>> {
        unreachable!()
    }
    async fn last_runs(
        &self,
        _: &[Uuid],
    ) -> Result<std::collections::HashMap<Uuid, ActionExecutionRecord>> {
        unreachable!()
    }
    async fn update_next_run_at(&self, _: &Uuid) -> Result<()> {
        unreachable!()
    }
    async fn update_last_executed(&self, _: &Uuid, _: DateTime<Utc>) -> Result<()> {
        unreachable!()
    }
}

struct NeverExecutor;
impl ScheduledActionExecutor for NeverExecutor {
    async fn execute_action(&self, _: ScheduledAction) -> Result<InProgressExecution> {
        panic!("cleanup must not execute actions")
    }
}

pub(super) fn action(owner: Owner, events: bool) -> ScheduledAction {
    let now = Utc::now();
    let config = configuration(events);
    ScheduledAction {
        id: Some(macro_uuid::generate_uuid_v7()),
        owner,
        name: config.name,
        next_run_at: next_run(&config.trigger, now, |_| false).unwrap(),
        trigger: config.trigger,
        kind: config.kind,
        created_at: now,
        updated_at: now,
        configuration_revision: ConfigurationRevision::INITIAL,
        event_activated_at: events.then_some(now),
        task: config.task,
        claimed: None,
        enabled: true,
        run_visibility: config.run_visibility,
        template_id: None,
        appearance: model_entity::EntityAppearance::default(),
        suggestion_id: None,
        description: String::new(),
        sub_routine: None,
    }
}

#[tokio::test]
async fn deletes_disabled_and_claimed_actions_not_other_owners_and_retries_empty() {
    let repo = Arc::new(FakeRepo::default());
    let mut disabled = action(Owner::User(user()), false);
    disabled.enabled = false;
    let mut claimed = action(Owner::User(user()), false);
    claimed.claimed = Some(Utc::now());
    let event = action(Owner::User(user()), true);
    let other = action(
        Owner::User(MacroUserIdStr::try_from_email("other@example.com").unwrap()),
        false,
    );
    *repo.actions.lock().unwrap() = vec![
        disabled.clone(),
        claimed.clone(),
        event.clone(),
        other.clone(),
    ];
    let (tx, mut rx) = tokio::sync::mpsc::channel(10);
    // Event management is disabled by default, but cleanup must still remove events.
    let service = ScheduledActionServiceImpl::new(
        repo.clone(),
        Arc::new(NeverExecutor),
        tx,
        Arc::new(UnusedGrants),
    );

    service.delete_user_actions(user()).await.unwrap();
    service.delete_user_actions(user()).await.unwrap();
    let remaining = repo.actions.lock().unwrap();
    assert_eq!(remaining.len(), 1);
    assert_eq!(remaining[0].id, other.id);
    for expected in [disabled.id, claimed.id, event.id] {
        assert!(matches!(rx.try_recv().unwrap(), DispatchEvent::Delete(a) if a.id == expected));
    }
    assert!(rx.try_recv().is_err());
}

#[tokio::test]
async fn repository_failure_keeps_retry_state_and_emits_no_delete() {
    let repo = Arc::new(FakeRepo::default());
    repo.actions
        .lock()
        .unwrap()
        .push(action(Owner::User(user()), false));
    *repo.fail_delete.lock().unwrap() = true;
    let (tx, mut rx) = tokio::sync::mpsc::channel(10);
    let service = ScheduledActionServiceImpl::new(
        repo.clone(),
        Arc::new(NeverExecutor),
        tx,
        Arc::new(UnusedGrants),
    );
    assert!(service.delete_user_actions(user()).await.is_err());
    assert_eq!(repo.actions.lock().unwrap().len(), 1);
    assert!(rx.try_recv().is_err());
    *repo.fail_delete.lock().unwrap() = false;
    service.delete_user_actions(user()).await.unwrap();
    assert!(repo.actions.lock().unwrap().is_empty());
}

#[tokio::test]
async fn closed_dispatcher_fails_before_deleting_rows() {
    let repo = Arc::new(FakeRepo::default());
    repo.actions
        .lock()
        .unwrap()
        .push(action(Owner::User(user()), false));
    let (tx, rx) = tokio::sync::mpsc::channel(10);
    drop(rx);
    let service = ScheduledActionServiceImpl::new(
        repo.clone(),
        Arc::new(NeverExecutor),
        tx,
        Arc::new(UnusedGrants),
    );
    assert!(service.delete_user_actions(user()).await.is_err());
    assert_eq!(repo.actions.lock().unwrap().len(), 1);
}
