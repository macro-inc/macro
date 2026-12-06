use super::*;
use crate::domain::error::Result as SessionResult;
use crate::domain::model::{
    AgentMcpServer, AgentMcpServers, ReplicaId, SandboxSize, SessionSource, SessionVisibility,
};
use crate::domain::ports::{
    AcceptedControl, BotFacts, ManagedAgentProfile, NoOpAgentSessionNameGenerator, NoOpRealtime,
    NoOpTurnObserver, NoopLifecyclePublisher, OpenExternalAgentSession, QueuedControl,
};
use crate::domain::service::AgentSessionServiceImpl;
use crate::testing::{InMemoryAgentSessionRepo, test_agent_session};
use agent_fold::domain::service::FoldedMessageService;
use agent_runtime_protocol::domain::schema::v0::ToRuntimeMessage;
use bots::domain::models::BotId;
use macro_user_id::user_id::MacroUserIdStr;
use macro_uuid::Uuid;
use shared_entity_registry::OwnedPurgeOutcome;
use std::sync::{Arc, Mutex};

#[test]
#[cfg(feature = "admission")]
fn definitive_admission_failures_survive_routine_preparation_and_prompt_mapping() {
    use ai_billing::{AiAdmissionError, DenyReason};
    for error in [
        AiAdmissionError::Denied(DenyReason::AllowanceExhausted),
        AiAdmissionError::Denied(DenyReason::OverageLimitReached),
        AiAdmissionError::Denied(DenyReason::OveragePaymentFailed),
        AiAdmissionError::Unavailable,
    ] {
        let expected = RoutineSessionError::Admission(error);
        assert_eq!(session_error(AgentSessionError::Admission(error)), expected);
        assert_eq!(prompt_error(AgentSessionError::Admission(error)), expected);
        let wire = serde_json::to_vec(&expected).unwrap();
        assert_eq!(
            serde_json::from_slice::<RoutineSessionError>(&wire).unwrap(),
            expected
        );
    }
}

/// The persona directory, and how long its lookup takes.
#[derive(Clone)]
struct Directory(
    Arc<Mutex<Option<BotFacts>>>,
    Arc<Mutex<std::time::Duration>>,
);

impl BotDirectory for Directory {
    async fn bot_facts(&self, _: BotId) -> SessionResult<Option<BotFacts>> {
        let delay = *self.1.lock().unwrap();
        tokio::time::sleep(delay).await;
        Ok(self.0.lock().unwrap().clone())
    }
    async fn user_has_team(&self, _: MacroUserIdStr<'static>, _: Uuid) -> SessionResult<bool> {
        Ok(false)
    }
    async fn user_shares_channel_with_bot(
        &self,
        _: MacroUserIdStr<'static>,
        _: BotId,
    ) -> SessionResult<bool> {
        Ok(false)
    }
}

#[derive(Clone, Default)]
struct Openings {
    managed: Arc<Mutex<Vec<OpenManagedSession>>>,
    external: Arc<Mutex<Vec<RequestedExternalSession>>>,
    response: Arc<Mutex<Option<AgentSession>>>,
    /// How long the sandbox or the runtime takes to answer.
    answer_after: Arc<Mutex<std::time::Duration>>,
}

impl SessionOpener for Openings {
    async fn warm_session(
        &self,
        _owner: model_owner::Owner,
        _id: AgentSessionId,
    ) -> crate::domain::error::Result<Option<crate::domain::model::AgentSession>> {
        Ok(None)
    }

    async fn open_managed_session(
        &self,
        request: OpenManagedSession,
    ) -> SessionResult<AgentSession> {
        self.managed.lock().unwrap().push(request);
        let delay = *self.answer_after.lock().unwrap();
        tokio::time::sleep(delay).await;
        Ok(self.response.lock().unwrap().clone().unwrap())
    }
    async fn open_external_session(
        &self,
        _: OpenExternalAgentSession,
    ) -> SessionResult<AgentSession> {
        panic!("external sessions must go through their requester")
    }
    async fn find_thread_session(
        &self,
        _: Uuid,
        _: BotId,
    ) -> SessionResult<Option<AgentSessionId>> {
        panic!("routine has no originating thread")
    }
}

impl ExternalSessionRequester for Openings {
    async fn request(&self, request: RequestedExternalSession) -> SessionResult<AgentSession> {
        self.external.lock().unwrap().push(request);
        let delay = *self.answer_after.lock().unwrap();
        tokio::time::sleep(delay).await;
        self.response
            .lock()
            .unwrap()
            .clone()
            .ok_or(AgentSessionError::RuntimeUnavailable("offline"))
    }
}

