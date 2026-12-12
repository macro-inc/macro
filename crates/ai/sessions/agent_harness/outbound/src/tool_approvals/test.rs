use std::sync::Mutex;

use agent_client_protocol::RawJsonRpcMessage;
use agent_egress_core::error::EgressError;
use agent_egress_core::model::AgentSessionId;
use agent_runtime_protocol_core::action::AgentActionId;
use agent_session_core::error::AgentSessionError;
use agent_session_core::service::MockAgentSessionService;
use agent_session_core::testing::RecordingLifecyclePublisher;
use bot_id::BotId;
use macro_uuid::Uuid;
use {
    agent_egress_core::approval::ApprovalAnswer, agent_egress_core::approval::ToolApprovalError,
    agent_egress_core::approval::ToolApprovalId,
};
use {
    agent_runtime_protocol_core::schema::v0::AcpMessage,
    agent_runtime_protocol_core::schema::v0::ToServerMessage,
};
use {
    agent_runtime_protocol_core::tool_approval::ToolApprovalNotice,
    agent_runtime_protocol_core::tool_approval::ToolApprovalStatus,
};
use {
    agent_session_core::events::SessionDeletedMetadata,
    agent_session_core::events::SessionIdentity,
    agent_session_core::events::SessionRenamedMetadata,
    agent_session_core::events::SessionStoppedMetadata,
};

use super::*;
use agent_harness_core::notifications::PlannedNotification;

#[derive(Default)]
struct RecordingReleases(Mutex<Vec<AgentSessionId>>);

impl ToolApprovalAnswers for RecordingReleases {
    async fn answer(
        &self,
        _session: AgentSessionId,
        _id: ToolApprovalId,
        _answer: ApprovalAnswer,
        _by: &MacroUserIdStr<'static>,
        _by_person: bool,
    ) -> Result<ToolApproval, ToolApprovalError> {
        unimplemented!("releases only")
    }

    async fn release_session(&self, session: AgentSessionId) -> Result<(), EgressError> {
        self.0.lock().unwrap().push(session);
        Ok(())
    }
}

fn identity(session: AgentSessionId) -> SessionIdentity {
    SessionIdentity {
        session_id: session,
        session_name: "Session".to_owned(),
        bot_id: BotId::new_from_uuid(Uuid::from_u128(1)),
        bot_name: "Macro".to_owned(),
        owner_id: MacroUserIdStr::try_from_email("owner@macro.com").unwrap(),
        origin: None,
        audience: Vec::new(),
        source: agent_session_core::model::SessionSource::User,
    }
}

#[tokio::test]
async fn stopping_or_deleting_a_session_releases_its_held_calls_before_publishing() {
    let releases = Arc::new(RecordingReleases::default());
    let published = RecordingLifecyclePublisher::new();
    let publisher = ReleaseHeldCallsOnTurnEnd::new(published.clone(), Arc::clone(&releases));
    let stopped = AgentSessionId::new();
    let deleted = AgentSessionId::new();
    let renamed = AgentSessionId::new();

    publisher
        .publish(AgentSessionLifecycleEvent::Stopped(
            SessionStoppedMetadata {
                identity: identity(stopped),
                reason: "closed".to_owned(),
                turn_in_flight: None,
            },
        ))
        .await;
    publisher
        .publish(AgentSessionLifecycleEvent::Deleted(
            SessionDeletedMetadata {
                identity: identity(deleted),
            },
        ))
        .await;
    publisher
        .publish(AgentSessionLifecycleEvent::Renamed(
            SessionRenamedMetadata {
                identity: identity(renamed),
            },
        ))
        .await;

    assert_eq!(*releases.0.lock().unwrap(), [stopped, deleted]);
    assert_eq!(published.published().len(), 3, "every fact still goes out");
}

#[derive(Clone, Default)]
struct RecordingNotifier(Arc<Mutex<Vec<PlannedNotification>>>);

impl AgentSessionNotifier for RecordingNotifier {
    fn notify(
        &self,
        notification: PlannedNotification,
    ) -> Pin<Box<dyn Future<Output = ()> + Send + '_>> {
        self.0.lock().unwrap().push(notification);
        Box::pin(async {})
    }
}

#[derive(Clone, Default)]
struct RecordingHeldCalls(Arc<Mutex<Vec<(AgentSessionId, ToolApprovalChange)>>>);

impl HeldToolCallObserver for RecordingHeldCalls {
    fn changed(&self, session: AgentSessionId, change: ToolApprovalChange) {
        self.0.lock().unwrap().push((session, change));
    }
}

#[derive(Clone, Default)]
struct RecordingLists(Arc<Mutex<Vec<AgentSessionId>>>);

impl SessionListSignal for RecordingLists {
    async fn session_changed(&self, session: AgentSessionId) -> Result<(), rootcause::Report> {
        self.0.lock().unwrap().push(session);
        Ok(())
    }
}

fn approval(session: AgentSessionId, status: ToolApprovalStatus) -> ToolApproval {
    ToolApproval {
        id: ToolApprovalId::mint(),
        session,
        turn_action_id: AgentActionId::mint(),
        request_id: serde_json::json!(1),
        owner: MacroUserIdStr::try_from_email("owner@macro.com").unwrap(),
        requested_by: Some(MacroUserIdStr::try_from_email("asker@macro.com").unwrap()),
        server_slug: "macro".to_owned(),
        server_name: "Macro".to_owned(),
        tool_name: "ListEmails".to_owned(),
        arguments: serde_json::json!({}),
        status,
        resolved_by: None,
        remembered: false,
    }
}

