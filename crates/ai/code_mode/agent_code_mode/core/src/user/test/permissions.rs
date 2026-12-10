//! The public MCP's gate for runs attributed to a managed session.

use super::*;
use crate::gate::fake::{FakeAnalyzer, FakeHolds, FakeRunner};
use crate::permissions::fake::{FakeCatalog, FakePolicies};
use crate::permissions::{PermissionState, Target};
use crate::{AllowScope, DeclineReason, HoldAnswer, SdkProgram};
use agent_session_core::testing::test_agent_session;
use std::sync::atomic::{AtomicBool, Ordering};

/// Sessions by id.
#[derive(Default)]
struct Sessions(Mutex<Vec<AgentSession>>);

#[async_trait]
impl ManagedSessions for Sessions {
    async fn session(&self, id: AgentSessionId) -> Result<Option<AgentSession>, CodeModeError> {
        Ok(self.0.lock().unwrap().iter().find(|s| s.id == id).cloned())
    }
}

/// The session's running turn, settable.
struct Turns(Mutex<Option<macro_uuid::Uuid>>);

#[async_trait]
impl ExecutionTurns for Turns {
    async fn active(&self, _: AgentSessionId) -> Result<Option<macro_uuid::Uuid>, CodeModeError> {
        Ok(*self.0.lock().unwrap())
    }
}

/// Every turn's kind follows one flag.
struct Flag(AtomicBool);

#[async_trait]
impl CodeModeKinds for Flag {
    async fn code_mode_kind(&self, _: AgentSessionId, _: &MacroUserIdStr<'static>) -> CodeModeKind {
        if self.0.load(Ordering::SeqCst) {
            CodeModeKind::Permissions
        } else {
            CodeModeKind::TypeScript
        }
    }
}

/// A session store that is down, counting how often it is asked.
#[derive(Default)]
struct Down(std::sync::atomic::AtomicUsize);

#[async_trait]
impl ManagedSessions for Down {
    async fn session(&self, _: AgentSessionId) -> Result<Option<AgentSession>, CodeModeError> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Err(CodeModeError::Unavailable)
    }
}

/// A managed session's runs with the store down and the owner's flag `on`.
fn store_down(on: bool) -> (UserCodeModeService, Arc<Down>, Arc<Credentials>) {
    let sessions = Arc::new(Down::default());
    let credentials = Arc::new(Credentials::default());
    let catalog = Arc::new(FakeCatalog::sample());
    let service = UserCodeModeService::new(
        Arc::new(Returns(json!({"data": 42}))),
        credentials.clone(),
        Arc::new(Programs::default()),
    )
    .with_permissions(UserPermissions {
        sessions: sessions.clone(),
        turns: Arc::new(Turns(Mutex::new(Some(macro_uuid::Uuid::from_u128(1))))),
        kinds: Arc::new(Flag(AtomicBool::new(on))),
        gate: Some(Arc::new(PermissionGate {
            analyzer: Arc::new(FakeAnalyzer),
            catalog: catalog.clone(),
            policies: Arc::new(FakePolicies::new(catalog)),
            holds: Arc::new(FakeHolds::default()),
            runner: Arc::new(FakeRunner::default()),
        })),
    });
    (service, sessions, credentials)
}

/// Flag off, a managed session's TypeScript run never reads the session's
/// row, so a session store that is down fails nothing (as before agent
/// permissions).
#[tokio::test]
async fn flag_off_a_managed_sessions_run_never_reads_its_row() {
    let (service, sessions, credentials) = store_down(false);
    let session = Some(macro_uuid::generate_uuid_v7());
    assert_eq!(
        service.code_mode_kind(&owner(), session).await,
        CodeModeKind::TypeScript
    );
    let receipt = service
        .execute(
            &owner(),
            &ToolCaller::ApiKey,
            session,
            request(),
            CancellationToken::new(),
        )
        .await
        .unwrap();
    assert_eq!(receipt.status, ExecutionStatus::Succeeded);
    assert_eq!(sessions.0.load(Ordering::SeqCst), 0);
    assert_eq!(credentials.0.lock().unwrap().len(), 1);
}

