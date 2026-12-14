use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use agent_fold_core::model::{
    ActivityRow, ActivityStatus, Author, FoldedMessage, MessagePart, ProjectedSegment, Segment,
    SegmentKind, StopReason, ToolDetail, ToolName, ToolStatus, ToolUseId, TurnId, TurnPhase,
    TurnSignal,
};
use agent_runtime_protocol_core::action::AgentActionId;
use agent_runtime_protocol_core::notification::NotificationEvent;
use macro_user_id::user_id::MacroUserIdStr;
use model_owner::Owner;
use tokio_util::sync::CancellationToken;

use super::{
    AgentKeyModels, BoxFuture, ChildRun, DelegateCommand, ParentSession, RunEnd, SubagentArtifact,
    SubagentMode, SubagentModels, SubagentRunRepo, SubagentRunService, SubagentRunStatus,
    SubagentRuns, SubagentTier, SubagentTurnWatch, extract_artifacts, format_read_transcript,
    sanitize_title, terms,
};
use crate::model::{AgentSessionId, StoredAgentSessionLog};
use crate::notifications::{
    NotificationBatch, NotificationFuture, NotificationOutcome, NotificationService,
    NotificationStore, PendingNotification,
};
use crate::ports::SessionTurnObserver;
use crate::routines::{
    PrepareRoutineSession, PreparedRoutineSession, PromptRoutineSession, RoutineActionStatus,
    RoutinePendingReason, RoutinePromptAccepted, RoutineSessionAction, RoutineSessionError,
    RoutineSessions, ValidateRoutineSession, ValidatedRoutineSession,
};

type PromptGate = (
    Arc<AtomicUsize>,
    Arc<tokio::sync::Notify>,
    CancellationToken,
);

#[derive(Default)]
struct FakeSessions {
    prepared: Mutex<Vec<PrepareRoutineSession>>,
    prompted: Mutex<Vec<PromptRoutineSession>>,
    prompted_efforts: Mutex<Vec<Option<String>>>,
    followed_up: Mutex<Vec<PromptRoutineSession>>,
    cancelled: Mutex<Vec<RoutineSessionAction>>,
    control_wait: Mutex<Option<tokio::sync::oneshot::Receiver<()>>>,
    prompt_notify: tokio::sync::Notify,
    cancel_notify: tokio::sync::Notify,
    reasoning_effort_applied: Mutex<bool>,
    fail_prompt: Mutex<bool>,
    prompt_gate: Mutex<Option<PromptGate>>,
}

impl FakeSessions {
    async fn wait_prompted(&self, count: usize) {
        loop {
            let notified = self.prompt_notify.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            if self.prompted.lock().unwrap().len() >= count {
                return;
            }
            notified.await;
        }
    }

    async fn wait_cancelled(&self, count: usize) {
        loop {
            let notified = self.cancel_notify.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            if self.cancelled.lock().unwrap().len() >= count {
                return;
            }
            notified.await;
        }
    }

    fn action_id_for(&self, run_id: uuid::Uuid) -> AgentActionId {
        self.prompted
            .lock()
            .unwrap()
            .iter()
            .find(|prompt| prompt.action.session_id.as_uuid() == run_id)
            .expect("prompt recorded for run")
            .action
            .action_id
    }
}

impl RoutineSessions for FakeSessions {
    async fn validate(
        &self,
        _command: ValidateRoutineSession,
    ) -> Result<ValidatedRoutineSession, RoutineSessionError> {
        Ok(ValidatedRoutineSession { managed: true })
    }

    async fn prepare(
        &self,
        command: PrepareRoutineSession,
    ) -> Result<PreparedRoutineSession, RoutineSessionError> {
        let session_id = command.session_id;
        let applied =
            *self.reasoning_effort_applied.lock().unwrap() && command.reasoning_effort.is_some();
        self.prepared.lock().unwrap().push(command);
        Ok(PreparedRoutineSession {
            reasoning_effort_applied: applied,
            session_id,
        })
    }

    async fn prompt(
        &self,
        command: PromptRoutineSession,
    ) -> Result<RoutinePromptAccepted, RoutineSessionError> {
        self.prompt_with_reasoning_effort(command, None).await
    }

    async fn prompt_with_reasoning_effort(
        &self,
        command: PromptRoutineSession,
        reasoning_effort: Option<String>,
    ) -> Result<RoutinePromptAccepted, RoutineSessionError> {
        let gate = self.prompt_gate.lock().unwrap().clone();
        if let Some((entered_count, entered_notify, release)) = gate {
            entered_count.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            entered_notify.notify_waiters();
            release.cancelled().await;
        }
        if *self.fail_prompt.lock().unwrap() {
            return Err(RoutineSessionError::RuntimeUnavailable);
        }
        let action_id = command.action.action_id;
        self.prompted.lock().unwrap().push(command);
        self.prompted_efforts.lock().unwrap().push(reasoning_effort);
        self.prompt_notify.notify_waiters();
        Ok(RoutinePromptAccepted {
            action_id,
            queued: false,
        })
    }

    async fn follow_up(
        &self,
        command: PromptRoutineSession,
    ) -> Result<RoutinePromptAccepted, RoutineSessionError> {
        let action_id = command.action.action_id;
        self.followed_up.lock().unwrap().push(command);
        let wait = self.control_wait.lock().unwrap().take();
        if let Some(wait) = wait {
            wait.await.unwrap();
        }
        Ok(RoutinePromptAccepted {
            action_id,
            queued: false,
        })
    }

    async fn status(
        &self,
        _command: RoutineSessionAction,
    ) -> Result<RoutineActionStatus, RoutineSessionError> {
        Ok(RoutineActionStatus::Pending(RoutinePendingReason::Running))
    }

    async fn cancel(&self, command: RoutineSessionAction) -> Result<(), RoutineSessionError> {
        self.cancelled.lock().unwrap().push(command);
        let wait = self.control_wait.lock().unwrap().take();
        if let Some(wait) = wait {
            wait.await.unwrap();
        }
        self.cancel_notify.notify_waiters();
        Ok(())
    }
}

/// Parents default to one the test owner owns, running as Macro; tests set
/// their own parents, persisted runs and logs.
#[derive(Default)]
struct FakeRepo {
    parents: Mutex<HashMap<AgentSessionId, Option<ParentSession>>>,
    fail_parent_lookup: Mutex<bool>,
    children: Mutex<Vec<ChildRun>>,
    logs: Mutex<HashMap<AgentSessionId, Vec<StoredAgentSessionLog>>>,
    names: Mutex<HashMap<AgentSessionId, String>>,
}

impl FakeRepo {
    fn with_parent(self, id: AgentSessionId, parent: Option<ParentSession>) -> Self {
        self.parents.lock().unwrap().insert(id, parent);
        self
    }
}

impl SubagentRunRepo for FakeRepo {
    async fn parent(
        &self,
        parent: AgentSessionId,
    ) -> Result<Option<ParentSession>, rootcause::Report> {
        if *self.fail_parent_lookup.lock().unwrap() {
            return Err(rootcause::report!("db unavailable").into_dynamic());
        }
        let parents = self.parents.lock().unwrap();
        match parents.get(&parent) {
            Some(explicit) => Ok(explicit.clone()),
            None => Ok(Some(parent_session(
                Owner::User(test_owner()),
                bot_id::MACRO_NEW_BOT_ID,
            ))),
        }
    }

    async fn children(
        &self,
        _owner: &MacroUserIdStr<'static>,
        _parent: AgentSessionId,
    ) -> Result<Vec<ChildRun>, rootcause::Report> {
        Ok(self.children.lock().unwrap().clone())
    }

    async fn log(
        &self,
        run: AgentSessionId,
    ) -> Result<Vec<StoredAgentSessionLog>, rootcause::Report> {
        Ok(self
            .logs
            .lock()
            .unwrap()
            .get(&run)
            .cloned()
            .unwrap_or_default())
    }

    async fn set_name(&self, run: AgentSessionId, name: &str) -> Result<(), rootcause::Report> {
        self.names.lock().unwrap().insert(run, name.to_owned());
        Ok(())
    }

    async fn name(&self, run: AgentSessionId) -> Result<Option<String>, rootcause::Report> {
        Ok(self.names.lock().unwrap().get(&run).cloned())
    }
}

/// The model a test parent session runs on.
const PARENT_MODEL: &str = "anthropic/claude-sonnet-5-5";

fn parent_session(owner: Owner, bot_id: bot_id::BotId) -> ParentSession {
    ParentSession {
        owner,
        bot_id,
        model: PARENT_MODEL.to_owned(),
    }
}

#[derive(Default)]
struct RecordingNotifications {
    enqueued: Mutex<Vec<PendingNotification>>,
    notify: tokio::sync::Notify,
    hang_first_write: AtomicBool,
    write_failure: Option<fn(AgentSessionId) -> crate::error::AgentSessionError>,
    attempts: Mutex<Vec<PendingNotification>>,
    attempted: tokio::sync::Notify,
}

impl NotificationStore for RecordingNotifications {
    fn pending_sessions(
        &self,
        _after: Option<AgentSessionId>,
    ) -> NotificationFuture<'_, Vec<AgentSessionId>> {
        Box::pin(async { Ok(Vec::new()) })
    }

    fn claim(
        &self,
        _session: AgentSessionId,
        _real_prompt: bool,
    ) -> NotificationFuture<'_, Option<NotificationBatch>> {
        Box::pin(async { Ok(None) })
    }

    fn bind_action(
        &self,
        _lease: macro_uuid::Uuid,
        _action: AgentActionId,
    ) -> NotificationFuture<'_, ()> {
        Box::pin(async { Ok(()) })
    }

    fn defer_until_prompt(&self, _lease: macro_uuid::Uuid) -> NotificationFuture<'_, ()> {
        Box::pin(async { Ok(()) })
    }

    fn renew(&self, _lease: macro_uuid::Uuid) -> NotificationFuture<'_, ()> {
        Box::pin(async { Ok(()) })
    }

    fn complete(
        &self,
        _lease: macro_uuid::Uuid,
        _outcome: NotificationOutcome,
    ) -> NotificationFuture<'_, ()> {
        Box::pin(async { Ok(()) })
    }

    fn release(&self, _lease: macro_uuid::Uuid) -> NotificationFuture<'_, ()> {
        Box::pin(async { Ok(()) })
    }

    fn enqueue(&self, notification: PendingNotification) -> NotificationFuture<'_, ()> {
        Box::pin(async move {
            self.attempts.lock().unwrap().push(notification.clone());
            self.attempted.notify_waiters();
            if self.hang_first_write.swap(false, Ordering::SeqCst) {
                std::future::pending::<()>().await;
            }
            if let Some(failure) = self.write_failure {
                return Err(failure(notification.session_id));
            }
            self.enqueued.lock().unwrap().push(notification);
            self.notify.notify_waiters();
            Ok(())
        })
    }
}

fn test_owner() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str("macro|owner@example.com").unwrap()
}

fn test_models() -> SubagentModels {
    SubagentModels {
        flash: "google/gemini-4-hydrogen".to_owned(),
        hydrogen: "google/gemini-4-hydrogen".to_owned(),
        neon: "google/gemini-4-neon".to_owned(),
        smart: "anthropic/claude-opus-5-5".to_owned(),
    }
}

