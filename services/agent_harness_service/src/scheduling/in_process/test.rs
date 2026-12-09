use std::{
    collections::{HashMap, VecDeque},
    path::Path,
    sync::{Arc, Mutex},
    time::Duration,
};

use ai_billing_core::{AiAdmissionError, DenyReason, PlanTier};
use anyhow::Result;
use chrono::{TimeZone, Utc};
use chrono_tz::UTC;
use entity_access_core::models::{
    AccessError, AccessLevel, EditAccessLevel, Entity, EntityAccessAuth, EntityAccessReceipt,
    EntityPermission, EntityType, OwnerAccessLevel, RequiredPermission, ViewAccessLevel,
};
use entity_kind::EntityAppearance;
use macro_user_id::user_id::MacroUserIdStr;
use model_owner::{CreationPrincipal, Owner, OwnerType};
use routine_program::{AgentSelection, AgentStep, Step};
use routines_core::{
    RoutineApp, RoutineConfiguration, RoutineEvent, RoutineService, RoutineTrigger,
};
use scheduled_action_core::{
    code_check::CodeCheckError,
    drafts::{InvalidDraft, jobs::DraftJobError},
    event_runs::ConfigurationRevision,
    event_trigger::{ActionTrigger, EventFilters},
    models::{
        ActionConfiguration, ActionConfigurationUpdate, ActionExecutionRecord, ActionKind,
        ActionPolicyError, AlreadyRunningError, CreatedRoutine, ExecutionResource,
        ExecutionResourceType, InProgressExecution, ListScope, ListedAction, ListedRun,
        OwnerNotUserError, Requester, RoutineAppsError, RunCaller, RunVisibility, Schedule,
        ScheduledAction, SubRoutineKey,
    },
    ports::{SavedAction, ScheduledActionService},
    routine_limit::RoutineLimit,
    target_validation::TargetValidationError,
    templates::TemplateInputError,
    usage::UsageRequestError,
};
use serde_json::json;
use uuid::Uuid;

use super::{
    InProcessRoutineService, LateBoundRoutineToolContext, MAX_REQUEST_BYTES, MAX_RESPONSE_BYTES,
    RoutineAccessReceipts, map_access_error, map_service_error, reason_text,
};

fn test_user() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str("macro|routine-owner@example.com").expect("valid user id")
}

fn other_user() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str("macro|routine-stranger@example.com").expect("valid user id")
}

fn sample_agent_config(bot_id: Uuid) -> RoutineConfiguration {
    RoutineConfiguration {
        name: "Daily standup".to_owned(),
        triggers: vec![RoutineTrigger::Cron {
            expression: "0 0 9 * * *".to_owned(),
            timezone: "UTC".to_owned(),
        }],
        steps: vec![Step::Agent(AgentStep {
            model: None,
            agent: Some(AgentSelection { bot_id }),
            instructions: "Summarize blockers".to_owned(),
        })],
        required_apps: Some(vec![RoutineApp {
            app_slug: "linear".to_owned(),
            name: "Linear".to_owned(),
        }]),
        dangerously_operate_as_user: None,
    }
}

fn sample_action(id: Option<Uuid>, owner: &MacroUserIdStr<'static>, name: &str) -> ScheduledAction {
    let created_at = Utc.with_ymd_and_hms(2026, 6, 1, 9, 0, 0).unwrap();
    ScheduledAction {
        id,
        owner: Owner::User(owner.clone()),
        name: name.to_owned(),
        trigger: ActionTrigger::Cron {
            schedule: Schedule::from_cron("0 0 9 * * *".to_owned()).unwrap(),
            timezone: UTC,
        },
        kind: ActionKind::Agent,
        created_at,
        updated_at: created_at,
        configuration_revision: ConfigurationRevision::INITIAL,
        event_activated_at: None,
        task: json!({
            "agent": { "bot_id": Uuid::from_u128(1) },
            "mcp_servers": [{ "app_slug": "linear", "server_name": "Linear" }],
            "prompt": "Base system prompt",
            "user_prompt": "Summarize blockers",
        }),
        claimed: None,
        next_run_at: Some(created_at + chrono::Duration::days(1)),
        enabled: true,
        run_visibility: RunVisibility::Unlisted,
        template_id: None,
        appearance: EntityAppearance::default(),
        suggestion_id: None,
        description: "Keep team synced".to_owned(),
        sub_routine: None,
    }
}

fn sample_listed_run(action_id: Uuid, index: u128, created: Vec<CreatedRoutine>) -> ListedRun {
    let at = Utc.with_ymd_and_hms(2026, 6, 1, 9, 0, 0).unwrap()
        + chrono::Duration::minutes(index as i64);
    ListedRun {
        record: ActionExecutionRecord {
            id: Some(Uuid::from_u128(1000 + index)),
            action_id,
            resource_id: Some(format!("session-{index}")),
            start_time: at,
            end_time: at + chrono::Duration::seconds(5),
            is_success: true,
            result: json!({
                "version": 1,
                "resource": { "type": "agent", "id": format!("session-{index}") },
                "error": null,
            }),
            created_at: at,
        },
        created,
    }
}

#[derive(Default)]
struct FakeAccess {
    grants: Mutex<HashMap<(String, Uuid), AccessLevel>>,
    forced_error: Mutex<Option<AccessError>>,
    recorded_checks: Mutex<Vec<(String, Uuid, &'static str)>>,
}

impl FakeAccess {
    fn grant(&self, user: &MacroUserIdStr<'static>, id: Uuid, level: AccessLevel) {
        self.grants
            .lock()
            .unwrap()
            .insert((user.as_ref().to_owned(), id), level);
    }

    fn set_error(&self, error: AccessError) {
        *self.forced_error.lock().unwrap() = Some(error);
    }

