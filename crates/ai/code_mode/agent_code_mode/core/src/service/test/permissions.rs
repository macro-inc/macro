//! Every path through the permission gate, with in-memory fakes.

use super::*;
use crate::gate::fake::{FakeAnalyzer, FakeHolds, FakeRunner, UNREADABLE};
use crate::permissions::fake::{FakeCatalog, FakePolicies};
use crate::permissions::{MethodKey, PermissionState, Target};
use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, Ordering};

/// The owner's flag, flipped by the test.
#[derive(Default)]
struct Flag(AtomicBool);

impl Flag {
    fn on() -> Arc<Self> {
        let flag = Self::default();
        flag.0.store(true, Ordering::SeqCst);
        Arc::new(flag)
    }
    fn set(&self, on: bool) {
        self.0.store(on, Ordering::SeqCst);
    }
}

#[async_trait]
impl OwnerRollout for Flag {
    async fn enabled(&self, _: &MacroUserIdStr<'static>) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

struct Gated {
    service: CodeModeService,
    credentials: Arc<Credentials>,
    store: Arc<MemoryStore>,
    turns: Arc<TestTurns>,
    policies: Arc<FakePolicies>,
    holds: Arc<FakeHolds>,
    runner: Arc<FakeRunner>,
    flag: Arc<Flag>,
    session: agent_session_core::model::AgentSession,
}

fn gated() -> Gated {
    let (service, credentials, store, turns) = super::service();
    let catalog = Arc::new(FakeCatalog::sample());
    let policies = Arc::new(FakePolicies::new(catalog.clone()));
    let holds = Arc::new(FakeHolds::default());
    let runner = Arc::new(FakeRunner::default());
    let flag = Flag::on();
    let service = service.with_permissions(
        flag.clone(),
        Some(Arc::new(PermissionGate {
            analyzer: Arc::new(FakeAnalyzer),
            catalog,
            policies: policies.clone(),
            holds: holds.clone(),
            runner: runner.clone(),
        })),
    );
    Gated {
        service,
        credentials,
        store,
        turns,
        policies,
        holds,
        runner,
        flag,
        session: test_agent_session(AgentSessionId::new_from_uuid(macro_uuid::generate_uuid_v7())),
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
    async fn run(&self, request: ProgramRequest) -> Result<ExecutionReceipt, CodeModeError> {
        self.service
            .execute(
                &self.session,
                ExecutionId::mint(),
                ai_toolset::actor::ToolActor::Owner,
                macro_uuid::Uuid::from_u128(1),
                request,
                CancellationToken::new(),
            )
            .await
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

    fn records(&self) -> usize {
        self.store.0.lock().unwrap().len()
    }
}

fn permission(receipt: &ExecutionReceipt) -> serde_json::Value {
    serde_json::to_value(receipt).unwrap()["permission"].clone()
}

#[tokio::test]
async fn a_program_the_analyzer_cant_read_fails_with_its_diagnostics_verbatim() {
    let gated = gated();
    let receipt = gated
        .run(sdk(&format!("{UNREADABLE} @Task.rename")))
        .await
        .unwrap();
    assert_eq!(receipt.status, ExecutionStatus::Failed);
    assert_eq!(
        receipt.error.as_deref(),
        Some(
            format!(
                "{}\n\nmain.ts:1:7  An SDK object can't be stored in a variable.\n\nmain.ts:2:1  Computed access on an SDK object isn't allowed.",
                crate::gate::CANNOT_ANALYZE
            )
            .as_str()
        )
    );
    assert_eq!(permission(&receipt), serde_json::Value::Null);
    assert_eq!(gated.runner.count(), 0);
    assert_eq!(gated.minted(), 0);
    assert_eq!(gated.holds.count(), 0);
}

#[tokio::test]
async fn a_denied_method_blocks_the_program_and_nothing_runs() {
    let gated = gated();
    gated.set("Task.delete", PermissionState::Deny);
    gated.set("Task.rename", PermissionState::Ask);
    let receipt = gated
        .run(sdk("@tasks.byId @Task.rename @Task.delete"))
        .await
        .unwrap();
    assert_eq!(receipt.status, ExecutionStatus::Failed);
    let error = receipt.error.clone().unwrap();
    assert!(
        error.contains("Task.delete (Task.delete summary)"),
        "{error}"
    );
    assert!(!error.contains("Task.rename"), "{error}");
    assert!(
        error.contains("Do not try to do this another way"),
        "{error}"
    );
    assert!(error.contains("ShowPermissions"), "{error}");
    assert!(error.contains("ChangePermissions"), "{error}");
    assert_eq!(
        permission(&receipt),
        json!({
            "status": "blocked",
            "methods": [{
                "method": "Task.delete",
                "entity": "tasks",
                "entityLabel": "Tasks",
                "kind": "delete",
                "summary": "Task.delete summary",
                "state": "deny",
                "level": "method",
            }],
        })
    );
    assert_eq!(gated.runner.count(), 0);
    assert_eq!(gated.minted(), 0);
    assert_eq!(gated.holds.count(), 0);
}

#[tokio::test]
async fn a_method_the_sdk_doesnt_know_is_denied() {
    let gated = gated();
    let receipt = gated.run(sdk("@Task.fly")).await.unwrap();
    assert_eq!(receipt.status, ExecutionStatus::Failed);
    assert_eq!(
        permission(&receipt),
        json!({
            "status": "blocked",
            "methods": [{"method": "Task.fly", "state": "deny", "level": "unknown"}],
        })
    );
    assert_eq!(gated.runner.count(), 0);
}

#[tokio::test]
async fn an_all_allowed_program_runs_without_asking_and_records_no_permission() {
    let gated = gated();
    let receipt = gated.run(sdk("@tasks.list @Task.rename")).await.unwrap();
    assert_eq!(receipt.status, ExecutionStatus::Succeeded);
    assert!(
        serde_json::to_value(&receipt)
            .unwrap()
            .get("permission")
            .is_none()
    );
    assert_eq!(gated.holds.count(), 0);
    assert_eq!(gated.runner.count(), 1);
    assert_eq!(gated.minted(), 1);
    let (program, token) = gated.runner.runs.lock().unwrap()[0].clone();
    assert_eq!(program.sdk, "@tasks.list @Task.rename");
    assert_eq!(token, "run-only-secret");
    // The run is audited against the analyzer's set, and its credential is
    // marked as gated.
    assert_eq!(
        gated.runner.approved.lock().unwrap()[0],
        BTreeSet::from([
            MethodKey("Task.rename".into()),
            MethodKey("tasks.list".into()),
        ])
    );
    assert_eq!(*gated.credentials.1.lock().unwrap(), [true]);
    let record = gated
        .store
        .get(gated.session.id, receipt.execution_id)
        .await
        .unwrap();
    assert_eq!(record.source, "@tasks.list @Task.rename");
    let record = serde_json::to_value(&record).unwrap();
    assert!(record.get("permission").is_none());
    assert!(record.get("module").is_none());
}

#[tokio::test]
async fn an_asked_method_allowed_once_runs_and_asks_again_next_time() {
    let gated = gated();
    gated.set("Task.rename", PermissionState::Ask);
    gated.holds.answer(HoldAnswer::Allowed {
        scope: AllowScope::Once,
        answered_by: Some(owner().as_ref().to_owned()),
    });
    let receipt = gated.run(sdk("@tasks.byId @Task.rename")).await.unwrap();
    assert_eq!(receipt.status, ExecutionStatus::Succeeded);
    assert_eq!(
        permission(&receipt),
        json!({
            "status": "allowed",
            "asked": [{
                "method": "Task.rename",
                "entity": "tasks",
                "entityLabel": "Tasks",
                "kind": "write",
                "summary": "Task.rename summary",
                "state": "ask",
                "level": "method",
            }],
            "answeredBy": "macro|owner@example.com",
            "scope": "once",
        })
    );
    assert_eq!(gated.runner.count(), 1);
    {
        let holds = gated.holds.holds.lock().unwrap();
        let [hold] = holds.as_slice() else {
            panic!("one hold");
        };
        assert_eq!(hold.owner, owner());
        assert_eq!(hold.execution, receipt.execution_id);
        assert_eq!(hold.program.sdk, "@tasks.byId @Task.rename");
        assert_eq!(
            hold.methods
                .iter()
                .map(|method| method.method.as_str())
                .collect::<Vec<_>>(),
            ["Task.rename"]
        );
    }
    assert_eq!(
        gated
            .policies
            .session_state(gated.session.id, &"Task.rename".into()),
        None
    );

    // Once is once: the next call asks again.
    gated
        .holds
        .answer(HoldAnswer::Declined(DeclineReason::Denied));
    let again = gated.run(sdk("@Task.rename")).await.unwrap();
    assert_eq!(again.status, ExecutionStatus::Failed);
    assert_eq!(gated.holds.count(), 2);
}

#[tokio::test]
async fn allowed_in_this_session_the_same_methods_run_without_asking_again() {
    let gated = gated();
    gated.set("Task.rename", PermissionState::Ask);
    gated.holds.answer(HoldAnswer::Allowed {
        scope: AllowScope::Session,
        answered_by: Some(owner().as_ref().to_owned()),
    });
    let first = gated.run(sdk("@Task.rename")).await.unwrap();
    assert_eq!(first.status, ExecutionStatus::Succeeded);
    assert_eq!(permission(&first)["scope"], "session");
    assert_eq!(
        gated
            .policies
            .session_state(gated.session.id, &"Task.rename".into()),
        Some(PermissionState::Allow)
    );
    let second = gated.run(sdk("@Task.rename")).await.unwrap();
    assert_eq!(second.status, ExecutionStatus::Succeeded);
    assert!(
        serde_json::to_value(&second)
            .unwrap()
            .get("permission")
            .is_none()
    );
    assert_eq!(gated.holds.count(), 1);
    assert_eq!(gated.runner.count(), 2);
}

#[tokio::test]
async fn an_asked_program_denied_cancelled_or_expired_never_runs() {
    for (reason, wording) in [
        (DeclineReason::Denied, "declined this program"),
        (DeclineReason::Cancelled, "was cancelled before"),
        (
            DeclineReason::Expired,
            "did not approve this program in time",
        ),
    ] {
        let gated = gated();
        gated.set("Task.rename", PermissionState::Ask);
        gated.holds.answer(HoldAnswer::Declined(reason));
        let receipt = gated.run(sdk("@Task.rename")).await.unwrap();
        assert_eq!(receipt.status, ExecutionStatus::Failed);
        let error = receipt.error.clone().unwrap();
        assert!(error.contains(wording), "{error}");
        assert!(error.contains("owner@example.com"), "{error}");
        assert!(
            error.contains("Task.rename (Task.rename summary)"),
            "{error}"
        );
        let permission = permission(&receipt);
        assert_eq!(permission["status"], "declined");
        assert_eq!(permission["reason"], serde_json::to_value(reason).unwrap());
        assert_eq!(permission["methods"][0]["method"], "Task.rename");
        assert_eq!(gated.runner.count(), 0);
        assert_eq!(gated.minted(), 0);
    }
}

#[tokio::test]
async fn a_program_held_when_its_turn_is_stopped_is_cancelled() {
    let gated = gated();
    gated.set("Task.rename", PermissionState::Ask);
    let cancel = CancellationToken::new();
    let running = {
        let cancel = cancel.clone();
        let service = gated.service.clone();
        let session = gated.session.clone();
        tokio::spawn(async move {
            service
                .execute(
                    &session,
                    ExecutionId::mint(),
                    ai_toolset::actor::ToolActor::Owner,
                    macro_uuid::Uuid::from_u128(1),
                    sdk("@Task.rename"),
                    cancel,
                )
                .await
        })
    };
    // No answer is queued, so the hold waits until the turn stops.
    gated.holds.wait_held().await;
    cancel.cancel();
    let receipt = running.await.unwrap().unwrap();
    assert_eq!(receipt.status, ExecutionStatus::Failed);
    assert_eq!(permission(&receipt)["reason"], "cancelled");
    assert_eq!(gated.runner.count(), 0);
}

#[tokio::test]
async fn a_turn_keeps_its_kind_when_the_flag_flips_and_the_next_turn_picks_it_up() {
    let gated = gated();
    let owner = owner();
    let first = gated.service.code_mode_kind(gated.session.id, &owner).await;
    assert_eq!(first, CodeModeKind::Permissions);
    gated.flag.set(false);
    assert_eq!(
        gated.service.code_mode_kind(gated.session.id, &owner).await,
        CodeModeKind::Permissions
    );
    // The turn still runs permission programs.
    assert_eq!(
        gated.run(sdk("@tasks.list")).await.unwrap().status,
        ExecutionStatus::Succeeded
    );
    // The next turn reads the flag again.
    *gated.turns.0.lock().unwrap() = Some(macro_uuid::Uuid::from_u128(2));
    assert_eq!(
        gated.service.code_mode_kind(gated.session.id, &owner).await,
        CodeModeKind::TypeScript
    );
}

/// A turn that started with the flag off stays TypeScript when the flag
/// turns on mid-turn (a cold read timed out and cached off, or the owner was
/// enabled): its model was given only the TypeScript tool, so its
/// TypeScript programs still run. The next turn reads the flag again.
#[tokio::test]
async fn a_typescript_turn_stays_typescript_when_the_flag_turns_on() {
    let gated = gated_off();
    let owner = owner();
    assert_eq!(
        gated.service.code_mode_kind(gated.session.id, &owner).await,
        CodeModeKind::TypeScript
    );
    gated.flag.set(true);
    assert_eq!(
        gated.service.code_mode_kind(gated.session.id, &owner).await,
        CodeModeKind::TypeScript
    );
    // The turn's TypeScript program runs, ungated.
    assert_eq!(
        gated.run(super::request()).await.unwrap().status,
        ExecutionStatus::Succeeded
    );
    assert_eq!(gated.runner.count(), 0);

    // The next turn is a permissions turn.
    *gated.turns.0.lock().unwrap() = Some(macro_uuid::Uuid::from_u128(2));
    assert_eq!(
        gated.service.code_mode_kind(gated.session.id, &owner).await,
        CodeModeKind::Permissions
    );
}

#[tokio::test]
async fn a_call_of_the_other_kind_is_refused_and_nothing_is_recorded() {
    let gated = gated();
    let refused = gated.run(super::request()).await.err().unwrap();
    assert_eq!(refused.to_string(), crate::gate::PERMISSIONS_ONLY_PROGRAM);
    assert_eq!(gated.records(), 0);

    // Flag off, an sdk program with a module can't run ungated.
    let gated = gated_off();
    let refused = gated
        .run(ProgramRequest {
            program: Program::Sdk(SdkProgram {
                sdk: "@tasks.list".into(),
                module: Some("export const f = () => 1;".into()),
            }),
            timeout_ms: 1000,
        })
        .await
        .err()
        .unwrap();
    assert_eq!(refused.to_string(), crate::gate::TYPESCRIPT_ONLY_PROGRAM);
    assert_eq!(gated.records(), 0);
    assert_eq!(gated.runner.count(), 0);
}

/// Checks and runs like [`super::Executor`], recording each check's shape
/// and each run's source and language.
#[derive(Default)]
struct Recording {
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
        super::Executor.check_program(request, shape, cancel).await
    }
    async fn execute_program(
        &self,
        request: ExecuteRequest,
        environment: code_execution_core::RunEnvironment,
        cancel: CancellationToken,
    ) -> Outcome {
        self.ran
            .lock()
            .unwrap()
            .push((request.source.clone(), environment.sdk_language));
        super::Executor
            .execute_program(request, environment, cancel)
            .await
    }
}

/// The flag went off under a client that kept the permissions tool list
/// (macrod, a sandbox): its `sdk` program with no module still runs, as
/// Macro's SDK language, ungated like any TypeScript turn's program.
#[tokio::test]
async fn flag_off_an_sdk_program_without_a_module_runs_ungated() {
    let executor = Arc::new(Recording::default());
    let credentials = Arc::new(Credentials::default());
    let store = Arc::new(MemoryStore::default());
    let runner = Arc::new(FakeRunner::default());
    let catalog = Arc::new(FakeCatalog::sample());
    let service = CodeModeService::new(
        Some(executor.clone()),
        credentials.clone(),
        store.clone(),
        Arc::new(TestTurns::default()),
        Arc::new(super::Pixels),
    )
    .with_permissions(
        Arc::new(Flag::default()),
        Some(Arc::new(PermissionGate {
            analyzer: Arc::new(FakeAnalyzer),
            catalog: catalog.clone(),
            policies: Arc::new(FakePolicies::new(catalog)),
            holds: Arc::new(FakeHolds::default()),
            runner: runner.clone(),
        })),
    );
    let session = test_agent_session(AgentSessionId::new_from_uuid(macro_uuid::generate_uuid_v7()));
    let program = "export async function main({macro}) { return {data: 42}; }";
    let receipt = service
        .execute(
            &session,
            ExecutionId::mint(),
            ai_toolset::actor::ToolActor::Owner,
            macro_uuid::Uuid::from_u128(1),
            sdk(program),
            CancellationToken::new(),
        )
        .await
        .unwrap();
    assert_eq!(receipt.status, ExecutionStatus::Succeeded);
    assert_eq!(receipt.result, Some(json!({"data": 42, "reviews": []})));
    assert!(receipt.permission.is_none());
    assert_eq!(
        *executor.checked.lock().unwrap(),
        [code_execution_core::ContextShape {
            session: true,
            execution: true,
            sdk_language: true,
        }]
    );
    assert_eq!(*executor.ran.lock().unwrap(), [(program.to_owned(), true)]);
    assert_eq!(
        *credentials.1.lock().unwrap(),
        [false],
        "not permission-gated"
    );
    assert_eq!(runner.count(), 0, "not through the gate");
    assert_eq!(store.0.lock().unwrap().len(), 1, "recorded like any run");
}

fn gated_off() -> Gated {
    let gated = gated();
    gated.flag.set(false);
    gated
}

#[tokio::test]
async fn flag_on_without_a_gate_refuses_and_runs_nothing() {
    let (service, credentials, store, _) = super::service();
    let service = service.with_permissions(Flag::on(), None);
    let session = test_agent_session(AgentSessionId::new_from_uuid(macro_uuid::generate_uuid_v7()));
    let refused = service
        .execute(
            &session,
            ExecutionId::mint(),
            ai_toolset::actor::ToolActor::Owner,
            macro_uuid::Uuid::from_u128(1),
            sdk("@tasks.list"),
            CancellationToken::new(),
        )
        .await
        .err()
        .unwrap();
    assert_eq!(refused.to_string(), PERMISSIONS_UNAVAILABLE);
    assert!(store.0.lock().unwrap().is_empty());
    assert!(credentials.0.lock().unwrap().is_empty());
}

#[tokio::test]
async fn flag_off_typescript_programs_run_as_before() {
    let gated = gated_off();
    let receipt = gated.run(super::request()).await.unwrap();
    assert_eq!(receipt.status, ExecutionStatus::Succeeded);
    assert!(
        serde_json::to_value(&receipt)
            .unwrap()
            .get("permission")
            .is_none()
    );
    assert_eq!(gated.holds.count(), 0);
    assert_eq!(gated.runner.count(), 0);
    // A TypeScript run's credential carries no permission_gated claim.
    assert_eq!(*gated.credentials.1.lock().unwrap(), [false]);
    // Its record and receipt serialize with main's fields: no `module` or
    // `permission` key.
    let records = gated.store.0.lock().unwrap();
    let [record] = records.values().collect::<Vec<_>>()[..] else {
        panic!("one record");
    };
    let record = serde_json::to_value(record).unwrap();
    assert!(record.get("module").is_none(), "{record}");
    assert!(record.get("permission").is_none(), "{record}");
    let mut keys: Vec<_> = serde_json::to_value(&receipt)
        .unwrap()
        .as_object()
        .unwrap()
        .keys()
        .cloned()
        .collect();
    keys.sort();
    assert_eq!(
        keys,
        ["activity", "error", "executionId", "result", "status"]
    );
}

#[tokio::test]
async fn when_the_policies_cant_be_read_nothing_runs() {
    let gated = gated();
    gated.policies.fail();
    let refused = gated.run(sdk("@Task.rename")).await.err().unwrap();
    assert!(matches!(refused, CodeModeError::Unavailable));
    assert_eq!(gated.runner.count(), 0);
    assert_eq!(gated.minted(), 0);
    assert_eq!(gated.holds.count(), 0);
}

#[tokio::test]
async fn a_program_approved_after_its_turn_ended_does_not_run() {
    let gated = gated();
    gated.set("Task.rename", PermissionState::Ask);
    let running = {
        let service = gated.service.clone();
        let session = gated.session.clone();
        tokio::spawn(async move {
            service
                .execute(
                    &session,
                    ExecutionId::mint(),
                    ai_toolset::actor::ToolActor::Owner,
                    macro_uuid::Uuid::from_u128(1),
                    sdk("@Task.rename"),
                    CancellationToken::new(),
                )
                .await
        })
    };
    gated.holds.wait_held().await;
    *gated.turns.0.lock().unwrap() = Some(macro_uuid::Uuid::from_u128(2));
    gated.holds.answer(HoldAnswer::Allowed {
        scope: AllowScope::Once,
        answered_by: None,
    });
    let receipt = running.await.unwrap().unwrap();
    assert_eq!(receipt.status, ExecutionStatus::Failed);
    assert_eq!(permission(&receipt)["status"], "declined");
    assert_eq!(permission(&receipt)["reason"], "cancelled");
    assert_eq!(gated.runner.count(), 0);
    assert_eq!(gated.minted(), 0);
}

#[tokio::test]
async fn routine_runs_and_unseen_sessions_keep_typescript_whatever_the_flag() {
    let mut routine = gated();
    routine.session.source = agent_session_core::model::SessionSource::Routine;
    let mut unseen = gated();
    unseen.session.visibility = agent_session_core::model::SessionVisibility::Hidden;
    unseen.session.origin = trigger_context::TriggerOrigin::Requested { by: owner() };
    unseen.session.instructions = Some("Draft the weekly summary.".into());
    assert!(unseen.session.is_background());
    for gated in [routine, unseen] {
        assert!(!permissions_apply(&gated.session));
        assert_eq!(
            session_code_mode_kind(&gated.service, &gated.session).await,
            CodeModeKind::TypeScript
        );
        // Ungated: an sdk program with no module runs as any of theirs.
        let receipt = gated.run(sdk("@tasks.list")).await.unwrap();
        assert_eq!(receipt.status, ExecutionStatus::Succeeded);
        assert_eq!(gated.runner.count(), 0);
        let receipt = gated.run(super::request()).await.unwrap();
        assert_eq!(receipt.status, ExecutionStatus::Succeeded);
    }
    assert!(permissions_apply(&gated().session));
}

/// Sessions a host says keep TypeScript; counts how often it is asked.
#[derive(Default)]
struct Exempt {
    sessions: std::sync::Mutex<Vec<AgentSessionId>>,
    asked: std::sync::atomic::AtomicUsize,
}

#[async_trait]
impl TypeScriptSessions for Exempt {
    async fn keeps_typescript(&self, session: AgentSessionId) -> bool {
        self.asked.fetch_add(1, Ordering::SeqCst);
        self.sessions.lock().unwrap().contains(&session)
    }
}

#[tokio::test]
async fn a_session_the_host_exempts_keeps_typescript_for_a_flag_on_owner() {
    let mut gated = gated();
    let exempt = Arc::new(Exempt::default());
    exempt.sessions.lock().unwrap().push(gated.session.id);
    gated.service = gated.service.with_typescript_sessions(exempt.clone());
    assert!(permissions_apply(&gated.session));
    assert_eq!(
        session_code_mode_kind(&gated.service, &gated.session).await,
        CodeModeKind::TypeScript
    );
    // Its TypeScript program runs, ungated, as it would with the flag off.
    let receipt = gated.run(super::request()).await.unwrap();
    assert_eq!(receipt.status, ExecutionStatus::Succeeded);
    assert_eq!(gated.runner.count(), 0);

    // Any other session of the same flag-on owner is still gated.
    let mut other = gated;
    other.session =
        test_agent_session(AgentSessionId::new_from_uuid(macro_uuid::generate_uuid_v7()));
    assert_eq!(
        session_code_mode_kind(&other.service, &other.session).await,
        CodeModeKind::Permissions
    );
}

#[tokio::test]
async fn a_flag_off_owner_never_asks_whether_its_session_is_exempt() {
    let mut gated = gated();
    let exempt = Arc::new(Exempt::default());
    gated.service = gated.service.with_typescript_sessions(exempt.clone());
    gated.flag.set(false);
    assert_eq!(
        session_code_mode_kind(&gated.service, &gated.session).await,
        CodeModeKind::TypeScript
    );
    assert_eq!(exempt.asked.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn a_program_that_doesnt_type_check_fails_before_anyone_is_asked() {
    let gated = gated();
    gated.set("Task.rename", PermissionState::Ask);
    let receipt = gated.run(sdk("@Task.rename TYPE_ERROR")).await.unwrap();
    assert_eq!(receipt.status, ExecutionStatus::Failed);
    assert!(
        receipt
            .error
            .as_deref()
            .unwrap()
            .contains("doesn't type-check against the Macro SDK")
    );
    assert_eq!(permission(&receipt), serde_json::Value::Null);
    assert_eq!(gated.holds.count(), 0);
    assert_eq!(gated.runner.count(), 0);
    assert_eq!(gated.minted(), 0);
}

/// A program waiting for its owner holds no admission slot: a replica's
/// whole budget of unanswered cards still lets other sessions' code run,
/// flag-off TypeScript included.
#[tokio::test]
async fn held_programs_leave_the_admission_budget_to_everyone_else() {
    let gated = std::sync::Arc::new(gated());
    gated.set("Task.rename", PermissionState::Ask);
    let budget = Limits::default().max_running + Limits::default().max_queued;
    let mut waiting = Vec::new();
    for _ in 0..budget {
        let held = std::sync::Arc::clone(&gated);
        waiting.push(tokio::spawn(
            async move { held.run(sdk("@Task.rename")).await },
        ));
        gated.holds.wait_held().await;
    }
    assert_eq!(gated.holds.count(), budget);

    // Another session, whose turn reads the flag as off: plain TypeScript.
    gated.flag.set(false);
    let other = test_agent_session(AgentSessionId::new_from_uuid(macro_uuid::generate_uuid_v7()));
    let receipt = gated
        .service
        .execute(
            &other,
            ExecutionId::mint(),
            ai_toolset::actor::ToolActor::Owner,
            macro_uuid::Uuid::from_u128(1),
            super::request(),
            CancellationToken::new(),
        )
        .await
        .unwrap();
    assert_eq!(receipt.status, ExecutionStatus::Succeeded);

    // (A held program taking a slot back once approved is every ask test's
    // path.)
    for handle in waiting {
        handle.abort();
    }
}

/// How a [`ReadTurns`] answers a read of the active turn.
#[derive(Clone, Copy)]
enum TurnRead {
    Answer,
    Fail,
    Hang,
}

/// The active turn, counting reads; each read answers as `read` says.
struct ReadTurns {
    turn: std::sync::Mutex<Option<macro_uuid::Uuid>>,
    read: std::sync::Mutex<TurnRead>,
    reads: std::sync::atomic::AtomicUsize,
}

impl ReadTurns {
    fn new(read: TurnRead) -> Arc<Self> {
        Arc::new(Self {
            turn: std::sync::Mutex::new(Some(macro_uuid::Uuid::from_u128(1))),
            read: std::sync::Mutex::new(read),
            reads: std::sync::atomic::AtomicUsize::new(0),
        })
    }
    fn answer(&self, read: TurnRead) {
        *self.read.lock().unwrap() = read;
    }
    fn reads(&self) -> usize {
        self.reads.load(Ordering::SeqCst)
    }
}

#[async_trait]
impl ExecutionTurns for ReadTurns {
    async fn active(&self, _: AgentSessionId) -> Result<Option<macro_uuid::Uuid>, CodeModeError> {
        self.reads.fetch_add(1, Ordering::SeqCst);
        let read = *self.read.lock().unwrap();
        match read {
            TurnRead::Answer => Ok(*self.turn.lock().unwrap()),
            TurnRead::Fail => Err(CodeModeError::Storage(
                rootcause::report!("the session's turn can't be read").into(),
            )),
            TurnRead::Hang => std::future::pending().await,
        }
    }
}

/// Counts image reads; none is expected.
#[derive(Default)]
struct CountedImages(std::sync::atomic::AtomicUsize);

#[async_trait]
impl ModelImages for CountedImages {
    async fn load_png(
        &self,
        _: &StaticFileId,
        _: &MacroUserIdStr<'_>,
    ) -> anyhow::Result<ModelImage> {
        self.0.fetch_add(1, Ordering::SeqCst);
        anyhow::bail!("no images here")
    }
}

struct TurnReads {
    service: CodeModeService,
    turns: Arc<ReadTurns>,
    credentials: Arc<Credentials>,
    store: Arc<MemoryStore>,
    images: Arc<CountedImages>,
    flag: Arc<Flag>,
    session: agent_session_core::model::AgentSession,
}

/// Code mode over `turns`, the owner's flag `on`, and no gate.
fn turn_reads(read: TurnRead, on: bool) -> TurnReads {
    let turns = ReadTurns::new(read);
    let credentials = Arc::new(Credentials::default());
    let store = Arc::new(MemoryStore::default());
    let images = Arc::new(CountedImages::default());
    let flag = Arc::new(Flag::default());
    flag.set(on);
    let service = CodeModeService::new(
        Some(Arc::new(super::Executor)),
        credentials.clone(),
        store.clone(),
        turns.clone(),
        images.clone(),
    )
    .with_permissions(flag.clone(), None);
    TurnReads {
        service,
        turns,
        credentials,
        store,
        images,
        flag,
        session: test_agent_session(AgentSessionId::new_from_uuid(macro_uuid::generate_uuid_v7())),
    }
}

impl TurnReads {
    fn settled(&self, turn: u128) -> Option<CodeModeKind> {
        self.service
            .turn_kinds()
            .get(self.session.id, macro_uuid::Uuid::from_u128(turn))
    }
    fn untouched(&self) {
        assert!(self.store.0.lock().unwrap().is_empty(), "nothing recorded");
        assert!(self.store.1.lock().unwrap().is_empty(), "nothing read back");
        assert!(
            self.credentials.0.lock().unwrap().is_empty(),
            "nothing minted"
        );
        assert_eq!(self.images.0.load(Ordering::SeqCst), 0, "no image read");
    }
}

/// Flag off, a turn read that fails resolves TypeScript, as before agent
/// permissions, and settles nothing: the next readable read settles.
#[tokio::test]
async fn flag_off_a_failed_turn_read_is_typescript_and_settles_nothing() {
    let reads = turn_reads(TurnRead::Fail, false);
    let owner = owner();
    assert_eq!(
        reads.service.code_mode_kind(reads.session.id, &owner).await,
        CodeModeKind::TypeScript
    );
    assert_eq!(reads.settled(1), None);
    reads.untouched();

    reads.turns.answer(TurnRead::Answer);
    assert_eq!(
        reads.service.code_mode_kind(reads.session.id, &owner).await,
        CodeModeKind::TypeScript
    );
    assert_eq!(reads.settled(1), Some(CodeModeKind::TypeScript));
    reads.untouched();
}

/// Flag on, a failed turn read resolves Permissions but keeps nothing; the
/// next call that reads the turn settles it, and the turn keeps it when the
/// flag goes off.
#[tokio::test]
async fn flag_on_a_failed_turn_read_is_permissions_unsettled_until_a_read_succeeds() {
    let reads = turn_reads(TurnRead::Fail, true);
    let owner = owner();
    assert_eq!(
        reads.service.code_mode_kind(reads.session.id, &owner).await,
        CodeModeKind::Permissions
    );
    assert_eq!(reads.settled(1), None);

    reads.turns.answer(TurnRead::Answer);
    assert_eq!(
        reads.service.code_mode_kind(reads.session.id, &owner).await,
        CodeModeKind::Permissions
    );
    assert_eq!(reads.settled(1), Some(CodeModeKind::Permissions));
    reads.flag.set(false);
    assert_eq!(
        reads.service.code_mode_kind(reads.session.id, &owner).await,
        CodeModeKind::Permissions
    );
    reads.untouched();
}

/// A turn read that never answers holds the kind for at most
/// `TURN_READ_BOUND`; flag off, it resolves TypeScript.
#[tokio::test(start_paused = true)]
async fn flag_off_a_turn_read_that_hangs_is_typescript_within_the_bound() {
    let reads = turn_reads(TurnRead::Hang, false);
    let started = tokio::time::Instant::now();
    let kind = tokio::time::timeout(
        TURN_READ_BOUND + std::time::Duration::from_millis(1),
        reads.service.code_mode_kind(reads.session.id, &owner()),
    )
    .await
    .expect("resolved within the bound");
    assert_eq!(kind, CodeModeKind::TypeScript);
    assert_eq!(started.elapsed(), TURN_READ_BOUND);
    assert_eq!(reads.settled(1), None);
    reads.untouched();
}

/// Flag off, an ExecuteCode in a turn whose kind was settled at its start
/// reads the session's turn exactly as main does: once in `execute` and
/// twice in the run (before authorization and before starting). The kind
/// comes from the verified turn, with no read of its own, and the caller's
/// claimed turn is looked up without one.
#[tokio::test]
async fn flag_off_execute_code_reads_the_turn_as_main_did() {
    let reads = turn_reads(TurnRead::Answer, false);
    let owner = owner();
    // Turn start.
    assert_eq!(
        reads.service.code_mode_kind(reads.session.id, &owner).await,
        CodeModeKind::TypeScript
    );
    assert_eq!(reads.turns.reads(), 1);

    // The internal MCP's lookup of the call's turn.
    let before = reads.turns.reads();
    assert_eq!(
        reads
            .service
            .claimed_turn_code_mode_kind(reads.session.id, macro_uuid::Uuid::from_u128(1), &owner)
            .await,
        CodeModeKind::TypeScript
    );
    assert_eq!(reads.turns.reads() - before, 0);

    let before = reads.turns.reads();
    let receipt = reads
        .service
        .execute(
            &reads.session,
            ExecutionId::mint(),
            ai_toolset::actor::ToolActor::Owner,
            macro_uuid::Uuid::from_u128(1),
            super::request(),
            CancellationToken::new(),
        )
        .await
        .unwrap();
    assert_eq!(receipt.status, ExecutionStatus::Succeeded);
    assert_eq!(reads.turns.reads() - before, 3);
}

/// A claimed turn nobody settled is resolved from the active turn, and is
/// not remembered: only `execute`, once it has verified the turn, keeps it.
#[tokio::test]
async fn a_claimed_turn_is_never_settled_unverified() {
    let reads = turn_reads(TurnRead::Answer, false);
    let owner = owner();
    assert_eq!(
        reads
            .service
            .claimed_turn_code_mode_kind(reads.session.id, macro_uuid::Uuid::from_u128(9), &owner)
            .await,
        CodeModeKind::TypeScript
    );
    assert_eq!(reads.turns.reads(), 1);
    assert_eq!(reads.settled(9), None);
    assert_eq!(reads.settled(1), Some(CodeModeKind::TypeScript));
}

/// A subagent run is gated by its agent's policy, held in the run itself, and
/// "Allow in this session" there allows for the whole conversation: a later
/// sibling run of the same parent runs unasked.
#[tokio::test]
async fn a_subagent_run_is_gated_as_its_agent_and_its_allow_covers_the_conversation() {
    let mut gated = gated();
    let parent = gated.session.id;
    let child = |id: u128| agent_session_core::model::AgentSession {
        parent_session_id: Some(parent),
        ..test_agent_session(AgentSessionId::new_from_uuid(macro_uuid::Uuid::from_u128(
            id,
        )))
    };
    gated.set("Task.rename", PermissionState::Ask);
    gated.session = child(0xc1);
    gated.holds.answer(HoldAnswer::Allowed {
        scope: AllowScope::Session,
        answered_by: Some(owner().as_ref().to_owned()),
    });

    let first = gated.run(sdk("@Task.rename")).await.unwrap();

    assert_eq!(first.status, ExecutionStatus::Succeeded);
    assert_eq!(permission(&first)["scope"], "session");
    {
        let holds = gated.holds.holds.lock().unwrap();
        let [hold] = holds.as_slice() else {
            panic!("one hold");
        };
        // Held in the run, where its turn waits on the answer.
        assert_eq!(hold.session, gated.session.id);
    }
    // Allowed for the conversation, not just the run.
    assert_eq!(
        gated.policies.session_state(parent, &"Task.rename".into()),
        Some(PermissionState::Allow)
    );
    assert_eq!(
        gated
            .policies
            .session_state(gated.session.id, &"Task.rename".into()),
        None
    );

    gated.session = child(0xc2);
    let sibling = gated.run(sdk("@Task.rename")).await.unwrap();
    assert_eq!(sibling.status, ExecutionStatus::Succeeded);
    assert_eq!(gated.holds.count(), 1, "the sibling ran unasked");
    assert_eq!(gated.runner.count(), 2);
}
