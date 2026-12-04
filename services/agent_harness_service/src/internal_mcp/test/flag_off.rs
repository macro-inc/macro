//! With agent permissions off, the internal MCP lists exactly what main
//! listed: every tool's name, description, schema and annotations, and the
//! server's instructions. The snapshot was generated from main's code before
//! the permissions kind existed; regenerate it only for a change meant to
//! reach flag-off agents, with `UPDATE_FLAG_OFF_SNAPSHOT=1`.

use super::*;
use agent_code_mode::domain::{
    CodeModeError, ExecutionId, ExecutionReceipt, ExecutionRecord, ProgramRequest, SessionCodeMode,
};
use agent_session::domain::model::AgentSession;
use async_trait::async_trait;
use entity_access::domain::models::{EntityAccessReceipt, ViewAccessLevel};
use serde_json::json;

const SNAPSHOT: &str = "src/internal_mcp/test/flag_off_typescript.json";

/// Code mode whose turns are always TypeScript; nothing runs.
struct TypeScriptCodeMode;

#[async_trait]
impl agent_code_mode::domain::CodeModeKinds for TypeScriptCodeMode {
    async fn code_mode_kind(
        &self,
        _: agent_session::domain::model::AgentSessionId,
        _: &macro_user_id::user_id::MacroUserIdStr<'static>,
    ) -> agent_code_mode::domain::CodeModeKind {
        agent_code_mode::domain::CodeModeKind::TypeScript
    }
}

#[async_trait]
impl SessionCodeMode for TypeScriptCodeMode {
    async fn execute(
        &self,
        _: &AgentSession,
        _: ExecutionId,
        _: ai_toolset::actor::ToolActor,
        _: macro_uuid::Uuid,
        _: ProgramRequest,
        _: tokio_util::sync::CancellationToken,
    ) -> Result<ExecutionReceipt, CodeModeError> {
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

#[tokio::test]
async fn flag_off_internal_mcp_lists_what_main_listed() {
    let repo = InMemoryAgentSessionRepo::new();
    let session = test_agent_session(AgentSessionId::new());
    repo.insert_session(session.clone());
    repo.set_egress_token_hash(session.id, &SessionToken::new("secret").hash())
        .await
        .unwrap();
    let tasks = FixedTasks::default();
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
            code_mode: Some(Arc::new(TypeScriptCodeMode)),
            cognition: None,
            reviews: Arc::new(OnceLock::new()),
            gate: Arc::new(agent_inmem::domain::tool_gate::UngatedNativeTools),
            app_url: "https://macro.com".into(),
            permissions: None,
        },
    );
    let (_, initialized) = rpc(
        app.clone(),
        Some("secret"),
        "initialize",
        json!({
            "protocolVersion": "2025-03-26",
            "capabilities": {},
            "clientInfo": { "name": "test", "version": "1.0.0" },
        }),
    )
    .await;
    let (_, listed) = rpc(app, Some("secret"), "tools/list", json!({})).await;
    let mut tools = listed["result"]["tools"]
        .as_array()
        .unwrap_or_else(|| panic!("tools are listed: {listed}"))
        .clone();
    tools.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
    let actual = json!({
        "instructions": initialized["result"]["instructions"],
        "tools": tools,
    });
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(SNAPSHOT);
    let rendered = format!("{}\n", serde_json::to_string_pretty(&actual).unwrap());
    if std::env::var_os("UPDATE_FLAG_OFF_SNAPSHOT").is_some() {
        std::fs::write(&path, rendered).unwrap();
        return;
    }
    let expected = std::fs::read_to_string(&path).unwrap();
    assert!(
        expected == rendered,
        "the flag-off internal MCP lists something other than main did; diff {SNAPSHOT} against UPDATE_FLAG_OFF_SNAPSHOT=1 output"
    );
}