    fn checks(&self) -> Vec<(String, Uuid, &'static str)> {
        self.recorded_checks.lock().unwrap().clone()
    }
}

impl RoutineAccessReceipts for FakeAccess {
    async fn scheduled_action_receipt<T: RequiredPermission>(
        &self,
        user: &MacroUserIdStr<'static>,
        id: Uuid,
    ) -> std::result::Result<EntityAccessReceipt<T>, AccessError> {
        let required = std::any::type_name::<T>();
        self.recorded_checks
            .lock()
            .unwrap()
            .push((user.as_ref().to_owned(), id, required));
        if let Some(error) = self.forced_error.lock().unwrap().take() {
            return Err(error);
        }
        let Some(level) = self
            .grants
            .lock()
            .unwrap()
            .get(&(user.as_ref().to_owned(), id))
            .copied()
        else {
            return Err(AccessError::Unauthorized);
        };
        let permission = EntityPermission::AccessLevel {
            access_level: level,
        };
        EntityAccessReceipt::try_new(
            EntityAccessAuth::Authenticated(user.clone()),
            Entity {
                entity_id: id.to_string(),
                entity_type: EntityType::ScheduledAction,
            },
            permission,
        )
    }
}

#[derive(Debug, Clone)]
struct RecordedCreate {
    principal: CreationPrincipal,
    input: ActionConfiguration,
    caller: RunCaller,
    key: Option<SubRoutineKey>,
}

#[derive(Debug, Clone)]
struct RecordedUpdate {
    id: String,
    input: ActionConfigurationUpdate,
    requester: Requester,
}

#[derive(Debug, Clone)]
struct RecordedSetEnabled {
    id: String,
    enabled: bool,
    requester: Requester,
}

#[derive(Default)]
struct FakeScheduledActionService {
    hang: Mutex<bool>,
    call_delay: Mutex<Option<Duration>>,
    create_results: Mutex<VecDeque<Result<SavedAction>>>,
    list_results: Mutex<VecDeque<Result<Vec<ListedAction>>>>,
    get_results: Mutex<VecDeque<Result<ScheduledAction>>>,
    history_results: Mutex<VecDeque<Result<Vec<ListedRun>>>>,
    update_results: Mutex<VecDeque<Result<ScheduledAction>>>,
    set_enabled_results: Mutex<VecDeque<Result<ScheduledAction>>>,
    delete_results: Mutex<VecDeque<Result<()>>>,
    execute_results: Mutex<VecDeque<Result<InProgressExecution>>>,
    created: Mutex<Vec<RecordedCreate>>,
    listed: Mutex<Vec<(MacroUserIdStr<'static>, bool, ListScope)>>,
    updated: Mutex<Vec<RecordedUpdate>>,
    enabled_changes: Mutex<Vec<RecordedSetEnabled>>,
    deleted: Mutex<Vec<String>>,
    executed: Mutex<Vec<String>>,
}

impl FakeScheduledActionService {
    async fn maybe_hang(&self) {
        if *self.hang.lock().unwrap() {
            std::future::pending::<()>().await;
        }
        let delay = *self.call_delay.lock().unwrap();
        if let Some(delay) = delay {
            tokio::time::sleep(delay).await;
        }
    }
}

impl ScheduledActionService for FakeScheduledActionService {
    async fn get_action<T: RequiredPermission>(
        &self,
        _receipt: &EntityAccessReceipt<T>,
    ) -> Result<ScheduledAction> {
        self.maybe_hang().await;
        self.get_results
            .lock()
            .unwrap()
            .pop_front()
            .expect("queued get_action result")
    }

    async fn delete_user_actions(&self, _user_id: MacroUserIdStr<'static>) -> Result<()> {
        unimplemented!()
    }

    async fn purge_owned_action(
        &self,
        _id: Uuid,
        _expected_owner: &Owner,
    ) -> Result<entity_registry_core::OwnedPurgeOutcome> {
        unimplemented!()
    }

    async fn create_action(
        &self,
        _principal: &CreationPrincipal,
        _input: ActionConfiguration,
    ) -> Result<ScheduledAction> {
        unimplemented!()
    }

    async fn create_action_from(
        &self,
        principal: &CreationPrincipal,
        input: ActionConfiguration,
        caller: RunCaller,
        key: Option<SubRoutineKey>,
    ) -> Result<SavedAction> {
        self.maybe_hang().await;
        self.created.lock().unwrap().push(RecordedCreate {
            principal: principal.clone(),
            input,
            caller,
            key,
        });
        self.create_results
            .lock()
            .unwrap()
            .pop_front()
            .expect("queued create_action_from result")
    }

    async fn spawn_sub_routine(
        &self,
        _principal: &CreationPrincipal,
        _request: scheduled_action_core::models::SpawnSubRoutine,
        _caller: RunCaller,
    ) -> Result<SavedAction> {
        unimplemented!()
    }

    async fn detach_action(
        &self,
        _receipt: EntityAccessReceipt<EditAccessLevel>,
    ) -> Result<ScheduledAction> {
        unimplemented!()
    }

    async fn check_action(
        &self,
        _principal: &CreationPrincipal,
        _input: ActionConfiguration,
        _created: Vec<scheduled_action_core::models::CreatedItem>,
        _missing_apps: Vec<bots_core::models::AgentMcpServer>,
        _correlation: Option<Uuid>,
    ) -> Result<scheduled_action_core::models::RoutineCheck> {
        unimplemented!()
    }

    async fn create_action_from_template(
        &self,
        _principal: &CreationPrincipal,
        _input: ActionConfiguration,
        _template_id: Uuid,
        _appearance: EntityAppearance,
        _requester: Requester,
    ) -> Result<ScheduledAction> {
        unimplemented!()
    }

    async fn create_action_from_suggestion(
        &self,
        _principal: &CreationPrincipal,
        _input: ActionConfiguration,
        _suggestion_id: Uuid,
        _requester: Requester,
    ) -> Result<ScheduledAction> {
        unimplemented!()
    }

    async fn get_actions(
        &self,
        user_id: MacroUserIdStr<'static>,
        include_events: bool,
        scope: ListScope,
    ) -> Result<Vec<ListedAction>> {
        self.maybe_hang().await;
        self.listed
            .lock()
            .unwrap()
            .push((user_id, include_events, scope));
        self.list_results
            .lock()
            .unwrap()
            .pop_front()
            .expect("queued get_actions result")
    }

    async fn update_action(
        &self,
        receipt: EntityAccessReceipt<EditAccessLevel>,
        input: ActionConfigurationUpdate,
        requester: Requester,
    ) -> Result<ScheduledAction> {
        self.maybe_hang().await;
        self.updated.lock().unwrap().push(RecordedUpdate {
            id: receipt.entity().entity_id.clone(),
            input,
            requester,
        });
        self.update_results
            .lock()
            .unwrap()
            .pop_front()
            .expect("queued update_action result")
    }

    async fn set_appearance(
        &self,
        _receipt: EntityAccessReceipt<OwnerAccessLevel>,
        _appearance: EntityAppearance,
    ) -> Result<EntityAppearance> {
        unimplemented!()
    }

    async fn set_enabled(
        &self,
        receipt: EntityAccessReceipt<EditAccessLevel>,
        enabled: bool,
        requester: Requester,
    ) -> Result<ScheduledAction> {
        self.maybe_hang().await;
        self.enabled_changes
            .lock()
            .unwrap()
            .push(RecordedSetEnabled {
                id: receipt.entity().entity_id.clone(),
                enabled,
                requester,
            });
        self.set_enabled_results
            .lock()
            .unwrap()
            .pop_front()
            .expect("queued set_enabled result")
    }