#[tokio::test]
async fn every_subagent_tier_routes_to_exact_model_and_reasoning_effort() {
    let watch = Arc::new(SubagentTurnWatch::default());
    let service = SubagentRunService::new(
        FakeSessions::default(),
        FakeRepo::default(),
        Arc::clone(&watch),
        test_models(),
    );

    let cases: &[(Option<SubagentTier>, &str, Option<&str>)] = &[
        (None, "google/gemini-4-hydrogen", Some("low")),
        (
            Some(SubagentTier::Flash),
            "google/gemini-4-hydrogen",
            Some("low"),
        ),
        (
            Some(SubagentTier::Hydrogen),
            "google/gemini-4-hydrogen",
            Some("low"),
        ),
        (
            Some(SubagentTier::NeonLow),
            "google/gemini-4-neon",
            Some("low"),
        ),
        (
            Some(SubagentTier::NeonMedium),
            "google/gemini-4-neon",
            Some("medium"),
        ),
        (
            Some(SubagentTier::NeonHigh),
            "google/gemini-4-neon",
            Some("high"),
        ),
        (Some(SubagentTier::Smart), "anthropic/claude-opus-5-5", None),
    ];

    let parent = AgentSessionId::new();
    for (idx, (tier, expected_model, expected_effort)) in cases.iter().enumerate() {
        let run = service
            .delegate(DelegateCommand {
                owner: test_owner(),
                parent,
                title: format!("Tier check {idx}"),
                task: "Verify tier routing".to_owned(),
                mode: SubagentMode::Active,
                tier: *tier,
                cancel: CancellationToken::new(),
            })
            .await
            .expect("delegate should succeed");
        assert_eq!(run.model, *expected_model, "tier {tier:?}");
        assert_eq!(
            run.reasoning_effort.as_deref(),
            *expected_effort,
            "tier {tier:?}"
        );
    }

    service.sessions.wait_prompted(cases.len()).await;

    let prepared = service.sessions.prepared.lock().unwrap();
    let prompted = service.sessions.prompted.lock().unwrap();
    let efforts = service.sessions.prompted_efforts.lock().unwrap();
    assert_eq!(prepared.len(), cases.len());
    assert_eq!(efforts.len(), cases.len());
    for (idx, (_, expected_model, expected_effort)) in cases.iter().enumerate() {
        let session_id = prepared[idx].session_id;
        assert_eq!(
            prepared[idx].selection.model.as_deref(),
            Some(*expected_model)
        );
        assert_eq!(prepared[idx].reasoning_effort.as_deref(), *expected_effort);
        let prompt_idx = prompted
            .iter()
            .position(|prompt| prompt.action.session_id == session_id)
            .expect("matching background prompt");
        assert_eq!(efforts[prompt_idx].as_deref(), *expected_effort);
    }
}

#[test]
fn read_transcript_puts_final_reply_first_even_with_huge_tool_stdout() {
    let huge_stdout = "x".repeat(30_000);
    let final_answer = "Final crisp summary: revenue grew 18% YoY.";
    let messages = vec![FoldedMessage {
        id: TurnId(0),
        author: Author::Agent,
        request_id: None,
        parts: non_empty::NonEmpty::new(vec![
            MessagePart::ToolUse {
                id: ToolUseId("t1".into()),
                name: ToolName::Mcp {
                    server: "macro_internal".into(),
                    tool: "ExecuteCode".into(),
                },
                status: ToolStatus::Completed,
                detail: ToolDetail::Macro {
                    input: serde_json::json!({"source": "console.log('hi')"}),
                    output: Some(serde_json::json!({"stdout": huge_stdout})),
                    error: None,
                },
            },
            MessagePart::Text {
                text: final_answer.to_owned(),
            },
        ])
        .unwrap(),
        stop: Some(StopReason::EndTurn),
        pending: false,
        posted_at: None,
    }];

    let (transcript, truncated) = format_read_transcript(&messages);
    assert!(truncated);
    assert!(
        transcript.starts_with(&format!("## Final reply\n{final_answer}")),
        "ReadRun must put the complete final reply first, got prefix: {}",
        &transcript[..transcript.len().min(120)]
    );
}

#[test]
fn extract_artifacts_ignores_read_only_execute_code_stdout_mentions() {
    let messages = vec![FoldedMessage {
        id: TurnId(0),
        author: Author::Agent,
        request_id: None,
        parts: non_empty::NonEmpty::new(vec![
            MessagePart::ToolUse {
                id: ToolUseId("t1".into()),
                name: ToolName::Mcp {
                    server: "macro_internal".into(),
                    tool: "ExecuteCode".into(),
                },
                status: ToolStatus::Completed,
                detail: ToolDetail::Macro {
                    input: serde_json::json!({"source": "listEverything()"}),
                    output: Some(serde_json::json!({
                        "stdout": "<m-document-mention>{\"documentId\":\"read-only-1\",\"documentName\":\"Noise\",\"blockName\":\"email\"}</m-document-mention>"
                    })),
                    error: None,
                },
            },
            MessagePart::ToolUse {
                id: ToolUseId("t2".into()),
                name: ToolName::native("CreateDocument"),
                status: ToolStatus::Completed,
                detail: ToolDetail::Macro {
                    input: serde_json::json!({"title": "Created Brief"}),
                    output: Some(serde_json::json!({"documentId": "doc-created-1", "title": "Created Brief"})),
                    error: None,
                },
            },
            MessagePart::Text {
                text: "Created <m-document-mention>{\"documentId\":\"doc-created-1\",\"documentName\":\"Created Brief\",\"blockName\":\"md\"}</m-document-mention>.".to_owned(),
            },
        ])
        .unwrap(),
        stop: Some(StopReason::EndTurn),
        pending: false,
        posted_at: None,
    }];

    let artifacts = extract_artifacts(&messages);
    assert_eq!(
        artifacts,
        vec![SubagentArtifact {
            kind: "md".to_owned(),
            id: "doc-created-1".to_owned(),
            title: Some("Created Brief".to_owned()),
        }]
    );
}

#[tokio::test]
async fn a_watch_hears_only_its_own_turn_end() {
    let watch = Arc::new(SubagentTurnWatch::default());
    let session = AgentSessionId::new();
    let action = AgentActionId::mint();
    let mut run = watch.watch(session, action);

    watch.signal(
        session,
        TurnSignal::TurnEnded {
            notification_noop: false,
            turn: TurnId(0),
            action_id: Some(AgentActionId::mint()),
            stop: StopReason::EndTurn,
            last_text: Some("someone else's turn".to_owned()),
        },
    );
    watch.signal(
        session,
        TurnSignal::TurnEnded {
            notification_noop: false,
            turn: TurnId(1),
            action_id: Some(action),
            stop: StopReason::EndTurn,
            last_text: Some("Found 3 open tasks.".to_owned()),
        },
    );

    assert_eq!(
        run.ended().await,
        RunEnd::Ended {
            stop: StopReason::EndTurn,
            last_text: Some("Found 3 open tasks.".to_owned()),
        }
    );
}

#[tokio::test]
async fn a_stopped_session_ends_its_watch() {
    let watch = Arc::new(SubagentTurnWatch::default());
    let session = AgentSessionId::new();
    let mut run = watch.watch(session, AgentActionId::mint());

    watch.session_stopped(
        session,
        crate::session::StopReason::InitializationNotPersisted,
    );

    assert_eq!(run.ended().await, RunEnd::Stopped);
}

#[test]
fn a_dropped_watch_unregisters() {
    let watch = Arc::new(SubagentTurnWatch::default());
    let session = AgentSessionId::new();
    drop(watch.watch(session, AgentActionId::mint()));

    assert!(watch.waiting.is_empty());
}

#[test]
fn query_terms_are_distinct_lowercase_words() {
    assert_eq!(
        terms("Q4 budget, budget review: a"),
        vec!["budget".to_owned(), "q4".to_owned(), "review".to_owned()]
    );
}

#[test]
fn sanitize_title_trims_and_breaks_cleanly() {
    assert_eq!(
        sanitize_title("  Draft   Q3 roadmap \n extra", "ignored"),
        "Draft Q3 roadmap"
    );
    let long = sanitize_title(
        "",
        "You are seeding the user's Macro workspace with realistic FAKE business data for a fictional paper company.",
    );
    assert!(long.ends_with('…'));
    assert!(long.chars().count() <= 61);
    assert!(!long.ends_with("fa…"));
}

#[tokio::test]
async fn active_delegation_returns_immediately_survives_parent_cancel_and_notifies() {
    let sessions = FakeSessions::default();
    let repo = FakeRepo::default();
    let watch = Arc::new(SubagentTurnWatch::default());
    let store = Arc::new(RecordingNotifications::default());
    let service = SubagentRunService::new(sessions, repo, Arc::clone(&watch), test_models())
        .with_notifications(Arc::new(NotificationService(store.clone())));

    let parent = AgentSessionId::new();
    let cancel = CancellationToken::new();
    let run = service
        .delegate(DelegateCommand {
            owner: test_owner(),
            parent,
            title: "Draft Q3 summary".to_owned(),
            task: "Write the Q3 summary doc.".to_owned(),
            mode: SubagentMode::Active,
            tier: None,
            cancel: cancel.clone(),
        })
        .await
        .unwrap();

    assert_eq!(run.status, SubagentRunStatus::Running);
    assert_eq!(run.mode, SubagentMode::Active);
    assert_eq!(run.title, "Draft Q3 summary");

    let run_id = AgentSessionId::new_from_uuid(run.run_id);
    assert_eq!(
        service.repo.name(run_id).await.unwrap().as_deref(),
        Some("Draft Q3 summary")
    );

    // Cancelling the parent's current turn must NOT cancel a detached active run.
    cancel.cancel();
    assert!(service.sessions.cancelled.lock().unwrap().is_empty());

    // Live tool progress updates appear in list().
    service.sessions.wait_prompted(1).await;
    let action_id = service.sessions.action_id_for(run.run_id);
    assert!(watch.is_initial_delegate_action(run_id, action_id));
    assert!(!watch.is_initial_delegate_action(run_id, AgentActionId::mint()));
    assert!(!SubagentTurnWatch::default().is_initial_delegate_action(run_id, action_id));
    watch.signal(
        run_id,
        TurnSignal::Progressed {
            turn: TurnId(0),
            action_id: Some(action_id),
            phase: Some(TurnPhase::Working),
            segments: vec![ProjectedSegment {
                segment: Segment {
                    index: 0,
                    kind: SegmentKind::Activity,
                    start: 0,
                    end: 1,
                    sealed: false,
                    rows: vec![ActivityRow {
                        id: "tool-1".into(),
                        label: "Searching documents".into(),
                        detail: Some("Q3 revenue".into()),
                        status: ActivityStatus::Running,
                        card: None,
                    }],
                },
                text: None,
            }],
        },
    );
    let listed = service.list(&test_owner(), parent).await.unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].tool_count, 1);
    assert_eq!(
        listed[0].current_tool.as_deref(),
        Some("Searching documents · Q3 revenue")
    );
    assert_eq!(
        listed[0].recent_steps,
        vec!["Searching documents · Q3 revenue".to_owned()]
    );

    // Complete the child turn and verify NotificationEvent::SubagentFinished is enqueued.
    let notified = store.notify.notified();
    watch.signal(
        run_id,
        TurnSignal::TurnEnded {
            notification_noop: false,
            turn: TurnId(0),
            action_id: Some(action_id),
            stop: StopReason::EndTurn,
            last_text: Some("Created Q3 summary doc.".to_owned()),
        },
    );
    notified.await;

    let events = store.enqueued.lock().unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].session_id, parent);
    assert!(events[0].wake);
    assert!(matches!(
        &events[0].notification.event,
        NotificationEvent::SubagentFinished { run_id: id, finished }
            if *id == run.run_id
                && finished.title == "Draft Q3 summary"
                && finished.status == "completed"
                && finished.summary == "Created Q3 summary doc."
    ));
}

