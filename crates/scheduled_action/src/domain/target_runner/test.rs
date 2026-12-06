use super::*;
use agent_session::domain::model::SessionVisibility;
use agent_session::domain::routines::{
    PreparedRoutineSession, RoutineFailureReason, RoutinePendingReason, RoutinePromptAccepted,
    ValidatedRoutineSession,
};
use chrono::Utc;
use macro_user_id::user_id::MacroUserIdStr;
use macro_uuid::generate_uuid_v7;
use model_owner::Owner;
use serde_json::json;
use std::{collections::VecDeque, sync::Mutex};
use tokio::time::Instant;

use crate::domain::{
    event_runs::{
        AuthorizedEventRun, ClaimToken, ClaimedEventRun, ConfigurationRevision,
        EventAccessCapability, EventExecutor, EventRunOutcome, PendingEventRun,
    },
    event_trigger::EventReference,
    execution::InProcessExecutor,
    models::{
        ActionExecutionRecord, ActionKind, ExecutionResult, RunVisibility, ScheduledAction,
        ScheduledActionUpdate,
    },
    ports::{ScheduledActionLiveUpdate, ScheduledActionRepo, ScheduledAgentRunner},
    program_runner::{ProgramRunner, test as program},
};
use entity_access::domain::models::{EntityAccessReceipt, ViewAccessLevel};
use macro_uuid::Uuid;
use model_entity::EntityType;
use routine_program::RoutineProgram;
use tokio_util::{sync::CancellationToken, task::TaskTracker};

const USER: &str = "macro|routine@macro.com";

struct NoModelAdmission;

impl ai_billing::AiAdmissionService for NoModelAdmission {
    fn admit<'a>(
        &'a self,
        _: &'a MacroUserIdStr<'_>,
        _: ai_usage::AiFeature,
    ) -> ai_billing::AdmissionFuture<'a> {
        panic!("agent funding must be decided by the session/harness service")
    }
}

#[tokio::test]
async fn agent_targets_delegate_admission_and_never_apply_the_model_gate() {
    use ai_billing::{AiAdmissionError, DenyReason};

    for admission_error in [
        None,
        Some(AiAdmissionError::Denied(DenyReason::AllowanceExhausted)),
        Some(AiAdmissionError::Unavailable),
    ] {
        let (sessions, runner) = program_runner(Sessions {
            prepare_error: admission_error.map(RoutineSessionError::Admission),
            statuses: Mutex::new([Ok(RoutineActionStatus::Succeeded)].into()),
            ..Default::default()
        });
        let live = Arc::new(Live::default());
        let executor = InProcessExecutor::new(
            Arc::new(UnusedRepo),
            runner,
            live.clone(),
            TaskTracker::new(),
            CancellationToken::new(),
        )
        .with_admission(Arc::new(NoModelAdmission));
        let run = event_run();
        let result = executor.execute(&run, std::future::pending()).await;
        let record = result.record.unwrap();
        let preparations = sessions.preparations.lock().unwrap();
        assert_eq!(preparations.len(), 1);
        assert_eq!(
            &preparations[0].selection.owner,
            run.action.owner_user().unwrap()
        );
        if let Some(error) = admission_error {
            assert_eq!(result.outcome, EventRunOutcome::Failed);
            assert!(!record.is_success);
            assert!(record.resource_id.is_none());
            assert_eq!(record.result["error"], error.to_string());
            assert!(sessions.prompts.lock().unwrap().is_empty());
            assert!(sessions.reads.lock().unwrap().is_empty());
            assert!(live.0.lock().unwrap().is_empty());
            // An admission refusal created no session, so there is none to stop.
            assert!(sessions.stops.lock().unwrap().is_empty());
        } else {
            assert_eq!(result.outcome, EventRunOutcome::Succeeded);
            assert!(record.is_success);
            assert_eq!(sessions.prompts.lock().unwrap().len(), 1);
            assert!(sessions.stops.lock().unwrap().is_empty());
        }
    }
}

#[tokio::test]
async fn agent_preparation_preserves_typed_admission_failures() {
    use ai_billing::{AiAdmissionError, DenyReason};
    for error in [
        AiAdmissionError::Denied(DenyReason::AllowanceExhausted),
        AiAdmissionError::Unavailable,
    ] {
        let runner = runner(Sessions {
            prepare_error: Some(RoutineSessionError::Admission(error)),
            ..Default::default()
        });
        let mut handle = ExecutionHandle::default();
        let returned = runner
            .prepare(&action(), &step(&action()), &[], &mut handle)
            .await
            .unwrap_err();
        assert_eq!(returned.downcast_ref::<AiAdmissionError>(), Some(&error));
        assert!(handle.resource.is_none());
        assert!(runner.sessions.reads.lock().unwrap().is_empty());
    }
}

