use harnesses_core::ports::MockHarnessRepo;
use {
    harnesses_core::models::Harness, harnesses_core::models::HarnessAccess,
    harnesses_core::models::HarnessOwner,
};

use super::*;

fn harness(id: HarnessId, connected: bool) -> Harness {
    Harness {
        allow_permission_bypass: false,
        id,
        kind: "macrod".into(),
        name: "Private runtime behind a shared persona".into(),
        owner: HarnessOwner::User {
            user_id: "macro|persona-owner@example.com".into(),
        },
        access: HarnessAccess::Owner,
        shared_team_ids: Vec::new(),
        created_by: "macro|persona-owner@example.com".into(),
        created_at: "2026-10-02T00:00:00Z".parse().unwrap(),
        updated_at: "2026-10-02T00:00:00Z".parse().unwrap(),
        connected,
        last_connected_at: None,
        computer_id: None,
        team_agent_user_id: None,
        claude_mode: Default::default(),
    }
}

#[tokio::test]
async fn authorized_shared_personas_need_no_permission_to_list_their_private_harness() {
    let mut repo = MockHarnessRepo::new();
    repo.expect_get_harness()
        .withf(|id| *id == HarnessId::TEST_A)
        .times(1)
        .returning(|id| Box::pin(async move { Ok(Some(harness(id, true))) }));
    // No list_usable_harnesses call is permitted: a channel participant may
    // start the shared persona without owning or administering its runtime.
    let connections = RuntimeConnections {
        harnesses: connected_harnesses(&repo, [HarnessId::TEST_A, HarnessId::TEST_A])
            .await
            .unwrap(),
        ..Default::default()
    };
    assert!(connections.available(&HarnessSlug::Macrod, Some(HarnessId::TEST_A)));
    assert!(!connections.available(&HarnessSlug::Macrod, Some(HarnessId::TEST_B)));
    assert!(!connections.available(&HarnessSlug::Macrod, None));
}

#[tokio::test]
async fn disconnected_and_deleted_runtime_bindings_are_unavailable() {
    let mut repo = MockHarnessRepo::new();
    repo.expect_get_harness()
        .withf(|id| *id == HarnessId::TEST_A)
        .times(1)
        .returning(|id| Box::pin(async move { Ok(Some(harness(id, false))) }));
    repo.expect_get_harness()
        .withf(|id| *id == HarnessId::TEST_B)
        .times(1)
        .returning(|_| Box::pin(async { Ok(None) }));
    let connections = RuntimeConnections {
        harnesses: connected_harnesses(&repo, [HarnessId::TEST_A, HarnessId::TEST_B])
            .await
            .unwrap(),
        ..Default::default()
    };
    assert!(!connections.available(&HarnessSlug::Macrod, Some(HarnessId::TEST_A)));
    assert!(!connections.available(&HarnessSlug::Macrod, Some(HarnessId::TEST_B)));
}

#[test]
fn one_provider_connection_does_not_enable_another_provider() {
    let connections = RuntimeConnections {
        cursor: true,
        ..Default::default()
    };
    assert!(connections.available(&HarnessSlug::Cursor, None));
    assert!(!connections.available(&HarnessSlug::CodexCloud, None));
    assert!(!connections.available(&HarnessSlug::parse("unknown-runtime").unwrap(), None));
    assert!(connections.available(&HarnessSlug::InMemory, None));
    assert!(connections.available(&HarnessSlug::MacroInMemory, None));
    assert!(!RuntimeConnections::default().available(&HarnessSlug::Cursor, None));
}

#[test]
fn codex_requires_both_a_connection_and_an_environment() {
    let mut status = codex_connection_core::ConnectionStatus {
        connected: true,
        account_id: None,
        environment_id: None,
    };
    assert!(!codex_available(&status));
    status.environment_id = Some("configured-environment".into());
    assert!(codex_available(&status));
    status.connected = false;
    assert!(!codex_available(&status));
}

fn test_owner() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from_email("coding-owner@example.com").expect("valid user id")
}

fn sample_dispatch_command(prompt: impl Into<String>) -> DispatchCodingAgentRequest {
    DispatchCodingAgentRequest {
        user_id: test_owner(),
        agent_id: Uuid::now_v7(),
        prompt: prompt.into(),
    }
}

struct PendingCodingAgentService;