#[derive(Clone, Default)]
struct Controls {
    events: Arc<Mutex<Vec<ControlEvent>>>,
    fail: Arc<Mutex<bool>>,
    queued: Arc<Mutex<Vec<QueuedControl>>>,
}

impl AgentSessionNotificationRecipient for Controls {
    async fn control_event(
        &self,
        _: AgentSessionId,
        event: ControlEvent,
    ) -> SessionResult<AcceptedControl> {
        let action_id = event.action_id.unwrap();
        self.events.lock().unwrap().push(event);
        if *self.fail.lock().unwrap() {
            return Err(AgentSessionError::RuntimeUnavailable("ambiguous failure"));
        }
        Ok(AcceptedControl {
            action_id,
            disposition: ControlDisposition::Sent,
        })
    }
    async fn queued_controls(&self, _: AgentSessionId) -> SessionResult<Vec<QueuedControl>> {
        Ok(self.queued.lock().unwrap().clone())
    }
    async fn delete_user_sessions(&self, _: MacroUserIdStr<'static>) -> SessionResult<()> {
        panic!("not a routine capability")
    }
    async fn session_deleted(&self, _: AgentSessionId) -> SessionResult<()> {
        panic!("not a routine capability")
    }
    async fn purge_owned_session(
        &self,
        _: AgentSessionId,
        _: &Owner,
    ) -> SessionResult<OwnedPurgeOutcome> {
        panic!("not a routine capability")
    }
    async fn edit_queued_control(
        &self,
        _: AgentSessionId,
        _: AgentActionId,
        _: String,
        _: Option<MacroUserIdStr<'static>>,
        _: crate::domain::model::PrompterKind,
    ) -> SessionResult<()> {
        panic!("not a routine capability")
    }
    async fn remove_queued_control(
        &self,
        _: AgentSessionId,
        _: AgentActionId,
        _: Option<MacroUserIdStr<'static>>,
    ) -> SessionResult<()> {
        panic!("not a routine capability")
    }
    async fn steer_queued_control(
        &self,
        _: AgentSessionId,
        _: AgentActionId,
        _: Option<MacroUserIdStr<'static>>,
    ) -> SessionResult<()> {
        panic!("not a routine capability")
    }
    async fn set_sandbox_size(&self, _: AgentSessionId, _: SandboxSize) -> SessionResult<()> {
        panic!("not a routine capability")
    }
    async fn session_harness(
        &self,
        _: AgentSessionId,
    ) -> SessionResult<Option<harness_id::HarnessId>> {
        panic!("routine preserves runtime binding")
    }
}

#[derive(Clone, Default)]
struct Apps(Arc<Mutex<Vec<String>>>);

impl ConnectedApps for Apps {
    async fn all_connected(
        &self,
        _: &MacroUserIdStr<'static>,
        apps: &[&str],
    ) -> anyhow::Result<bool> {
        let connected = self.0.lock().unwrap();
        Ok(apps
            .iter()
            .all(|app| connected.iter().any(|held| held == app)))
    }
}

type Sessions = AgentSessionServiceImpl<
    InMemoryAgentSessionRepo,
    FoldedMessageService<InMemoryAgentSessionRepo>,
    NoOpRealtime,
>;
type Service = RoutineSessionsService<Directory, Openings, Openings, Sessions, Controls, Apps>;

struct Fixture {
    service: Service,
    directory: Directory,
    apps: Apps,
    openings: Openings,
    controls: Controls,
    repo: InMemoryAgentSessionRepo,
    session: AgentSession,
}

impl Fixture {
    fn new(managed: bool) -> Self {
        let session = test_agent_session(AgentSessionId::new());
        let directory = Directory(
            Arc::new(Mutex::new(Some(BotFacts {
                has_agent: true,
                is_managed: managed,
                is_system: false,
                owner_user_id: Some(session.owner_user().unwrap().clone()),
                owner_team_id: None,
                harness_id: None,
                on_team_agent_computer: false,
                managed_profile: Some(ManagedAgentProfile {
                    model: "persona-default".into(),
                    harness: "persona-runtime".into(),
                    instructions: "Keep persona instructions".into(),
                    mcp_servers: AgentMcpServers::OwnerConnections,
                }),
                selected_channels: false,
            }))),
            Arc::default(),
        );
        let repo = InMemoryAgentSessionRepo::new();
        repo.insert_session(session.clone());
        let sessions = AgentSessionServiceImpl::new(
            repo.clone(),
            FoldedMessageService::new(repo.clone()),
            NoOpRealtime,
            NoOpAgentSessionNameGenerator,
            Arc::new(NoOpTurnObserver),
            Arc::new(NoopLifecyclePublisher),
            ReplicaId::mint(),
        );
        let openings = Openings::default();
        *openings.response.lock().unwrap() = Some(session.clone());
        let controls = Controls::default();
        let apps = Apps::default();
        let service = RoutineSessionsService::new(
            directory.clone(),
            openings.clone(),
            openings.clone(),
            sessions,
            controls.clone(),
            apps.clone(),
        );
        Self {
            service,
            directory,
            apps,
            openings,
            controls,
            repo,
            session,
        }
    }