#[derive(Default)]
struct Sessions {
    preparations: Mutex<Vec<PrepareRoutineSession>>,
    prompts: Mutex<Vec<PromptRoutineSession>>,
    reads: Mutex<Vec<(Instant, RoutineSessionAction)>>,
    stops: Mutex<Vec<RoutineSessionAction>>,
    statuses: Mutex<VecDeque<std::result::Result<RoutineActionStatus, RoutineSessionError>>>,
    prepare_error: Option<RoutineSessionError>,
    prompt_error: Option<RoutineSessionError>,
    cancel_error: Option<RoutineSessionError>,
    wrong_session: bool,
    wrong_action: bool,
    stall_prepare: bool,
    stall_status: bool,
}

impl RoutineSessions for Sessions {
    async fn validate(
        &self,
        _: ValidateRoutineSession,
    ) -> std::result::Result<ValidatedRoutineSession, RoutineSessionError> {
        panic!("preparation reauthorizes; runner must not preflight validation")
    }
    async fn prepare(
        &self,
        command: PrepareRoutineSession,
    ) -> std::result::Result<PreparedRoutineSession, RoutineSessionError> {
        self.preparations.lock().unwrap().push(command.clone());
        if self.stall_prepare {
            std::future::pending::<()>().await;
        }
        if let Some(error) = self.prepare_error {
            return Err(error);
        }
        let session_id = if self.wrong_session {
            AgentSessionId::new_from_uuid(generate_uuid_v7())
        } else {
            command.session_id
        };
        Ok(PreparedRoutineSession { session_id })
    }
    async fn prompt(
        &self,
        command: PromptRoutineSession,
    ) -> std::result::Result<RoutinePromptAccepted, RoutineSessionError> {
        self.prompts.lock().unwrap().push(command.clone());
        if let Some(error) = self.prompt_error {
            return Err(error);
        }
        let action_id = if self.wrong_action {
            AgentActionId::mint()
        } else {
            command.action.action_id
        };
        Ok(RoutinePromptAccepted {
            action_id,
            queued: true,
        })
    }
    async fn status(
        &self,
        command: RoutineSessionAction,
    ) -> std::result::Result<RoutineActionStatus, RoutineSessionError> {
        self.reads.lock().unwrap().push((Instant::now(), command));
        if self.stall_status {
            std::future::pending::<()>().await;
        }
        self.statuses
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or(Ok(RoutineActionStatus::Pending(
                RoutinePendingReason::Running,
            )))
    }
    async fn cancel(
        &self,
        command: RoutineSessionAction,
    ) -> std::result::Result<(), RoutineSessionError> {
        self.stops.lock().unwrap().push(command);
        self.cancel_error.map_or(Ok(()), Err)
    }
}

fn action() -> ScheduledAction {
    ScheduledAction {
        id: Some(generate_uuid_v7()),
        owner: Owner::User(MacroUserIdStr::parse_from_str(USER).unwrap()),
        name: "routine".into(),
        trigger: serde_json::from_value(
            json!({"type":"cron", "schedule":"0 0 * * * *", "timezone":"UTC"}),
        )
        .unwrap(),
        kind: ActionKind::Agent,
        task: json!({"agent":{"bot_id":generate_uuid_v7()}, "model":"runtime/model", "prompt":"Keep these instructions", "user_prompt":"Do this task"}),
        enabled: true,
        next_run_at: Some(Utc::now()),
        claimed: None,
        configuration_revision: ConfigurationRevision::INITIAL,
        event_activated_at: None,
        created_at: Utc::now(),
        updated_at: Utc::now(),
        run_visibility: RunVisibility::Unlisted,
        template_id: None,
        appearance: model_entity::EntityAppearance::default(),
        suggestion_id: None,
        description: String::new(),
        sub_routine: None,
    }
}

fn runner(sessions: Sessions) -> TargetRunner<Sessions> {
    TargetRunner::new(Arc::new(sessions))
}

/// What the executor runs: the program runner, handing agent steps to the
/// target runner under test.
type Program = ProgramRunner<TargetRunner<Sessions>, program::Content>;

fn program_runner(sessions: Sessions) -> (Arc<Sessions>, Arc<Program>) {
    let sessions = Arc::new(sessions);
    let runner = ProgramRunner::new(
        Arc::new(TargetRunner::new(Arc::clone(&sessions))),
        Arc::new(program::Content(Ok(json!({})), None)),
    );
    (sessions, Arc::new(runner))
}

