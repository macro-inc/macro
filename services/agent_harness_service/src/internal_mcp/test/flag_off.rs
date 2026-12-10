//! With agent permissions off, the internal MCP lists exactly what main
//! listed: every tool's name, description, schema and annotations, and the
//! server's instructions. The snapshot was generated from main's code before
//! the permissions kind existed; regenerate it only for a change meant to
//! reach flag-off agents, with `UPDATE_FLAG_OFF_SNAPSHOT=1`.
//!
//! Code mode is the real `CodeModeService` with the real `PermissionsFlag`
//! over a flag client whose answer for the owner is off, or a failure.

use super::*;
use agent_code_mode_core::{
    CodeModeError, ExecutionId, ExecutionIdentity, ExecutionRecord, IssuedRun, ModelImage,
    StaticFileId,
};
use agent_session_core::model::AgentSessionId as SessionId;
use async_trait::async_trait;
use macro_user_id::user_id::MacroUserIdStr;
use serde_json::json;
use std::sync::atomic::{AtomicUsize, Ordering};

const SNAPSHOT: &str = "src/internal_mcp/test/flag_off_typescript.json";

/// Every code-mode store a flag-off listing must not touch; counts reads.
#[derive(Default)]
struct Untouched(AtomicUsize);

impl Untouched {
    fn touched(&self) -> CodeModeError {
        self.0.fetch_add(1, Ordering::SeqCst);
        CodeModeError::Unavailable
    }
}

/// The session's running turn, read to keep its kind for the rest of it.
struct OneTurn;

#[async_trait]
impl agent_code_mode_core::ExecutionTurns for OneTurn {
    async fn active(&self, _: SessionId) -> Result<Option<macro_uuid::Uuid>, CodeModeError> {
        Ok(Some(macro_uuid::Uuid::from_u128(1)))
    }
}

#[async_trait]
impl agent_code_mode_core::ExecutionCredentials for Untouched {
    async fn approve(
        &self,
        _: &ExecutionIdentity,
        _: &str,
        _: tokio_util::sync::CancellationToken,
    ) -> Result<MacroUserIdStr<'static>, CodeModeError> {
        Err(self.touched())
    }

    async fn issue(
        &self,
        _: &ExecutionIdentity,
        _: MacroUserIdStr<'static>,
        _: bool,
        _: tokio_util::sync::CancellationToken,
    ) -> Result<IssuedRun, CodeModeError> {
        Err(self.touched())
    }
}

#[async_trait]
impl agent_code_mode_core::ExecutionStore for Untouched {
    async fn create(&self, _: SessionId, _: &ExecutionRecord) -> Result<(), CodeModeError> {
        Err(self.touched())
    }

    async fn save(&self, _: SessionId, _: &ExecutionRecord) -> Result<(), CodeModeError> {
        Err(self.touched())
    }

    async fn get(&self, _: SessionId, _: ExecutionId) -> Result<ExecutionRecord, CodeModeError> {
        Err(self.touched())
    }
}

#[async_trait]
impl agent_code_mode_core::ModelImages for Untouched {
    async fn load_png(
        &self,
        _: &StaticFileId,
        _: &MacroUserIdStr<'_>,
    ) -> anyhow::Result<ModelImage> {
        Err(anyhow::anyhow!("{:?}", self.touched()))
    }
}

#[tokio::test]
async fn flag_off_internal_mcp_lists_what_main_listed() {
    let owner = MacroUserIdStr::try_from_email("owner@example.com").unwrap();
    for flag in [
        Ok(feature_flags_core::FlagSnapshot::new([])),
        Err("posthog is down".to_owned()),
    ] {
        let mut flags = feature_flags_core::fake::FakeFeatureFlags::default();
        flags.set(owner.clone(), flag.clone());
        let untouched = Arc::new(Untouched::default());
        let code_mode = agent_code_mode_core::CodeModeService::new(
            None,
            untouched.clone(),
            untouched.clone(),
            Arc::new(OneTurn),
            untouched.clone(),
        )
        .with_permissions(
            Arc::new(crate::code_mode::permissions::PermissionsFlag::new(Some(
                flags,
            ))),
            None,
        );
        assert_eq!(
            listing(code_mode).await,
            rendered_snapshot(),
            "flag {flag:?}: the flag-off internal MCP lists something other than main did; diff {SNAPSHOT} against UPDATE_FLAG_OFF_SNAPSHOT=1 output"
        );
        assert_eq!(
            untouched.0.load(Ordering::SeqCst),
            0,
            "flag {flag:?}: no code-mode store is read"
        );
    }
}