/// Flag on, a session row that can't be read fails closed: nothing runs.
#[tokio::test]
async fn flag_on_a_managed_session_that_cant_be_read_runs_nothing() {
    let (service, sessions, credentials) = store_down(true);
    let refused = service
        .execute(
            &owner(),
            &ToolCaller::ApiKey,
            Some(macro_uuid::generate_uuid_v7()),
            request(),
            CancellationToken::new(),
        )
        .await
        .err()
        .unwrap();
    assert!(matches!(refused, CodeModeError::Unavailable));
    assert_eq!(sessions.0.load(Ordering::SeqCst), 1);
    assert_eq!(credentials.0.lock().unwrap().len(), 0);
}

struct Gated {
    service: UserCodeModeService,
    credentials: Arc<Credentials>,
    policies: Arc<FakePolicies>,
    holds: Arc<FakeHolds>,
    runner: Arc<FakeRunner>,
    turns: Arc<Turns>,
    session: AgentSession,
}

fn gated() -> Gated {
    let credentials = Arc::new(Credentials::default());
    let catalog = Arc::new(FakeCatalog::sample());
    let policies = Arc::new(FakePolicies::new(catalog.clone()));
    let holds = Arc::new(FakeHolds::default());
    let runner = Arc::new(FakeRunner::default());
    let turns = Arc::new(Turns(Mutex::new(Some(macro_uuid::Uuid::from_u128(1)))));
    let session = test_agent_session(AgentSessionId::new_from_uuid(macro_uuid::generate_uuid_v7()));
    let service = UserCodeModeService::new(
        Arc::new(Returns(json!({"data": 42}))),
        credentials.clone(),
        Arc::new(Programs::default()),
    )
    .with_permissions(UserPermissions {
        sessions: Arc::new(Sessions(Mutex::new(vec![session.clone()]))),
        turns: turns.clone(),
        kinds: Arc::new(Flag(AtomicBool::new(true))),
        gate: Some(Arc::new(PermissionGate {
            analyzer: Arc::new(FakeAnalyzer),
            catalog,
            policies: policies.clone(),
            holds: holds.clone(),
            runner: runner.clone(),
        })),
    });
    Gated {
        service,
        credentials,
        policies,
        holds,
        runner,
        turns,
        session,
    }
}

fn owner() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from("macro|owner@example.com".to_owned()).unwrap()
}

fn sdk(sdk: &str) -> ProgramRequest {
    ProgramRequest {
        program: Program::Sdk(SdkProgram {
            sdk: sdk.into(),
            module: None,
        }),
        timeout_ms: 1000,
    }
}

impl Gated {
    async fn run(
        &self,
        session: Option<uuid::Uuid>,
        request: ProgramRequest,
    ) -> Result<UserExecutionReceipt, CodeModeError> {
        self.service
            .execute(
                &owner(),
                &ToolCaller::ApiKey,
                session,
                request,
                CancellationToken::new(),
            )
            .await
    }

    async fn in_session(
        &self,
        request: ProgramRequest,
    ) -> Result<UserExecutionReceipt, CodeModeError> {
        self.run(Some(self.session.id.as_uuid()), request).await
    }

    fn set(&self, method: &str, state: PermissionState) {
        self.policies.set(
            &owner(),
            self.session.bot_id,
            Target::Method {
                method: method.into(),
            },
            state,
        );
    }

    fn minted(&self) -> usize {
        self.credentials.0.lock().unwrap().len()
    }
}

fn permission(receipt: &UserExecutionReceipt) -> Value {
    serde_json::to_value(receipt).unwrap()["permission"].clone()
}

#[tokio::test]
async fn a_managed_sessions_turn_sets_the_kind_and_no_session_is_typescript() {
    let gated = gated();
    assert_eq!(
        gated
            .service
            .code_mode_kind(&owner(), Some(gated.session.id.as_uuid()))
            .await,
        CodeModeKind::Permissions
    );
    assert_eq!(
        gated.service.code_mode_kind(&owner(), None).await,
        CodeModeKind::TypeScript
    );
}

/// The owner's flag, flipped by the test.
struct Rollout(AtomicBool);