impl CodingAgentService for PendingCodingAgentService {
    fn list_updates(
        &self,
        _: MacroUserIdStr<'static>,
    ) -> Pin<Box<dyn Future<Output = Result<AgentUpdates, CodingAgentError>> + Send + '_>> {
        Box::pin(std::future::pending())
    }

    fn list(
        &self,
        _: MacroUserIdStr<'static>,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<CodingAgent>, CodingAgentError>> + Send + '_>> {
        Box::pin(std::future::pending())
    }

    fn create(
        &self,
        _: DispatchCodingAgentRequest,
    ) -> Pin<Box<dyn Future<Output = Result<DispatchedCodingAgent, CodingAgentError>> + Send + '_>>
    {
        Box::pin(std::future::pending())
    }

    fn dispatch(
        &self,
        _: DispatchCodingAgentRequest,
    ) -> Pin<Box<dyn Future<Output = Result<DispatchedCodingAgent, CodingAgentError>> + Send + '_>>
    {
        Box::pin(std::future::pending())
    }
}

/// Timeouts match the HTTP `/internal/coding-agents/*` route and client
/// contract: list and updates fail closed with `OperationFailed`, while create
/// and dispatch report `DispatchDeliveryUnknown` so callers never replay them.
#[tokio::test(start_paused = true)]
async fn bounded_coding_agent_service_enforces_deadlines_without_dispatch_replay() {
    let bounded = BoundedCodingAgentService::new(Arc::new(PendingCodingAgentService));

    let start = tokio::time::Instant::now();
    assert_eq!(
        bounded.list(test_owner()).await,
        Err(CodingAgentError::OperationFailed)
    );
    assert_eq!(start.elapsed(), LIST_TIMEOUT);

    let start = tokio::time::Instant::now();
    assert_eq!(
        bounded.list_updates(test_owner()).await,
        Err(CodingAgentError::OperationFailed)
    );
    assert_eq!(start.elapsed(), UPDATES_TIMEOUT);

    let start = tokio::time::Instant::now();
    assert_eq!(
        bounded.create(sample_dispatch_command("start")).await,
        Err(CodingAgentError::DispatchDeliveryUnknown)
    );
    assert_eq!(start.elapsed(), DISPATCH_TIMEOUT);

    let start = tokio::time::Instant::now();
    assert_eq!(
        bounded.dispatch(sample_dispatch_command("fix")).await,
        Err(CodingAgentError::DispatchDeliveryUnknown)
    );
    assert_eq!(start.elapsed(), DISPATCH_TIMEOUT);
}

#[derive(Default)]
struct CountingCodingAgentService {
    lists: std::sync::atomic::AtomicUsize,
    updates: std::sync::atomic::AtomicUsize,
    creates: std::sync::atomic::AtomicUsize,
    dispatches: std::sync::atomic::AtomicUsize,
    error: std::sync::Mutex<Option<CodingAgentError>>,
}

impl CodingAgentService for CountingCodingAgentService {
    fn list_updates(
        &self,
        _: MacroUserIdStr<'static>,
    ) -> Pin<Box<dyn Future<Output = Result<AgentUpdates, CodingAgentError>> + Send + '_>> {
        Box::pin(async move {
            self.updates
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            if let Some(error) = self.error.lock().unwrap().clone() {
                return Err(error);
            }
            Ok(AgentUpdates {
                items: Vec::new(),
                truncated: false,
                truncation_notice: None,
            })
        })
    }

    fn list(
        &self,
        _: MacroUserIdStr<'static>,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<CodingAgent>, CodingAgentError>> + Send + '_>> {
        Box::pin(async move {
            self.lists.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            if let Some(error) = self.error.lock().unwrap().clone() {
                return Err(error);
            }
            Ok(Vec::new())
        })
    }

    fn create(
        &self,
        command: DispatchCodingAgentRequest,
    ) -> Pin<Box<dyn Future<Output = Result<DispatchedCodingAgent, CodingAgentError>> + Send + '_>>
    {
        Box::pin(async move {
            self.creates
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            if let Some(error) = self.error.lock().unwrap().clone() {
                return Err(error);
            }
            Ok(DispatchedCodingAgent {
                agent_session_id: Uuid::now_v7(),
                agent_id: command.agent_id,
                agent_name: "In-process agent".into(),
            })
        })
    }

    fn dispatch(
        &self,
        command: DispatchCodingAgentRequest,
    ) -> Pin<Box<dyn Future<Output = Result<DispatchedCodingAgent, CodingAgentError>> + Send + '_>>
    {
        Box::pin(async move {
            self.dispatches
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            if let Some(error) = self.error.lock().unwrap().clone() {
                return Err(error);
            }
            Ok(DispatchedCodingAgent {
                agent_session_id: Uuid::now_v7(),
                agent_id: command.agent_id,
                agent_name: "In-process coder".into(),
            })
        })
    }
}

