//! Every path through the permission gate, with in-memory fakes.

use super::*;
use crate::domain::gate::fake::{FakeAnalyzer, FakeHolds, FakeRunner, UNREADABLE};
use crate::domain::permissions::fake::{FakeCatalog, FakePolicies};
use crate::domain::permissions::{MethodKey, PermissionState, Target};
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
    session: agent_session::domain::model::AgentSession,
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
                crate::domain::gate::CANNOT_ANALYZE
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

#[tokio::test]
async fn a_call_of_the_other_kind_is_refused_and_nothing_is_recorded() {
    let gated = gated();
    let refused = gated.run(super::request()).await.err().unwrap();
    assert_eq!(
        refused.to_string(),
        crate::domain::gate::PERMISSIONS_ONLY_PROGRAM
    );
    assert_eq!(gated.records(), 0);

    let gated = gated_off();
    let refused = gated.run(sdk("@tasks.list")).await.err().unwrap();
    assert_eq!(
        refused.to_string(),
        crate::domain::gate::TYPESCRIPT_ONLY_PROGRAM
    );
    assert_eq!(gated.records(), 0);
    assert_eq!(gated.runner.count(), 0);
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
    routine.session.source = agent_session::domain::model::SessionSource::Routine;
    let mut unseen = gated();
    unseen.session.visibility = agent_session::domain::model::SessionVisibility::Hidden;
    unseen.session.origin = trigger_context::TriggerOrigin::Requested { by: owner() };
    unseen.session.instructions = Some("Draft the weekly summary.".into());
    assert!(unseen.session.is_background());
    for gated in [routine, unseen] {
        assert!(!permissions_apply(&gated.session));
        assert_eq!(
            session_code_mode_kind(&gated.service, &gated.session).await,
            CodeModeKind::TypeScript
        );
        let refused = gated.run(sdk("@tasks.list")).await.err().unwrap();
        assert_eq!(refused.to_string(), TYPESCRIPT_ONLY_PROGRAM);
        let receipt = gated.run(super::request()).await.unwrap();
        assert_eq!(receipt.status, ExecutionStatus::Succeeded);
    }
    assert!(permissions_apply(&gated().session));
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