    async fn delete_action(&self, receipt: EntityAccessReceipt<OwnerAccessLevel>) -> Result<()> {
        self.maybe_hang().await;
        self.deleted
            .lock()
            .unwrap()
            .push(receipt.entity().entity_id.clone());
        self.delete_results
            .lock()
            .unwrap()
            .pop_front()
            .expect("queued delete_action result")
    }

    async fn execute_action_now(
        &self,
        receipt: EntityAccessReceipt<OwnerAccessLevel>,
    ) -> Result<InProgressExecution> {
        self.maybe_hang().await;
        self.executed
            .lock()
            .unwrap()
            .push(receipt.entity().entity_id.clone());
        self.execute_results
            .lock()
            .unwrap()
            .pop_front()
            .expect("queued execute_action_now result")
    }

    async fn stop_run(&self, _receipt: EntityAccessReceipt<OwnerAccessLevel>) -> Result<()> {
        unimplemented!()
    }

    async fn get_execution_records(
        &self,
        _receipt: EntityAccessReceipt<ViewAccessLevel>,
    ) -> Result<Vec<ListedRun>> {
        self.maybe_hang().await;
        self.history_results
            .lock()
            .unwrap()
            .pop_front()
            .expect("queued get_execution_records result")
    }

    fn catalog(
        &self,
        _timezone: chrono_tz::Tz,
    ) -> Vec<scheduled_action_core::catalog::CatalogEntry> {
        unimplemented!()
    }

    async fn get_code_upgrades(
        &self,
        _receipt: EntityAccessReceipt<ViewAccessLevel>,
    ) -> Result<Vec<scheduled_action_core::code_upgrade::CodeUpgrade>> {
        unimplemented!()
    }

    async fn get_unusable_knobs(
        &self,
        _receipt: EntityAccessReceipt<ViewAccessLevel>,
    ) -> Result<Vec<scheduled_action_core::knob_entities::UnusableKnob>> {
        unimplemented!()
    }
}

#[tokio::test]
async fn create_maps_configuration_and_enforces_program_requester() {
    let svc = Arc::new(FakeScheduledActionService::default());
    let access = Arc::new(FakeAccess::default());
    let adapter = InProcessRoutineService::new(Arc::clone(&svc), Arc::clone(&access));
    let user = test_user();
    let bot_id = Uuid::from_u128(1);
    let action_id = Uuid::from_u128(42);
    svc.create_results
        .lock()
        .unwrap()
        .push_back(Ok(SavedAction::Created(sample_action(
            Some(action_id),
            &user,
            "Daily standup",
        ))));

    let config = sample_agent_config(bot_id);
    let created = adapter
        .create(&user, &config)
        .await
        .expect("create succeeds");

    assert_eq!(created.id, action_id);
    assert_eq!(created.name, "Daily standup");
    assert!(created.enabled);
    assert!(created.not_editable_here.is_none());
    let saved = created.configuration.expect("editable configuration");
    assert_eq!(saved.name, "Daily standup");
    assert_eq!(saved.required_apps.as_ref().map(Vec::len), Some(1));

    let calls = svc.created.lock().unwrap();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].principal, CreationPrincipal::User(user));
    assert_eq!(
        calls[0].caller,
        RunCaller {
            routine: None,
            correlation: None,
            requester: Requester::Program,
        }
    );
    assert!(calls[0].key.is_none());
    assert!(calls[0].input.enabled);
    assert_eq!(calls[0].input.kind, ActionKind::Agent);
    assert_eq!(
        calls[0].input.task,
        json!({
            "agent": { "bot_id": bot_id },
            "mcp_servers": [{ "app_slug": "linear", "server_name": "Linear" }],
            "prompt": "",
            "user_prompt": "Summarize blockers",
        })
    );
}

#[tokio::test]
async fn create_combines_schedules_and_activity_events_like_http_client() {
    let svc = Arc::new(FakeScheduledActionService::default());
    let access = Arc::new(FakeAccess::default());
    let adapter = InProcessRoutineService::new(Arc::clone(&svc), Arc::clone(&access));
    let user = test_user();
    let action_id = Uuid::from_u128(43);
    svc.create_results
        .lock()
        .unwrap()
        .push_back(Ok(SavedAction::Created(sample_action(
            Some(action_id),
            &user,
            "Inbox triage",
        ))));

    let config = RoutineConfiguration {
        name: "Inbox triage".to_owned(),
        triggers: vec![
            RoutineTrigger::Cron {
                expression: "0 0 9 * * MON-FRI".to_owned(),
                timezone: "UTC".to_owned(),
            },
            RoutineTrigger::Event {
                events: vec![RoutineEvent::EmailMessageReceived],
                ids: None,
                labels: None,
                condition: Some(" Is it urgent? ".to_owned()),
            },
            RoutineTrigger::Event {
                events: vec![RoutineEvent::TaskStatusChanged],
                ids: Some(vec![Uuid::from_u128(7)]),
                labels: None,
                condition: None,
            },
        ],
        steps: vec![Step::Agent(AgentStep {
            model: Some("test-model".to_owned()),
            agent: None,
            instructions: "Triage".to_owned(),
        })],
        required_apps: None,
        dangerously_operate_as_user: None,
    };

    adapter
        .create(&user, &config)
        .await
        .expect("create succeeds");

    let calls = svc.created.lock().unwrap();
    let trigger_json = serde_json::to_value(&calls[0].input.trigger).unwrap();
    assert_eq!(trigger_json["type"], "multiple");
    assert_eq!(trigger_json["triggers"][0]["type"], "cron");
    assert_eq!(trigger_json["triggers"][1]["type"], "events");
    let filters = trigger_json["triggers"][1]["filters"]
        .as_array()
        .expect("event filters array");
    let email_filter = filters
        .iter()
        .find(|f| f["events"] == json!(["email.message_received"]))
        .expect("email filter");
    assert_eq!(email_filter["condition"], "Is it urgent?");
    let task_filter = filters
        .iter()
        .find(|f| f["events"] == json!(["task.status_changed"]))
        .expect("task filter");
    assert_eq!(task_filter["ids"][0], Uuid::from_u128(7).to_string());
}