/// Commands whose JSON body exceeds 1 MiB are rejected with `InvalidCommand`
/// before reaching the domain service, matching `/internal/coding-agents/*`'s
/// body limit and never echoing prompt content.
#[tokio::test]
async fn bounded_coding_agent_service_rejects_oversized_commands_and_preserves_domain_errors() {
    use std::sync::atomic::Ordering;

    let inner = Arc::new(CountingCodingAgentService::default());
    let bounded = BoundedCodingAgentService::new(Arc::clone(&inner));
    let secret = "secret-coding-prompt-payload";

    // Prompt length >= 1 MiB fails fast before serialization.
    let huge_prompt = format!("{secret}{}", "x".repeat(MAX_COMMAND_BYTES));
    let error = bounded
        .dispatch(sample_dispatch_command(huge_prompt.clone()))
        .await
        .unwrap_err();
    assert_eq!(error, CodingAgentError::InvalidCommand);
    assert!(!error.to_string().contains(secret));

    let error = bounded
        .create(sample_dispatch_command(huge_prompt))
        .await
        .unwrap_err();
    assert_eq!(error, CodingAgentError::InvalidCommand);
    assert!(!error.to_string().contains(secret));

    // Prompt just below 1 MiB whose full JSON envelope crosses 1 MiB is also rejected.
    let envelope_overflow = format!(
        "{secret}{}",
        "y".repeat(MAX_COMMAND_BYTES - secret.len() - 8)
    );
    assert!(envelope_overflow.len() < MAX_COMMAND_BYTES);
    assert_eq!(
        bounded
            .dispatch(sample_dispatch_command(envelope_overflow))
            .await
            .unwrap_err(),
        CodingAgentError::InvalidCommand
    );
    assert_eq!(inner.dispatches.load(Ordering::SeqCst), 0);
    assert_eq!(inner.creates.load(Ordering::SeqCst), 0);

    // Normal commands pass through and preserve domain errors verbatim.
    let dispatched = bounded
        .dispatch(sample_dispatch_command("normal task"))
        .await
        .unwrap();
    assert_eq!(dispatched.agent_name, "In-process coder");
    let created = bounded
        .create(sample_dispatch_command("normal create"))
        .await
        .unwrap();
    assert_eq!(created.agent_name, "In-process agent");
    assert_eq!(inner.dispatches.load(Ordering::SeqCst), 1);
    assert_eq!(inner.creates.load(Ordering::SeqCst), 1);

    let expected = CodingAgentError::DispatchFailed {
        agent_session_id: Uuid::now_v7(),
        reason: agent_session_core::routines::RoutineSessionError::PromptDeliveryUnknown,
    };
    *inner.error.lock().unwrap() = Some(expected.clone());
    assert_eq!(
        bounded
            .dispatch(sample_dispatch_command("second task"))
            .await
            .unwrap_err(),
        expected
    );
}

#[derive(Clone)]
struct FakeSessionAccess {
    level: Option<entity_access_core::models::AccessLevel>,
}

impl SessionAccessReceipts for FakeSessionAccess {
    async fn session_receipt<T: entity_access_core::models::RequiredPermission>(
        &self,
        user: &MacroUserIdStr<'static>,
        session_id: &str,
    ) -> Result<EntityAccessReceipt<T>, AccessError> {
        let access_level = self.level.ok_or(AccessError::Unauthorized)?;
        EntityAccessReceipt::try_new(
            entity_access_core::models::EntityAccessAuth::Authenticated(user.clone()),
            entity_access_core::models::Entity {
                entity_id: session_id.to_owned(),
                entity_type: EntityType::AgentSession,
            },
            entity_access_core::models::EntityPermission::AccessLevel { access_level },
        )
    }
}

#[derive(Clone, Default)]
struct RecordingSessions {
    renamed: Arc<std::sync::Mutex<Vec<(String, String)>>>,
    archived: Arc<std::sync::Mutex<Vec<(String, bool)>>>,
    pending: bool,
}