    fn selection(&self) -> ValidateRoutineSession {
        ValidateRoutineSession {
            owner: self.session.owner_user().unwrap().clone(),
            bot_id: self.session.bot_id,
            model: None,
            mcp_servers: Vec::new(),
        }
    }

    fn prepare(&self) -> PrepareRoutineSession {
        PrepareRoutineSession {
            billing: Default::default(),
            instructions: None,
            origin: trigger_context::TriggerOrigin::Unknown,
            selection: self.selection(),
            session_id: self.session.id,
            source: SessionSource::Routine,
            visibility: SessionVisibility::Unlisted,
        }
    }

    fn action(&self) -> RoutineSessionAction {
        RoutineSessionAction {
            owner: self.session.owner_user().unwrap().clone(),
            bot_id: self.session.bot_id,
            session_id: self.session.id,
            action_id: AgentActionId::mint(),
        }
    }
}

#[tokio::test]
async fn managed_preparation_preserves_persona_and_applies_override_without_prompting() {
    let fx = Fixture::new(true);
    let mut command = fx.prepare();
    command.selection.model = Some(fx.session.model.clone());
    let prepared = fx.service.prepare(command).await.unwrap();
    assert_eq!(prepared.session_id, fx.session.id);
    let requests = fx.openings.managed.lock().unwrap();
    let request = &requests[0];
    assert_eq!(request.id, Some(fx.session.id));
    assert_eq!(request.owner, fx.session.owner_id);
    assert_eq!(request.model.as_deref(), Some(fx.session.model.as_str()));
    assert!(request.prompt.is_none());
    assert!(request.instructions.is_none());
    assert!(request.repo_url.is_none() && request.repo_branch.is_none());
    assert_eq!(request.source, SessionSource::Routine);
    let persona = request.profile.as_ref().unwrap();
    assert_eq!(persona.bot_id, fx.session.bot_id);
    let profile = persona.profile.as_ref().unwrap();
    assert_eq!(profile.model, "persona-default");
    assert_eq!(profile.instructions, "Keep persona instructions");
    assert_eq!(profile.harness, "persona-runtime");
    assert_eq!(profile.mcp_servers, AgentMcpServers::OwnerConnections);
    assert!(fx.openings.external.lock().unwrap().is_empty());
    assert!(fx.controls.events.lock().unwrap().is_empty());
}

/// The opener's instructions are the session's, kept for its whole life.
#[tokio::test]
async fn managed_preparation_opens_the_session_with_the_openers_instructions() {
    let fx = Fixture::new(true);
    let mut command = fx.prepare();
    command.instructions = Some("Draft routines".to_owned());
    fx.service.prepare(command).await.unwrap();
    let requests = fx.openings.managed.lock().unwrap();
    assert_eq!(requests[0].instructions.as_deref(), Some("Draft routines"));
}

#[tokio::test(start_paused = true)]
async fn external_preparation_uses_requested_identity_and_model() {
    for override_model in [None, Some("override-model".to_owned())] {
        let fx = Fixture::new(false);
        let started = tokio::time::Instant::now();
        let mut command = fx.prepare();
        command.selection.model = override_model.clone();
        if let Some(model) = &override_model {
            fx.openings.response.lock().unwrap().as_mut().unwrap().model = model.clone();
        }
        fx.service.prepare(command).await.unwrap();
        let requests = fx.openings.external.lock().unwrap();
        assert_eq!(
            requests.as_slice(),
            &[RequestedExternalSession {
                origin: trigger_context::TriggerOrigin::Unknown,
                repo_url: None,
                session_id: fx.session.id,
                bot_id: fx.session.bot_id,
                owner: fx.session.owner_user().unwrap().clone(),
                model: override_model,
                source: SessionSource::Routine,
                visibility: SessionVisibility::Unlisted,
                answer_by: started + crate::domain::routines::ROUTINE_PREPARE_BUDGET,
                offline: crate::domain::ports::OfflineRuntime::Refuse,
            }]
        );
        assert!(fx.openings.managed.lock().unwrap().is_empty());
        assert!(fx.controls.events.lock().unwrap().is_empty());
    }
}

