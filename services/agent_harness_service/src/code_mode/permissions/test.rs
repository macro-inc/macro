use super::*;
use agent_code_mode::domain::permissions::{Kind, MethodInfo};
use agent_code_mode::domain::{ExecutionId, SdkProgram};
use agent_egress::domain::approval::{PermissionAnswer, SdkPermissionHold, ToolApprovalId};
use agent_egress::domain::error::EgressError;
use agent_session::domain::model::{AgentSessionId, PrompterKind, TurnPrompter};
use agent_session::testing::{InMemoryAgentSessionRepo, test_agent_session};
use feature_flags::{FlagSnapshot, FlagValue, outbound::fake::FakeFeatureFlags};
use std::sync::Mutex;

/// Serves the flag on until told to fail every read.
#[derive(Default)]
struct FlakyFlags(std::sync::atomic::AtomicBool);

impl feature_flags::FeatureFlags for FlakyFlags {
    async fn load(&self, _: &MacroUserIdStr<'_>) -> Result<FlagSnapshot, rootcause::Report> {
        if self.0.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(rootcause::report!("posthog is down").into_dynamic());
        }
        Ok(FlagSnapshot::new([(
            AGENT_PERMISSIONS_FLAG.to_owned(),
            FlagValue::Boolean(true),
        )]))
    }
}

/// A PostHog outage keeps a gated owner gated: the last value read stands.
#[tokio::test]
async fn a_failed_read_keeps_the_owners_last_known_value() {
    let flag = PermissionsFlag::new(Some(FlakyFlags::default()));
    let gated = owner();
    let never_read = MacroUserIdStr::try_from("macro|new@example.com".to_owned()).unwrap();
    assert!(flag.enabled(&gated).await);
    flag.flags
        .as_ref()
        .unwrap()
        .0
        .store(true, std::sync::atomic::Ordering::SeqCst);
    assert!(flag.enabled(&gated).await);
    assert!(!flag.enabled(&never_read).await);
}

fn owner() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from("macro|owner@example.com".to_owned()).unwrap()
}

#[tokio::test]
async fn the_flag_is_on_only_where_posthog_says_so() {
    let mut flags = FakeFeatureFlags::default();
    let on = owner();
    let off = MacroUserIdStr::try_from("macro|off@example.com".to_owned()).unwrap();
    let unreadable = MacroUserIdStr::try_from("macro|broken@example.com".to_owned()).unwrap();
    flags.set(
        on.clone(),
        Ok(FlagSnapshot::new([(
            AGENT_PERMISSIONS_FLAG.to_owned(),
            FlagValue::Boolean(true),
        )])),
    );
    flags.set(off.clone(), Ok(FlagSnapshot::new([])));
    flags.set(unreadable.clone(), Err("posthog is down".into()));
    let flag = PermissionsFlag::new(Some(flags));
    assert!(flag.enabled(&on).await);
    assert!(!flag.enabled(&off).await);
    assert!(!flag.enabled(&unreadable).await);
    assert!(
        !PermissionsFlag::<FakeFeatureFlags>::new(None)
            .enabled(&on)
            .await
    );
}

#[tokio::test]
async fn the_language_analyzer_lists_the_methods_an_sdk_program_calls() {
    let analysis = LanguageAnalyzer::embedded()
        .analyze(
            "export async function main({ macro }: CodeContext) {\n  const task = macro.tasks.byId('t');\n  await task.rename('Done');\n  return { data: null };\n}\n",
        )
        .await
        .unwrap();
    assert!(
        analysis
            .methods
            .contains(&agent_code_mode::domain::permissions::MethodKey(
                "Task.rename".into()
            )),
        "{:?}",
        analysis.methods
    );
}

#[tokio::test]
async fn a_program_outside_the_language_comes_back_with_its_rendered_diagnostics() {
    let program = "import x from 'y';\nexport async function main({ macro }: CodeContext) {\n  return { data: null };\n}\n";
    let refused = LanguageAnalyzer::embedded()
        .analyze(program)
        .await
        .unwrap_err();
    assert!(!refused.is_empty());
    assert!(
        refused[0].rendered.contains("error["),
        "{}",
        refused[0].rendered
    );
}

#[tokio::test]
async fn without_a_kind_table_every_program_is_refused() {
    let refused = LanguageAnalyzer { table: None }
        .analyze("export async function main() { return { data: 1 }; }")
        .await
        .unwrap_err();
    assert_eq!(refused[0].rendered, ANALYZER_UNAVAILABLE);
}