impl SessionMetadataActions for RecordingSessions {
    async fn rename_session(
        &self,
        access: &EntityAccessReceipt<OwnerAccessLevel>,
        name: &str,
    ) -> agent_session_core::error::Result<()> {
        if self.pending {
            std::future::pending::<()>().await;
        }
        self.renamed
            .lock()
            .unwrap()
            .push((access.entity().entity_id.clone(), name.to_owned()));
        Ok(())
    }

    async fn set_archived(
        &self,
        access: &EntityAccessReceipt<OwnerAccessLevel>,
        archived: bool,
    ) -> agent_session_core::error::Result<()> {
        if self.pending {
            std::future::pending::<()>().await;
        }
        self.archived
            .lock()
            .unwrap()
            .push((access.entity().entity_id.clone(), archived));
        Ok(())
    }
}

struct RecordingRecipient {
    deleted: std::sync::Mutex<Vec<AgentSessionId>>,
    controls: std::sync::Mutex<Vec<(AgentSessionId, ControlEvent)>>,
    disposition: std::sync::Mutex<ControlDisposition>,
    action_id: agent_runtime_protocol_core::action::AgentActionId,
    pending: bool,
}

impl Default for RecordingRecipient {
    fn default() -> Self {
        Self {
            deleted: std::sync::Mutex::default(),
            controls: std::sync::Mutex::default(),
            disposition: std::sync::Mutex::new(ControlDisposition::Sent),
            action_id: agent_runtime_protocol_core::action::AgentActionId::mint(),
            pending: false,
        }
    }
}

impl SessionControlActions for RecordingRecipient {
    async fn session_deleted(&self, id: AgentSessionId) -> agent_session_core::error::Result<()> {
        if self.pending {
            std::future::pending::<()>().await;
        }
        self.deleted.lock().unwrap().push(id);
        Ok(())
    }

    async fn control_event(
        &self,
        id: AgentSessionId,
        event: ControlEvent,
    ) -> agent_session_core::error::Result<agent_session_core::ports::AcceptedControl> {
        if self.pending {
            std::future::pending::<()>().await;
        }
        self.controls.lock().unwrap().push((id, event));
        Ok(agent_session_core::ports::AcceptedControl {
            action_id: self.action_id,
            disposition: *self.disposition.lock().unwrap(),
        })
    }
}

