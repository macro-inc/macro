//! The public MCP's gate for runs attributed to a managed session.

use super::*;
use crate::domain::gate::fake::{FakeAnalyzer, FakeHolds, FakeRunner};
use crate::domain::permissions::fake::{FakeCatalog, FakePolicies};
use crate::domain::permissions::{PermissionState, Target};
use crate::domain::{AllowScope, DeclineReason, HoldAnswer, SdkProgram};
use agent_session::testing::test_agent_session;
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
            .code_mode_kind(Some(gated.session.id.as_uuid()))
            .await,
        CodeModeKind::Permissions
    );
    assert_eq!(
        gated.service.code_mode_kind(None).await,
        CodeModeKind::TypeScript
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
    let refused = gated.run(None, sdk("@tasks.list")).await.err().unwrap();
    assert_eq!(refused.to_string(), TYPESCRIPT_ONLY_PROGRAM_TEXT);
}

const TYPESCRIPT_ONLY_PROGRAM_TEXT: &str = crate::domain::TYPESCRIPT_ONLY_PROGRAM;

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