fn owner() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(USER).unwrap()
}

/// The routine's only step: its agent.
fn step(action: &ScheduledAction) -> AgentStep {
    RoutineProgram::from_task(&action.task)
        .unwrap()
        .agent_steps()[0]
        .clone()
}

const PROMPT: &str = "Routine instructions\nDo this task";

fn assert_identity(
    identity: &RoutineSessionAction,
    action: &ScheduledAction,
    handle: &ExecutionHandle,
) {
    assert_eq!(&identity.owner, action.owner_user().unwrap());
    assert_eq!(identity.session_id.as_uuid(), handle.session_id);
    assert_eq!(identity.action_id.as_uuid(), handle.action_id);
    assert_eq!(
        serde_json::to_value(identity.bot_id).unwrap(),
        action
            .task
            .get("agent")
            .filter(|agent| !agent.is_null())
            .map(|agent| agent["bot_id"].clone())
            .unwrap_or_else(|| json!(bot_id::MACRO_NEW_BOT_ID))
    );
}

#[tokio::test]
async fn model_targets_use_macro_sessions_with_the_selected_model() {
    {
        let runner = runner(Sessions {
            statuses: Mutex::new([Ok(RoutineActionStatus::Succeeded)].into()),
            ..Default::default()
        });
        let mut action = action();
        action.task.as_object_mut().unwrap().remove("agent");
        action.run_visibility = RunVisibility::Listed;
        let mut handle = ExecutionHandle::default();
        runner
            .prepare(&action, &step(&action), &[], &mut handle)
            .await
            .unwrap();
        let context = TriggerContext::Routine(trigger_context::RoutineContext {
            routine_id: action.id.unwrap(),
            name: action.name.clone(),
            owner: trigger_context::ContextPerson {
                id: USER.into(),
                name: "routine@macro.com".into(),
                email: Some("routine@macro.com".into()),
            },
            instructions: "Do this task".into(),
            triggers: Vec::new(),
            firing: trigger_context::RoutineFiring::Manual {
                requested_at: Utc::now(),
            },
        });
        runner
            .run(&owner(), &handle, PROMPT.into(), Some(context.clone()))
            .await
            .unwrap();
        runner.cancel(&owner(), &handle).await.unwrap();

        let preparations = runner.sessions.preparations.lock().unwrap();
        assert_eq!(preparations.len(), 1);
        assert_eq!(preparations[0].selection.bot_id, bot_id::MACRO_NEW_BOT_ID);
        assert_eq!(
            preparations[0].selection.model.as_deref(),
            Some("runtime/model")
        );
        assert_eq!(
            &preparations[0].selection.owner,
            action.owner_user().unwrap()
        );
        assert_eq!(preparations[0].session_id.as_uuid(), handle.session_id);
        // The session records that a routine started it, and is listed the
        // way the routine says.
        assert_eq!(preparations[0].source, SessionSource::Routine);
        assert_eq!(preparations[0].visibility, SessionVisibility::Listed);

        let prompts = runner.sessions.prompts.lock().unwrap();
        assert_eq!(prompts.len(), 1);
        assert_eq!(prompts[0].prompt, PROMPT);
        assert_eq!(prompts[0].context, Some(context));
        let identity = &prompts[0].action;
        assert_eq!(identity.bot_id, bot_id::MACRO_NEW_BOT_ID);
        assert_eq!(identity.session_id.as_uuid(), handle.session_id);
        assert_eq!(identity.action_id.as_uuid(), handle.action_id);
        assert_eq!(&identity.owner, action.owner_user().unwrap());
        assert_identity(
            &runner.sessions.reads.lock().unwrap()[0].1,
            &action,
            &handle,
        );
        assert_identity(&runner.sessions.stops.lock().unwrap()[0], &action, &handle);
        let resource = handle.resource.unwrap();
        assert_eq!(resource.resource_type, ExecutionResourceType::Agent);
        assert_eq!(resource.id, handle.session_id.to_string());
    }
}