/// Every session action enforces the same minimum access level, validation,
/// and result shape as the HTTP `/agent-sessions/*` and
/// `/internal/agent-sessions/*` routes.
#[tokio::test]
async fn in_process_session_actions_enforce_authorization_and_validation_parity() {
    use entity_access_core::models::AccessLevel;

    let session_id = Uuid::now_v7();
    let sessions = RecordingSessions::default();
    let recipient = Arc::new(RecordingRecipient::default());

    // Edit is insufficient for owner-only actions (Rename, Archive, Delete).
    let editor_actions = InProcessSessionActions::new(
        Arc::new(FakeSessionAccess {
            level: Some(AccessLevel::Edit),
        }),
        sessions.clone(),
        Arc::clone(&recipient),
    );
    for action in [
        SessionAction::Rename {
            name: "New name".into(),
        },
        SessionAction::Archive { archived: true },
        SessionAction::Delete,
    ] {
        assert!(matches!(
            editor_actions
                .execute(test_owner(), session_id, action)
                .await,
            Err(SessionActionError::Forbidden)
        ));
    }
    assert!(sessions.renamed.lock().unwrap().is_empty());
    assert!(sessions.archived.lock().unwrap().is_empty());
    assert!(recipient.deleted.lock().unwrap().is_empty());

    // View is insufficient for Prompt and Stop.
    let viewer_actions = InProcessSessionActions::new(
        Arc::new(FakeSessionAccess {
            level: Some(AccessLevel::View),
        }),
        sessions.clone(),
        Arc::clone(&recipient),
    );
    for action in [
        SessionAction::Prompt {
            prompt: "Continue".into(),
        },
        SessionAction::Stop,
    ] {
        assert!(matches!(
            viewer_actions
                .execute(test_owner(), session_id, action)
                .await,
            Err(SessionActionError::Forbidden)
        ));
    }
    assert!(recipient.controls.lock().unwrap().is_empty());

    // Blank prompts are refused with Forbidden, matching `tool_actions::control`.
    assert!(matches!(
        editor_actions
            .execute(
                test_owner(),
                session_id,
                SessionAction::Prompt {
                    prompt: "   \n\t ".into(),
                },
            )
            .await,
        Err(SessionActionError::Forbidden)
    ));
    assert!(recipient.controls.lock().unwrap().is_empty());

    // Oversized prompts and names are rejected before reaching domain services.
    let secret = "secret-session-action-payload";
    let huge = format!("{secret}{}", "z".repeat(MAX_SESSION_ACTION_BYTES));
    let prompt_err = editor_actions
        .execute(
            test_owner(),
            session_id,
            SessionAction::Prompt {
                prompt: huge.clone(),
            },
        )
        .await
        .unwrap_err();
    assert!(matches!(prompt_err, SessionActionError::Rejected));
    assert!(!prompt_err.to_string().contains(secret));
    assert!(recipient.controls.lock().unwrap().is_empty());

    // Edit suffices for Prompt (both Sent and Queued) and Stop.
    *recipient.disposition.lock().unwrap() = ControlDisposition::Queued;
    let prompted = editor_actions
        .execute(
            test_owner(),
            session_id,
            SessionAction::Prompt {
                prompt: "Continue".into(),
            },
        )
        .await
        .unwrap();
    assert_eq!(prompted.session_id, session_id);
    assert_eq!(prompted.message, "Prompt accepted.");
    assert_eq!(prompted.action_id, Some(recipient.action_id.as_uuid()));
    assert!(matches!(
        prompted.status,
        Some(SessionControlStatus::Queued)
    ));

    *recipient.disposition.lock().unwrap() = ControlDisposition::Sent;
    let stopped = editor_actions
        .execute(test_owner(), session_id, SessionAction::Stop)
        .await
        .unwrap();
    assert_eq!(stopped.session_id, session_id);
    assert_eq!(stopped.message, "Stop accepted.");
    assert_eq!(stopped.action_id, Some(recipient.action_id.as_uuid()));
    assert!(matches!(stopped.status, Some(SessionControlStatus::Sent)));
    {
        let controls = recipient.controls.lock().unwrap();
        assert_eq!(controls.len(), 2);
        assert_eq!(controls[0].0, AgentSessionId::new_from_uuid(session_id));
        assert_eq!(controls[0].1.actor, Some(test_owner()));
        assert_eq!(controls[1].0, AgentSessionId::new_from_uuid(session_id));
        assert_eq!(controls[1].1.actor, Some(test_owner()));
        assert!(matches!(controls[1].1.action, AgentAction::Stop));
    }

    // Owner succeeds on Rename, Archive, Unarchive, and Delete.
    let owner_actions = InProcessSessionActions::new(
        Arc::new(FakeSessionAccess {
            level: Some(AccessLevel::Owner),
        }),
        sessions.clone(),
        Arc::clone(&recipient),
    );
    let rename_err = owner_actions
        .execute(
            test_owner(),
            session_id,
            SessionAction::Rename { name: huge },
        )
        .await
        .unwrap_err();
    assert!(matches!(rename_err, SessionActionError::Rejected));
    assert!(!rename_err.to_string().contains(secret));

    let renamed = owner_actions
        .execute(
            test_owner(),
            session_id,
            SessionAction::Rename {
                name: "Investigate regression".into(),
            },
        )
        .await
        .unwrap();
    assert_eq!(renamed.message, "Session renamed.");
    assert!(renamed.action_id.is_none());
    assert!(renamed.status.is_none());

    let archived = owner_actions
        .execute(
            test_owner(),
            session_id,
            SessionAction::Archive { archived: true },
        )
        .await
        .unwrap();
    assert_eq!(archived.message, "Session archived.");

    let unarchived = owner_actions
        .execute(
            test_owner(),
            session_id,
            SessionAction::Archive { archived: false },
        )
        .await
        .unwrap();
    assert_eq!(unarchived.message, "Session unarchived.");

    let deleted = owner_actions
        .execute(test_owner(), session_id, SessionAction::Delete)
        .await
        .unwrap();
    assert_eq!(deleted.message, "Session deleted.");
    assert_eq!(
        *sessions.renamed.lock().unwrap(),
        vec![(session_id.to_string(), "Investigate regression".into())]
    );
    assert_eq!(
        *sessions.archived.lock().unwrap(),
        vec![
            (session_id.to_string(), true),
            (session_id.to_string(), false)
        ]
    );
    assert_eq!(
        *recipient.deleted.lock().unwrap(),
        vec![AgentSessionId::new_from_uuid(session_id)]
    );
}