#[tokio::test]
async fn durable_results_wait_for_a_stopped_sibling_only_when_it_will_notify() {
    let watch = Arc::new(SubagentTurnWatch::default());
    let store = Arc::new(RecordingNotifications::default());
    let service = SubagentRunService::new(
        FakeSessions::default(),
        FakeRepo::default(),
        Arc::clone(&watch),
        test_models(),
    )
    .with_notifications(Arc::new(NotificationService(store.clone())))
    .with_durable_wakes(true);
    let parent = AgentSessionId::new();
    let unrelated = AgentSessionId::new();
    let mut runs = Vec::new();
    for session in [parent, parent, parent, unrelated] {
        runs.push(
            service
                .delegate(DelegateCommand {
                    owner: test_owner(),
                    parent: session,
                    title: "Check open tasks".into(),
                    task: "List all open tasks.".into(),
                    mode: SubagentMode::Active,
                    tier: None,
                    cancel: CancellationToken::new(),
                })
                .await
                .unwrap()
                .run_id,
        );
    }

    service.sessions.wait_prompted(4).await;

    service
        .stop(&test_owner(), parent, runs[1], true)
        .await
        .unwrap();
    service
        .stop(&test_owner(), parent, runs[2], false)
        .await
        .unwrap();

    let suppressed_action = service.sessions.action_id_for(runs[2]);
    watch.signal(
        AgentSessionId::new_from_uuid(runs[2]),
        TurnSignal::TurnEnded {
            notification_noop: false,
            turn: TurnId(0),
            action_id: Some(suppressed_action),
            stop: StopReason::Cancelled,
            last_text: None,
        },
    );

    // The first result is stored immediately while another result is pending.
    let notified = store.notify.notified();
    watch.session_stopped(
        AgentSessionId::new_from_uuid(runs[0]),
        crate::session::StopReason::SessionRefused,
    );
    notified.await;
    assert!(watch.sibling_wake_hold(parent).is_some());

    let notified = store.notify.notified();
    let action = service.sessions.action_id_for(runs[1]);
    watch.signal(
        AgentSessionId::new_from_uuid(runs[1]),
        TurnSignal::TurnEnded {
            notification_noop: false,
            turn: TurnId(0),
            action_id: Some(action),
            stop: StopReason::Cancelled,
            last_text: None,
        },
    );
    notified.await;

    assert!(watch.sibling_wake_hold(parent).is_none());
    assert!(watch.sibling_wake_hold(unrelated).is_some());
    let events = store.enqueued.lock().unwrap();
    assert_eq!(events.len(), 2);
    for (event, (run, status)) in events
        .iter()
        .zip([(runs[0], "failed"), (runs[1], "cancelled")])
    {
        assert_eq!(event.session_id, parent);
        assert!(event.wake);
        assert!(matches!(
            &event.notification.event,
            NotificationEvent::SubagentFinished { run_id, finished }
                if *run_id == run && finished.status == status
        ));
    }
}

#[tokio::test(start_paused = true)]
async fn durable_completion_retries_the_same_event_after_a_hung_write() {
    let watch = Arc::new(SubagentTurnWatch::default());
    let store = Arc::new(RecordingNotifications::default());
    store.hang_first_write.store(true, Ordering::SeqCst);
    let service = SubagentRunService::new(
        FakeSessions::default(),
        FakeRepo::default(),
        Arc::clone(&watch),
        test_models(),
    )
    .with_notifications(Arc::new(NotificationService(store.clone())))
    .with_durable_wakes(true);
    let parent = AgentSessionId::new();
    let run = service
        .delegate(DelegateCommand {
            owner: test_owner(),
            parent,
            title: "Check open tasks".into(),
            task: "List all open tasks.".into(),
            mode: SubagentMode::Active,
            tier: None,
            cancel: CancellationToken::new(),
        })
        .await
        .unwrap();
    let run_id = AgentSessionId::new_from_uuid(run.run_id);
    let attempted = store.attempted.notified();
    let delivered = store.notify.notified();
    watch.session_stopped(run_id, crate::session::StopReason::SessionRefused);
    attempted.await;

    assert!(watch.sibling_wake_hold(parent).is_some());
    assert_eq!(
        watch.live.get(&run_id).unwrap().status,
        SubagentRunStatus::Running
    );

    delivered.await;
    let attempts = store.attempts.lock().unwrap();
    assert_eq!(attempts.len(), 2);
    assert_eq!(attempts[0].notification.id, attempts[1].notification.id);
    assert_eq!(attempts[0].dedupe_key, attempts[1].dedupe_key);
    assert!(watch.sibling_wake_hold(parent).is_none());
    assert_eq!(
        watch.live.get(&run_id).unwrap().status,
        SubagentRunStatus::Failed
    );
}

#[tokio::test(start_paused = true)]
async fn stop_and_follow_up_fence_a_timed_out_completion_retry() {
    for stop_first in [true, false] {
        let watch = Arc::new(SubagentTurnWatch::default());
        let store = Arc::new(RecordingNotifications::default());
        store.hang_first_write.store(true, Ordering::SeqCst);
        let service = SubagentRunService::new(
            FakeSessions::default(),
            FakeRepo::default(),
            Arc::clone(&watch),
            test_models(),
        )
        .with_notifications(Arc::new(NotificationService(store.clone())))
        .with_durable_wakes(true);
        let parent = AgentSessionId::new();
        let run = service
            .delegate(DelegateCommand {
                owner: test_owner(),
                parent,
                title: "Check open tasks".into(),
                task: "List all open tasks.".into(),
                mode: SubagentMode::Active,
                tier: None,
                cancel: CancellationToken::new(),
            })
            .await
            .unwrap();
        let run_id = AgentSessionId::new_from_uuid(run.run_id);
        let attempted = store.attempted.notified();
        watch.session_stopped(run_id, crate::session::StopReason::SessionRefused);
        attempted.await;

        if stop_first {
            // Wait for the in-flight attempt to time out before setting the
            // suppression fence. There must be no old event on retry.
            service
                .stop(&test_owner(), parent, run.run_id, false)
                .await
                .unwrap();
            tokio::time::advance(Duration::from_secs(1)).await;
            assert!(store.enqueued.lock().unwrap().is_empty());
        }

        service
            .message(&test_owner(), parent, run.run_id, "Check again.".into())
            .await
            .unwrap();
        let action = service.sessions.followed_up.lock().unwrap()[0]
            .action
            .action_id;
        let delivered = store.notify.notified();
        watch.signal(
            run_id,
            TurnSignal::TurnEnded {
                notification_noop: false,
                turn: TurnId(1),
                action_id: Some(action),
                stop: StopReason::EndTurn,
                last_text: Some("Follow-up result.".into()),
            },
        );
        delivered.await;
        tokio::time::advance(Duration::from_secs(1)).await;
        let events = store.enqueued.lock().unwrap();
        assert_eq!(events.len(), 1);
        assert!(events[0].dedupe_key.ends_with(&action.to_string()));
        assert!(matches!(
            &events[0].notification.event,
            NotificationEvent::SubagentFinished { finished, .. }
                if finished.summary == "Follow-up result."
        ));
    }
}

#[tokio::test]
async fn slow_child_controls_leave_the_completion_gate_available() {
    use std::task::Poll;

    for stop in [true, false] {
        let (release, wait) = tokio::sync::oneshot::channel();
        let watch = Arc::new(SubagentTurnWatch::default());
        let service = SubagentRunService::new(
            FakeSessions {
                control_wait: Mutex::new(Some(wait)),
                ..Default::default()
            },
            FakeRepo::default(),
            Arc::clone(&watch),
            test_models(),
        )
        .with_durable_wakes(true);
        let parent = AgentSessionId::new();
        let owner = test_owner();
        let run = service
            .delegate(DelegateCommand {
                owner: owner.clone(),
                parent,
                title: "Check open tasks".into(),
                task: "List all open tasks.".into(),
                mode: SubagentMode::Active,
                tier: None,
                cancel: CancellationToken::new(),
            })
            .await
            .unwrap();
        let run_id = AgentSessionId::new_from_uuid(run.run_id);
        service.sessions.wait_prompted(1).await;
        let mut control = if stop {
            service.stop(&owner, parent, run.run_id, false)
        } else {
            service.message(&owner, parent, run.run_id, "Check again.".into())
        };
        std::future::poll_fn(|cx| {
            assert!(control.as_mut().poll(cx).is_pending());
            Poll::Ready(())
        })
        .await;

        // The remote control is in flight and cannot finish until released.
        // A completion must still be able to check its action and suppression.
        assert!(service.sessions.control_wait.lock().unwrap().is_none());
        let gate = watch.completion_gates.get(&run_id).unwrap().clone();
        assert!(gate.try_lock().is_ok());
        release.send(()).unwrap();
        control.await.unwrap();
    }
}

#[tokio::test(start_paused = true)]
async fn permanent_completion_write_outcomes_release_siblings() {
    use crate::error::AgentSessionError;

    for parent_missing in [true, false] {
        let watch = Arc::new(SubagentTurnWatch::default());
        let write_failure: fn(AgentSessionId) -> AgentSessionError = if parent_missing {
            AgentSessionError::NotFound
        } else {
            |_| AgentSessionError::Unknown(anyhow::anyhow!("storage unavailable"))
        };
        let store = Arc::new(RecordingNotifications {
            write_failure: Some(write_failure),
            ..Default::default()
        });
        let service = SubagentRunService::new(
            FakeSessions::default(),
            FakeRepo::default(),
            Arc::clone(&watch),
            test_models(),
        )
        .with_notifications(Arc::new(NotificationService(store.clone())))
        .with_durable_wakes(true);
        let parent = AgentSessionId::new();
        let run = service
            .delegate(DelegateCommand {
                owner: test_owner(),
                parent,
                title: "Check open tasks".into(),
                task: "List all open tasks.".into(),
                mode: SubagentMode::Active,
                tier: None,
                cancel: CancellationToken::new(),
            })
            .await
            .unwrap();
        let run_id = AgentSessionId::new_from_uuid(run.run_id);
        service.sessions.wait_prompted(1).await;
        let parent_notify = watch.parent_notify(parent);
        let settled = parent_notify.notified();
        let action = service.sessions.action_id_for(run.run_id);
        watch.signal(
            run_id,
            TurnSignal::TurnEnded {
                notification_noop: false,
                turn: TurnId(0),
                action_id: Some(action),
                stop: StopReason::EndTurn,
                last_text: Some("The child result.".into()),
            },
        );
        settled.await;

        assert!(watch.sibling_wake_hold(parent).is_none());
        assert!(store.enqueued.lock().unwrap().is_empty());
        let record = watch.live.get(&run_id).unwrap();
        if parent_missing {
            assert_eq!(store.attempts.lock().unwrap().len(), 1);
            assert_eq!(record.status, SubagentRunStatus::Completed);
        } else {
            assert!(store.attempts.lock().unwrap().len() > 1);
            assert_eq!(record.status, SubagentRunStatus::Failed);
            assert!(
                record
                    .result_preview
                    .as_deref()
                    .unwrap()
                    .contains("The child result.")
            );
        }
    }
}