#[async_trait]
impl crate::OwnerRollout for Rollout {
    async fn enabled(&self, _: &MacroUserIdStr<'static>) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

/// A managed session's turn that started TypeScript keeps running
/// TypeScript when the owner's flag turns on mid-turn, with the session's
/// own code mode resolving the kind; the next turn is a permissions turn.
#[tokio::test]
async fn a_managed_sessions_typescript_turn_stays_typescript_when_the_flag_turns_on() {
    let rollout = Arc::new(Rollout(AtomicBool::new(false)));
    let turns = Arc::new(Turns(Mutex::new(Some(macro_uuid::Uuid::from_u128(1)))));
    let kinds = crate::CodeModeService::new(
        None,
        Arc::new(crate::service::test::Credentials::default()),
        Arc::new(crate::service::test::MemoryStore::default()),
        turns.clone(),
        Arc::new(crate::service::test::Pixels),
    )
    .with_permissions(rollout.clone(), None);
    let gated = gated();
    let service = UserCodeModeService::new(
        Arc::new(Returns(json!({"data": 42}))),
        gated.credentials.clone(),
        Arc::new(Programs::default()),
    )
    .with_permissions(UserPermissions {
        sessions: Arc::new(Sessions(Mutex::new(vec![gated.session.clone()]))),
        turns: turns.clone(),
        kinds: Arc::new(kinds),
        gate: None,
    });
    let session = Some(gated.session.id.as_uuid());
    assert_eq!(
        service.code_mode_kind(&owner(), session).await,
        CodeModeKind::TypeScript
    );

    rollout.0.store(true, Ordering::SeqCst);
    let receipt = service
        .execute(
            &owner(),
            &ToolCaller::ApiKey,
            session,
            request(),
            CancellationToken::new(),
        )
        .await
        .unwrap();
    assert_eq!(receipt.status, ExecutionStatus::Succeeded);
    assert_eq!(
        service.code_mode_kind(&owner(), session).await,
        CodeModeKind::TypeScript
    );

    *turns.0.lock().unwrap() = Some(macro_uuid::Uuid::from_u128(2));
    assert_eq!(
        service.code_mode_kind(&owner(), session).await,
        CodeModeKind::Permissions
    );
}

#[tokio::test]
async fn with_no_session_a_typescript_program_runs_ungated_as_before() {
    let gated = gated();
    let receipt = gated.run(None, request()).await.unwrap();
    assert_eq!(receipt.status, ExecutionStatus::Succeeded);
    assert!(
        serde_json::to_value(&receipt)
            .unwrap()
            .get("permission")
            .is_none()
    );
    assert_eq!(gated.runner.count(), 0);
    assert_eq!(gated.holds.count(), 0);
    // An sdk program with a module can't run ungated.
    let refused = gated
        .run(
            None,
            ProgramRequest {
                program: Program::Sdk(SdkProgram {
                    sdk: "@tasks.list".into(),
                    module: Some("export const f = () => 1;".into()),
                }),
                timeout_ms: 1000,
            },
        )
        .await
        .err()
        .unwrap();
    assert_eq!(refused.to_string(), TYPESCRIPT_ONLY_PROGRAM_TEXT);
}

/// Checks and runs like [`Returns`], recording each check's shape and each
/// run's source and language.
struct Recording {
    returns: Returns,
    checked: Mutex<Vec<code_execution_core::ContextShape>>,
    ran: Mutex<Vec<(String, bool)>>,
}

#[async_trait]
impl ProgramExecutor for Recording {
    async fn check_program(
        &self,
        request: &ExecuteRequest,
        shape: code_execution_core::ContextShape,
        cancel: CancellationToken,
    ) -> Result<(), Outcome> {
        self.checked.lock().unwrap().push(shape);
        self.returns.check_program(request, shape, cancel).await
    }
    async fn execute_program(
        &self,
        request: ExecuteRequest,
        environment: RunEnvironment,
        cancel: CancellationToken,
    ) -> Outcome {
        self.returns
            .execute_program(request, environment, cancel)
            .await
    }
    async fn execute_program_with_progress(
        &self,
        request: ExecuteRequest,
        environment: RunEnvironment,
        cancel: CancellationToken,
        progress: tokio::sync::mpsc::Sender<Value>,
    ) -> Outcome {
        self.ran
            .lock()
            .unwrap()
            .push((request.source.clone(), environment.sdk_language));
        self.returns
            .execute_program_with_progress(request, environment, cancel, progress)
            .await
    }
}

/// The owner's flag went off under a managed session's client that kept
/// the permissions tool list: its `sdk` program with no module runs as
/// Macro's SDK language, ungated, and its row is never read.
#[tokio::test]
async fn flag_off_a_managed_sessions_sdk_program_without_a_module_runs_ungated() {
    let executor = Arc::new(Recording {
        returns: Returns(json!({"data": 42})),
        checked: Mutex::default(),
        ran: Mutex::default(),
    });
    let sessions = Arc::new(Down::default());
    let runner = Arc::new(FakeRunner::default());
    let catalog = Arc::new(FakeCatalog::sample());
    let service = UserCodeModeService::new(
        executor.clone(),
        Arc::new(Credentials::default()),
        Arc::new(Programs::default()),
    )
    .with_permissions(UserPermissions {
        sessions: sessions.clone(),
        turns: Arc::new(Turns(Mutex::new(Some(macro_uuid::Uuid::from_u128(1))))),
        kinds: Arc::new(Flag(AtomicBool::new(false))),
        gate: Some(Arc::new(PermissionGate {
            analyzer: Arc::new(FakeAnalyzer),
            catalog: catalog.clone(),
            policies: Arc::new(FakePolicies::new(catalog)),
            holds: Arc::new(FakeHolds::default()),
            runner: runner.clone(),
        })),
    });
    let program = "export async function main({macro}) { return {data: 42}; }";
    let receipt = service
        .execute(
            &owner(),
            &ToolCaller::ApiKey,
            Some(macro_uuid::generate_uuid_v7()),
            sdk(program),
            CancellationToken::new(),
        )
        .await
        .unwrap();
    assert_eq!(receipt.status, ExecutionStatus::Succeeded);
    assert_eq!(receipt.result, Some(json!({"data": 42})));
    assert!(receipt.permission.is_none());
    assert_eq!(*executor.checked.lock().unwrap(), [USER_SDK_PROGRAM]);
    assert_eq!(*executor.ran.lock().unwrap(), [(program.to_owned(), true)]);
    assert_eq!(runner.count(), 0, "not through the gate");
    assert_eq!(sessions.0.load(Ordering::SeqCst), 0);
}

const TYPESCRIPT_ONLY_PROGRAM_TEXT: &str = crate::TYPESCRIPT_ONLY_PROGRAM;

#[tokio::test]
async fn a_permissions_session_refuses_a_typescript_program() {
    let gated = gated();
    let refused = gated.in_session(request()).await.err().unwrap();
    assert_eq!(refused.to_string(), PERMISSIONS_ONLY_PROGRAM);
    assert_eq!(gated.minted(), 0);
}

#[tokio::test]
async fn a_denied_method_blocks_the_program_in_the_session() {
    let gated = gated();
    gated.set("Task.delete", PermissionState::Deny);
    let receipt = gated.in_session(sdk("@Task.delete")).await.unwrap();
    assert_eq!(receipt.status, ExecutionStatus::Failed);
    assert_eq!(permission(&receipt)["status"], "blocked");
    // This host lists no permission tools, so the agent is pointed at Macro.
    let error = receipt.error.as_deref().unwrap_or_default();
    assert!(error.contains("Settings > Agents"), "{error}");
    assert!(!error.contains("ShowPermissions"), "{error}");
    assert_eq!(gated.runner.count(), 0);
    assert_eq!(gated.minted(), 0);
}

#[tokio::test]
async fn an_asked_method_is_held_in_the_session_and_runs_once_allowed() {
    let gated = gated();
    gated.set("Task.rename", PermissionState::Ask);
    gated.holds.answer(HoldAnswer::Allowed {
        scope: AllowScope::Once,
        answered_by: Some(owner().as_ref().to_owned()),
    });
    let receipt = gated.in_session(sdk("@Task.rename")).await.unwrap();
    assert_eq!(receipt.status, ExecutionStatus::Succeeded);
    assert_eq!(permission(&receipt)["status"], "allowed");
    assert_eq!(permission(&receipt)["scope"], "once");
    {
        let holds = gated.holds.holds.lock().unwrap();
        assert_eq!(holds.len(), 1);
        assert_eq!(holds[0].session, gated.session.id);
        assert_eq!(holds[0].owner, owner());
    }
    assert_eq!(gated.runner.count(), 1);
    assert_eq!(gated.minted(), 1);
}

#[tokio::test]
async fn allowed_in_the_session_the_next_run_isnt_asked() {
    let gated = gated();
    gated.set("Task.rename", PermissionState::Ask);
    gated.holds.answer(HoldAnswer::Allowed {
        scope: AllowScope::Session,
        answered_by: None,
    });
    assert_eq!(
        gated.in_session(sdk("@Task.rename")).await.unwrap().status,
        ExecutionStatus::Succeeded
    );
    let second = gated.in_session(sdk("@Task.rename")).await.unwrap();
    assert_eq!(second.status, ExecutionStatus::Succeeded);
    assert_eq!(permission(&second), Value::Null);
    assert_eq!(gated.holds.count(), 1);
    assert_eq!(gated.runner.count(), 2);
}

#[tokio::test]
async fn with_no_turn_to_ask_in_an_asked_program_is_refused_and_names_its_methods() {
    let gated = gated();
    gated.set("Task.rename", PermissionState::Ask);
    *gated.turns.0.lock().unwrap() = None;
    let receipt = gated.in_session(sdk("@Task.rename")).await.unwrap();
    assert_eq!(receipt.status, ExecutionStatus::Failed);
    let error = receipt.error.clone().unwrap();
    assert!(
        error.contains("Task.rename (Task.rename summary)"),
        "{error}"
    );
    assert!(error.contains("Settings > Agents"), "{error}");
    assert_eq!(permission(&receipt)["status"], "declined");
    assert_eq!(gated.holds.count(), 0);
    assert_eq!(gated.runner.count(), 0);
    assert_eq!(gated.minted(), 0);
}

#[tokio::test]
async fn an_asked_program_declined_in_the_session_never_runs() {
    let gated = gated();
    gated.set("Task.rename", PermissionState::Ask);
    gated
        .holds
        .answer(HoldAnswer::Declined(DeclineReason::Denied));
    let receipt = gated.in_session(sdk("@Task.rename")).await.unwrap();
    assert_eq!(permission(&receipt)["reason"], "denied");
    assert_eq!(gated.runner.count(), 0);
}

/// A session whose turn can't be read.
struct UnreadableTurns;

#[async_trait]
impl ExecutionTurns for UnreadableTurns {
    async fn active(&self, _: AgentSessionId) -> Result<Option<macro_uuid::Uuid>, CodeModeError> {
        Err(CodeModeError::Storage(
            rootcause::report!("the session's turn can't be read").into(),
        ))
    }
}

/// Flag off, with the session code mode's own kinds: a managed session
/// whose turn can't be read runs TypeScript, as before agent permissions,
/// and its row is never read.
#[tokio::test]
async fn flag_off_a_managed_session_whose_turn_cant_be_read_runs_typescript() {
    let kinds = crate::CodeModeService::new(
        None,
        Arc::new(crate::service::test::Credentials::default()),
        Arc::new(crate::service::test::MemoryStore::default()),
        Arc::new(UnreadableTurns),
        Arc::new(crate::service::test::Pixels),
    )
    .with_permissions(Arc::new(crate::RolloutOff), None);
    let sessions = Arc::new(Down::default());
    let credentials = Arc::new(Credentials::default());
    let service = UserCodeModeService::new(
        Arc::new(Returns(json!({"data": 42}))),
        credentials.clone(),
        Arc::new(Programs::default()),
    )
    .with_permissions(UserPermissions {
        sessions: sessions.clone(),
        turns: Arc::new(UnreadableTurns),
        kinds: Arc::new(kinds),
        gate: None,
    });
    let session = Some(macro_uuid::generate_uuid_v7());
    assert_eq!(
        service.code_mode_kind(&owner(), session).await,
        CodeModeKind::TypeScript
    );
    let receipt = service
        .execute(
            &owner(),
            &ToolCaller::ApiKey,
            session,
            request(),
            CancellationToken::new(),
        )
        .await
        .unwrap();
    assert_eq!(receipt.status, ExecutionStatus::Succeeded);
    assert_eq!(sessions.0.load(Ordering::SeqCst), 0);
    assert_eq!(credentials.0.lock().unwrap().len(), 1);
}