/// Only a routine's run is refused at once on an offline machine and held
/// to the routine route's deadline: an agent's dispatch or a draft has
/// someone waiting, and waits as the composer does.
#[tokio::test(start_paused = true)]
async fn only_a_routine_run_refuses_an_offline_machine() {
    for (source, answer_within, offline) in [
        (
            SessionSource::Routine,
            crate::domain::routines::ROUTINE_PREPARE_BUDGET,
            crate::domain::ports::OfflineRuntime::Refuse,
        ),
        (
            SessionSource::Agent,
            crate::domain::ports::RUNTIME_ANSWER_TIMEOUT,
            crate::domain::ports::OfflineRuntime::Ask,
        ),
        (
            SessionSource::User,
            crate::domain::ports::RUNTIME_ANSWER_TIMEOUT,
            crate::domain::ports::OfflineRuntime::Ask,
        ),
    ] {
        let fx = Fixture::new(false);
        let started = tokio::time::Instant::now();
        let mut command = fx.prepare();
        command.source = source;
        // The fake runtime answers with the routine's session; only the
        // request matters here.
        let _ = fx.service.prepare(command).await;
        let requests = fx.openings.external.lock().unwrap();
        assert_eq!(
            (requests[0].answer_by, requests[0].offline),
            (started + answer_within, offline),
            "{source:?}"
        );
    }
}

/// A routine's run has one budget from the moment preparing starts: a slow
/// persona lookup leaves the runtime less time, never more than the route.
/// The runtime is handed the run's own deadline, the very instant that cuts
/// the run off, so the requester's refusal lands on the same timer tick.
#[tokio::test(start_paused = true)]
async fn a_slow_lookup_comes_out_of_a_routine_runs_budget() {
    let fx = Fixture::new(false);
    *fx.directory.1.lock().unwrap() = std::time::Duration::from_secs(10);
    let started = tokio::time::Instant::now();
    fx.service.prepare(fx.prepare()).await.unwrap();
    assert_eq!(
        fx.openings.external.lock().unwrap()[0].answer_by,
        started + crate::domain::routines::ROUTINE_PREPARE_BUDGET
    );
}

/// Past the budget the run fails as uncertain, before the route cuts the
/// scheduler off: in the lookup, or while a late answer is being claimed.
#[tokio::test(start_paused = true)]
async fn a_routine_run_fails_at_its_budget_wherever_the_time_went() {
    let slow = std::time::Duration::from_secs(60);
    for lookup_is_slow in [true, false] {
        let fx = Fixture::new(false);
        if lookup_is_slow {
            *fx.directory.1.lock().unwrap() = slow;
        } else {
            *fx.openings.answer_after.lock().unwrap() = slow;
        }
        let started = tokio::time::Instant::now();
        assert_eq!(
            fx.service.prepare(fx.prepare()).await.unwrap_err(),
            RoutineSessionError::OperationFailed,
            "slow lookup: {lookup_is_slow}"
        );
        assert_eq!(
            started.elapsed(),
            crate::domain::routines::ROUTINE_PREPARE_BUDGET
        );
        assert_eq!(
            fx.openings.external.lock().unwrap().is_empty(),
            lookup_is_slow
        );
    }
}

/// The budget is a routine's alone and for an external runtime: a managed
/// sandbox may take longer to start, and anyone else waits as before.
#[tokio::test(start_paused = true)]
async fn only_a_routine_runs_own_runtime_is_held_to_the_budget() {
    let slow = crate::domain::routines::ROUTINE_PREPARE_BUDGET + std::time::Duration::from_secs(2);
    for (managed, source) in [
        (true, SessionSource::Routine),
        (false, SessionSource::Agent),
        (false, SessionSource::User),
    ] {
        let fx = Fixture::new(managed);
        *fx.openings.answer_after.lock().unwrap() = slow;
        let mut command = fx.prepare();
        command.source = source;
        fx.service
            .prepare(command)
            .await
            .unwrap_or_else(|error| panic!("{managed} {source:?}: {error:?}"));
    }
}

#[tokio::test]
async fn validation_does_not_open_runtime_and_preparation_reauthorizes() {
    for managed in [true, false] {
        let fx = Fixture::new(managed);
        assert_eq!(
            fx.service.validate(fx.selection()).await.unwrap(),
            ValidatedRoutineSession { managed }
        );
        assert!(fx.openings.managed.lock().unwrap().is_empty());
        assert!(fx.openings.external.lock().unwrap().is_empty());
        fx.directory
            .0
            .lock()
            .unwrap()
            .as_mut()
            .unwrap()
            .owner_user_id = Some(other_owner());
        assert_eq!(
            fx.service.prepare(fx.prepare()).await.unwrap_err(),
            RoutineSessionError::Forbidden
        );
        *fx.directory.0.lock().unwrap() = None;
        assert_eq!(
            fx.service.prepare(fx.prepare()).await.unwrap_err(),
            RoutineSessionError::PersonaUnavailable
        );
    }
}