fn notice_of(message: &ToServerMessage) -> ToolApprovalNotice {
    let ToServerMessage::Acp(AcpMessage(RawJsonRpcMessage::Notification(frame))) = message else {
        panic!("a notice is a notification");
    };
    ToolApprovalNotice::from_notification(&frame.method, frame.params.as_ref()).unwrap()
}

#[tokio::test]
async fn every_state_of_a_held_call_is_recorded_and_told_to_the_harness() {
    let session = AgentSessionId::new();
    let recorded: Arc<Mutex<Vec<ToolApprovalNotice>>> = Arc::default();
    let mut sessions = MockAgentSessionService::new();
    let frames = Arc::clone(&recorded);
    sessions
        .expect_record_frame()
        .times(2)
        .returning(move |id, message| {
            assert_eq!(id, session);
            frames.lock().unwrap().push(notice_of(&message));
            Box::pin(async { Ok(()) })
        });
    // The owner's notification reads the session; a lookup that fails
    // costs the notification and nothing else.
    sessions
        .expect_get_session()
        .returning(move |_| Box::pin(async move { Err(AgentSessionError::Disconnected(session)) }));
    let notifier = RecordingNotifier::default();
    let held = RecordingHeldCalls::default();
    let lists = RecordingLists::default();
    let announcer =
        SessionToolApprovalAnnouncer::new(sessions, notifier.clone(), held.clone(), lists.clone());

    let pending = approval(session, ToolApprovalStatus::Pending);
    announcer.requested(&pending, &pending.owner).await;
    announcer
        .resolved(&ToolApproval {
            status: ToolApprovalStatus::Approved,
            ..pending.clone()
        })
        .await;

    let recorded = recorded.lock().unwrap();
    assert_eq!(
        recorded
            .iter()
            .map(|notice| notice.status)
            .collect::<Vec<_>>(),
        [ToolApprovalStatus::Pending, ToolApprovalStatus::Approved]
    );
    assert_eq!(recorded[0].approval_id, pending.id.to_string());
    assert!(notifier.0.lock().unwrap().is_empty());
    assert!(lists.0.lock().unwrap().is_empty());
    assert_eq!(
        *held.0.lock().unwrap(),
        [
            (
                session,
                ToolApprovalChange::Held(HeldToolCall {
                    approval_id: pending.id.to_string(),
                    server_slug: "macro".to_owned(),
                    server_name: "Macro".to_owned(),
                    tool_name: "ListEmails".to_owned(),
                })
            ),
            (
                session,
                ToolApprovalChange::Settled {
                    approval_id: pending.id.to_string(),
                }
            ),
        ]
    );
}

/// A subagent run's held call stays in the run's log, but its owner is told
/// under the conversation (the notification opens the parent), and the
/// parent's list row is re-read when the hold starts and when it ends.
#[tokio::test]
async fn a_subagent_runs_held_call_reaches_its_owner_through_the_parent() {
    let parent = agent_session_core::testing::test_agent_session(AgentSessionId::new());
    let run = agent_session_core::model::AgentSession {
        parent_session_id: Some(parent.id),
        ..agent_session_core::testing::test_agent_session(AgentSessionId::new())
    };
    let recorded: Arc<Mutex<Vec<AgentSessionId>>> = Arc::default();
    let mut sessions = MockAgentSessionService::new();
    let frames = Arc::clone(&recorded);
    sessions.expect_record_frame().returning(move |id, _| {
        frames.lock().unwrap().push(id);
        Box::pin(async { Ok(()) })
    });
    let rows = [parent.clone(), run.clone()];
    sessions.expect_get_session().returning(move |id| {
        let row = rows.iter().find(|row| row.id == id).cloned();
        Box::pin(async move { row.ok_or(AgentSessionError::NotFound(id)) })
    });
    let parent_bot = parent.bot_id;
    sessions.expect_session_bot().returning(move |id| {
        assert_eq!(id, parent_bot);
        Box::pin(async move {
            Ok(agent_session_core::model::SessionBot {
                id,
                name: "Asker".to_owned(),
                handle: "asker".to_owned(),
                avatar_url: None,
            })
        })
    });
    let parent_id = parent.id;
    sessions.expect_session_participants().returning(move |id| {
        assert_eq!(id, parent_id);
        Box::pin(async { Ok(Vec::new()) })
    });
    let notifier = RecordingNotifier::default();
    let lists = RecordingLists::default();
    let announcer = SessionToolApprovalAnnouncer::new(
        sessions,
        notifier.clone(),
        RecordingHeldCalls::default(),
        lists.clone(),
    );

    let pending = approval(run.id, ToolApprovalStatus::Pending);
    announcer.requested(&pending, &pending.owner).await;
    announcer
        .resolved(&ToolApproval {
            status: ToolApprovalStatus::Approved,
            ..pending.clone()
        })
        .await;

    assert_eq!(
        *recorded.lock().unwrap(),
        [run.id, run.id],
        "frames stay in the run"
    );
    assert_eq!(*lists.0.lock().unwrap(), [parent.id, parent.id]);
    let notified = notifier.0.lock().unwrap();
    let [PlannedNotification::WaitingForInput(notify)] = notified.as_slice() else {
        panic!("one waiting-for-input notification, got {notified:?}");
    };
    assert_eq!(notify.entity.entity_id, parent.id.to_string());
    assert_eq!(notify.metadata.session.session_id, parent.id.as_uuid());
}