fn rendered_snapshot() -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(SNAPSHOT);
    std::fs::read_to_string(path).unwrap()
}

/// The handshake's instructions and the sorted tools list, rendered as the
/// snapshot is; with `UPDATE_FLAG_OFF_SNAPSHOT` set, also written to it.
async fn listing(code_mode: agent_code_mode_core::CodeModeService) -> String {
    let app = app(code_mode).await;
    let (_, initialized) = initialize(app.clone()).await;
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
    let rendered = format!("{}\n", serde_json::to_string_pretty(&actual).unwrap());
    if std::env::var_os("UPDATE_FLAG_OFF_SNAPSHOT").is_some() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(SNAPSHOT);
        std::fs::write(&path, &rendered).unwrap();
    }
    rendered
}

/// The internal MCP over `code_mode` for one session, whose token is
/// `secret`.
async fn app(code_mode: agent_code_mode_core::CodeModeService) -> axum::Router {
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
            code_mode: Some(Arc::new(code_mode)),
            cognition: None,
            reviews: Arc::new(OnceLock::new()),
            gate: Arc::new(agent_inmem_core::tool_gate::UngatedNativeTools),
            app_url: "https://macro.com".into(),
            permissions: None,
        },
    );
    app
}

async fn initialize(app: axum::Router) -> (axum::http::StatusCode, serde_json::Value) {
    rpc(
        app,
        Some("secret"),
        "initialize",
        json!({
            "protocolVersion": "2025-03-26",
            "capabilities": {},
            "clientInfo": { "name": "test", "version": "1.0.0" },
        }),
    )
    .await
}

/// Turn 1 is running; counts reads of it.
#[derive(Default)]
struct CountedTurns(AtomicUsize);

#[async_trait]
impl agent_code_mode_core::ExecutionTurns for CountedTurns {
    async fn active(&self, _: SessionId) -> Result<Option<macro_uuid::Uuid>, CodeModeError> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Ok(Some(macro_uuid::Uuid::from_u128(1)))
    }
}

/// Flag off, an ExecuteCode call in a turn whose kind its tool list already
/// settled reads no turn before code mode's own `execute`, as on main; a
/// call naming a turn nobody settled reads the active turn once.
#[tokio::test]
async fn flag_off_execute_code_reads_no_turn_before_execute() {
    let owner = MacroUserIdStr::try_from_email("owner@example.com").unwrap();
    let mut flags = feature_flags_core::fake::FakeFeatureFlags::default();
    flags.set(owner, Ok(feature_flags_core::FlagSnapshot::new([])));
    let turns = Arc::new(CountedTurns::default());
    let untouched = Arc::new(Untouched::default());
    // No executor: `execute` refuses before it reads anything.
    let code_mode = agent_code_mode_core::CodeModeService::new(
        None,
        untouched.clone(),
        untouched.clone(),
        turns.clone(),
        untouched.clone(),
    )
    .with_permissions(
        Arc::new(crate::code_mode::permissions::PermissionsFlag::new(Some(
            flags,
        ))),
        None,
    );
    let app = app(code_mode).await;
    initialize(app.clone()).await;
    rpc(app.clone(), Some("secret"), "tools/list", json!({})).await;
    assert_eq!(
        turns.0.load(Ordering::SeqCst),
        1,
        "the listing settles turn 1"
    );

    let call = |turn: &str| {
        json!({"name": "ExecuteCode", "arguments": {
            "acting_as": "owner",
            "turn_id": turn,
            "execution_id": ExecutionId::mint(),
            "source": "export async function main() { return 1; }",
        }})
    };
    let (_, called) = rpc(
        app.clone(),
        Some("secret"),
        "tools/call",
        call("00000000-0000-0000-0000-000000000001"),
    )
    .await;
    assert!(
        called["result"]["isError"].as_bool().unwrap_or(false),
        "{called}"
    );
    assert_eq!(turns.0.load(Ordering::SeqCst), 1, "no read before execute");

    rpc(
        app,
        Some("secret"),
        "tools/call",
        call("00000000-0000-0000-0000-000000000002"),
    )
    .await;
    assert_eq!(
        turns.0.load(Ordering::SeqCst),
        2,
        "an unsettled turn is read"
    );
    assert_eq!(untouched.0.load(Ordering::SeqCst), 0);
}
