//! The internal MCP follows each turn's code-mode kind: a permissions turn
//! lists the `{sdk, module?}` ExecuteCode and the permission tools; a
//! TypeScript turn, a routine run or an unseen session lists today's tools,
//! and a call written for the other kind is told how to fix it.

use super::*;
use agent_code_mode_core::permission_settings::PermissionSettings;
use agent_code_mode_core::permissions::{
    AgentPolicies, Effective, Level, MethodCatalog, MethodInfo, MethodKey, PermissionState,
    PermissionsError, PolicyId, PolicyView, Resolved, Target,
};
use agent_code_mode_core::{
    CodeModeError, CodeModeKind, ExecutionId, ExecutionReceipt, ExecutionRecord,
    PERMISSIONS_ONLY_PROGRAM, Program, ProgramRequest, SessionCodeMode, TYPESCRIPT_ONLY_PROGRAM,
};
use agent_session_core::model::AgentSession;
use async_trait::async_trait;
use entity_access_core::models::{EntityAccessReceipt, ViewAccessLevel};
use macro_user_id::user_id::MacroUserIdStr;
use serde_json::json;

/// Code mode whose turns are all `kind`; records the programs it is handed.
struct KindCodeMode {
    kind: CodeModeKind,
    programs: std::sync::Mutex<Vec<String>>,
}

#[async_trait]
impl agent_code_mode_core::CodeModeKinds for KindCodeMode {
    async fn code_mode_kind(&self, _: AgentSessionId, _: &MacroUserIdStr<'static>) -> CodeModeKind {
        self.kind
    }
}

#[async_trait]
impl SessionCodeMode for KindCodeMode {
    async fn execute(
        &self,
        _: &AgentSession,
        _: ExecutionId,
        _: ai_toolset::actor::ToolActor,
        _: macro_uuid::Uuid,
        request: ProgramRequest,
        _: tokio_util::sync::CancellationToken,
    ) -> Result<ExecutionReceipt, CodeModeError> {
        self.programs.lock().unwrap().push(match request.program {
            Program::Sdk(program) => format!("sdk:{}", program.sdk),
            Program::Source(source) => format!("source:{source}"),
            Program::Revision(_) => "revise".into(),
        });
        Err(CodeModeError::Unavailable)
    }

    async fn read(
        &self,
        _: &EntityAccessReceipt<ViewAccessLevel>,
        _: ExecutionId,
    ) -> Result<ExecutionRecord, CodeModeError> {
        Err(CodeModeError::NotFound)
    }
}

/// A catalog with no methods.
struct NoMethods;

impl MethodCatalog for NoMethods {
    fn describe(&self, _: &MethodKey) -> Option<MethodInfo> {
        None
    }
    fn entity_label(&self, _: &str) -> Option<String> {
        None
    }
    fn methods(&self, _: &Target) -> Vec<MethodInfo> {
        Vec::new()
    }
}

/// An empty policy: everything falls back to allow.
struct EmptyPolicy;

#[async_trait]
impl AgentPolicies for EmptyPolicy {
    async fn resolve(
        &self,
        _: &MacroUserIdStr<'static>,
        _: bot_id::BotId,
        _: AgentSessionId,
        methods: &[MethodKey],
    ) -> Result<Vec<Resolved>, PermissionsError> {
        Ok(methods
            .iter()
            .map(|method| Resolved {
                method: method.clone(),
                state: PermissionState::Allow,
                level: Level::Default,
            })
            .collect())
    }
    async fn allow_for_session(
        &self,
        _: AgentSessionId,
        _: &[MethodKey],
    ) -> Result<(), PermissionsError> {
        Ok(())
    }
    async fn view(
        &self,
        _: &MacroUserIdStr<'static>,
        _: bot_id::BotId,
    ) -> Result<PolicyView, PermissionsError> {
        Ok(PolicyView {
            policy_id: PolicyId(macro_uuid::Uuid::from_u128(7)),
            entries: Vec::new(),
        })
    }
    async fn effective(
        &self,
        _: &MacroUserIdStr<'static>,
        _: bot_id::BotId,
        _: AgentSessionId,
        targets: &[Target],
    ) -> Result<Vec<Effective>, PermissionsError> {
        Ok(targets
            .iter()
            .map(|target| Effective {
                target: target.clone(),
                state: PermissionState::Allow,
                level: Level::Default,
            })
            .collect())
    }
    async fn tighten(
        &self,
        user: &MacroUserIdStr<'static>,
        agent: bot_id::BotId,
        _: &[(Target, PermissionState)],
    ) -> Result<PolicyView, PermissionsError> {
        self.view(user, agent).await
    }
}

fn app(session: AgentSession, kind: CodeModeKind) -> (Router, Arc<KindCodeMode>) {
    let repo = InMemoryAgentSessionRepo::new();
    repo.insert_session(session.clone());
    futures::executor::block_on(
        repo.set_egress_token_hash(session.id, &SessionToken::new("secret").hash()),
    )
    .unwrap();
    let tasks = FixedTasks::default();
    let code_mode = Arc::new(KindCodeMode {
        kind,
        programs: std::sync::Mutex::default(),
    });
    let app = router(
        Arc::new(repo.clone()),
        Vec::new(),
        InternalTools {
            service: Arc::new(SessionPullRequestService::new(
                repo.clone(),
                RecordingRealtime::new(),
                Arc::new(tasks.clone()),
            )),
            tasks: Arc::new(tasks),
            code_mode: Some(code_mode.clone()),
            cognition: None,
            reviews: Arc::new(OnceLock::new()),
            gate: Arc::new(agent_inmem_core::tool_gate::UngatedNativeTools),
            app_url: "https://macro.com".into(),
            permissions: Some(PermissionSettings::new(
                Arc::new(EmptyPolicy),
                Arc::new(NoMethods),
            )),
        },
    );
    (app, code_mode)
}