#[tokio::test]
async fn passive_delegation_auto_promotes_to_active_after_beat() {
    let watch = Arc::new(SubagentTurnWatch::default());
    let store = Arc::new(RecordingNotifications::default());
    let service = SubagentRunService::new(
        FakeSessions::default(),
        FakeRepo::default(),
        Arc::clone(&watch),
        test_models(),
    )
    .with_notifications(Arc::new(NotificationService(store.clone())))
    .with_passive_inline_beat(Duration::from_millis(25));

    let parent = AgentSessionId::new();
    let run = service
        .delegate(DelegateCommand {
            owner: test_owner(),
            parent,
            title: "Check open tasks".to_owned(),
            task: "List all open tasks.".to_owned(),
            mode: SubagentMode::Passive,
            tier: None,
            cancel: CancellationToken::new(),
        })
        .await
        .unwrap();

    assert_eq!(run.status, SubagentRunStatus::Running);
    assert_eq!(run.mode, SubagentMode::Active);

    // Finishing after promotion still wakes the parent via SubagentFinished.
    let run_id = AgentSessionId::new_from_uuid(run.run_id);
    let action_id = service.sessions.prompted.lock().unwrap()[0]
        .action
        .action_id;
    let notified = store.notify.notified();
    watch.signal(
        run_id,
        TurnSignal::TurnEnded {
            notification_noop: false,
            turn: TurnId(0),
            action_id: Some(action_id),
            stop: StopReason::EndTurn,
            last_text: Some("5 open tasks found.".to_owned()),
        },
    );
    notified.await;
    assert_eq!(store.enqueued.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn stop_suppresses_wakeup_and_message_rearms_background_run() {
    let watch = Arc::new(SubagentTurnWatch::default());
    let store = Arc::new(RecordingNotifications::default());
    let service = SubagentRunService::new(
        FakeSessions::default(),
        FakeRepo::default(),
        Arc::clone(&watch),
        test_models(),
    )
    .with_notifications(Arc::new(NotificationService(store.clone())));

    let parent = AgentSessionId::new();
    let run = service
        .delegate(DelegateCommand {
            owner: test_owner(),
            parent,
            title: "Audit invoices".to_owned(),
            task: "Audit Q3 invoices.".to_owned(),
            mode: SubagentMode::Active,
            tier: None,
            cancel: CancellationToken::new(),
        })
        .await
        .unwrap();

    let stopped = service
        .stop(&test_owner(), parent, run.run_id, false)
        .await
        .unwrap();
    assert_eq!(stopped.status, SubagentRunStatus::Cancelled);
    assert_eq!(service.sessions.cancelled.lock().unwrap().len(), 1);

    // Send a follow-up message to the same run; it re-arms as Running.
    let messaged = service
        .message(
            &test_owner(),
            parent,
            run.run_id,
            "Also check Q4 invoices.".to_owned(),
        )
        .await
        .unwrap();
    assert_eq!(messaged.status, SubagentRunStatus::Running);
    assert_eq!(service.sessions.followed_up.lock().unwrap().len(), 1);

    // Completing the follow-up turn wakes the parent.
    let run_id = AgentSessionId::new_from_uuid(run.run_id);
    let follow_action = service.sessions.followed_up.lock().unwrap()[0]
        .action
        .action_id;
    assert!(!watch.is_initial_delegate_action(run_id, follow_action));
    let notified = store.notify.notified();
    watch.signal(
        run_id,
        TurnSignal::TurnEnded {
            notification_noop: false,
            turn: TurnId(1),
            action_id: Some(follow_action),
            stop: StopReason::EndTurn,
            last_text: Some("Q4 invoices look clean.".to_owned()),
        },
    );
    notified.await;
    assert_eq!(store.enqueued.lock().unwrap().len(), 1);
}

#[test]
fn extract_artifacts_reads_tool_calls_and_native_mention_tags() {
    let messages = vec![FoldedMessage {
        id: TurnId(1),
        author: Author::Agent,
        request_id: None,
        posted_at: None,
        pending: false,
        stop: Some(StopReason::EndTurn),
        parts: non_empty::NonEmpty::new(vec![
            MessagePart::ToolUse {
                id: ToolUseId("t1".into()),
                name: ToolName::native("CreateDocument"),
                status: ToolStatus::Completed,
                detail: ToolDetail::Macro {
                    input: serde_json::json!({ "name": "Q4 Sales Report" }),
                    output: Some(serde_json::json!({ "id": "doc-123" })),
                    error: None,
                },
            },
            MessagePart::Text {
                text: r#"Created <m-document-mention>{"documentId":"folder-9","documentName":"Acme Paper Co.","blockName":"project","blockParams":{}}</m-document-mention> and <m-document-mention>{"documentId":"doc-123","documentName":"Q4 Sales Report","blockName":"md","blockParams":{}}</m-document-mention>."#.into(),
            },
        ])
        .unwrap(),
    }];

    let artifacts = extract_artifacts(&messages);
    assert_eq!(
        artifacts,
        vec![
            SubagentArtifact {
                kind: "md".into(),
                id: "doc-123".into(),
                title: Some("Q4 Sales Report".into()),
            },
            SubagentArtifact {
                kind: "project".into(),
                id: "folder-9".into(),
                title: Some("Acme Paper Co.".into()),
            },
        ]
    );
}

#[tokio::test]
async fn parallel_passive_delegations_launch_immediately_without_inline_beat() {
    let watch = Arc::new(SubagentTurnWatch::default());
    let service = SubagentRunService::new(
        FakeSessions::default(),
        FakeRepo::default(),
        Arc::clone(&watch),
        test_models(),
    )
    .with_passive_inline_beat(Duration::from_secs(10));

    let parent = AgentSessionId::new();
    let started = tokio::time::Instant::now();
    let (first, second) = tokio::join!(
        service.delegate(DelegateCommand {
            owner: test_owner(),
            parent,
            title: "Scan tasks".to_owned(),
            task: "Summarize open tasks.".to_owned(),
            mode: SubagentMode::Passive,
            tier: Some(SubagentTier::Hydrogen),
            cancel: CancellationToken::new(),
        }),
        service.delegate(DelegateCommand {
            owner: test_owner(),
            parent,
            title: "Scan email".to_owned(),
            task: "Summarize unread emails.".to_owned(),
            mode: SubagentMode::Passive,
            tier: Some(SubagentTier::Hydrogen),
            cancel: CancellationToken::new(),
        }),
    );

    let elapsed = started.elapsed();
    let first = first.expect("first delegate succeeds");
    let second = second.expect("second delegate succeeds");
    assert_eq!(first.mode, SubagentMode::Active);
    assert_eq!(first.status, SubagentRunStatus::Running);
    assert_eq!(second.mode, SubagentMode::Active);
    assert_eq!(second.status, SubagentRunStatus::Running);
    assert!(
        elapsed < Duration::from_secs(1),
        "parallel passive fan-out should not wait on the 10s beat, took {elapsed:?}"
    );
}

#[tokio::test]
async fn sibling_completions_coalesce_within_window_into_one_batch() {
    let watch = Arc::new(SubagentTurnWatch::default());
    let store = Arc::new(RecordingNotifications::default());
    let service = SubagentRunService::new(
        FakeSessions::default(),
        FakeRepo::default(),
        Arc::clone(&watch),
        test_models(),
    )
    .with_notifications(Arc::new(NotificationService(store.clone())))
    .with_coalesce_window(Duration::from_millis(250));

    let parent = AgentSessionId::new();
    let run_a = service
        .delegate(DelegateCommand {
            owner: test_owner(),
            parent,
            title: "Scan tasks".to_owned(),
            task: "Summarize open tasks.".to_owned(),
            mode: SubagentMode::Active,
            tier: Some(SubagentTier::Hydrogen),
            cancel: CancellationToken::new(),
        })
        .await
        .unwrap();
    let run_b = service
        .delegate(DelegateCommand {
            owner: test_owner(),
            parent,
            title: "Scan email".to_owned(),
            task: "Summarize unread emails.".to_owned(),
            mode: SubagentMode::Active,
            tier: Some(SubagentTier::Hydrogen),
            cancel: CancellationToken::new(),
        })
        .await
        .unwrap();

    service.sessions.wait_prompted(2).await;
    let (action_a, action_b) = (
        service.sessions.action_id_for(run_a.run_id),
        service.sessions.action_id_for(run_b.run_id),
    );

    // Finish A while B is still running: A should wait inside the coalescing window.
    watch.signal(
        AgentSessionId::new_from_uuid(run_a.run_id),
        TurnSignal::TurnEnded {
            notification_noop: false,
            turn: TurnId(0),
            action_id: Some(action_a),
            stop: StopReason::EndTurn,
            last_text: Some("Tasks summary.".to_owned()),
        },
    );
    tokio::time::sleep(Duration::from_millis(40)).await;
    assert_eq!(
        store.enqueued.lock().unwrap().len(),
        0,
        "first sibling should hold notification briefly while sibling B is still running"
    );

    // Finish B 40ms later: both notifications flush immediately together!
    let flushed = tokio::time::Instant::now();
    watch.signal(
        AgentSessionId::new_from_uuid(run_b.run_id),
        TurnSignal::TurnEnded {
            notification_noop: false,
            turn: TurnId(0),
            action_id: Some(action_b),
            stop: StopReason::EndTurn,
            last_text: Some("Email summary.".to_owned()),
        },
    );

    // Wait for both notifications to arrive.
    let deadline = tokio::time::Instant::now() + Duration::from_secs(1);
    while store.enqueued.lock().unwrap().len() < 2 {
        tokio::time::timeout_at(deadline, store.notify.notified())
            .await
            .expect("coalesced notifications should flush promptly");
    }
    assert!(
        flushed.elapsed() < Duration::from_millis(150),
        "all siblings finished so flush should happen immediately without waiting out coalesce window"
    );
    let enqueued = store.enqueued.lock().unwrap();
    assert_eq!(enqueued.len(), 2);
    assert!(enqueued.iter().all(|n| n.wake && n.session_id == parent));
}

#[tokio::test]
async fn running_subagent_hides_transient_step_failed_rows() {
    let parent = AgentSessionId::new();
    let watch = Arc::new(SubagentTurnWatch::default());
    let repo = FakeRepo::default();
    let service = SubagentRunService::new(
        FakeSessions::default(),
        repo,
        Arc::clone(&watch),
        test_models(),
    );

    let run = service
        .delegate(DelegateCommand {
            owner: test_owner(),
            parent,
            title: "Audit workspace".to_owned(),
            task: "Summarize key docs".to_owned(),
            mode: SubagentMode::Active,
            tier: Some(SubagentTier::Hydrogen),
            cancel: CancellationToken::new(),
        })
        .await
        .unwrap();
    let run_session = AgentSessionId::new_from_uuid(run.run_id);
    service.sessions.wait_prompted(1).await;
    let action_id = service.sessions.action_id_for(run.run_id);

    // Emit a failed/retried step row first: must NEVER populate current_tool or recent_steps.
    watch.signal(
        run_session,
        TurnSignal::Progressed {
            turn: TurnId(0),
            action_id: Some(action_id),
            phase: Some(TurnPhase::Working),
            segments: vec![ProjectedSegment {
                segment: Segment {
                    index: 0,
                    kind: SegmentKind::Activity,
                    start: 0,
                    end: 1,
                    sealed: false,
                    rows: vec![ActivityRow {
                        id: "r1".to_owned(),
                        label: "A step failed".to_owned(),
                        detail: None,
                        status: ActivityStatus::Failed,
                        card: None,
                    }],
                },
                text: None,
            }],
        },
    );
    let list = service.list(&test_owner(), parent).await.unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].tool_count, 1);
    assert_eq!(list[0].current_tool, None);
    assert!(list[0].recent_steps.is_empty());

    // Subsequent calm step plus another transient failure: only the calm step surfaces.
    watch.signal(
        run_session,
        TurnSignal::Progressed {
            turn: TurnId(0),
            action_id: Some(action_id),
            phase: Some(TurnPhase::Working),
            segments: vec![ProjectedSegment {
                segment: Segment {
                    index: 0,
                    kind: SegmentKind::Activity,
                    start: 0,
                    end: 3,
                    sealed: false,
                    rows: vec![
                        ActivityRow {
                            id: "r1".to_owned(),
                            label: "A step failed".to_owned(),
                            detail: None,
                            status: ActivityStatus::Failed,
                            card: None,
                        },
                        ActivityRow {
                            id: "r2".to_owned(),
                            label: "Searching documents".to_owned(),
                            detail: Some("Q3".to_owned()),
                            status: ActivityStatus::Running,
                            card: None,
                        },
                        ActivityRow {
                            id: "r3".to_owned(),
                            label: "Step interrupted".to_owned(),
                            detail: None,
                            status: ActivityStatus::Interrupted,
                            card: None,
                        },
                    ],
                },
                text: None,
            }],
        },
    );
    let list = service.list(&test_owner(), parent).await.unwrap();
    assert_eq!(list[0].tool_count, 3);
    assert_eq!(
        list[0].current_tool.as_deref(),
        Some("Searching documents · Q3")
    );
    assert_eq!(list[0].recent_steps, vec!["Searching documents · Q3"]);
}