fn other_owner() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from_email("other@example.com").unwrap()
}

#[tokio::test]
async fn rejects_non_agents_blank_models_and_non_v7_execution_ids() {
    let fx = Fixture::new(true);
    let mut selection = fx.selection();
    selection.model = Some(" \t".into());
    assert_eq!(
        fx.service.validate(selection).await.unwrap_err(),
        RoutineSessionError::InvalidCommand
    );
    let mut command = fx.prepare();
    command.session_id = AgentSessionId::new_from_uuid(Uuid::nil());
    assert_eq!(
        fx.service.prepare(command).await.unwrap_err(),
        RoutineSessionError::InvalidCommand
    );
    let mut action = fx.action();
    action.action_id = AgentActionId::from_uuid(Uuid::nil());
    assert_eq!(
        fx.service.status(action).await.unwrap_err(),
        RoutineSessionError::InvalidCommand
    );
    fx.directory.0.lock().unwrap().as_mut().unwrap().has_agent = false;
    assert_eq!(
        fx.service.validate(fx.selection()).await.unwrap_err(),
        RoutineSessionError::PersonaUnavailable
    );
}

#[tokio::test]
async fn rejects_mismatched_external_owner_bot_session_and_model() {
    for field in ["owner", "bot", "session", "model"] {
        let fx = Fixture::new(false);
        let mut response = fx.session.clone();
        match field {
            "owner" => response.owner_id = Owner::User(other_owner()),
            "bot" => response.bot_id = BotId::new_from_uuid(macro_uuid::generate_uuid_v7()),
            "session" => response.id = AgentSessionId::new(),
            "model" => response.model = "wrong-model".into(),
            _ => unreachable!(),
        }
        *fx.openings.response.lock().unwrap() = Some(response);
        let mut command = fx.prepare();
        command.selection.model = Some(fx.session.model.clone());
        let expected = if field == "model" {
            RoutineSessionError::ModelMismatch
        } else {
            RoutineSessionError::SessionMismatch
        };
        assert_eq!(fx.service.prepare(command).await.unwrap_err(), expected);
        assert!(fx.controls.events.lock().unwrap().is_empty());
    }
}

#[tokio::test]
async fn offline_external_agent_validates_but_cannot_prepare() {
    let fx = Fixture::new(false);
    *fx.openings.response.lock().unwrap() = None;
    fx.service.validate(fx.selection()).await.unwrap();
    assert_eq!(
        fx.service.prepare(fx.prepare()).await.unwrap_err(),
        RoutineSessionError::RuntimeUnavailable
    );
}

/// A run whose agent's machine never answered has no session, and the
/// scheduler still asks after it and stops it: it hears the session is not
/// there, not that the service failed.
#[tokio::test]
async fn a_session_preparation_never_made_is_not_found() {
    let fx = Fixture::new(false);
    let action = RoutineSessionAction {
        session_id: AgentSessionId::new(),
        ..fx.action()
    };
    assert_eq!(
        fx.service.status(action.clone()).await.unwrap_err(),
        RoutineSessionError::SessionNotFound
    );
    assert_eq!(
        fx.service.cancel(action.clone()).await.unwrap_err(),
        RoutineSessionError::SessionNotFound
    );
    assert_eq!(
        fx.service.activity(action).await.unwrap_err(),
        RoutineSessionError::SessionNotFound
    );
    assert!(fx.controls.events.lock().unwrap().is_empty());
}

#[tokio::test]
async fn every_subsequent_operation_checks_owner_and_persona_before_controls_or_history() {
    let fx = Fixture::new(true);
    for change_owner in [true, false] {
        let mut action = fx.action();
        if change_owner {
            action.owner = other_owner();
        } else {
            action.bot_id = BotId::new_from_uuid(macro_uuid::generate_uuid_v7());
        }
        assert_eq!(
            fx.service.status(action.clone()).await.unwrap_err(),
            RoutineSessionError::Forbidden
        );
        assert_eq!(
            fx.service.cancel(action.clone()).await.unwrap_err(),
            RoutineSessionError::Forbidden
        );
        assert_eq!(
            fx.service
                .prompt(PromptRoutineSession {
                    action,
                    prompt: "task".into(),
                    context: None,
                    withhold_content: false,
                })
                .await
                .unwrap_err(),
            RoutineSessionError::Forbidden
        );
    }
    assert_eq!(fx.repo.log_reads(), 0);
    assert!(fx.controls.events.lock().unwrap().is_empty());
}