async fn listed(app: &Router) -> serde_json::Value {
    let (_, listed) = rpc(app.clone(), Some("secret"), "tools/list", json!({})).await;
    listed
}

fn tool<'a>(listed: &'a serde_json::Value, name: &str) -> Option<&'a serde_json::Value> {
    listed["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|tool| tool["name"] == name)
}

async fn call(app: &Router, name: &str, arguments: serde_json::Value) -> serde_json::Value {
    let (_, called) = rpc(
        app.clone(),
        Some("secret"),
        "tools/call",
        json!({"name": name, "arguments": arguments}),
    )
    .await;
    called
}

fn text(called: &serde_json::Value) -> &str {
    called["result"]["content"][0]["text"]
        .as_str()
        .unwrap_or_default()
}

#[tokio::test]
async fn a_permissions_turn_lists_its_execute_code_and_the_permission_tools() {
    let session = test_agent_session(AgentSessionId::new());
    let turn = macro_uuid::Uuid::from_u128(1);
    let (app, code_mode) = app(session, CodeModeKind::Permissions);
    let listed = listed(&app).await;
    let execute = tool(&listed, "ExecuteCode").unwrap();
    assert!(execute["inputSchema"]["properties"].get("sdk").is_some());
    assert!(execute["inputSchema"]["properties"].get("source").is_none());
    for name in ["ShowPermissions", "ChangePermissions"] {
        let listed = tool(&listed, name).unwrap_or_else(|| panic!("{name} is listed"));
        assert!(
            listed["inputSchema"]["properties"]
                .get("acting_as")
                .is_none(),
            "{name} acts with nobody's access"
        );
    }

    let shown = call(&app, "ShowPermissions", json!({})).await;
    assert_ne!(shown["result"]["isError"], true, "{shown}");
    assert_eq!(
        shown["result"]["structuredContent"]["policyId"], "00000000-0000-0000-0000-000000000007",
        "{shown}"
    );

    let refused = call(
        &app,
        "ExecuteCode",
        json!({"acting_as": "owner", "turn_id": turn, "source": "export async function main() {}"}),
    )
    .await;
    assert_eq!(refused["result"]["isError"], true);
    assert_eq!(text(&refused), PERMISSIONS_ONLY_PROGRAM);
    assert!(code_mode.programs.lock().unwrap().is_empty());

    call(
        &app,
        "ExecuteCode",
        json!({"acting_as": "owner", "turn_id": turn, "sdk": "export async function main() {}"}),
    )
    .await;
    assert_eq!(
        *code_mode.programs.lock().unwrap(),
        ["sdk:export async function main() {}"]
    );
}

#[tokio::test]
async fn a_typescript_turn_lists_no_permission_tools_and_runs_only_a_moduleless_sdk_call() {
    let session = test_agent_session(AgentSessionId::new());
    let (app, code_mode) = app(session, CodeModeKind::TypeScript);
    let listed = listed(&app).await;
    assert!(tool(&listed, "ShowPermissions").is_none());
    assert!(tool(&listed, "ChangePermissions").is_none());
    let execute = tool(&listed, "ExecuteCode").unwrap();
    assert!(execute["inputSchema"]["properties"].get("source").is_some());

    let unavailable = call(&app, "ShowPermissions", json!({})).await;
    assert_eq!(unavailable["result"]["isError"], true);
    assert_eq!(
        text(&unavailable),
        "ShowPermissions is not available in this session."
    );
    // A client that listed the tools with the flag on (macrod, a sandbox)
    // keeps working once it is off: an sdk program with no module reaches
    // code mode, which runs it ungated; one with a module is refused.
    let turn = macro_uuid::Uuid::from_u128(1);
    let refused = call(
        &app,
        "ExecuteCode",
        json!({"acting_as": "owner", "turn_id": turn, "sdk": "x", "module": "y"}),
    )
    .await;
    assert_eq!(text(&refused), TYPESCRIPT_ONLY_PROGRAM);
    assert!(code_mode.programs.lock().unwrap().is_empty());
    call(
        &app,
        "ExecuteCode",
        json!({"acting_as": "owner", "turn_id": turn, "sdk": "x"}),
    )
    .await;
    assert_eq!(*code_mode.programs.lock().unwrap(), ["sdk:x"]);
}

#[tokio::test]
async fn a_routine_run_keeps_typescript_whatever_the_flag() {
    let mut session = test_agent_session(AgentSessionId::new());
    session.source = agent_session_core::model::SessionSource::Routine;
    let (app, _) = app(session, CodeModeKind::Permissions);
    let listed = listed(&app).await;
    assert!(tool(&listed, "ShowPermissions").is_none());
    let execute = tool(&listed, "ExecuteCode").unwrap();
    assert!(execute["inputSchema"]["properties"].get("source").is_some());
}