#[tokio::test]
async fn list_opts_into_events_reverses_order_and_marks_uneditable_routines() {
    let svc = Arc::new(FakeScheduledActionService::default());
    let access = Arc::new(FakeAccess::default());
    let adapter = InProcessRoutineService::new(Arc::clone(&svc), Arc::clone(&access));
    let user = test_user();

    let oldest_id = Uuid::from_u128(10);
    let newest_id = Uuid::from_u128(20);
    let oldest = sample_action(Some(oldest_id), &user, "Oldest");
    let mut newest = sample_action(Some(newest_id), &user, "Github watcher");
    let github_filters: EventFilters = serde_json::from_value(json!([
        { "events": ["github"], "github": { "events": ["push"] } }
    ]))
    .expect("valid github filter");
    newest.trigger = ActionTrigger::Events {
        filters: github_filters,
    };

    svc.list_results.lock().unwrap().push_back(Ok(vec![
        ListedAction {
            action: oldest,
            last_run: None,
        },
        ListedAction {
            action: newest,
            last_run: None,
        },
    ]));

    let routines = adapter.list(&user).await.expect("list succeeds");
    assert_eq!(routines.len(), 2);
    // Most recent first (reversed relative to `get_actions`).
    assert_eq!(routines[0].id, newest_id);
    assert!(routines[0].configuration.is_none());
    assert!(
        routines[0]
            .not_editable_here
            .as_deref()
            .is_some_and(|text| text.contains("GitHub or payload filters")),
        "{:?}",
        routines[0].not_editable_here
    );
    assert_eq!(routines[1].id, oldest_id);
    assert!(routines[1].configuration.is_some());
    assert!(routines[1].not_editable_here.is_none());

    let listed = svc.listed.lock().unwrap();
    assert_eq!(listed.as_slice(), &[(user, true, ListScope::TopLevel)]);
}

#[tokio::test]
async fn read_serializes_execution_records_and_caps_history_at_50() {
    let svc = Arc::new(FakeScheduledActionService::default());
    let access = Arc::new(FakeAccess::default());
    let adapter = InProcessRoutineService::new(Arc::clone(&svc), Arc::clone(&access));
    let user = test_user();
    let id = Uuid::from_u128(50);
    access.grant(&user, id, AccessLevel::View);

    svc.get_results
        .lock()
        .unwrap()
        .push_back(Ok(sample_action(Some(id), &user, "Check in")));
    let mut runs = Vec::new();
    for i in 0..65 {
        let created = if i == 0 {
            vec![CreatedRoutine {
                id: Uuid::from_u128(999),
                name: "Follow-up".to_owned(),
            }]
        } else {
            Vec::new()
        };
        runs.push(sample_listed_run(id, i, created));
    }
    svc.history_results.lock().unwrap().push_back(Ok(runs));

    let details = adapter.read(&user, id).await.expect("read succeeds");
    assert_eq!(details.routine.id, id);
    assert_eq!(details.runs.len(), 50);
    assert_eq!(details.runs[0]["created"][0]["name"], "Follow-up");
    assert!(details.runs[1].get("created").is_none());
}