#[tokio::test(start_paused = true)]
async fn fast_completion_keeps_owner_override_and_ids_in_one_prompt() {
    let runner = runner(Sessions {
        statuses: Mutex::new([Ok(RoutineActionStatus::Succeeded)].into()),
        ..Default::default()
    });
    let action = action();
    let mut handle = ExecutionHandle::default();
    runner
        .prepare(&action, &step(&action), &[], &mut handle)
        .await
        .unwrap();
    let start = Instant::now();
    runner
        .run(&owner(), &handle, PROMPT.into(), None)
        .await
        .unwrap();
    assert_eq!(Instant::now(), start);
    let preparations = runner.sessions.preparations.lock().unwrap();
    assert_eq!(preparations.len(), 1);
    assert_eq!(
        preparations[0].selection.model.as_deref(),
        Some("runtime/model")
    );
    assert_eq!(
        &preparations[0].selection.owner,
        action.owner_user().unwrap()
    );
    let prompts = runner.sessions.prompts.lock().unwrap();
    assert_eq!(prompts.len(), 1);
    assert_identity(&prompts[0].action, &action, &handle);
    assert_eq!(prompts[0].prompt, PROMPT);
    assert_eq!(
        handle.resource.unwrap().resource_type,
        ExecutionResourceType::Agent
    );
    assert!(runner.sessions.stops.lock().unwrap().is_empty());
}

#[tokio::test]
async fn omitted_override_preserves_persona_default() {
    let runner = runner(Sessions::default());
    let mut action = action();
    action.task.as_object_mut().unwrap().remove("model");
    let mut handle = ExecutionHandle::default();
    runner
        .prepare(&action, &step(&action), &[], &mut handle)
        .await
        .unwrap();
    assert_eq!(
        runner.sessions.preparations.lock().unwrap()[0]
            .selection
            .model,
        None
    );
}

#[tokio::test(start_paused = true)]
async fn safe_reads_back_off_and_recover_without_replaying_prompt() {
    let runner = runner(Sessions {
        statuses: Mutex::new(
            [
                Err(RoutineSessionError::OperationFailed),
                Err(RoutineSessionError::RuntimeUnavailable),
                Ok(RoutineActionStatus::Pending(
                    RoutinePendingReason::Permission,
                )),
                Ok(RoutineActionStatus::Pending(
                    RoutinePendingReason::Elicitation,
                )),
                Ok(RoutineActionStatus::Pending(
                    RoutinePendingReason::Disconnected,
                )),
                Ok(RoutineActionStatus::Succeeded),
            ]
            .into(),
        ),
        ..Default::default()
    });
    let action = action();
    let mut handle = ExecutionHandle::default();
    runner
        .prepare(&action, &step(&action), &[], &mut handle)
        .await
        .unwrap();
    runner
        .run(&owner(), &handle, PROMPT.into(), None)
        .await
        .unwrap();
    let reads = runner.sessions.reads.lock().unwrap();
    let delays: Vec<_> = reads
        .windows(2)
        .map(|pair| (pair[1].0 - pair[0].0).as_secs())
        .collect();
    assert_eq!(delays, [1, 2, 4, 8, 10]);
    for (_, identity) in reads.iter() {
        assert_identity(identity, &action, &handle);
    }
    assert_eq!(runner.sessions.prompts.lock().unwrap().len(), 1);
}

#[tokio::test(start_paused = true)]
async fn repeated_status_failures_are_bounded() {
    let runner = runner(Sessions {
        statuses: Mutex::new(vec![Err(RoutineSessionError::OperationFailed); 10].into()),
        ..Default::default()
    });
    let action = action();
    let mut handle = ExecutionHandle::default();
    runner
        .prepare(&action, &step(&action), &[], &mut handle)
        .await
        .unwrap();
    let error = runner
        .run(&owner(), &handle, PROMPT.into(), None)
        .await
        .unwrap_err();
    assert_eq!(
        error.downcast_ref(),
        Some(&RoutineSessionError::OperationFailed)
    );
    assert_eq!(
        runner.sessions.reads.lock().unwrap().len(),
        usize::from(MAX_STATUS_FAILURES)
    );
    assert_eq!(runner.sessions.prompts.lock().unwrap().len(), 1);
}

#[tokio::test(start_paused = true)]
async fn stalled_status_reads_are_bounded_too() {
    let runner = runner(Sessions {
        stall_status: true,
        ..Default::default()
    });
    let action = action();
    let mut handle = ExecutionHandle::default();
    runner
        .prepare(&action, &step(&action), &[], &mut handle)
        .await
        .unwrap();
    assert!(
        runner
            .run(&owner(), &handle, PROMPT.into(), None)
            .await
            .is_err()
    );
    assert_eq!(
        runner.sessions.reads.lock().unwrap().len(),
        usize::from(MAX_STATUS_FAILURES)
    );
}