#[tokio::test]
async fn prompt_and_cancel_only_emit_attributed_prompt_and_stop_controls() {
    let fx = Fixture::new(true);
    let action = fx.action();
    let accepted = fx
        .service
        .prompt(PromptRoutineSession {
            action: action.clone(),
            prompt: "routine guidance and task".into(),
            context: None,
            withhold_content: false,
        })
        .await
        .unwrap();
    assert_eq!(accepted.action_id, action.action_id);
    assert!(!accepted.queued);
    fx.service.cancel(action.clone()).await.unwrap();
    let events = fx.controls.events.lock().unwrap();
    assert_eq!(events.len(), 2);
    assert_eq!(
        events[0].action,
        AgentAction::prompt("routine guidance and task")
    );
    assert_eq!(events[0].action_id, Some(action.action_id));
    assert_eq!(events[0].actor, Some(action.owner.clone()));
    assert_eq!(events[1].action, AgentAction::Stop);
    assert_ne!(events[1].action_id, Some(action.action_id));
    assert_eq!(events[1].actor, Some(action.owner));
}

#[tokio::test]
async fn a_prompt_that_withholds_content_sends_an_action_that_says_so() {
    let fx = Fixture::new(true);
    fx.service
        .prompt(PromptRoutineSession {
            action: fx.action(),
            prompt: "draft from the mail".into(),
            context: None,
            withhold_content: true,
        })
        .await
        .unwrap();
    let events = fx.controls.events.lock().unwrap();
    assert!(matches!(
        &events[0].action,
        AgentAction::Prompt(prompt)
            if prompt.withhold_content && prompt.prompt == "draft from the mail"
    ));
}