#[tokio::test]
async fn cross_owner_or_missing_parent_delegate_fails_closed() {
    let parent = AgentSessionId::new();
    let missing_parent = AgentSessionId::new();
    let owner = test_owner();
    let collaborator = MacroUserIdStr::try_from_email("collaborator@example.com").unwrap();

    let watch = Arc::new(SubagentTurnWatch::default());
    let store = Arc::new(RecordingNotifications::default());
    let repo = FakeRepo::default()
        .with_parent(
            parent,
            Some(parent_session(
                Owner::User(owner.clone()),
                bot_id::MACRO_NEW_BOT_ID,
            )),
        )
        .with_parent(missing_parent, None);

    let service = SubagentRunService::new(
        FakeSessions::default(),
        repo,
        Arc::clone(&watch),
        test_models(),
    )
    .with_notifications(Arc::new(NotificationService(store.clone())));

    // 1. Collaborator (acting_as="requester") cannot attach a child run to Owner's parent session.
    let err = service
        .delegate(DelegateCommand {
            owner: collaborator.clone(),
            parent,
            title: "Collaborator run".to_owned(),
            task: "Try to attach to owner's session".to_owned(),
            mode: SubagentMode::Active,
            tier: None,
            cancel: CancellationToken::new(),
        })
        .await
        .expect_err("cross-owner delegation must be refused");
    assert!(matches!(err, super::SubagentRunError::NotParentOwner));

    // 2. Missing or non-user-owned parent fails closed.
    let err = service
        .delegate(DelegateCommand {
            owner: owner.clone(),
            parent: missing_parent,
            title: "Missing parent".to_owned(),
            task: "Try to delegate from nonexistent parent".to_owned(),
            mode: SubagentMode::Active,
            tier: None,
            cancel: CancellationToken::new(),
        })
        .await
        .expect_err("missing parent must fail closed");
    assert!(matches!(err, super::SubagentRunError::NotParentOwner));

    // 3. Parent lookup error fails closed.
    *service.repo.fail_parent_lookup.lock().unwrap() = true;
    let err = service
        .delegate(DelegateCommand {
            owner: owner.clone(),
            parent,
            title: "Lookup error".to_owned(),
            task: "Try when parent lookup errors".to_owned(),
            mode: SubagentMode::Active,
            tier: None,
            cancel: CancellationToken::new(),
        })
        .await
        .expect_err("lookup error must fail closed");
    assert!(matches!(err, super::SubagentRunError::Internal(_)));
    *service.repo.fail_parent_lookup.lock().unwrap() = false;

    // None of the refused attempts prepared a child session, registered a live run, or armed a wake.
    assert!(service.sessions.prepared.lock().unwrap().is_empty());
    assert!(service.sessions.prompted.lock().unwrap().is_empty());
    assert!(watch.live.is_empty());
    assert!(store.enqueued.lock().unwrap().is_empty());

    // 4. Legitimate owner delegation on their own parent still succeeds cleanly.
    let run = service
        .delegate(DelegateCommand {
            owner,
            parent,
            title: "Owner run".to_owned(),
            task: "Summarize docs".to_owned(),
            mode: SubagentMode::Active,
            tier: None,
            cancel: CancellationToken::new(),
        })
        .await
        .expect("owner delegation should succeed");
    assert_eq!(run.status, SubagentRunStatus::Running);
    assert_eq!(service.sessions.prepared.lock().unwrap().len(), 1);
}

#[test]
fn subagent_turn_watch_atomic_counters_stay_exact_across_insert_overwrite_drop_and_fire() {
    use std::sync::atomic::Ordering;

    let watch = Arc::new(SubagentTurnWatch::default());
    assert_eq!(watch.active_live.load(Ordering::Acquire), 0);
    assert_eq!(watch.active_waiting.load(Ordering::Acquire), 0);

    let owner = MacroUserIdStr::try_from_email("owner@example.com").unwrap();
    let parent = AgentSessionId::new();
    let run_id = AgentSessionId::new();
    let action_1 = AgentActionId::mint();
    let action_2 = AgentActionId::mint();

    // 1. Live record insert, overwrite (MessageRun re-arm), and remove keep active_live exact.
    let make_record = |action_id| super::LiveSubagentRecord {
        run_id,
        parent_id: parent,
        owner: owner.clone(),
        bot_id: bot_id::MACRO_NEW_BOT_ID,
        title: "Check".to_owned(),
        mode: SubagentMode::Active,
        status: SubagentRunStatus::Running,
        model: "google/gemini-3.8-flash".to_owned(),
        tier: Some(SubagentTier::Flash),
        reasoning_effort: None,
        started_at: chrono::Utc::now(),
        finished_at: None,
        tool_count: 0,
        current_tool: None,
        recent_steps: Vec::new(),
        result_preview: None,
        action_id,
        initial_action: false,
        suppressed_wakeup: false,
        pending_wake_since: None,
        startup_cancel: CancellationToken::new(),
        startup_gate: Arc::new(tokio::sync::Mutex::new(())),
    };
    watch.insert_live(run_id, make_record(action_1));
    assert_eq!(watch.active_live.load(Ordering::Acquire), 1);
    watch.insert_live(run_id, make_record(action_2));
    assert_eq!(
        watch.active_live.load(Ordering::Acquire),
        1,
        "overwriting an existing live record must not double-count active_live"
    );
    assert!(watch.remove_live(&run_id).is_some());
    assert_eq!(watch.active_live.load(Ordering::Acquire), 0);
    assert!(watch.remove_live(&run_id).is_none());
    assert_eq!(watch.active_live.load(Ordering::Acquire), 0);

    // 2. Waiting watch insert, overwrite, stale drop, and fire keep active_waiting exact.
    let guard_1 = watch.watch(run_id, action_1);
    assert_eq!(watch.active_waiting.load(Ordering::Acquire), 1);
    let guard_2 = watch.watch(run_id, action_2);
    assert_eq!(
        watch.active_waiting.load(Ordering::Acquire),
        1,
        "overwriting an existing watch must not double-count active_waiting"
    );
    // Dropping the superseded guard_1 must not remove guard_2 or decrement active_waiting.
    drop(guard_1);
    assert_eq!(watch.active_waiting.load(Ordering::Acquire), 1);
    // Firing resolves guard_2 and brings active_waiting back to 0.
    watch.fire(run_id, super::RunEnd::Stopped);
    assert_eq!(watch.active_waiting.load(Ordering::Acquire), 0);
    // Dropping guard_2 after fire must not underflow.
    drop(guard_2);
    assert_eq!(watch.active_waiting.load(Ordering::Acquire), 0);

    // 3. Dropping an unfired guard decrements active_waiting cleanly back to 0.
    let guard_3 = watch.watch(run_id, AgentActionId::mint());
    assert_eq!(watch.active_waiting.load(Ordering::Acquire), 1);
    drop(guard_3);
    assert_eq!(watch.active_waiting.load(Ordering::Acquire), 0);
}

#[tokio::test]
async fn active_delegations_return_immediately_and_launch_concurrently() {
    let sessions = FakeSessions::default();
    let entered_count = Arc::new(AtomicUsize::new(0));
    let entered_notify = Arc::new(tokio::sync::Notify::new());
    let release = CancellationToken::new();
    *sessions.prompt_gate.lock().unwrap() = Some((
        Arc::clone(&entered_count),
        Arc::clone(&entered_notify),
        release.clone(),
    ));

    let watch = Arc::new(SubagentTurnWatch::default());
    let service = SubagentRunService::new(
        sessions,
        FakeRepo::default(),
        Arc::clone(&watch),
        test_models(),
    );

    let parent = AgentSessionId::new();
    // Even while prompt_with_reasoning_effort is blocked on the gate, two
    // sequential active Delegate calls return immediately without waiting.
    let first = service
        .delegate(DelegateCommand {
            owner: test_owner(),
            parent,
            title: "First concurrent child".to_owned(),
            task: "Scan calendar".to_owned(),
            mode: SubagentMode::Active,
            tier: Some(SubagentTier::Hydrogen),
            cancel: CancellationToken::new(),
        })
        .await
        .expect("first active delegate returns immediately");
    let second = service
        .delegate(DelegateCommand {
            owner: test_owner(),
            parent,
            title: "Second concurrent child".to_owned(),
            task: "Scan inbox".to_owned(),
            mode: SubagentMode::Active,
            tier: Some(SubagentTier::Hydrogen),
            cancel: CancellationToken::new(),
        })
        .await
        .expect("second active delegate returns immediately");

    assert_eq!(first.status, SubagentRunStatus::Running);
    assert_eq!(second.status, SubagentRunStatus::Running);

    // Wait until BOTH background launches are concurrently inside prompt_with_reasoning_effort.
    loop {
        let notified = entered_notify.notified();
        tokio::pin!(notified);
        notified.as_mut().enable();
        if entered_count.load(std::sync::atomic::Ordering::SeqCst) >= 2 {
            break;
        }
        notified.await;
    }
    assert!(service.sessions.prompted.lock().unwrap().is_empty());

    // Release the gate and confirm both background launches finish prompting.
    release.cancel();
    service.sessions.wait_prompted(2).await;
    assert_eq!(service.sessions.prompted.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn active_delegation_startup_failure_marks_failed_and_notifies_parent() {
    let sessions = FakeSessions::default();
    *sessions.fail_prompt.lock().unwrap() = true;
    let watch = Arc::new(SubagentTurnWatch::default());
    let store = Arc::new(RecordingNotifications::default());
    let service = SubagentRunService::new(
        sessions,
        FakeRepo::default(),
        Arc::clone(&watch),
        test_models(),
    )
    .with_notifications(Arc::new(NotificationService(store.clone())))
    .with_coalesce_window(Duration::ZERO);

    let parent = AgentSessionId::new();
    let notified = store.notify.notified();
    tokio::pin!(notified);
    notified.as_mut().enable();

    let run = service
        .delegate(DelegateCommand {
            owner: test_owner(),
            parent,
            title: "Failing startup".to_owned(),
            task: "Do work".to_owned(),
            mode: SubagentMode::Active,
            tier: Some(SubagentTier::Hydrogen),
            cancel: CancellationToken::new(),
        })
        .await
        .expect("active delegate returns immediately after prepare");
    assert_eq!(run.status, SubagentRunStatus::Running);

    // Background prompt failure must wake parent with status="failed".
    notified.await;

    let listed = service.list(&test_owner(), parent).await.unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].status, SubagentRunStatus::Failed);
    assert!(
        listed[0]
            .result_preview
            .as_deref()
            .is_some_and(|preview| preview.contains("could not start"))
    );

    let events = store.enqueued.lock().unwrap();
    assert_eq!(events.len(), 1);
    assert!(matches!(
        &events[0].notification.event,
        NotificationEvent::SubagentFinished { run_id, finished }
            if *run_id == run.run_id
                && finished.status == "failed"
                && finished.summary.contains("could not start")
    ));
}