#[tokio::test]
async fn ambiguous_prompt_is_never_retried_and_keeps_resource_for_failed_history() {
    let runner = runner(Sessions {
        prompt_error: Some(RoutineSessionError::PromptDeliveryUnknown),
        ..Default::default()
    });
    let action = action();
    let mut handle = ExecutionHandle::default();
    runner
        .prepare(&action, &step(&action), &[], &mut handle)
        .await
        .unwrap();
    assert!(
        runner
            .run(&owner(), &handle, PROMPT.into(), None)
            .await
            .is_err()
    );
    runner.cancel(&owner(), &handle).await.unwrap();
    assert_eq!(runner.sessions.prompts.lock().unwrap().len(), 1);
    assert!(runner.sessions.reads.lock().unwrap().is_empty());
    assert_identity(&runner.sessions.stops.lock().unwrap()[0], &action, &handle);
    assert_eq!(handle.resource.unwrap().id, handle.session_id.to_string());
}

#[tokio::test]
async fn offline_byoa_and_rejected_overrides_never_fall_back() {
    for error in [
        RoutineSessionError::RuntimeUnavailable,
        RoutineSessionError::ModelMismatch,
        RoutineSessionError::Forbidden,
        RoutineSessionError::PersonaUnavailable,
    ] {
        let runner = runner(Sessions {
            prepare_error: Some(error),
            statuses: Mutex::new([Err(RoutineSessionError::OperationFailed)].into()),
            ..Default::default()
        });
        let action = action();
        let mut handle = ExecutionHandle::default();
        assert_eq!(
            runner
                .prepare(&action, &step(&action), &[], &mut handle)
                .await
                .unwrap_err()
                .downcast_ref(),
            Some(&error)
        );
        assert_eq!(
            handle.resource.is_some(),
            error == RoutineSessionError::ModelMismatch
        );
        runner.cancel(&owner(), &handle).await.unwrap();
        assert_identity(&runner.sessions.stops.lock().unwrap()[0], &action, &handle);
        assert!(runner.sessions.prompts.lock().unwrap().is_empty());
        assert_eq!(runner.sessions.preparations.lock().unwrap().len(), 1);
    }
}

/// A run whose agent's machine never answered has no session: stopping it
/// finds nothing, and that is not a failure. Any other refusal still is.
#[tokio::test]
async fn stopping_a_session_preparation_never_made_succeeds() {
    for (cancel_error, succeeds) in [
        (RoutineSessionError::SessionNotFound, true),
        (RoutineSessionError::OperationFailed, false),
    ] {
        let runner = runner(Sessions {
            prepare_error: Some(RoutineSessionError::RuntimeUnavailable),
            statuses: Mutex::new([Err(RoutineSessionError::SessionNotFound)].into()),
            cancel_error: Some(cancel_error),
            ..Default::default()
        });
        let action = action();
        let mut handle = ExecutionHandle::default();
        assert!(
            runner
                .prepare(&action, &step(&action), &[], &mut handle)
                .await
                .is_err()
        );
        assert!(handle.resource.is_none());
        assert_eq!(runner.cancel(&owner(), &handle).await.is_ok(), succeeds);
        assert_identity(&runner.sessions.stops.lock().unwrap()[0], &action, &handle);
    }
}

#[tokio::test]
async fn ambiguous_prepare_can_establish_resource_with_safe_read_but_never_prompts() {
    let runner = runner(Sessions {
        prepare_error: Some(RoutineSessionError::OperationFailed),
        ..Default::default()
    });
    let action = action();
    let mut handle = ExecutionHandle::default();
    assert!(
        runner
            .prepare(&action, &step(&action), &[], &mut handle)
            .await
            .is_err()
    );
    assert_eq!(handle.resource.unwrap().id, handle.session_id.to_string());
    assert_eq!(runner.sessions.reads.lock().unwrap().len(), 1);
    assert!(runner.sessions.prompts.lock().unwrap().is_empty());
}

#[tokio::test]
async fn mismatched_session_or_action_never_reports_success() {
    let action = action();
    for wrong_session in [true, false] {
        let runner = runner(Sessions {
            wrong_session,
            wrong_action: !wrong_session,
            ..Default::default()
        });
        let mut handle = ExecutionHandle::default();
        let prepared = runner
            .prepare(&action, &step(&action), &[], &mut handle)
            .await;
        if wrong_session {
            assert!(prepared.is_err());
            assert!(handle.resource.is_none());
            assert!(runner.sessions.prompts.lock().unwrap().is_empty());
        } else {
            prepared.unwrap();
            assert!(
                runner
                    .run(&owner(), &handle, PROMPT.into(), None)
                    .await
                    .is_err()
            );
        }
        assert!(runner.sessions.reads.lock().unwrap().is_empty());
    }
}