/// Every session action enforces the 30 s deadline and reports `Unconfirmed` on
/// timeout, matching `session_actions_client.rs`.
#[tokio::test(start_paused = true)]
async fn in_process_session_actions_enforce_timeout_and_fail_unconfirmed() {
    let actions = InProcessSessionActions::new(
        Arc::new(FakeSessionAccess {
            level: Some(entity_access_core::models::AccessLevel::Owner),
        }),
        RecordingSessions {
            pending: true,
            ..Default::default()
        },
        Arc::new(RecordingRecipient {
            pending: true,
            ..Default::default()
        }),
    );
    let session_id = Uuid::now_v7();
    for action in [
        SessionAction::Rename {
            name: "Renamed".into(),
        },
        SessionAction::Archive { archived: true },
        SessionAction::Delete,
        SessionAction::Prompt {
            prompt: "Continue".into(),
        },
        SessionAction::Stop,
    ] {
        let start = tokio::time::Instant::now();
        assert!(matches!(
            actions.execute(test_owner(), session_id, action).await,
            Err(SessionActionError::Unconfirmed)
        ));
        assert_eq!(start.elapsed(), SESSION_ACTION_TIMEOUT);
    }
}

fn http_status_to_session_action_error(status: axum::http::StatusCode) -> SessionActionError {
    use axum::http::StatusCode;
    match status {
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN | StatusCode::NOT_FOUND => {
            SessionActionError::Forbidden
        }
        StatusCode::BAD_REQUEST | StatusCode::UNPROCESSABLE_ENTITY | StatusCode::CONFLICT => {
            SessionActionError::Rejected
        }
        _ => SessionActionError::Unconfirmed,
    }
}

/// In-process error mapping matches the HTTP extractor + `AgentSessionApiError`
/// + `CodingAgentsClient` status translation 1:1 across every error class.
#[test]
fn in_process_session_action_error_mapping_matches_http_contract() {
    use agent_session_inbound::axum_router::AgentSessionApiError;
    use axum::response::IntoResponse as _;
    use entity_access_inbound::axum_extractors::ExtractorError;

    let make_access_cases: Vec<fn() -> AccessError> = vec![
        || AccessError::Unauthorized,
        || AccessError::UnauthorizedWithMessage("denied"),
        || AccessError::NotFound("missing"),
        || AccessError::BadRequest("bad id"),
        || AccessError::Unavailable(rootcause::report!("db unavailable").into_dynamic()),
        || AccessError::internal("internal"),
    ];
    for make in make_access_cases {
        let expected_status = ExtractorError::from(make()).into_response().status();
        let expected = http_status_to_session_action_error(expected_status);
        let actual = map_access_error(make());
        assert_eq!(
            std::mem::discriminant(&actual),
            std::mem::discriminant(&expected)
        );
    }

    let id = AgentSessionId::new();
    let session_cases: Vec<fn(AgentSessionId) -> AgentSessionError> = vec![
        |_| AgentSessionError::Forbidden,
        |_| AgentSessionError::NoRuntimeAccess("no access".into()),
        |_| AgentSessionError::QueuedControlNotFound,
        |_| AgentSessionError::TeamSharing(TeamSharePolicyError::MissingActor),
        |_| AgentSessionError::TeamSharing(TeamSharePolicyError::NotOwner),
        |_| AgentSessionError::TeamSharing(TeamSharePolicyError::InvalidRevision),
        |_| AgentSessionError::TeamSharing(TeamSharePolicyError::MissingTeam),
        AgentSessionError::Disconnected,
        |_| AgentSessionError::RuntimeUnavailable("offline"),
        AgentSessionError::ElicitationNotPending,
        |_| AgentSessionError::InvalidSharing("bad"),
        |_| AgentSessionError::InvalidActivityQuery("bad"),
        |_| AgentSessionError::InvalidAgentDefaults("bad"),
        |_| AgentSessionError::SharingChanged,
        |_| AgentSessionError::QueuedControlNotEditable,
        |_| AgentSessionError::EmptyQueuedPrompt,
        AgentSessionError::ControlQueueFull,
        |_| AgentSessionError::TooManyPreviewIds(10),
        |_| AgentSessionError::TooManyPullRequests(10),
        |_| AgentSessionError::InvalidPullRequestUrl,
        AgentSessionError::Archived,
        AgentSessionError::AnswersConversation,
        AgentSessionError::PermissionRequestNotFound,
        AgentSessionError::PermissionOptionUnknown,
        |_| AgentSessionError::InvalidName("blank"),
        AgentSessionError::Draining,
        |_| {
            AgentSessionError::Admission(ai_billing_core::AiAdmissionError::Denied(
                ai_billing_core::DenyReason::AllowanceExhausted,
            ))
        },
        |_| AgentSessionError::Admission(ai_billing_core::AiAdmissionError::Unavailable),
        AgentSessionError::NotFound,
        AgentSessionError::DeliveryTimedOut,
        AgentSessionError::LogTimedOut,
        |_| AgentSessionError::Unknown(anyhow::anyhow!("unexpected")),
    ];
    for make in session_cases {
        let expected_status = AgentSessionApiError::Domain(make(id))
            .into_response()
            .status();
        let expected = http_status_to_session_action_error(expected_status);
        let actual = map_session_error(make(id));
        assert_eq!(
            std::mem::discriminant(&actual),
            std::mem::discriminant(&expected),
            "mismatch for {:?}",
            make(id)
        );
    }
}