#[tokio::test]
async fn stop_racing_in_flight_active_startup_cancels_child_without_waking_parent() {
    let sessions = FakeSessions::default();
    let entered_count = Arc::new(AtomicUsize::new(0));
    let entered_notify = Arc::new(tokio::sync::Notify::new());
    let release = CancellationToken::new();
    *sessions.prompt_gate.lock().unwrap() = Some((
        Arc::clone(&entered_count),
        Arc::clone(&entered_notify),
        release.clone(),
    ));

    let watch = Arc::new(SubagentTurnWatch::default());
    let store = Arc::new(RecordingNotifications::default());
    let service = SubagentRunService::new(
        sessions,
        FakeRepo::default(),
        Arc::clone(&watch),
        test_models(),
    )
    .with_notifications(Arc::new(NotificationService(store.clone())))
    .with_coalesce_window(Duration::ZERO);

    let parent = AgentSessionId::new();
    let run = service
        .delegate(DelegateCommand {
            owner: test_owner(),
            parent,
            title: "Stop mid-startup".to_owned(),
            task: "Long task".to_owned(),
            mode: SubagentMode::Active,
            tier: Some(SubagentTier::Hydrogen),
            cancel: CancellationToken::new(),
        })
        .await
        .unwrap();

    // Wait until the background task is actively inside prompt_with_reasoning_effort.
    loop {
        let notified = entered_notify.notified();
        tokio::pin!(notified);
        notified.as_mut().enable();
        if entered_count.load(std::sync::atomic::Ordering::SeqCst) >= 1 {
            break;
        }
        notified.await;
    }

    // Stop the run with notify_parent=false while prompt is still in-flight.
    let stopped = service
        .stop(&test_owner(), parent, run.run_id, false)
        .await
        .unwrap();
    assert_eq!(stopped.status, SubagentRunStatus::Cancelled);
    assert_eq!(service.sessions.cancelled.lock().unwrap().len(), 1);

    // Release the prompt gate; background task must issue a follow-up cancel
    // and must NOT wake the parent.
    release.cancel();
    service.sessions.wait_cancelled(2).await;

    let listed = service.list(&test_owner(), parent).await.unwrap();
    assert_eq!(listed[0].status, SubagentRunStatus::Cancelled);
    assert!(store.enqueued.lock().unwrap().is_empty());
}

#[tokio::test]
async fn prepared_reasoning_effort_applied_skips_redundant_prompt_config_round_trip() {
    let sessions = FakeSessions::default();
    *sessions.reasoning_effort_applied.lock().unwrap() = true;
    let watch = Arc::new(SubagentTurnWatch::default());
    let service = SubagentRunService::new(
        sessions,
        FakeRepo::default(),
        Arc::clone(&watch),
        test_models(),
    );

    let parent = AgentSessionId::new();
    let run = service
        .delegate(DelegateCommand {
            owner: test_owner(),
            parent,
            title: "Skip config round trip".to_owned(),
            task: "Check metrics".to_owned(),
            mode: SubagentMode::Active,
            tier: Some(SubagentTier::NeonMedium),
            cancel: CancellationToken::new(),
        })
        .await
        .unwrap();
    assert_eq!(run.reasoning_effort.as_deref(), Some("medium"));

    service.sessions.wait_prompted(1).await;
    assert_eq!(
        service.sessions.prepared.lock().unwrap()[0]
            .reasoning_effort
            .as_deref(),
        Some("medium")
    );
    assert_eq!(
        service.sessions.prompted_efforts.lock().unwrap()[0],
        None,
        "when prepare applied reasoning_effort, prompt must not send a redundant set_config_option"
    );
}

#[test]
fn extract_reasoning_effort_reads_session_new_config_options() {
    use agent_fold_core::session_config::{
        SessionConfigKind, SessionConfigOption, SessionConfigSelectOption,
    };

    let option = |current: &str| SessionConfigOption {
        id: "reasoning_effort".to_owned(),
        name: "Reasoning effort".to_owned(),
        description: None,
        category: Some("thought_level".to_owned()),
        kind: SessionConfigKind::Select {
            current_value: current.to_owned(),
            options: vec![SessionConfigSelectOption {
                value: current.to_owned(),
                name: current.to_owned(),
                description: None,
                group: None,
            }],
        },
    };

    assert_eq!(
        super::extract_reasoning_effort(&[], &[option("low")]).as_deref(),
        Some("low")
    );
    assert_eq!(
        super::extract_reasoning_effort(&[], &[option("default")]),
        None
    );
}

#[tokio::test]
async fn sibling_wake_hold_is_none_for_flag_off_and_non_delegating_sessions() {
    let watch = Arc::new(SubagentTurnWatch::default());
    let flag_off_session = AgentSessionId::new();
    // With zero live subagents (100% of Flag-OFF traffic), sibling_wake_hold returns None.
    assert!(watch.sibling_wake_hold(flag_off_session).is_none());

    let service = SubagentRunService::new(
        FakeSessions::default(),
        FakeRepo::default(),
        Arc::clone(&watch),
        test_models(),
    )
    .with_durable_wakes(true);

    let delegating_parent = AgentSessionId::new();
    service
        .delegate(DelegateCommand {
            owner: test_owner(),
            parent: delegating_parent,
            title: "Active sibling".to_owned(),
            task: "Do work".to_owned(),
            mode: SubagentMode::Active,
            tier: None,
            cancel: CancellationToken::new(),
        })
        .await
        .unwrap();

    // Delegating parent has an active 10s SiblingWakeHold; Flag-OFF session still gets None.
    assert!(watch.sibling_wake_hold(delegating_parent).is_some());
    assert!(watch.sibling_wake_hold(flag_off_session).is_none());
}

#[tokio::test]
async fn message_during_active_startup_waits_for_initial_prompt() {
    let watch = Arc::new(SubagentTurnWatch::default());
    let sessions = Arc::new(FakeSessions::default());
    let entered_count = Arc::new(AtomicUsize::new(0));
    let entered_notify = Arc::new(tokio::sync::Notify::new());
    let release = CancellationToken::new();
    *sessions.prompt_gate.lock().unwrap() = Some((
        Arc::clone(&entered_count),
        Arc::clone(&entered_notify),
        release.clone(),
    ));

    let service = Arc::new(SubagentRunService::new(
        Arc::clone(&sessions),
        FakeRepo::default(),
        Arc::clone(&watch),
        test_models(),
    ));

    let parent = AgentSessionId::new();
    let owner = test_owner();
    let run = service
        .delegate(DelegateCommand {
            owner: owner.clone(),
            parent,
            title: "Initial task".to_owned(),
            task: "First task payload".to_owned(),
            mode: SubagentMode::Active,
            tier: None,
            cancel: CancellationToken::new(),
        })
        .await
        .unwrap();

    // Wait until background startup is actively inside `prompt_with_reasoning_effort`.
    loop {
        let notified = entered_notify.notified();
        tokio::pin!(notified);
        notified.as_mut().enable();
        if entered_count.load(Ordering::SeqCst) >= 1 {
            break;
        }
        notified.await;
    }

    // Racing MessageRun must wait on startup_gate rather than superseding/dropping the initial task.
    let svc_clone = Arc::clone(&service);
    let owner_clone = owner.clone();
    let msg_handle = tokio::spawn(async move {
        svc_clone
            .message(
                &owner_clone,
                parent,
                run.run_id,
                "Follow-up task".to_owned(),
            )
            .await
    });
    tokio::task::yield_now().await;
    assert!(
        sessions.followed_up.lock().unwrap().is_empty(),
        "follow-up must not overtake initial active startup prompt"
    );

    release.cancel();
    let followup_run = msg_handle.await.unwrap().unwrap();
    assert_eq!(followup_run.run_id, run.run_id);

    let initial_prompts = sessions.prompted.lock().unwrap();
    let follow_ups = sessions.followed_up.lock().unwrap();
    assert_eq!(initial_prompts.len(), 1);
    assert_eq!(initial_prompts[0].prompt, "First task payload");
    assert_eq!(follow_ups.len(), 1);
    assert_eq!(follow_ups[0].prompt, "Follow-up task");
}

#[tokio::test]
async fn stop_with_notify_parent_during_startup_error_keeps_cancelled_status() {
    let watch = Arc::new(SubagentTurnWatch::default());
    let sessions = Arc::new(FakeSessions::default());
    let entered_count = Arc::new(AtomicUsize::new(0));
    let entered_notify = Arc::new(tokio::sync::Notify::new());
    let release = CancellationToken::new();
    *sessions.prompt_gate.lock().unwrap() = Some((
        Arc::clone(&entered_count),
        Arc::clone(&entered_notify),
        release.clone(),
    ));
    *sessions.fail_prompt.lock().unwrap() = true;

    let store = Arc::new(RecordingNotifications::default());
    let service = SubagentRunService::new(
        sessions,
        FakeRepo::default(),
        Arc::clone(&watch),
        test_models(),
    )
    .with_notifications(Arc::new(NotificationService(store.clone())))
    .with_coalesce_window(Duration::ZERO);

    let parent = AgentSessionId::new();
    let owner = test_owner();
    let run = service
        .delegate(DelegateCommand {
            owner: owner.clone(),
            parent,
            title: "Cancelled during failing startup".to_owned(),
            task: "Start work".to_owned(),
            mode: SubagentMode::Active,
            tier: None,
            cancel: CancellationToken::new(),
        })
        .await
        .unwrap();

    loop {
        let notified = entered_notify.notified();
        tokio::pin!(notified);
        notified.as_mut().enable();
        if entered_count.load(Ordering::SeqCst) >= 1 {
            break;
        }
        notified.await;
    }

    service
        .stop(&owner, parent, run.run_id, true)
        .await
        .unwrap();
    release.cancel();

    loop {
        let notified = store.notify.notified();
        tokio::pin!(notified);
        notified.as_mut().enable();
        if !store.enqueued.lock().unwrap().is_empty() {
            break;
        }
        notified.await;
    }
    let run_id = AgentSessionId::new_from_uuid(run.run_id);
    assert_eq!(
        watch.live.get(&run_id).unwrap().status,
        SubagentRunStatus::Cancelled,
        "startup error after stop(notify_parent: true) must preserve Cancelled status"
    );
    let notifications = store.enqueued.lock().unwrap();
    match &notifications[0].notification.event {
        NotificationEvent::SubagentFinished { finished, .. } => {
            assert_eq!(finished.status, "cancelled");
        }
        other => panic!("unexpected notification event: {other:?}"),
    }
}

#[derive(Default)]
struct RecordingWakeTrigger {
    woken: Mutex<Vec<AgentSessionId>>,
    notify: tokio::sync::Notify,
}

impl RecordingWakeTrigger {
    async fn wait_for(&self, count: usize) {
        loop {
            let notified = self.notify.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            if self.woken.lock().unwrap().len() >= count {
                return;
            }
            notified.await;
        }
    }
}

impl crate::notifications::NotificationWakeTrigger for RecordingWakeTrigger {
    fn wake(&self, session: AgentSessionId) {
        self.woken.lock().unwrap().push(session);
        self.notify.notify_waiters();
    }
}