#[tokio::test]
async fn all_terminal_failures_and_authorization_errors_fail_without_retry() {
    let statuses = [
        Ok(RoutineActionStatus::Failed(RoutineFailureReason::Cancelled)),
        Ok(RoutineActionStatus::Failed(RoutineFailureReason::Refusal)),
        Ok(RoutineActionStatus::Failed(RoutineFailureReason::MaxTokens)),
        Ok(RoutineActionStatus::Failed(
            RoutineFailureReason::MaxTurnRequests,
        )),
        Ok(RoutineActionStatus::Failed(
            RoutineFailureReason::RuntimeError,
        )),
        Ok(RoutineActionStatus::Failed(
            RoutineFailureReason::UnknownStopReason,
        )),
        Err(RoutineSessionError::Forbidden),
        Err(RoutineSessionError::SessionMismatch),
        // The session went away under the run: nothing to wait on.
        Err(RoutineSessionError::SessionNotFound),
    ];
    for status in statuses {
        let runner = runner(Sessions {
            statuses: Mutex::new([status].into()),
            ..Default::default()
        });
        let action = action();
        let mut handle = ExecutionHandle::default();
        runner
            .prepare(&action, &step(&action), &[], &mut handle)
            .await
            .unwrap();
        assert!(
            runner
                .run(&owner(), &handle, PROMPT.into(), None)
                .await
                .is_err()
        );
        assert_eq!(runner.sessions.reads.lock().unwrap().len(), 1);
    }
}

// Event execution never writes to the cron repository: the worker owns finalization.
struct UnusedRepo;
impl ScheduledActionRepo for UnusedRepo {
    async fn set_appearance(
        &self,
        _change: crate::domain::appearance::ChangeAppearance,
    ) -> Result<crate::domain::appearance::AppearanceSet> {
        anyhow::bail!("appearance writes are not supported by this execution-only adapter")
    }

    async fn create_action(
        &self,
        _: ScheduledAction,
        _: Option<crate::domain::routine_limit::RoutineLimit>,
    ) -> Result<ScheduledAction> {
        unimplemented!()
    }
    async fn get_owned_actions(&self, _: &MacroUserIdStr<'static>) -> Result<Vec<ScheduledAction>> {
        unimplemented!()
    }
    async fn get_actions_by_ids(&self, _: &[Uuid]) -> Result<Vec<ScheduledAction>> {
        unimplemented!()
    }
    async fn get_action(&self, _: &Uuid) -> Result<Option<ScheduledAction>> {
        unimplemented!()
    }
    async fn get_next_unclaimed_actions(&self, _: i64) -> Result<Vec<ScheduledAction>> {
        unimplemented!()
    }
    async fn update_action(
        &self,
        _: ScheduledAction,
        _: Option<crate::domain::routine_limit::RoutineLimit>,
        _: Option<Uuid>,
    ) -> Result<ScheduledAction> {
        unimplemented!()
    }
    async fn delete_action(&self, _: &Uuid) -> Result<()> {
        unimplemented!()
    }
    async fn claim_action(
        &self,
        _: &Uuid,
        _: ConfigurationRevision,
        _expected_next_run_at: Option<chrono::DateTime<chrono::Utc>>,
    ) -> Result<ClaimToken> {
        unimplemented!()
    }
    async fn release_action(&self, _: &Uuid, _: ClaimToken) -> Result<()> {
        unimplemented!()
    }
    async fn create_execution_record(&self, _: ActionExecutionRecord) -> Result<()> {
        unimplemented!()
    }
    async fn get_execution_records(&self, _: &Uuid) -> Result<Vec<ActionExecutionRecord>> {
        unimplemented!()
    }
    async fn last_runs(
        &self,
        _: &[Uuid],
    ) -> Result<std::collections::HashMap<Uuid, ActionExecutionRecord>> {
        unimplemented!()
    }
    async fn update_next_run_at(&self, _: &Uuid) -> Result<()> {
        unimplemented!()
    }
    async fn update_last_executed(&self, _: &Uuid, _: chrono::DateTime<Utc>) -> Result<()> {
        unimplemented!()
    }
}

#[derive(Default)]
struct Live(Mutex<Vec<ScheduledActionUpdate>>);
impl ScheduledActionLiveUpdate for Live {
    async fn publish_update(&self, update: ScheduledActionUpdate) {
        self.0.lock().unwrap().push(update);
    }
}