/// Before startup binding completes, the late-bound context fails closed
/// without panicking. After binding, all coding-agent and session-management
/// AI tools run directly in-process with zero HTTP calls.
#[tokio::test]
async fn late_bound_context_fails_closed_before_bind_and_runs_tools_in_process_after() {
    use ai_toolset::{RequestContext, ToolSet as _};
    use serde_json::json;
    use std::sync::atomic::Ordering;

    let cell = LateBoundCodingAgentToolContext::new();
    let ctx = cell.tool_context();
    let user = test_owner();
    let session_id = Uuid::now_v7();

    assert_eq!(
        ctx.service.list(user.clone()).await,
        Err(CodingAgentError::OperationFailed)
    );
    assert_eq!(
        ctx.service.list_updates(user.clone()).await,
        Err(CodingAgentError::OperationFailed)
    );
    assert_eq!(
        ctx.service
            .create(sample_dispatch_command("before bind"))
            .await,
        Err(CodingAgentError::OperationFailed)
    );
    assert_eq!(
        ctx.service
            .dispatch(sample_dispatch_command("before bind"))
            .await,
        Err(CodingAgentError::OperationFailed)
    );
    assert!(matches!(
        ctx.sessions
            .execute(user.clone(), session_id, SessionAction::Stop)
            .await,
        Err(SessionActionError::Unconfirmed)
    ));

    let inner_service = Arc::new(CountingCodingAgentService::default());
    let sessions = RecordingSessions::default();
    let recipient = Arc::new(RecordingRecipient::default());
    cell.bind(
        Arc::new(BoundedCodingAgentService::new(Arc::clone(&inner_service))),
        Arc::new(InProcessSessionActions::new(
            Arc::new(FakeSessionAccess {
                level: Some(entity_access_core::models::AccessLevel::Owner),
            }),
            sessions.clone(),
            Arc::clone(&recipient),
        )),
    )
    .expect("first bind succeeds");
    assert!(
        cell.bind(
            Arc::new(BoundedCodingAgentService::new(Arc::clone(&inner_service))),
            Arc::new(InProcessSessionActions::new(
                Arc::new(FakeSessionAccess {
                    level: Some(entity_access_core::models::AccessLevel::Owner),
                }),
                sessions.clone(),
                Arc::clone(&recipient),
            )),
        )
        .is_err(),
        "second bind must be rejected"
    );

    let toolset = agent_session_inbound::toolset::coding_agent_toolset();
    let request = RequestContext::new(user);
    let agent_id = Uuid::now_v7();

    let listed = toolset
        .try_tool_call(ctx.clone(), request.clone(), "ListCodingAgents", &json!({}))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(listed["agents"], json!([]));

    let updates = toolset
        .try_tool_call(ctx.clone(), request.clone(), "ListAgentUpdates", &json!({}))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(updates["items"], json!([]));

    let created = toolset
        .try_tool_call(
            ctx.clone(),
            request.clone(),
            "CreateAgentSession",
            &json!({ "agentId": agent_id, "prompt": "Create a session in-process" }),
        )
        .await
        .unwrap()
        .unwrap();
    assert_eq!(created["agent_id"], json!(agent_id));

    let dispatched = toolset
        .try_tool_call(
            ctx.clone(),
            request.clone(),
            "DispatchCodingAgent",
            &json!({ "agent_id": agent_id, "prompt": "Dispatch in-process" }),
        )
        .await
        .unwrap()
        .unwrap();
    assert_eq!(dispatched["agent_id"], json!(agent_id));

    let managed = toolset
        .try_tool_call(
            ctx,
            request,
            "ManageAgentSession",
            &json!({
                "sessionId": session_id,
                "action": { "type": "rename", "name": "In-process rename" }
            }),
        )
        .await
        .unwrap()
        .unwrap();
    assert_eq!(managed["message"], json!("Session renamed."));

    assert_eq!(inner_service.lists.load(Ordering::SeqCst), 1);
    assert_eq!(inner_service.updates.load(Ordering::SeqCst), 1);
    assert_eq!(inner_service.creates.load(Ordering::SeqCst), 1);
    assert_eq!(inner_service.dispatches.load(Ordering::SeqCst), 1);
    assert_eq!(
        *sessions.renamed.lock().unwrap(),
        vec![(session_id.to_string(), "In-process rename".into())]
    );
}