#[tokio::test]
async fn final_durable_sibling_wakes_parent_immediately_without_poll_or_debounce() {
    let watch = Arc::new(SubagentTurnWatch::default());
    let store = Arc::new(RecordingNotifications::default());
    let wake_trigger = Arc::new(RecordingWakeTrigger::default());
    let service = SubagentRunService::new(
        FakeSessions::default(),
        FakeRepo::default(),
        Arc::clone(&watch),
        test_models(),
    )
    .with_notifications(Arc::new(NotificationService(store.clone())))
    .with_durable_wakes(true)
    .with_wake_trigger(wake_trigger.clone());

    let parent = AgentSessionId::new();
    let unrelated = AgentSessionId::new();
    let owner = test_owner();
    let run1 = service
        .delegate(DelegateCommand {
            owner: owner.clone(),
            parent,
            title: "First sibling".to_owned(),
            task: "Task 1".to_owned(),
            mode: SubagentMode::Active,
            tier: None,
            cancel: CancellationToken::new(),
        })
        .await
        .unwrap();
    let run2 = service
        .delegate(DelegateCommand {
            owner,
            parent,
            title: "Second sibling".to_owned(),
            task: "Task 2".to_owned(),
            mode: SubagentMode::Active,
            tier: None,
            cancel: CancellationToken::new(),
        })
        .await
        .unwrap();

    service.sessions.wait_prompted(2).await;

    // First sibling completes while second is still running: notification is
    // persisted, hold-expiry timer is armed, and parent is NOT woken yet.
    let child1 = AgentSessionId::new_from_uuid(run1.run_id);
    watch.signal(
        child1,
        TurnSignal::TurnEnded {
            turn: TurnId(1),
            action_id: Some(service.sessions.action_id_for(run1.run_id)),
            stop: StopReason::EndTurn,
            last_text: Some("Result 1".to_owned()),
            notification_noop: false,
        },
    );
    loop {
        let notified = store.notify.notified();
        tokio::pin!(notified);
        notified.as_mut().enable();
        if !store.enqueued.lock().unwrap().is_empty() {
            break;
        }
        notified.await;
    }
    tokio::task::yield_now().await;
    assert!(
        wake_trigger.woken.lock().unwrap().is_empty(),
        "earlier sibling completion must wait for still-running sibling before waking"
    );
    assert!(
        watch.wake_deadlines.contains_key(&parent),
        "earlier sibling completion must arm a hold-expiry deadline timer"
    );
    assert!(
        !watch.wake_deadlines.contains_key(&unrelated),
        "Flag-OFF / non-delegating sessions must never receive a wake deadline"
    );

    // Final sibling completes: parent must be woken IMMEDIATELY with zero poll
    // wait or debounce, and the hold-expiry timer must be cancelled.
    let child2 = AgentSessionId::new_from_uuid(run2.run_id);
    watch.signal(
        child2,
        TurnSignal::TurnEnded {
            turn: TurnId(1),
            action_id: Some(service.sessions.action_id_for(run2.run_id)),
            stop: StopReason::EndTurn,
            last_text: Some("Result 2".to_owned()),
            notification_noop: false,
        },
    );
    wake_trigger.wait_for(1).await;
    assert_eq!(wake_trigger.woken.lock().unwrap().as_slice(), &[parent]);
    assert!(
        !watch.wake_deadlines.contains_key(&parent),
        "final sibling wake must cancel and remove the hold-expiry timer"
    );
}

#[tokio::test]
async fn stop_without_notify_of_last_sibling_wakes_parent_for_held_siblings() {
    let watch = Arc::new(SubagentTurnWatch::default());
    let store = Arc::new(RecordingNotifications::default());
    let wake_trigger = Arc::new(RecordingWakeTrigger::default());
    let service = SubagentRunService::new(
        FakeSessions::default(),
        FakeRepo::default(),
        Arc::clone(&watch),
        test_models(),
    )
    .with_notifications(Arc::new(NotificationService(store.clone())))
    .with_durable_wakes(true)
    .with_wake_trigger(wake_trigger.clone());

    let parent = AgentSessionId::new();
    let owner = test_owner();
    let run1 = service
        .delegate(DelegateCommand {
            owner: owner.clone(),
            parent,
            title: "Finished sibling".to_owned(),
            task: "Task 1".to_owned(),
            mode: SubagentMode::Active,
            tier: None,
            cancel: CancellationToken::new(),
        })
        .await
        .unwrap();
    let run2 = service
        .delegate(DelegateCommand {
            owner: owner.clone(),
            parent,
            title: "Stopped sibling".to_owned(),
            task: "Task 2".to_owned(),
            mode: SubagentMode::Active,
            tier: None,
            cancel: CancellationToken::new(),
        })
        .await
        .unwrap();
    service.sessions.wait_prompted(2).await;

    // Sibling #1 finishes and is held by Sibling #2.
    watch.signal(
        AgentSessionId::new_from_uuid(run1.run_id),
        TurnSignal::TurnEnded {
            turn: TurnId(1),
            action_id: Some(service.sessions.action_id_for(run1.run_id)),
            stop: StopReason::EndTurn,
            last_text: Some("Result 1".to_owned()),
            notification_noop: false,
        },
    );
    loop {
        let notified = store.notify.notified();
        tokio::pin!(notified);
        notified.as_mut().enable();
        if !store.enqueued.lock().unwrap().is_empty() {
            break;
        }
        notified.await;
    }
    assert!(wake_trigger.woken.lock().unwrap().is_empty());

    // Stopping Sibling #2 with notify_parent = false clears the last pending
    // sibling and must immediately wake parent so Sibling #1 is not stuck
    // waiting for periodic recovery.
    service
        .stop(&owner, parent, run2.run_id, false)
        .await
        .unwrap();
    wake_trigger.wait_for(1).await;
    assert_eq!(wake_trigger.woken.lock().unwrap().as_slice(), &[parent]);
    assert!(!watch.wake_deadlines.contains_key(&parent));
}

#[tokio::test(start_paused = true)]
async fn slow_sibling_wakes_parent_at_hold_expiry_without_recovery_poll() {
    let watch = Arc::new(SubagentTurnWatch::default());
    let store = Arc::new(RecordingNotifications::default());
    let wake_trigger = Arc::new(RecordingWakeTrigger::default());
    let service = SubagentRunService::new(
        FakeSessions::default(),
        FakeRepo::default(),
        Arc::clone(&watch),
        test_models(),
    )
    .with_notifications(Arc::new(NotificationService(store.clone())))
    .with_durable_wakes(true)
    .with_wake_trigger(wake_trigger.clone());

    let parent = AgentSessionId::new();
    let owner = test_owner();
    let run1 = service
        .delegate(DelegateCommand {
            owner: owner.clone(),
            parent,
            title: "Fast sibling 1".to_owned(),
            task: "Task 1".to_owned(),
            mode: SubagentMode::Active,
            tier: None,
            cancel: CancellationToken::new(),
        })
        .await
        .unwrap();
    let run2 = service
        .delegate(DelegateCommand {
            owner: owner.clone(),
            parent,
            title: "Fast sibling 2".to_owned(),
            task: "Task 2".to_owned(),
            mode: SubagentMode::Active,
            tier: None,
            cancel: CancellationToken::new(),
        })
        .await
        .unwrap();
    let _run3 = service
        .delegate(DelegateCommand {
            owner,
            parent,
            title: "Slow sibling 3".to_owned(),
            task: "Task 3".to_owned(),
            mode: SubagentMode::Active,
            tier: None,
            cancel: CancellationToken::new(),
        })
        .await
        .unwrap();
    service.sessions.wait_prompted(3).await;

    // Sibling #1 finishes at t = 0 while Sibling #2 and #3 are still running.
    watch.signal(
        AgentSessionId::new_from_uuid(run1.run_id),
        TurnSignal::TurnEnded {
            turn: TurnId(1),
            action_id: Some(service.sessions.action_id_for(run1.run_id)),
            stop: StopReason::EndTurn,
            last_text: Some("Result 1".to_owned()),
            notification_noop: false,
        },
    );
    loop {
        let notified = store.notify.notified();
        tokio::pin!(notified);
        notified.as_mut().enable();
        if store.enqueued.lock().unwrap().len() >= 1 {
            break;
        }
        notified.await;
    }

    // Sibling #2 finishes at t = 3s while Sibling #3 is still running; it must
    // NOT push back the original 10s deadline from Sibling #1.
    tokio::time::advance(Duration::from_secs(3)).await;
    watch.signal(
        AgentSessionId::new_from_uuid(run2.run_id),
        TurnSignal::TurnEnded {
            turn: TurnId(1),
            action_id: Some(service.sessions.action_id_for(run2.run_id)),
            stop: StopReason::EndTurn,
            last_text: Some("Result 2".to_owned()),
            notification_noop: false,
        },
    );
    loop {
        let notified = store.notify.notified();
        tokio::pin!(notified);
        notified.as_mut().enable();
        if store.enqueued.lock().unwrap().len() >= 2 {
            break;
        }
        notified.await;
    }

    // At t = 9s, still before the 10s hold expiry: zero wakes yet.
    tokio::time::advance(Duration::from_secs(6)).await;
    tokio::task::yield_now().await;
    assert!(wake_trigger.woken.lock().unwrap().is_empty());

    // At t = 10.1s (right past 10s + 50ms slack from Sibling #1): deadline timer
    // wakes parent automatically without any recover_notifications poll!
    tokio::time::advance(Duration::from_millis(1_100)).await;
    wake_trigger.wait_for(1).await;
    assert_eq!(wake_trigger.woken.lock().unwrap().as_slice(), &[parent]);
}

/// A custom agent, as a person makes one in Settings.
fn custom_agent() -> bot_id::BotId {
    bot_id::BotId::new_from_uuid(uuid::Uuid::from_u128(0xa5e7))
}

fn delegate(parent: AgentSessionId, mode: SubagentMode) -> DelegateCommand {
    DelegateCommand {
        owner: test_owner(),
        parent,
        title: "List documents".to_owned(),
        task: "List my documents.".to_owned(),
        mode,
        tier: None,
        cancel: CancellationToken::new(),
    }
}

/// A run acts as its parent's agent, never Macro: it opens, is prompted,
/// stopped and messaged as that agent, so the agent's permissions apply.
#[tokio::test]
async fn a_run_acts_as_its_parents_agent_from_open_to_follow_up() {
    let parent = AgentSessionId::new();
    let watch = Arc::new(SubagentTurnWatch::default());
    let service = SubagentRunService::new(
        FakeSessions::default(),
        FakeRepo::default().with_parent(
            parent,
            Some(parent_session(Owner::User(test_owner()), custom_agent())),
        ),
        Arc::clone(&watch),
        test_models(),
    );

    let run = service
        .delegate(delegate(parent, SubagentMode::Active))
        .await
        .unwrap();
    service.sessions.wait_prompted(1).await;
    {
        let prepared = service.sessions.prepared.lock().unwrap();
        let [prepared] = prepared.as_slice() else {
            panic!("one run opened");
        };
        assert_eq!(prepared.selection.bot_id, custom_agent());
        assert_eq!(prepared.selection.owner, test_owner());
        // The persona's own instructions; the runtime adds the subagent role.
        assert_eq!(prepared.instructions, None);
        assert_eq!(prepared.parent_session_id, Some(parent));
    }
    assert_eq!(
        service.sessions.prompted.lock().unwrap()[0].action.bot_id,
        custom_agent()
    );

    service
        .stop(&test_owner(), parent, run.run_id, false)
        .await
        .unwrap();
    service
        .message(&test_owner(), parent, run.run_id, "Also tasks.".to_owned())
        .await
        .unwrap();
    assert_eq!(
        service.sessions.cancelled.lock().unwrap()[0].bot_id,
        custom_agent()
    );
    assert_eq!(
        service.sessions.followed_up.lock().unwrap()[0]
            .action
            .bot_id,
        custom_agent()
    );
}