#[tokio::test]
async fn update_preserves_saved_apps_prompt_and_activation_and_refuses_uneditable() {
    let svc = Arc::new(FakeScheduledActionService::default());
    let access = Arc::new(FakeAccess::default());
    let adapter = InProcessRoutineService::new(Arc::clone(&svc), Arc::clone(&access));
    let user = test_user();
    let id = Uuid::from_u128(60);
    access.grant(&user, id, AccessLevel::Edit);

    // 1. Editable routine preserves saved apps + prompt prefix when omitted.
    let saved = sample_action(Some(id), &user, "Check in");
    svc.get_results.lock().unwrap().push_back(Ok(saved.clone()));
    svc.update_results.lock().unwrap().push_back(Ok(saved));

    let replacement = RoutineConfiguration {
        name: "Check in v2".to_owned(),
        triggers: vec![RoutineTrigger::Cron {
            expression: "0 0 10 * * *".to_owned(),
            timezone: "UTC".to_owned(),
        }],
        steps: vec![Step::Agent(AgentStep {
            model: None,
            agent: Some(AgentSelection {
                bot_id: Uuid::from_u128(1),
            }),
            instructions: "Base system prompt\n\nNew task details".to_owned(),
        })],
        required_apps: None,
        dangerously_operate_as_user: None,
    };
    adapter
        .update(&user, id, &replacement)
        .await
        .expect("update succeeds");

    let updates = svc.updated.lock().unwrap();
    assert_eq!(updates.len(), 1);
    assert_eq!(updates[0].id, id.to_string());
    assert_eq!(updates[0].requester, Requester::Program);
    assert!(updates[0].input.enabled.is_none());
    assert!(updates[0].input.run_visibility.is_none());
    assert!(updates[0].input.description.is_none());
    assert!(updates[0].input.appearance.is_none());
    assert_eq!(updates[0].input.task["prompt"], "Base system prompt");
    assert_eq!(updates[0].input.task["user_prompt"], "New task details");
    assert_eq!(
        updates[0].input.task["mcp_servers"],
        json!([{ "app_slug": "linear", "server_name": "Linear" }])
    );
    drop(updates);

    // 2. Non-editable routine is refused before calling `update_action`.
    let mut uneditable = sample_action(Some(id), &user, "Github watcher");
    let github_filters: EventFilters = serde_json::from_value(json!([
        { "events": ["github"], "github": { "events": ["push"] } }
    ]))
    .unwrap();
    uneditable.trigger = ActionTrigger::Events {
        filters: github_filters,
    };
    svc.get_results.lock().unwrap().push_back(Ok(uneditable));

    let error = adapter
        .update(&user, id, &replacement)
        .await
        .unwrap_err()
        .to_string();
    assert!(error.contains("GitHub or payload filters"), "{error}");
    assert_eq!(svc.updated.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn set_enabled_delete_and_run_now_enforce_permissions_and_map_responses() {
    let svc = Arc::new(FakeScheduledActionService::default());
    let access = Arc::new(FakeAccess::default());
    let adapter = InProcessRoutineService::new(Arc::clone(&svc), Arc::clone(&access));
    let user = test_user();
    let id = Uuid::from_u128(70);

    // View is insufficient for set_enabled, update, delete, run_now.
    access.grant(&user, id, AccessLevel::View);
    let err = adapter.set_enabled(&user, id, false).await.unwrap_err();
    assert!(
        err.to_string().contains("unavailable to this user"),
        "{err}"
    );
    // Even with an oversized body, EditAccessLevel authorization runs before
    // request-size and ActionConfigurationUpdate parsing (matching Axum).
    svc.get_results
        .lock()
        .unwrap()
        .push_back(Ok(sample_action(Some(id), &user, "Check in")));
    let mut oversized_update = sample_agent_config(Uuid::from_u128(1));
    oversized_update.name = "x".repeat(MAX_REQUEST_BYTES + 1024);
    let err = adapter
        .update(&user, id, &oversized_update)
        .await
        .unwrap_err();
    assert!(
        err.to_string().contains("unavailable to this user"),
        "{err}"
    );
    assert!(svc.updated.lock().unwrap().is_empty());

    // Edit allows set_enabled, but NOT delete or run_now (which require Owner).
    access.grant(&user, id, AccessLevel::Edit);
    let mut paused = sample_action(Some(id), &user, "Check in");
    paused.enabled = false;
    svc.set_enabled_results
        .lock()
        .unwrap()
        .push_back(Ok(paused));
    let info = adapter
        .set_enabled(&user, id, false)
        .await
        .expect("edit can pause");
    assert!(!info.enabled);
    {
        let changes = svc.enabled_changes.lock().unwrap();
        assert_eq!(changes[0].id, id.to_string());
        assert!(!changes[0].enabled);
        assert_eq!(changes[0].requester, Requester::Program);
    }

    let err = adapter.delete(&user, id).await.unwrap_err();
    assert!(
        err.to_string().contains("unavailable to this user"),
        "{err}"
    );
    let err = adapter.run_now(&user, id).await.unwrap_err();
    assert!(
        err.to_string().contains("unavailable to this user"),
        "{err}"
    );
    assert!(svc.deleted.lock().unwrap().is_empty());
    assert!(svc.executed.lock().unwrap().is_empty());

    // Owner allows delete and run_now.
    access.grant(&user, id, AccessLevel::Owner);
    svc.delete_results.lock().unwrap().push_back(Ok(()));
    svc.execute_results
        .lock()
        .unwrap()
        .push_back(Ok(InProgressExecution {
            action_id: id,
            chat_id: None,
            resource: Some(ExecutionResource {
                resource_type: ExecutionResourceType::Agent,
                id: "session-42".to_owned(),
            }),
        }));

    adapter.delete(&user, id).await.expect("owner can delete");
    let started = adapter.run_now(&user, id).await.expect("owner can run now");
    assert_eq!(started.routine_id, id);
    assert_eq!(
        started.resource,
        Some(json!({ "type": "agent", "id": "session-42" }))
    );

    // Stranger with no grant is denied on read too.
    let err = adapter.read(&other_user(), id).await.unwrap_err();
    assert!(
        err.to_string().contains("unavailable to this user"),
        "{err}"
    );
    // Access service backend failure maps to unavailable without leaking details.
    access.set_error(AccessError::internal("sensitive db detail"));
    let err = adapter.read(&user, id).await.unwrap_err().to_string();
    assert_eq!(
        err,
        "Routine service is unavailable. Check ListRoutines before retrying a creation."
    );
    assert!(!access.checks().is_empty());
}

#[tokio::test]
async fn validation_size_and_timeout_guards_match_http_contract() {
    let svc = Arc::new(FakeScheduledActionService::default());
    let access = Arc::new(FakeAccess::default());
    let adapter = InProcessRoutineService::new(Arc::clone(&svc), Arc::clone(&access));
    let user = test_user();
    let id = Uuid::from_u128(80);
    access.grant(&user, id, AccessLevel::Owner);

    // 1. Client-side validation fails before reaching service.
    let empty_triggers = RoutineConfiguration {
        name: "No trigger".to_owned(),
        triggers: Vec::new(),
        steps: vec![Step::Agent(AgentStep {
            model: Some("m".to_owned()),
            agent: None,
            instructions: "Go".to_owned(),
        })],
        required_apps: None,
        dangerously_operate_as_user: None,
    };
    let err = adapter
        .create(&user, &empty_triggers)
        .await
        .unwrap_err()
        .to_string();
    assert!(err.contains("Add a trigger"), "{err}");
    assert!(svc.created.lock().unwrap().is_empty());

    // 2. Deserialization rejection (e.g. >100 IDs in one event filter) maps as 400 Invalid routine.
    let too_many_ids = RoutineConfiguration {
        name: "Many ids".to_owned(),
        triggers: vec![RoutineTrigger::Event {
            events: vec![RoutineEvent::TaskStatusChanged],
            ids: Some((0..101).map(Uuid::from_u128).collect()),
            labels: None,
            condition: None,
        }],
        steps: vec![Step::Agent(AgentStep {
            model: Some("m".to_owned()),
            agent: None,
            instructions: "Go".to_owned(),
        })],
        required_apps: None,
        dangerously_operate_as_user: None,
    };
    let err = adapter
        .create(&user, &too_many_ids)
        .await
        .unwrap_err()
        .to_string();
    assert!(err.starts_with("Invalid routine ("), "{err}");
    assert!(svc.created.lock().unwrap().is_empty());

    // 3. Request exceeding 2 MiB is rejected before reaching service on create and update.
    let huge_request = RoutineConfiguration {
        name: "x".repeat(MAX_REQUEST_BYTES + 1024),
        triggers: vec![RoutineTrigger::Cron {
            expression: "0 0 9 * * *".to_owned(),
            timezone: "UTC".to_owned(),
        }],
        steps: vec![Step::Agent(AgentStep {
            model: Some("m".to_owned()),
            agent: None,
            instructions: "Go".to_owned(),
        })],
        required_apps: None,
        dangerously_operate_as_user: None,
    };
    let err = adapter
        .create(&user, &huge_request)
        .await
        .unwrap_err()
        .to_string();
    assert!(err.contains("size limit"), "{err}");
    assert!(svc.created.lock().unwrap().is_empty());

    svc.get_results
        .lock()
        .unwrap()
        .push_back(Ok(sample_action(Some(id), &user, "Normal")));
    let err = adapter
        .update(&user, id, &huge_request)
        .await
        .unwrap_err()
        .to_string();
    assert!(err.contains("size limit"), "{err}");
    assert!(svc.updated.lock().unwrap().is_empty());

    // Oversized run_now response is rejected.
    svc.execute_results
        .lock()
        .unwrap()
        .push_back(Ok(InProgressExecution {
            action_id: id,
            chat_id: Some("w".repeat(MAX_RESPONSE_BYTES + 1024)),
            resource: None,
        }));
    let err = adapter.run_now(&user, id).await.unwrap_err().to_string();
    assert_eq!(err, "Routine response is too large.");

    // 4. Response exceeding 2 MiB is rejected with RoutineClient's message.
    let mut oversized_action = sample_action(Some(id), &user, "Oversized");
    oversized_action.description = "y".repeat(MAX_RESPONSE_BYTES + 1024);
    svc.get_results
        .lock()
        .unwrap()
        .push_back(Ok(oversized_action.clone()));
    let err = adapter.read(&user, id).await.unwrap_err().to_string();
    assert_eq!(err, "Routine response is too large.");

    svc.list_results
        .lock()
        .unwrap()
        .push_back(Ok(vec![ListedAction {
            action: oversized_action,
            last_run: None,
        }]));
    let err = adapter.list(&user).await.unwrap_err().to_string();
    assert_eq!(err, "Routine response is too large.");

    // Oversized history response.
    svc.get_results
        .lock()
        .unwrap()
        .push_back(Ok(sample_action(Some(id), &user, "Normal")));
    let mut huge_run = sample_listed_run(id, 1, Vec::new());
    huge_run.record.result = json!({ "blob": "z".repeat(MAX_RESPONSE_BYTES + 1024) });
    svc.history_results
        .lock()
        .unwrap()
        .push_back(Ok(vec![huge_run]));
    let err = adapter.read(&user, id).await.unwrap_err().to_string();
    assert_eq!(err, "Routine response is too large.");

    // Missing id on returned action fails cleanly.
    svc.get_results
        .lock()
        .unwrap()
        .push_back(Ok(sample_action(None, &user, "No id")));
    let err = adapter.read(&user, id).await.unwrap_err().to_string();
    assert_eq!(err, "Invalid routine service response");

    // 5. Timeout guard returns RoutineClient's non-replayable error.
    let fast_timeout = adapter.clone().with_timeout(Duration::from_millis(10));
    *svc.hang.lock().unwrap() = true;
    let err = fast_timeout
        .create(&user, &sample_agent_config(Uuid::from_u128(1)))
        .await
        .unwrap_err()
        .to_string();
    assert_eq!(
        err,
        "Routine request failed. Check ListRoutines before retrying a creation; the write may have succeeded."
    );
}

#[tokio::test(start_paused = true)]
async fn read_and_update_give_each_phase_its_own_request_budget() {
    let svc = Arc::new(FakeScheduledActionService::default());
    let access = Arc::new(FakeAccess::default());
    let adapter = InProcessRoutineService::new(Arc::clone(&svc), Arc::clone(&access));
    let user = test_user();
    let id = Uuid::from_u128(81);
    access.grant(&user, id, AccessLevel::Edit);

    // 20s per phase = 40s total (> 30s single deadline), matching two 30s HTTP requests.
    *svc.call_delay.lock().unwrap() = Some(Duration::from_secs(20));
    svc.get_results
        .lock()
        .unwrap()
        .push_back(Ok(sample_action(Some(id), &user, "Slow read")));
    svc.history_results.lock().unwrap().push_back(Ok(vec![]));
    let details = adapter
        .read(&user, id)
        .await
        .expect("two 20s phases fit within per-phase 30s budgets");
    assert_eq!(details.routine.id, id);

    svc.get_results
        .lock()
        .unwrap()
        .push_back(Ok(sample_action(Some(id), &user, "Slow update")));
    svc.update_results
        .lock()
        .unwrap()
        .push_back(Ok(sample_action(Some(id), &user, "Slow update")));
    let updated = adapter
        .update(&user, id, &sample_agent_config(Uuid::from_u128(1)))
        .await
        .expect("two 20s update phases fit within per-phase 30s budgets");
    assert_eq!(updated.id, id);

    // A single phase exceeding 30s still times out.
    *svc.call_delay.lock().unwrap() = Some(Duration::from_secs(31));
    svc.get_results
        .lock()
        .unwrap()
        .push_back(Ok(sample_action(Some(id), &user, "Too slow")));
    let err = adapter.read(&user, id).await.unwrap_err().to_string();
    assert_eq!(
        err,
        "Routine request failed. Check ListRoutines before retrying a creation; the write may have succeeded."
    );
}

#[test]
fn error_mapping_matches_axum_router_and_routine_client_exhaustively() {
    use agent_session_core::routines::RoutineSessionError;

    // Access errors.
    assert!(
        map_access_error(AccessError::Unauthorized)
            .to_string()
            .contains("unavailable to this user")
    );
    assert!(
        map_access_error(AccessError::UnauthorizedWithMessage("no grant"))
            .to_string()
            .contains("no grant")
    );
    assert!(
        map_access_error(AccessError::NotFound("routine"))
            .to_string()
            .contains("Not found: routine")
    );
    assert!(
        map_access_error(AccessError::BadRequest("bad id"))
            .to_string()
            .starts_with("Invalid routine (Bad request: bad id)")
    );
    assert_eq!(
        map_access_error(AccessError::internal("db secret password")).to_string(),
        "Routine service is unavailable. Check ListRoutines before retrying a creation."
    );
    assert_eq!(
        map_access_error(AccessError::Unavailable(rootcause::report!("pool down"))).to_string(),
        "Routine service is unavailable. Check ListRoutines before retrying a creation."
    );

    // Admission errors.
    assert_eq!(
        map_service_error(AiAdmissionError::Denied(DenyReason::AllowanceExhausted).into())
            .to_string(),
        "The user's AI allowance is exhausted, so the routine cannot run now."
    );
    assert_eq!(
        map_service_error(AiAdmissionError::Unavailable.into()).to_string(),
        "Routine service is unavailable. Check ListRoutines before retrying a creation."
    );

    // Plan limit vs allowance.
    let plan_err = map_service_error(
        ActionPolicyError::RoutineLimitReached(RoutineLimit::for_plan(PlanTier::Free)).into(),
    )
    .to_string();
    assert!(
        plan_err.contains("Routine not saved as active:"),
        "{plan_err}"
    );
    assert!(plan_err.contains("active routines"), "{plan_err}");
    assert!(!plan_err.contains("allowance"), "{plan_err}");

    // Policy 404/403/409/400.
    for unavailable in [
        ActionPolicyError::NotFound,
        ActionPolicyError::NotSuggesting,
        ActionPolicyError::OwnerIdentityNeedsPerson,
    ] {
        let msg = map_service_error(unavailable.into()).to_string();
        assert!(
            msg.starts_with("Routine or target is unavailable to this user ("),
            "{msg}"
        );
    }
    for conflict_err in [
        ActionPolicyError::UpdateConflict,
        ActionPolicyError::TooManySubRoutines,
        ActionPolicyError::UnreviewedRewrite,
    ] {
        assert_eq!(
            map_service_error(conflict_err.into()).to_string(),
            "Routine is running or changed. Read it again before editing."
        );
    }
    let nul_err =
        map_service_error(ActionPolicyError::NulCharacter("step 1".to_owned()).into()).to_string();
    assert!(
        nul_err.starts_with("Invalid routine (step 1 contains a NUL character"),
        "{nul_err}"
    );

    for bad_request in [
        ActionPolicyError::NoFutureFirings,
        ActionPolicyError::EventManagementDisabled,
        ActionPolicyError::EmailLabelsDisabled,
        ActionPolicyError::TaskDatesDisabled,
        ActionPolicyError::SubRoutinesDisabled,
        ActionPolicyError::ConditionsDisabled,
        ActionPolicyError::InvalidAppearance("bad color".to_owned()),
        ActionPolicyError::GithubNotLinked,
        ActionPolicyError::UnknownInboxes,
        ActionPolicyError::DescriptionTooLong,
        ActionPolicyError::KeyOutsideRun,
        ActionPolicyError::SpawnOutsideRun,
        ActionPolicyError::InvalidSubRoutine {
            id: "sub".to_owned(),
            reason: "bad".to_owned(),
        },
        ActionPolicyError::InvalidKey,
        ActionPolicyError::NotSubRoutine,
    ] {
        let msg = map_service_error(bad_request.into()).to_string();
        assert!(msg.starts_with("Invalid routine ("), "{msg}");
    }

    // Other domain errors.
    assert!(
        map_service_error(UsageRequestError::EmptyWindow.into())
            .to_string()
            .starts_with("Invalid routine (")
    );
    assert!(
        map_service_error(InvalidDraft("empty draft".to_owned()).into())
            .to_string()
            .starts_with("Invalid routine (")
    );
    assert!(
        map_service_error(DraftJobError::NotFound.into())
            .to_string()
            .starts_with("Routine or target is unavailable to this user (")
    );
    assert_eq!(
        map_service_error(DraftJobError::TooMany.into()).to_string(),
        "Routine is running or changed. Read it again before editing."
    );
    assert!(
        map_service_error(CodeCheckError::DoesNotCheck { steps: Vec::new() }.into())
            .to_string()
            .starts_with("Invalid routine (")
    );
    assert_eq!(
        map_service_error(CodeCheckError::Unavailable("busy".to_owned()).into()).to_string(),
        "Routine service is unavailable. Check ListRoutines before retrying a creation."
    );
    assert!(
        map_service_error(TemplateInputError::DescriptionTooLong.into())
            .to_string()
            .starts_with("Invalid routine (")
    );
    assert!(
        map_service_error(TargetValidationError::InvalidTask.into())
            .to_string()
            .starts_with("Invalid routine (")
    );
    assert_eq!(
        map_service_error(TargetValidationError::ExplicitAgentRequired.into()).to_string(),
        "Routine is running or changed. Read it again before editing."
    );

    // RoutineAppsError (422 structured, preserves full list beyond 300 bytes).
    let apps: Vec<String> = (1..=30).map(|n| format!("App number {n}")).collect();
    let not_connected =
        map_service_error(RoutineAppsError::NotConnected(vec!["GitHub".to_owned()]).into())
            .to_string();
    assert!(
        not_connected.starts_with("Routine not run: This routine needs GitHub connected."),
        "{not_connected}"
    );
    assert!(
        not_connected.contains("DiscoverConnectors"),
        "{not_connected}"
    );

    let unsupported = map_service_error(RoutineAppsError::Unsupported(apps).into()).to_string();
    assert!(
        unsupported.contains("App number 30 from the routine"),
        "{unsupported}"
    );
    assert!(
        unsupported.contains("select an agent that can use apps"),
        "{unsupported}"
    );

    // RoutineSessionError variants.
    assert_eq!(
        map_service_error(
            RoutineSessionError::Admission(AiAdmissionError::Denied(
                DenyReason::OverageLimitReached,
            ))
            .into(),
        )
        .to_string(),
        "The user's AI allowance is exhausted, so the routine cannot run now."
    );
    assert!(
        map_service_error(RoutineSessionError::InvalidCommand.into())
            .to_string()
            .starts_with("Invalid routine (")
    );
    assert!(
        map_service_error(RoutineSessionError::PersonaUnavailable.into())
            .to_string()
            .starts_with("Routine or target is unavailable to this user (")
    );
    assert!(
        map_service_error(RoutineSessionError::AppNotConnected.into())
            .to_string()
            .starts_with("Invalid routine configuration, or a required app is not connected")
    );
    assert_eq!(
        map_service_error(RoutineSessionError::Conflict.into()).to_string(),
        "Routine is running or changed. Read it again before editing."
    );
    assert_eq!(
        map_service_error(RoutineSessionError::RuntimeUnavailable.into()).to_string(),
        "Routine service is unavailable. Check ListRoutines before retrying a creation."
    );

    // AlreadyRunningError / OwnerNotUserError / unknown internal error.
    assert_eq!(
        map_service_error(
            AlreadyRunningError {
                action_id: Uuid::from_u128(1),
            }
            .into(),
        )
        .to_string(),
        "Routine is running or changed. Read it again before editing."
    );
    assert!(
        map_service_error(
            OwnerNotUserError {
                owner_type: OwnerType::Team,
            }
            .into(),
        )
        .to_string()
        .starts_with("Invalid routine (")
    );
    let internal = map_service_error(anyhow::anyhow!("sqlx secret detail")).to_string();
    assert_eq!(
        internal,
        "Routine service is unavailable. Check ListRoutines before retrying a creation."
    );
    assert!(!internal.contains("sqlx"));

    // Reason truncation + UTF-8 safety + blank fallback.
    assert_eq!(reason_text(b"   "), "no reason given");
    let multibyte = "é".repeat(200);
    assert!(reason_text(multibyte.as_bytes()).len() <= 303);
}

#[tokio::test]
async fn late_bound_fails_closed_before_bind_and_delegates_after() {
    let late = LateBoundRoutineToolContext::new();
    let context = late.tool_context();
    let service = context.service.expect("service is wired");
    let user = test_user();
    let id = Uuid::from_u128(90);
    let config = sample_agent_config(Uuid::from_u128(1));

    // Pre-bind: every operation fails closed without panicking.
    for result in [
        service.create(&user, &config).await.map(|_| ()),
        service.list(&user).await.map(|_| ()),
        service.read(&user, id).await.map(|_| ()),
        service.update(&user, id, &config).await.map(|_| ()),
        service.set_enabled(&user, id, true).await.map(|_| ()),
        service.delete(&user, id).await,
        service.run_now(&user, id).await.map(|_| ()),
    ] {
        assert_eq!(
            result.unwrap_err().to_string(),
            "Routine service is unavailable. Check ListRoutines before retrying a creation."
        );
    }

    // Bind once, reject second bind, then delegate.
    let fake = Arc::new(FakeScheduledActionService::default());
    let access = Arc::new(FakeAccess::default());
    let bound: Arc<dyn RoutineService> =
        Arc::new(InProcessRoutineService::new(Arc::clone(&fake), access));
    late.bind(Arc::clone(&bound)).expect("first bind succeeds");
    assert_eq!(
        late.bind(bound).unwrap_err(),
        "routine tool context was initialized twice"
    );

    fake.list_results.lock().unwrap().push_back(Ok(vec![]));
    assert!(
        service
            .list(&user)
            .await
            .expect("list after bind")
            .is_empty()
    );
}

#[tokio::test]
async fn spans_are_emitted_and_strictly_content_free() {
    let spans = crate::test_spans::exported_spans();
    let svc = Arc::new(FakeScheduledActionService::default());
    let access = Arc::new(FakeAccess::default());
    let adapter = InProcessRoutineService::new(Arc::clone(&svc), Arc::clone(&access));

    let canary_email = "canary-routine-span-owner@example.com";
    let canary_name = "CANARY_SECRET_ROUTINE_NAME_8842";
    let canary_prompt = "CANARY_SECRET_INSTRUCTIONS_9917";
    let canary_error = "CANARY_SECRET_ERROR_TEXT_7731";
    let user = MacroUserIdStr::try_from_email(canary_email).unwrap();
    let id = Uuid::from_u128(0xABCD);
    access.grant(&user, id, AccessLevel::Owner);

    let mut action = sample_action(Some(id), &user, canary_name);
    action.task["user_prompt"] = json!(canary_prompt);

    svc.create_results
        .lock()
        .unwrap()
        .push_back(Ok(SavedAction::Created(action.clone())));
    svc.list_results
        .lock()
        .unwrap()
        .push_back(Ok(vec![ListedAction {
            action: action.clone(),
            last_run: None,
        }]));
    svc.get_results
        .lock()
        .unwrap()
        .push_back(Ok(action.clone()));
    svc.history_results.lock().unwrap().push_back(Ok(vec![]));
    svc.get_results
        .lock()
        .unwrap()
        .push_back(Ok(action.clone()));
    svc.update_results
        .lock()
        .unwrap()
        .push_back(Ok(action.clone()));
    svc.set_enabled_results
        .lock()
        .unwrap()
        .push_back(Ok(action));
    svc.delete_results.lock().unwrap().push_back(Ok(()));
    svc.execute_results
        .lock()
        .unwrap()
        .push_back(Ok(InProgressExecution {
            action_id: id,
            chat_id: None,
            resource: None,
        }));

    let config = RoutineConfiguration {
        name: canary_name.to_owned(),
        triggers: vec![RoutineTrigger::Cron {
            expression: "0 0 9 * * *".to_owned(),
            timezone: "UTC".to_owned(),
        }],
        steps: vec![Step::Agent(AgentStep {
            model: Some("test-model".to_owned()),
            agent: None,
            instructions: canary_prompt.to_owned(),
        })],
        required_apps: None,
        dangerously_operate_as_user: None,
    };

    let before = spans.exporter.get_finished_spans().unwrap().len();
    adapter.create(&user, &config).await.unwrap();
    adapter.list(&user).await.unwrap();
    adapter.read(&user, id).await.unwrap();
    adapter.update(&user, id, &config).await.unwrap();
    adapter.set_enabled(&user, id, false).await.unwrap();
    adapter.delete(&user, id).await.unwrap();
    adapter.run_now(&user, id).await.unwrap();
    // Error path must not record error text or caller details on the span either.
    svc.delete_results
        .lock()
        .unwrap()
        .push_back(Err(ActionPolicyError::InvalidAppearance(
            canary_error.to_owned(),
        )
        .into()));
    let _ = adapter.delete(&user, id).await.unwrap_err();
    let _ = spans.provider.force_flush();

    let emitted = spans.exporter.get_finished_spans().unwrap();
    let routine_spans: Vec<_> = emitted[before..]
        .iter()
        .filter(|span| span.name == "routine")
        .collect();
    let operations: Vec<String> = routine_spans
        .iter()
        .filter_map(|span| {
            span.attributes
                .iter()
                .find(|kv| kv.key.as_str() == "operation")
                .map(|kv| kv.value.as_str().into_owned())
        })
        .collect();
    for expected in [
        "create",
        "list",
        "read",
        "update",
        "set_enabled",
        "delete",
        "run_now",
    ] {
        assert!(
            operations.iter().any(|op| op == expected),
            "missing routine span for {expected}: {operations:?}"
        );
    }

    for span in &emitted[before..] {
        for kv in &span.attributes {
            let value = kv.value.as_str();
            for secret in [canary_email, canary_name, canary_prompt, canary_error] {
                assert!(
                    !value.contains(secret),
                    "span `{}` attribute `{}` leaked `{secret}`: `{value}`",
                    span.name,
                    kv.key.as_str()
                );
            }
        }
    }
}

#[test]
fn agent_harness_service_has_zero_loopback_routine_client_calls() {
    fn visit_non_test_rs(dir: &Path, files: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(dir).expect("read src dir") {
            let path = entry.expect("dir entry").path();
            let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
            if path.is_dir() {
                if name == "test" || name == "tests" {
                    continue;
                }
                visit_non_test_rs(&path, files);
            } else if path.extension().and_then(|s| s.to_str()) == Some("rs") && name != "test.rs" {
                files.push(path);
            }
        }
    }

    let src_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    visit_non_test_rs(&src_root, &mut files);
    assert!(!files.is_empty());

    for file in &files {
        let contents = std::fs::read_to_string(file).expect("read source file");
        for forbidden in [
            "build_routine_tool_context",
            "routines_outbound",
            "RoutineClient",
        ] {
            // Doc comments may reference `routines_outbound::RoutineClient` for
            // parity context; forbid any code usage outside comments.
            for (line_no, line) in contents.lines().enumerate() {
                let code = line.split("//").next().unwrap_or("");
                assert!(
                    !code.contains(forbidden),
                    "{}:{} references loopback routine client `{forbidden}`",
                    file.display(),
                    line_no + 1
                );
            }
        }
    }

    // Verify `lib.rs` wires the late-bound in-process service and binds it
    // before HTTP serving begins.
    let lib_rs = std::fs::read_to_string(src_root.join("lib.rs")).expect("read lib.rs");
    let compact: String = lib_rs.split_whitespace().collect::<Vec<_>>().join(" ");
    let override_pos = compact
        .find("tool_context.schedule_tool_context = late_bound_routines.tool_context();")
        .expect("lib.rs overrides tool_context.schedule_tool_context");
    let bind_pos = compact
        .find("late_bound_routines .bind(Arc::clone(&scheduling_runtime.routine_service))")
        .or_else(|| {
            compact
                .find("late_bound_routines.bind(Arc::clone(&scheduling_runtime.routine_service))")
        })
        .expect("lib.rs binds late_bound_routines");
    let serve_pos = compact
        .find("api::setup_and_serve(")
        .expect("lib.rs calls api::setup_and_serve");
    assert!(
        override_pos < bind_pos && bind_pos < serve_pos,
        "expected override ({override_pos}) < bind ({bind_pos}) < serve ({serve_pos})"
    );
}