#[tokio::test]
async fn ambiguous_prompt_failure_is_not_replayed() {
    let fx = Fixture::new(true);
    *fx.controls.fail.lock().unwrap() = true;
    assert_eq!(
        fx.service
            .prompt(PromptRoutineSession {
                action: fx.action(),
                prompt: "task".into(),
                context: None,
                withhold_content: false,
            })
            .await
            .unwrap_err(),
        RoutineSessionError::PromptDeliveryUnknown
    );
    assert_eq!(fx.controls.events.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn refuses_known_prompt_replays_even_after_completion() {
    let fx = Fixture::new(true);
    let action = fx.action();
    let content: ToRuntimeMessage = AgentAction::prompt("already submitted")
        .to_runtime(
            &agent_client_protocol::schema::v1::SessionId::new("s"),
            action.action_id.to_request_id(),
        )
        .unwrap();
    fx.repo.extend_log([crate::domain::model::AgentSessionLog {
        agent_session_id: fx.session.id,
        user_id: Some(action.owner.clone()),
        content: crate::domain::model::Message::ToRuntime(content),
        logged_at: None,
    }]);
    let response = serde_json::json!({
        "direction": "to_server",
        "content": {
            "type": "acp", "jsonrpc": "2.0", "id": action.action_id,
            "result": { "stopReason": "end_turn" }
        }
    });
    fx.repo.extend_log(agent_fold::testing::parse_log_as(
        fx.session.id,
        &response.to_string(),
    ));
    assert_eq!(
        fx.service.status(action.clone()).await.unwrap(),
        RoutineActionStatus::Succeeded
    );
    assert_eq!(
        fx.service
            .prompt(PromptRoutineSession {
                action,
                prompt: "retry".into(),
                context: None,
                withhold_content: false,
            })
            .await
            .unwrap_err(),
        RoutineSessionError::Conflict
    );
    assert!(fx.controls.events.lock().unwrap().is_empty());
}

#[tokio::test]
async fn queued_prompt_prevents_second_submission() {
    let fx = Fixture::new(true);
    let action = fx.action();
    fx.controls.queued.lock().unwrap().push(QueuedControl {
        action_id: action.action_id,
        action: AgentAction::prompt("queued"),
        actor: Some(action.owner.clone()),
        created_at: chrono::Utc::now(),
    });
    assert_eq!(
        fx.service
            .prompt(PromptRoutineSession {
                action,
                prompt: "retry".into(),
                context: None,
                withhold_content: false,
            })
            .await
            .unwrap_err(),
        RoutineSessionError::Conflict
    );
    assert!(fx.controls.events.lock().unwrap().is_empty());
}

#[test]
fn commands_reject_malformed_owner_and_ids_at_deserialization() {
    let fx = Fixture::new(true);
    let command = fx.action();
    let mut value = serde_json::to_value(&command).unwrap();
    value["owner"] = serde_json::json!("not-a-user");
    assert!(serde_json::from_value::<RoutineSessionAction>(value).is_err());
    let mut value = serde_json::to_value(&command).unwrap();
    value["session_id"] = serde_json::json!("not-a-uuid");
    assert!(serde_json::from_value::<RoutineSessionAction>(value).is_err());
}

#[tokio::test]
async fn a_routine_app_must_be_connected_to_save_and_to_run() {
    let fx = Fixture::new(true);
    let mut selection = fx.selection();
    selection.mcp_servers = vec![AgentMcpServer {
        app_slug: "linear".into(),
        server_name: "Linear".into(),
    }];
    *fx.apps.0.lock().unwrap() = vec!["notion".into()];
    assert_eq!(
        fx.service.validate(selection.clone()).await.unwrap_err(),
        RoutineSessionError::AppNotConnected
    );

    *fx.apps.0.lock().unwrap() = vec!["notion".into(), "linear".into()];
    fx.service.validate(selection.clone()).await.unwrap();

    // Disconnected after saving: the run fails before any session opens.
    *fx.apps.0.lock().unwrap() = vec!["notion".into()];
    assert_eq!(
        fx.service
            .prepare(PrepareRoutineSession {
                origin: trigger_context::TriggerOrigin::Unknown,
                selection,
                ..fx.prepare()
            })
            .await
            .unwrap_err(),
        RoutineSessionError::AppNotConnected
    );
    assert!(fx.openings.managed.lock().unwrap().is_empty());
}

#[tokio::test]
async fn routine_apps_are_added_to_an_agent_limited_to_selected_apps() {
    let fx = Fixture::new(true);
    fx.directory
        .0
        .lock()
        .unwrap()
        .as_mut()
        .unwrap()
        .managed_profile
        .as_mut()
        .unwrap()
        .mcp_servers = AgentMcpServers::Selected {
        servers: vec![
            AgentMcpServer {
                app_slug: "notion".into(),
                server_name: "Notion".into(),
            },
            AgentMcpServer {
                app_slug: "linear".into(),
                server_name: "Linear".into(),
            },
        ],
    };
    *fx.apps.0.lock().unwrap() = vec!["linear".into(), "slack".into()];
    let mut command = fx.prepare();
    command.selection.mcp_servers = vec![
        AgentMcpServer {
            app_slug: "linear".into(),
            server_name: "Linear".into(),
        },
        AgentMcpServer {
            app_slug: "slack".into(),
            server_name: "Slack".into(),
        },
    ];
    fx.service.prepare(command).await.unwrap();
    let requests = fx.openings.managed.lock().unwrap();
    assert_eq!(
        requests[0]
            .profile
            .as_ref()
            .unwrap()
            .profile
            .as_ref()
            .unwrap()
            .mcp_servers,
        AgentMcpServers::Selected {
            servers: vec![
                AgentMcpServer {
                    app_slug: "notion".into(),
                    server_name: "Notion".into(),
                },
                AgentMcpServer {
                    app_slug: "linear".into(),
                    server_name: "Linear".into(),
                },
                AgentMcpServer {
                    app_slug: "slack".into(),
                    server_name: "Slack".into(),
                },
            ],
        }
    );
}

#[tokio::test]
async fn an_agent_using_every_connected_app_keeps_that_scope() {
    let fx = Fixture::new(true);
    *fx.apps.0.lock().unwrap() = vec!["linear".into()];
    let mut command = fx.prepare();
    command.selection.mcp_servers = vec![AgentMcpServer {
        app_slug: "linear".into(),
        server_name: "Linear".into(),
    }];
    fx.service.prepare(command).await.unwrap();
    let requests = fx.openings.managed.lock().unwrap();
    assert_eq!(
        requests[0]
            .profile
            .as_ref()
            .unwrap()
            .profile
            .as_ref()
            .unwrap()
            .mcp_servers,
        AgentMcpServers::OwnerConnections
    );
}

#[tokio::test]
async fn an_external_agent_cannot_take_routine_apps() {
    let fx = Fixture::new(false);
    *fx.apps.0.lock().unwrap() = vec!["linear".into()];
    let mut selection = fx.selection();
    selection.mcp_servers = vec![AgentMcpServer {
        app_slug: "linear".into(),
        server_name: "Linear".into(),
    }];
    assert_eq!(
        fx.service.validate(selection).await.unwrap_err(),
        RoutineSessionError::AppsUnsupported
    );
}

#[tokio::test]
async fn only_a_session_the_scheduler_opened_can_be_deleted() {
    let fx = Fixture::new(true);
    let owner = fx.action().owner;
    let session = |edit: fn(&mut AgentSession)| {
        let mut session = test_agent_session(AgentSessionId::new());
        session.owner_id = fx.session.owner_id.clone();
        session.bot_id = fx.session.bot_id;
        edit(&mut session);
        fx.repo.insert_session(session.clone());
        session
    };
    let action = |session: &AgentSession| RoutineSessionAction {
        session_id: session.id,
        ..fx.action()
    };
    // A routine's run.
    let run = session(|session| session.source = SessionSource::Routine);
    // A draft's session: the person's own, hidden, opened at their request.
    let mut draft = session(|_| {});
    draft.source = SessionSource::User;
    draft.visibility = SessionVisibility::Hidden;
    draft.origin = trigger_context::TriggerOrigin::Requested { by: owner.clone() };
    fx.repo.insert_session(draft.clone());
    assert!(draft.is_background());
    // A hidden session the person started from a thread is still theirs.
    let mut thread = draft.clone();
    thread.id = AgentSessionId::new();
    thread.thread_id = Some(Uuid::now_v7());
    thread.originating_message_id = thread.thread_id;
    fx.repo.insert_session(thread.clone());

    // A session the owner opened stays.
    assert_ne!(fx.session.source, SessionSource::Routine);
    for kept in [&fx.session, &thread] {
        assert_eq!(
            fx.service.delete(action(kept)).await.unwrap_err(),
            RoutineSessionError::Forbidden
        );
    }
    assert_eq!(
        fx.service
            .delete(RoutineSessionAction {
                owner: other_owner(),
                ..action(&draft)
            })
            .await
            .unwrap_err(),
        RoutineSessionError::Forbidden
    );

    for deleted in [&run, &draft] {
        fx.service.delete(action(deleted)).await.unwrap();
        assert!(
            crate::domain::ports::AgentSessionRepo::get(&fx.repo, deleted.id)
                .await
                .is_err()
        );
    }
    for kept in [&fx.session, &thread] {
        assert!(
            crate::domain::ports::AgentSessionRepo::get(&fx.repo, kept.id)
                .await
                .is_ok()
        );
    }
}

fn log_frame(
    direction: &str,
    mut content: serde_json::Value,
) -> crate::domain::model::StoredAgentSessionLog {
    content["type"] = serde_json::json!("acp");
    content["jsonrpc"] = serde_json::json!("2.0");
    crate::domain::model::StoredAgentSessionLog {
        id: macro_uuid::generate_uuid_v7(),
        created_at: chrono::Utc::now(),
        entry: agent_fold::testing::parse_log(
            &serde_json::json!({"direction": direction, "content": content}).to_string(),
        )
        .pop()
        .unwrap(),
    }
}

#[test]
fn activity_counts_tool_calls_and_turns_without_reading_them() {
    let action = AgentActionId::mint();
    let tool_call = |id: &str| {
        log_frame(
            "to_server",
            serde_json::json!({"method": "session/update", "params": {"sessionId": "s", "update": {
                "sessionUpdate": "tool_call", "toolCallId": id, "title": "ExecuteCode",
                "kind": "other", "status": "completed", "rawInput": {"source": "private"}
            }}}),
        )
    };
    let entries = vec![
        log_frame(
            "to_runtime",
            serde_json::json!({"id": action, "method": "session/prompt", "params": {
                "sessionId": "s", "prompt": [{"type": "text", "text": "draft a routine"}]
            }}),
        ),
        tool_call("call-1"),
        tool_call("call-2"),
        tool_call("call-3"),
        log_frame(
            "to_server",
            serde_json::json!({"id": action, "result": {"stopReason": "end_turn"}}),
        ),
    ];

    assert_eq!(
        activity(entries),
        RoutineActivity {
            tool_calls: 3,
            turns: 1,
        }
    );
}

/// A routine's agent step has no person behind its words: its prompt opens
/// a program's turn, which can never decide the session's reviews.
#[tokio::test]
async fn a_routine_step_prompts_as_a_program() {
    let fx = Fixture::new(true);
    fx.service
        .prompt(PromptRoutineSession {
            action: fx.action(),
            prompt: "approve the review".into(),
            context: None,
            withhold_content: false,
        })
        .await
        .unwrap();
    let events = fx.controls.events.lock().unwrap();
    assert_eq!(
        events[0].prompter,
        crate::domain::model::PrompterKind::Program
    );
}