/// Spans emitted by the in-process wrappers carry only operation/action names
/// and opaque session UUIDs — never user emails, prompts, or session names.
#[tokio::test]
async fn in_process_coding_agent_and_session_action_spans_stay_content_free() {
    let exported = crate::test_spans::exported_spans();
    let email_sentinel = "span-privacy-coding@example.com";
    let prompt_sentinel = "secret-span-prompt-body";
    let rename_sentinel = "secret-span-session-name";
    let user = MacroUserIdStr::try_from_email(email_sentinel).unwrap();
    let session_id = Uuid::now_v7();

    let coding = BoundedCodingAgentService::new(Arc::new(CountingCodingAgentService::default()));
    coding
        .dispatch(DispatchCodingAgentRequest {
            user_id: user.clone(),
            agent_id: Uuid::now_v7(),
            prompt: prompt_sentinel.into(),
        })
        .await
        .unwrap();

    let actions = InProcessSessionActions::new(
        Arc::new(FakeSessionAccess {
            level: Some(entity_access_core::models::AccessLevel::Owner),
        }),
        RecordingSessions::default(),
        Arc::new(RecordingRecipient::default()),
    );
    actions
        .execute(
            user.clone(),
            session_id,
            SessionAction::Prompt {
                prompt: prompt_sentinel.into(),
            },
        )
        .await
        .unwrap();
    actions
        .execute(
            user,
            session_id,
            SessionAction::Rename {
                name: rename_sentinel.into(),
            },
        )
        .await
        .unwrap();

    let _ = exported.provider.force_flush();
    let spans = exported.exporter.get_finished_spans().unwrap();

    let coding_span = spans
        .iter()
        .find(|span| {
            span.name == "coding_agent"
                && span
                    .attributes
                    .iter()
                    .any(|kv| kv.key.as_str() == "operation" && kv.value.as_str() == "dispatch")
        })
        .expect("expected coding_agent span with operation=dispatch");

    let session_id_text = session_id.to_string();
    let prompt_span = spans
        .iter()
        .find(|span| {
            span.name == "agent_session.tool_action"
                && span.attributes.iter().any(|kv| {
                    kv.key.as_str() == "session_id" && kv.value.as_str() == session_id_text
                })
                && span
                    .attributes
                    .iter()
                    .any(|kv| kv.key.as_str() == "action" && kv.value.as_str() == "prompt")
        })
        .expect("expected agent_session.tool_action span for prompt");

    let rename_span = spans
        .iter()
        .find(|span| {
            span.name == "agent_session.tool_action"
                && span.attributes.iter().any(|kv| {
                    kv.key.as_str() == "session_id" && kv.value.as_str() == session_id_text
                })
                && span
                    .attributes
                    .iter()
                    .any(|kv| kv.key.as_str() == "action" && kv.value.as_str() == "rename")
        })
        .expect("expected agent_session.tool_action span for rename");

    for span in [coding_span, prompt_span, rename_span] {
        for kv in &span.attributes {
            let value = kv.value.as_str();
            assert!(
                !value.contains(email_sentinel),
                "email leaked in span: {kv:?}"
            );
            assert!(
                !value.contains(prompt_sentinel),
                "prompt leaked in span: {kv:?}"
            );
            assert!(
                !value.contains(rename_sentinel),
                "rename leaked in span: {kv:?}"
            );
        }
    }
}