fn event_run() -> ClaimedEventRun {
    let mut action = action();
    action.trigger = serde_json::from_value(json!({
        "type":"events", "filters":[{"events":["document.updated"]}],
    }))
    .unwrap();
    let event: EventReference = serde_json::from_value(json!({
        "event_id":generate_uuid_v7(), "event_name":"document.updated",
        "entity_id":generate_uuid_v7(), "message_id":null,
    }))
    .unwrap();
    ClaimedEventRun {
        run: AuthorizedEventRun {
            access: EventAccessCapability::Document(
                EntityAccessReceipt::<ViewAccessLevel>::dangerously_assert_authenticated_user(
                    MacroUserIdStr::parse_from_str(USER).unwrap(),
                    &event.entity_id().unwrap().to_string(),
                    EntityType::Document,
                ),
            ),
            pending: PendingEventRun {
                action_id: action.id.unwrap(),
                revision: action.configuration_revision,
                event,
                admitted_at: Utc::now(),
                traceparent: None,
            },
        },
        action,
        token: ClaimToken::generate(),
        started_at: Utc::now(),
        deadline: Utc::now() + chrono::Duration::seconds(3),
    }
}

#[tokio::test(start_paused = true)]
async fn executor_deadline_stops_preallocated_session_even_during_preparation() {
    for stall_prepare in [true, false] {
        let (sessions, runner) = program_runner(Sessions {
            stall_prepare,
            stall_status: true,
            ..Default::default()
        });
        let live = Arc::new(Live::default());
        let executor = InProcessExecutor::new(
            Arc::new(UnusedRepo),
            runner,
            live.clone(),
            TaskTracker::new(),
            CancellationToken::new(),
        );
        let run = event_run();
        let result = executor.execute(&run, std::future::pending()).await;
        assert_eq!(result.outcome, EventRunOutcome::Failed);
        let record = result.record.unwrap();
        assert!(!record.is_success);
        let result: ExecutionResult = serde_json::from_value(record.result).unwrap();
        assert_eq!(result.resource.is_some(), !stall_prepare);
        let preparations = sessions.preparations.lock().unwrap();
        let stops = sessions.stops.lock().unwrap();
        assert_eq!(stops.len(), 1);
        assert_eq!(stops[0].session_id, preparations[0].session_id);
        assert_eq!(&stops[0].owner, run.action.owner_user().unwrap());
        if let Some(resource) = result.resource {
            assert_eq!(resource.resource_type, ExecutionResourceType::Agent);
            assert_eq!(resource.id, stops[0].session_id.to_string());
            let updates = live.0.lock().unwrap();
            assert!(matches!(
                &updates[..],
                [
                    ScheduledActionUpdate::Started { chat_id: None, .. },
                    ScheduledActionUpdate::Stopped {
                        chat_id: None,
                        is_success: false,
                        ..
                    },
                ]
            ));
        }
    }
}

#[tokio::test]
async fn executor_failed_model_prompt_keeps_session_history_and_stops_once() {
    let (sessions, runner) = program_runner(Sessions {
        prompt_error: Some(RoutineSessionError::PromptDeliveryUnknown),
        ..Default::default()
    });
    let executor = InProcessExecutor::new(
        Arc::new(UnusedRepo),
        runner,
        Arc::new(Live::default()),
        TaskTracker::new(),
        CancellationToken::new(),
    );
    let mut run = event_run();
    run.action.task.as_object_mut().unwrap().remove("agent");
    let result = executor.execute(&run, std::future::pending()).await;
    assert_eq!(result.outcome, EventRunOutcome::Failed);
    let record = result.record.unwrap();
    let metadata: ExecutionResult = serde_json::from_value(record.result).unwrap();
    let resource = metadata.resource.unwrap();
    assert_eq!(resource.resource_type, ExecutionResourceType::Agent);
    assert_eq!(record.resource_id, Some(resource.id));
    assert_eq!(sessions.prompts.lock().unwrap().len(), 1);
    assert_eq!(sessions.stops.lock().unwrap().len(), 1);
    assert_eq!(
        sessions.stops.lock().unwrap()[0].bot_id,
        bot_id::MACRO_NEW_BOT_ID
    );
}

#[tokio::test]
async fn executor_failed_prompt_finalizes_agent_history_and_stops_once() {
    use ai_billing::{AiAdmissionError, DenyReason};
    for error in [
        RoutineSessionError::PromptDeliveryUnknown,
        RoutineSessionError::Admission(AiAdmissionError::Denied(DenyReason::AllowanceExhausted)),
        RoutineSessionError::Admission(AiAdmissionError::Unavailable),
    ] {
        let (sessions, runner) = program_runner(Sessions {
            prompt_error: Some(error),
            ..Default::default()
        });
        let live = Arc::new(Live::default());
        let executor = InProcessExecutor::new(
            Arc::new(UnusedRepo),
            runner,
            live.clone(),
            TaskTracker::new(),
            CancellationToken::new(),
        );
        let result = executor.execute(&event_run(), std::future::pending()).await;
        assert_eq!(result.outcome, EventRunOutcome::Failed);
        let record = result.record.unwrap();
        let metadata: ExecutionResult = serde_json::from_value(record.result).unwrap();
        let resource = metadata.resource.unwrap();
        assert_eq!(resource.resource_type, ExecutionResourceType::Agent);
        assert_eq!(record.resource_id, Some(resource.id));
        assert_eq!(metadata.error, Some(error.to_string()));
        assert_eq!(
            serde_json::to_value(&metadata.steps).unwrap(),
            json!([{ "path": "0", "kind": "agent", "error": error.to_string() }])
        );
        assert_eq!(sessions.prompts.lock().unwrap().len(), 1);
        assert_eq!(sessions.stops.lock().unwrap().len(), 1);
        assert!(matches!(
            live.0.lock().unwrap().as_slice(),
            [
                ScheduledActionUpdate::Started { .. },
                ScheduledActionUpdate::Stopped {
                    is_success: false,
                    ..
                },
            ]
        ));
    }
}