/// Answers every hold with a fixed answer and records what it was asked.
struct Answering {
    answer: PermissionAnswer,
    held: Mutex<Vec<SdkPermissionHold>>,
}

#[async_trait]
impl PermissionApprovals for Answering {
    async fn hold_permissions(
        &self,
        hold: SdkPermissionHold,
    ) -> Result<PermissionAnswer, EgressError> {
        self.held.lock().unwrap().push(hold);
        Ok(self.answer.clone())
    }
}

fn answer(status: ToolApprovalStatus, remembered: bool) -> PermissionAnswer {
    PermissionAnswer {
        id: ToolApprovalId::from_uuid(macro_uuid::Uuid::from_u128(9)),
        status,
        remembered,
        resolved_by: Some(owner()),
    }
}

fn hold(session: AgentSessionId) -> PermissionHold {
    PermissionHold {
        session,
        owner: owner(),
        execution: ExecutionId::from_uuid(macro_uuid::Uuid::from_u128(5)),
        program: SdkProgram {
            sdk: "await macro.tasks.byId(id).rename(\"x\");".into(),
            module: Some("export const f = () => 1;".into()),
        },
        methods: vec![MethodInfo {
            method: "Task.rename".into(),
            entity: "tasks".into(),
            entity_label: "Tasks".into(),
            kind: Kind::Write,
            summary: "Rename a task".into(),
        }],
    }
}

#[tokio::test]
async fn a_hold_carries_the_program_and_asked_methods_and_maps_each_answer() {
    let sessions = InMemoryAgentSessionRepo::new();
    let session = test_agent_session(AgentSessionId::new());
    sessions.insert_session(session.clone());
    let prompter = TurnPrompter {
        kind: PrompterKind::User,
        action_id: agent_runtime_protocol::domain::action::AgentActionId::from_uuid(
            macro_uuid::Uuid::from_u128(3),
        ),
        user: Some(owner()),
        client: None,
    };
    sessions
        .set_turn_prompter(session.id, &prompter)
        .await
        .unwrap();
    for (status, remembered, expected) in [
        (
            ToolApprovalStatus::Approved,
            false,
            HoldAnswer::Allowed {
                scope: AllowScope::Once,
                answered_by: Some(owner().as_ref().to_owned()),
            },
        ),
        (
            ToolApprovalStatus::Approved,
            true,
            HoldAnswer::Allowed {
                scope: AllowScope::Session,
                answered_by: Some(owner().as_ref().to_owned()),
            },
        ),
        (
            ToolApprovalStatus::Denied,
            false,
            HoldAnswer::Declined(DeclineReason::Denied),
        ),
        (
            ToolApprovalStatus::Cancelled,
            false,
            HoldAnswer::Declined(DeclineReason::Cancelled),
        ),
        (
            ToolApprovalStatus::Expired,
            false,
            HoldAnswer::Declined(DeclineReason::Expired),
        ),
    ] {
        let approvals = Arc::new(Answering {
            answer: answer(status, remembered),
            held: Mutex::default(),
        });
        let holds = EgressPermissionHolds {
            sessions: sessions.clone(),
            approvals: approvals.clone(),
        };
        let outcome = holds.hold(hold(session.id)).await.unwrap();
        assert_eq!(outcome.answer, expected);
        assert_eq!(
            outcome.approval_id.as_deref(),
            Some("00000000-0000-0000-0000-000000000009")
        );
        let held = approvals.held.lock().unwrap();
        let [held] = held.as_slice() else {
            panic!("one hold");
        };
        assert_eq!(held.approver, owner());
        assert_eq!(held.prompter, prompter);
        assert_eq!(held.methods, ["Task.rename"]);
        assert_eq!(
            held.arguments,
            serde_json::json!({
                "executionId": "00000000-0000-0000-0000-000000000005",
                "sdk": "await macro.tasks.byId(id).rename(\"x\");",
                "module": "export const f = () => 1;",
                "methods": [{
                    "method": "Task.rename",
                    "entity": "tasks",
                    "entityLabel": "Tasks",
                    "kind": "write",
                    "summary": "Rename a task",
                }],
            })
        );
    }
}