/// A run this replica doesn't hold live (after a restart) is stopped and
/// messaged as the agent its own row names.
#[tokio::test]
async fn a_persisted_run_is_controlled_as_the_agent_on_its_row() {
    let parent = AgentSessionId::new();
    let run = AgentSessionId::new();
    let repo = FakeRepo::default();
    repo.children.lock().unwrap().push(ChildRun {
        id: run,
        bot_id: custom_agent(),
        model: "google/gemini-4-hydrogen".to_owned(),
        created_at: chrono::Utc::now(),
    });
    let service = SubagentRunService::new(
        FakeSessions::default(),
        repo,
        Arc::new(SubagentTurnWatch::default()),
        test_models(),
    );

    service
        .stop(&test_owner(), parent, run.as_uuid(), false)
        .await
        .unwrap();
    service.watch.remove_live(&run);
    service
        .message(&test_owner(), parent, run.as_uuid(), "Again.".to_owned())
        .await
        .unwrap();

    assert_eq!(
        service.sessions.cancelled.lock().unwrap()[0].bot_id,
        custom_agent()
    );
    assert_eq!(
        service.sessions.followed_up.lock().unwrap()[0]
            .action
            .bot_id,
        custom_agent()
    );
}

/// A parent that is itself a run has the agent it inherited on its row, and
/// passes it on: inheritance holds at any depth.
#[tokio::test]
async fn a_run_delegated_from_a_run_keeps_the_inherited_agent() {
    let top = AgentSessionId::new();
    let service = SubagentRunService::new(
        FakeSessions::default(),
        FakeRepo::default().with_parent(
            top,
            Some(parent_session(Owner::User(test_owner()), custom_agent())),
        ),
        Arc::new(SubagentTurnWatch::default()),
        test_models(),
    );
    let first = service
        .delegate(delegate(top, SubagentMode::Active))
        .await
        .unwrap();
    // The first run's row, as it was stored when it opened.
    let stored_bot = service.sessions.prepared.lock().unwrap()[0]
        .selection
        .bot_id;
    let first = AgentSessionId::new_from_uuid(first.run_id);
    service.repo.parents.lock().unwrap().insert(
        first,
        Some(parent_session(Owner::User(test_owner()), stored_bot)),
    );

    service
        .delegate(delegate(first, SubagentMode::Active))
        .await
        .unwrap();

    let prepared = service.sessions.prepared.lock().unwrap();
    assert_eq!(prepared[1].selection.bot_id, custom_agent());
    assert_eq!(prepared[1].parent_session_id, Some(first));
}

/// Only a parent a person owns, delegated by that person, gives a run an
/// identity; a bot- or team-owned session gives none.
#[test]
fn only_the_parents_owner_gets_a_run_identity() {
    let owned = parent_session(Owner::User(test_owner()), custom_agent());
    let identity = owned.run_identity(&test_owner()).unwrap();
    assert_eq!(identity.owner, test_owner());
    assert_eq!(identity.bot_id, custom_agent());

    let collaborator = MacroUserIdStr::try_from_email("collaborator@example.com").unwrap();
    assert!(matches!(
        owned.run_identity(&collaborator),
        Err(super::SubagentRunError::NotParentOwner)
    ));
    for owner in [
        Owner::Bot(custom_agent()),
        Owner::Team(uuid::Uuid::from_u128(7)),
    ] {
        assert!(matches!(
            parent_session(owner, custom_agent()).run_identity(&test_owner()),
            Err(super::SubagentRunError::NotParentOwner)
        ));
    }
}

/// Serves only Anthropic models, like an agent on its own Anthropic key.
struct AnthropicKey;

impl AgentKeyModels for AnthropicKey {
    fn serves<'a>(
        &'a self,
        agent: bot_id::BotId,
        owner: &'a MacroUserIdStr<'static>,
        model: &'a str,
    ) -> BoxFuture<'a, bool> {
        assert_eq!(agent, custom_agent());
        assert_eq!(*owner, test_owner());
        Box::pin(async move { model.starts_with("anthropic/") })
    }
}

/// A tier model the agent's own key doesn't serve gives way to the model the
/// parent runs on, at its default effort; a model the key serves stays.
#[tokio::test]
async fn an_agent_on_its_own_key_runs_tiers_its_key_cant_serve_on_the_parents_model() {
    let parent = AgentSessionId::new();
    let service = SubagentRunService::new(
        FakeSessions::default(),
        FakeRepo::default().with_parent(
            parent,
            Some(parent_session(Owner::User(test_owner()), custom_agent())),
        ),
        Arc::new(SubagentTurnWatch::default()),
        test_models(),
    )
    .with_agent_key_models(Arc::new(AnthropicKey));

    let fallback = service
        .delegate(delegate(parent, SubagentMode::Active))
        .await
        .unwrap();
    let smart = service
        .delegate(DelegateCommand {
            tier: Some(SubagentTier::Smart),
            ..delegate(parent, SubagentMode::Active)
        })
        .await
        .unwrap();

    assert_eq!(fallback.model, PARENT_MODEL);
    assert_eq!(fallback.reasoning_effort, None);
    assert_eq!(smart.model, "anthropic/claude-opus-5-5");
    let prepared = service.sessions.prepared.lock().unwrap();
    assert_eq!(prepared[0].selection.model.as_deref(), Some(PARENT_MODEL));
    assert_eq!(prepared[0].reasoning_effort, None);
    assert_eq!(
        prepared[1].selection.model.as_deref(),
        Some("anthropic/claude-opus-5-5")
    );
}

/// The run's log: its task, then a call held for the owner's approval.
fn held_run_log(
    run: AgentSessionId,
    status: agent_runtime_protocol_core::tool_approval::ToolApprovalStatus,
) -> Vec<StoredAgentSessionLog> {
    use agent_runtime_protocol_core::tool_approval::{ToolApprovalNotice, ToolApprovalStatus};
    let pending = |status| ToolApprovalNotice {
        approval_id: "approval-1".to_owned(),
        server_slug: "macro-sdk".to_owned(),
        server_name: "Macro".to_owned(),
        tool_name: "ExecuteCode".to_owned(),
        arguments: serde_json::json!({"methods": ["Document.list"], "sdk": "export async function main() {}"}),
        requested_by: Some(test_owner().as_ref().to_owned()),
        status,
        resolved_by: None,
        remembered: false,
        approver: Some(test_owner().as_ref().to_owned()),
    };
    let mut entries = agent_fold_core::testing::parse_log_as(
        run,
        r#"{"direction":"to_runtime","content":{"type":"acp","jsonrpc":"2.0","id":1,"method":"session/prompt","params":{"sessionId":"s","prompt":[{"type":"text","text":"List my documents."}]}}}"#,
    );
    let notice = |notice: ToolApprovalNotice| crate::model::AgentSessionLog {
        agent_session_id: run,
        user_id: None,
        content: crate::model::Message::ToServer(notice.to_server_message()),
        logged_at: None,
    };
    entries.push(notice(pending(ToolApprovalStatus::Pending)));
    if status != ToolApprovalStatus::Pending {
        entries.push(notice(pending(status)));
    }
    entries
        .into_iter()
        .map(|entry| StoredAgentSessionLog {
            id: macro_uuid::generate_uuid_v7(),
            created_at: chrono::Utc::now(),
            entry,
        })
        .collect()
}

/// The parent's run list carries a held run's pending approvals, for the
/// parent to show and its owner to answer on the run; once answered, none.
#[tokio::test]
async fn a_held_runs_snapshot_lists_its_pending_approvals_until_answered() {
    use agent_runtime_protocol_core::tool_approval::ToolApprovalStatus;
    let parent = AgentSessionId::new();
    let run = AgentSessionId::new();
    let repo = FakeRepo::default();
    repo.children.lock().unwrap().push(ChildRun {
        id: run,
        bot_id: custom_agent(),
        model: "google/gemini-4-hydrogen".to_owned(),
        created_at: chrono::Utc::now(),
    });
    repo.logs
        .lock()
        .unwrap()
        .insert(run, held_run_log(run, ToolApprovalStatus::Pending));
    let service = SubagentRunService::new(
        FakeSessions::default(),
        repo,
        Arc::new(SubagentTurnWatch::default()),
        test_models(),
    );

    let list = service.list(&test_owner(), parent).await.unwrap();
    let [snapshot] = list.as_slice() else {
        panic!("one run");
    };
    let wire = serde_json::to_value(snapshot).unwrap();
    assert_eq!(
        wire["pendingApprovals"],
        serde_json::json!([{
            "approvalId": "approval-1",
            "serverSlug": "macro-sdk",
            "serverName": "Macro",
            "toolName": "ExecuteCode",
            "arguments": {"methods": ["Document.list"], "sdk": "export async function main() {}"},
            "requestedBy": "macro|owner@example.com",
            "approver": "macro|owner@example.com",
        }])
    );

    service
        .repo
        .logs
        .lock()
        .unwrap()
        .insert(run, held_run_log(run, ToolApprovalStatus::Approved));
    let list = service.list(&test_owner(), parent).await.unwrap();
    assert!(list[0].pending_approvals.is_empty());
    let wire = serde_json::to_value(&list[0]).unwrap();
    assert!(wire.get("pendingApprovals").is_none(), "omitted when empty");
}

/// A run's log as stored: its task, a reply in progress, and, once `ended`,
/// the turn's stop.
fn mid_turn_run_log(run: AgentSessionId, ended: bool) -> Vec<StoredAgentSessionLog> {
    let mut lines = vec![
        r#"{"direction":"to_runtime","content":{"type":"acp","jsonrpc":"2.0","id":"agent_session:1","method":"session/prompt","params":{"sessionId":"s","prompt":[{"type":"text","text":"Search five times."}]}}}"#,
        r#"{"direction":"to_server","content":{"type":"acp","jsonrpc":"2.0","method":"session/update","params":{"sessionId":"s","update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"Searching now."}}}}}"#,
    ];
    if ended {
        lines.push(
            r#"{"direction":"to_server","content":{"type":"acp","jsonrpc":"2.0","id":"agent_session:1","result":{"stopReason":"end_turn"}}}"#,
        );
    }
    agent_fold_core::testing::parse_log_as(run, &lines.join("\n"))
        .into_iter()
        .map(|entry| StoredAgentSessionLog {
            id: macro_uuid::generate_uuid_v7(),
            created_at: chrono::Utc::now(),
            entry,
        })
        .collect()
}

/// A replica that isn't running the child reads it from its log: a turn still
/// open there is a run still working, never `completed` before it ends.
#[tokio::test]
async fn a_run_another_replica_is_running_lists_as_running_until_its_turn_ends() {
    let parent = AgentSessionId::new();
    let run = AgentSessionId::new();
    let repo = FakeRepo::default();
    repo.children.lock().unwrap().push(ChildRun {
        id: run,
        bot_id: custom_agent(),
        model: "google/gemini-4-hydrogen".to_owned(),
        created_at: chrono::Utc::now(),
    });
    repo.logs
        .lock()
        .unwrap()
        .insert(run, mid_turn_run_log(run, false));
    let service = SubagentRunService::new(
        FakeSessions::default(),
        repo,
        Arc::new(SubagentTurnWatch::default()),
        test_models(),
    );

    let list = service.list(&test_owner(), parent).await.unwrap();
    assert_eq!(list[0].status, SubagentRunStatus::Running);
    assert!(list[0].finished_at.is_none());

    service
        .repo
        .logs
        .lock()
        .unwrap()
        .insert(run, mid_turn_run_log(run, true));
    let list = service.list(&test_owner(), parent).await.unwrap();
    assert_eq!(list[0].status, SubagentRunStatus::Completed);
    assert!(list[0].finished_at.is_some());
}