#[tokio::test]
async fn invalid_targets_and_non_user_owners_never_reach_sessions() {
    let (sessions, runner) = program_runner(Sessions::default());
    let mut action = action();
    action.owner = Owner::Team(generate_uuid_v7());
    assert!(
        runner
            .prepare(&action, &mut ExecutionHandle::default())
            .await
            .is_err()
    );
    action.owner = Owner::User(MacroUserIdStr::parse_from_str(USER).unwrap());
    for value in [
        json!({}),
        json!({"model":" ", "prompt":"", "user_prompt":""}),
    ] {
        action.task = value;
        assert!(
            runner
                .prepare(&action, &mut ExecutionHandle::default())
                .await
                .is_err()
        );
    }
    assert!(sessions.preparations.lock().unwrap().is_empty());
}

#[tokio::test]
async fn preparation_carries_the_routine_apps_and_fails_when_one_is_disconnected() {
    let apps = [bots::domain::models::AgentMcpServer {
        app_slug: "linear".into(),
        server_name: "Linear".into(),
    }];
    let connected = runner(Sessions::default());
    let action = action();
    let mut handle = ExecutionHandle::default();
    connected
        .prepare(&action, &step(&action), &apps, &mut handle)
        .await
        .unwrap();
    assert_eq!(
        connected.sessions.preparations.lock().unwrap()[0]
            .selection
            .mcp_servers,
        apps
    );

    let disconnected = runner(Sessions {
        prepare_error: Some(RoutineSessionError::AppNotConnected),
        ..Default::default()
    });
    let mut handle = ExecutionHandle::default();
    let error = disconnected
        .prepare(&action, &step(&action), &apps, &mut handle)
        .await
        .unwrap_err();
    assert_eq!(
        error.downcast_ref(),
        Some(&RoutineAppsError::NotConnected(vec!["Linear".into()]))
    );
    assert!(handle.resource.is_none());
}

#[tokio::test]
async fn a_run_refused_over_its_apps_says_which_apps_to_fix() {
    let mut action = action();
    action.task["mcp_servers"] = json!([
        {"app_slug": "github", "server_name": "GitHub"},
        {"app_slug": "slack", "server_name": "Slack"},
        {"app_slug": "slack_v2", "server_name": "Slack"},
    ]);
    for (refusal, expected) in [
        (
            RoutineSessionError::AppNotConnected,
            RoutineAppsError::NotConnected(vec!["GitHub".into(), "Slack".into()]),
        ),
        (
            RoutineSessionError::AppsUnsupported,
            RoutineAppsError::Unsupported(vec!["GitHub".into(), "Slack".into()]),
        ),
    ] {
        let (_, runner) = program_runner(Sessions {
            prepare_error: Some(refusal),
            ..Default::default()
        });
        let error = runner
            .prepare(&action, &mut ExecutionHandle::default())
            .await
            .unwrap_err();
        assert_eq!(error.downcast_ref(), Some(&expected));
        // What the run's history shows.
        let message = error.to_string();
        assert!(
            message.contains("GitHub and Slack"),
            "{message} names the apps"
        );
    }
}

#[tokio::test]
async fn a_program_hands_its_apps_to_the_agent_it_opens_up_front() {
    let (sessions, runner) = program_runner(Sessions::default());
    let mut action = action();
    action.task["mcp_servers"] = json!([{"app_slug": "linear", "server_name": "Linear"}]);
    runner
        .prepare(&action, &mut ExecutionHandle::default())
        .await
        .unwrap();
    assert_eq!(
        sessions.preparations.lock().unwrap()[0]
            .selection
            .mcp_servers,
        vec![bots::domain::models::AgentMcpServer {
            app_slug: "linear".into(),
            server_name: "Linear".into(),
        }]
    );
}