#[tokio::test]
async fn with_no_turn_to_ask_in_nobody_is_asked() {
    let sessions = InMemoryAgentSessionRepo::new();
    let session = test_agent_session(AgentSessionId::new());
    sessions.insert_session(session.clone());
    let approvals = Arc::new(Answering {
        answer: answer(ToolApprovalStatus::Approved, false),
        held: Mutex::default(),
    });
    let holds = EgressPermissionHolds {
        sessions,
        approvals: approvals.clone(),
    };
    let outcome = holds.hold(hold(session.id)).await.unwrap();
    assert_eq!(
        outcome.answer,
        HoldAnswer::Declined(DeclineReason::Cancelled)
    );
    assert!(approvals.held.lock().unwrap().is_empty());
}

/// The widest programs the 64 KiB cap admits (checked before analysis):
/// array, object and string-tuple literals as wide as fits.
fn widest_programs() -> Vec<String> {
    let max = code_execution::domain::Limits::default().max_source_bytes;
    let fill = |item: &dyn Fn(usize) -> String, open: &str, close: &str| {
        let head = format!(
            "export async function main({{ macro }}: CodeContext) {{\n  const wide = {open}"
        );
        let tail =
            format!("{close};\n  return {{ data: await macro.tasks.byId('t').name() }};\n}}\n");
        let mut body = String::new();
        let mut index = 0;
        while head.len() + body.len() + tail.len() + 24 < max {
            body.push_str(&item(index));
            index += 1;
        }
        format!("{head}{body}{tail}")
    };
    let programs = vec![
        fill(&|_| "1, ".to_owned(), "[", "0]"),
        fill(&|index| format!("k{index}: 1, "), "{ ", "z: 0 }"),
        fill(&|index| format!("'s{index}', "), "[", "'end']"),
    ];
    assert!(programs.iter().all(|program| program.len() <= max));
    programs
}

/// The analyzer has quadratic corners in literal width (object and tuple
/// literals), so the gate's 64 KiB cap on `sdk` (checked before analysis)
/// must keep the widest program it admits fast.
#[tokio::test]
async fn the_widest_programs_the_size_cap_admits_analyze_quickly() {
    let analyzer = LanguageAnalyzer::embedded();
    for program in widest_programs() {
        let started = std::time::Instant::now();
        let analyzed = analyzer.analyze(&program).await;
        let took = started.elapsed();
        // Analyzed in full, not refused early.
        assert!(
            analyzed.is_ok(),
            "{:?}",
            analyzed.err().map(|errors| errors[0].rendered.clone())
        );
        assert!(
            took < std::time::Duration::from_secs(2),
            "{} bytes took {took:?}",
            program.len()
        );
    }
}

/// Analysis runs off the async runtime: on a single-threaded runtime, a
/// timer keeps ticking while the widest programs are analyzed.
#[tokio::test(flavor = "current_thread")]
async fn analysis_leaves_the_runtime_free() {
    let analyzer = LanguageAnalyzer::embedded();
    let programs = widest_programs();
    let ticks = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let counted = std::sync::Arc::clone(&ticks);
    let ticker = tokio::spawn(async move {
        loop {
            tokio::time::sleep(std::time::Duration::from_millis(1)).await;
            counted.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
    });
    for program in &programs {
        let started = std::time::Instant::now();
        // Several in a row, so the analysis outlasts many ticks.
        for _ in 0..5 {
            assert!(analyzer.analyze(program).await.is_ok());
        }
        let elapsed = started.elapsed();
        let ticked = ticks.swap(0, std::sync::atomic::Ordering::Relaxed);
        // Blocking the only worker would leave the ticker at 0 or 1.
        assert!(
            elapsed < std::time::Duration::from_millis(20) || ticked >= 3,
            "{ticked} ticks in {elapsed:?}"
        );
    }
    ticker.abort();
}

/// More programs at once than analysis permits: each waits its turn and
/// every one is analyzed.
#[tokio::test]
async fn a_burst_of_analyses_waits_its_turn_and_all_finish() {
    let analyzer = std::sync::Arc::new(LanguageAnalyzer::embedded());
    let program = "export async function main({ macro }: CodeContext) {\n  return { data: await macro.tasks.byId('t').name() };\n}\n";
    let burst: Vec<_> = (0..MAX_ANALYSES * 3)
        .map(|_| {
            let analyzer = std::sync::Arc::clone(&analyzer);
            tokio::spawn(async move { analyzer.analyze(program).await })
        })
        .collect();
    for analysis in burst {
        assert!(analysis.await.unwrap().is_ok());
    }
}
