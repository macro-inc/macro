//! Outside clients (no managed session) and flag-off sessions see exactly
//! what main listed on the public MCP: the code-mode tools' names,
//! descriptions, schemas and annotations, and the code-mode instructions.
//! The snapshot was generated from main's code before the permissions kind
//! existed; regenerate it only for a change meant to reach them, with
//! `UPDATE_FLAG_OFF_SNAPSHOT=1`.

use super::*;

const SNAPSHOT: &str = "src/public_mcp/tool_service/test/code_mode/flag_off_typescript.json";

#[tokio::test]
async fn outside_clients_list_what_main_listed() {
    let app = app(Arc::new(Runs::default()));
    let initialized = rpc(
        app.clone(),
        USER,
        "initialize",
        serde_json::json!({
            "protocolVersion": "2025-06-18",
            "capabilities": {},
            "clientInfo": {"name": "test", "version": "1"},
        }),
    )
    .await;
    let listed = rpc(app, USER, "tools/list", serde_json::json!({})).await;
    let mut tools = listed["result"]["tools"]
        .as_array()
        .unwrap_or_else(|| panic!("tools are listed: {listed}"))
        .clone();
    tools.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
    let actual = serde_json::json!({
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
        "the public MCP lists outside clients something other than main did; diff {SNAPSHOT} against UPDATE_FLAG_OFF_SNAPSHOT=1 output"
    );
}

/// Runs every program, returning `{data: 42}`; records whether each run's
/// credential was permission-gated.
#[derive(Default)]
struct Executes(Mutex<Vec<bool>>);

#[async_trait::async_trait]
impl code_execution_core::ProgramExecutor for Executes {
    async fn check_program(
        &self,
        _: &code_execution_core::ExecuteRequest,
        _: code_execution_core::ContextShape,
        _: CancellationToken,
    ) -> Result<(), code_execution_core::Outcome> {
        Ok(())
    }

    async fn execute_program(
        &self,
        _: code_execution_core::ExecuteRequest,
        _: code_execution_core::RunEnvironment,
        _: CancellationToken,
    ) -> code_execution_core::Outcome {
        code_execution_core::Outcome::Succeeded {
            value: serde_json::json!({"data": 42}),
        }
    }
}

#[async_trait::async_trait]
impl agent_code_mode_core::UserExecutionCredentials for Executes {
    async fn issue(
        &self,
        _: &MacroUserIdStr<'static>,
        _: &ToolCaller,
        _: Option<uuid::Uuid>,
        gated: bool,
    ) -> Result<code_execution_core::RunEnvironment, CodeModeError> {
        self.0.lock().unwrap().push(gated);
        Ok(code_execution_core::RunEnvironment::default())
    }
}

#[async_trait::async_trait]
impl agent_code_mode_core::UserPrograms for Executes {
    async fn save(
        &self,
        _: &MacroUserIdStr<'static>,
        _: ExecutionId,
        _: &str,
    ) -> Result<(), CodeModeError> {
        Ok(())
    }

    async fn get(
        &self,
        _: &MacroUserIdStr<'static>,
        _: ExecutionId,
    ) -> Result<Option<String>, CodeModeError> {
        Ok(None)
    }
}

/// A session store and turn reader that are down, counting reads: flag
/// off, neither may be asked.
#[derive(Default)]
struct Unreadable(std::sync::atomic::AtomicUsize);

#[async_trait::async_trait]
impl agent_code_mode_core::ManagedSessions for Unreadable {
    async fn session(
        &self,
        _: agent_session_core::model::AgentSessionId,
    ) -> Result<Option<agent_session_core::model::AgentSession>, CodeModeError> {
        self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Err(CodeModeError::Unavailable)
    }
}

#[async_trait::async_trait]
impl agent_code_mode_core::ExecutionTurns for Unreadable {
    async fn active(
        &self,
        _: agent_session_core::model::AgentSessionId,
    ) -> Result<Option<macro_uuid::Uuid>, CodeModeError> {
        self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Err(CodeModeError::Unavailable)
    }
}

/// Each turn's kind straight from the harness's real flag adapter (cached
/// PostHog reads over `flags`): permissions where it is on.
struct FlagKinds(
    crate::code_mode::permissions::PermissionsFlag<feature_flags_core::fake::FakeFeatureFlags>,
);

#[async_trait::async_trait]
impl agent_code_mode_core::CodeModeKinds for FlagKinds {
    async fn code_mode_kind(
        &self,
        _: agent_session_core::model::AgentSessionId,
        owner: &MacroUserIdStr<'static>,
    ) -> agent_code_mode_core::CodeModeKind {
        use agent_code_mode_core::OwnerRollout;
        if self.0.enabled(owner).await {
            agent_code_mode_core::CodeModeKind::Permissions
        } else {
            agent_code_mode_core::CodeModeKind::TypeScript
        }
    }
}

/// The handshake instructions and sorted tool list, as the snapshot keeps them.
async fn handshake_and_list(app: axum::Router, caller: Option<ToolCaller>) -> serde_json::Value {
    let initialized = rpc_as(
        app.clone(),
        USER,
        caller.clone(),
        "initialize",
        serde_json::json!({
            "protocolVersion": "2025-06-18",
            "capabilities": {},
            "clientInfo": {"name": "test", "version": "1"},
        }),
    )
    .await;
    let listed = rpc_as(app, USER, caller, "tools/list", serde_json::json!({})).await;
    let mut tools = listed["result"]["tools"]
        .as_array()
        .unwrap_or_else(|| panic!("tools are listed: {listed}"))
        .clone();
    tools.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
    serde_json::json!({
        "instructions": initialized["result"]["instructions"],
        "tools": tools,
    })
}

/// A managed session (macrod's) whose owner has the flag off, or whose
/// flag can't be read, sees exactly what main showed it: the handshake,
/// `tools/list` and a TypeScript `ExecuteCode` run, ungated. Neither the
/// session's row nor its turn is read, so a store that is down fails
/// nothing.
#[tokio::test]
async fn flag_off_managed_sessions_see_what_main_showed_them() {
    let owner = MacroUserIdStr::try_from_email(USER).unwrap();
    for flag in [
        Ok(feature_flags_core::FlagSnapshot::new([])),
        Err("posthog is down".to_owned()),
    ] {
        let mut flags = feature_flags_core::fake::FakeFeatureFlags::default();
        flags.set(owner.clone(), flag.clone());
        let runs = Arc::new(Executes::default());
        let unreadable = Arc::new(Unreadable::default());
        let service = agent_code_mode_core::UserCodeModeService::new(
            runs.clone(),
            runs.clone(),
            runs.clone(),
        )
        .with_permissions(agent_code_mode_core::UserPermissions {
            sessions: unreadable.clone(),
            turns: unreadable.clone(),
            kinds: Arc::new(FlagKinds(
                crate::code_mode::permissions::PermissionsFlag::new(Some(flags)),
            )),
            gate: None,
        });
        let external = app(Arc::new(service));
        let managed = external.clone().layer(axum::Extension(
            mcp_auth_proxy::inbound::middleware::ManagedAgentSession(uuid::Uuid::now_v7()),
        ));
        let agent = Some(ToolCaller::Agent(BotId::TEST_A));

        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(SNAPSHOT);
        let expected: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(
            handshake_and_list(managed.clone(), agent.clone()).await,
            expected,
            "flag {flag:?}: a managed session's handshake or tools differ from main's"
        );

        let call = serde_json::json!({
            "name": "ExecuteCode",
            "arguments": {"source": "export async function main() { return { data: 42 }; }"},
        });
        let mut ran = rpc_as(managed, USER, agent, "tools/call", call.clone()).await;
        let mut outside = rpc(external, USER, "tools/call", call).await;
        for response in [&mut ran, &mut outside] {
            let shown = response.to_string();
            let receipt = &mut response["result"]["structuredContent"];
            assert_eq!(receipt["status"], "succeeded", "flag {flag:?}: {shown}");
            assert!(receipt.get("permission").is_none(), "{shown}");
            receipt["executionId"] = serde_json::Value::Null;
            response["result"]["content"] = serde_json::Value::Null;
        }
        assert_eq!(ran, outside, "flag {flag:?}");
        assert_eq!(*runs.0.lock().unwrap(), [false, false], "no run is gated");
        assert_eq!(
            unreadable.0.load(std::sync::atomic::Ordering::SeqCst),
            0,
            "flag {flag:?}: the session's row and turn are never read"
        );
    }
}

#[async_trait::async_trait]
impl agent_code_mode_core::ExecutionCredentials for Unreadable {
    async fn approve(
        &self,
        _: &agent_code_mode_core::ExecutionIdentity,
        _: &str,
        _: CancellationToken,
    ) -> Result<MacroUserIdStr<'static>, CodeModeError> {
        self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Err(CodeModeError::Unavailable)
    }

    async fn issue(
        &self,
        _: &agent_code_mode_core::ExecutionIdentity,
        _: MacroUserIdStr<'static>,
        _: bool,
        _: CancellationToken,
    ) -> Result<agent_code_mode_core::IssuedRun, CodeModeError> {
        self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Err(CodeModeError::Unavailable)
    }
}

#[async_trait::async_trait]
impl agent_code_mode_core::ExecutionStore for Unreadable {
    async fn create(
        &self,
        _: agent_session_core::model::AgentSessionId,
        _: &agent_code_mode_core::ExecutionRecord,
    ) -> Result<(), CodeModeError> {
        self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Err(CodeModeError::Unavailable)
    }

    async fn save(
        &self,
        _: agent_session_core::model::AgentSessionId,
        _: &agent_code_mode_core::ExecutionRecord,
    ) -> Result<(), CodeModeError> {
        self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Err(CodeModeError::Unavailable)
    }

    async fn get(
        &self,
        _: agent_session_core::model::AgentSessionId,
        _: ExecutionId,
    ) -> Result<agent_code_mode_core::ExecutionRecord, CodeModeError> {
        self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Err(CodeModeError::Unavailable)
    }
}

#[async_trait::async_trait]
impl agent_code_mode_core::ModelImages for Unreadable {
    async fn load_png(
        &self,
        _: &agent_code_mode_core::StaticFileId,
        _: &MacroUserIdStr<'_>,
    ) -> anyhow::Result<agent_code_mode_core::ModelImage> {
        self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        anyhow::bail!("unreadable")
    }
}

/// The same with the kinds the harness wires: the session code mode's own
/// (`CodeModeService` over the real flag adapter), whose turn reads fail.
/// Flag off or unreadable, the handshake, `tools/list` and `ExecuteCode` are
/// main's, and the session's row and code-mode stores are never read.
#[tokio::test]
async fn flag_off_managed_sessions_see_what_main_showed_them_through_session_code_mode() {
    let owner = MacroUserIdStr::try_from_email(USER).unwrap();
    for flag in [
        Ok(feature_flags_core::FlagSnapshot::new([])),
        Err("posthog is down".to_owned()),
    ] {
        let mut flags = feature_flags_core::fake::FakeFeatureFlags::default();
        flags.set(owner.clone(), flag.clone());
        let runs = Arc::new(Executes::default());
        let rows = Arc::new(Unreadable::default());
        let turns = Arc::new(Unreadable::default());
        let stores = Arc::new(Unreadable::default());
        let kinds = agent_code_mode_core::CodeModeService::new(
            None,
            stores.clone(),
            stores.clone(),
            turns.clone(),
            stores.clone(),
        )
        .with_permissions(
            Arc::new(crate::code_mode::permissions::PermissionsFlag::new(Some(
                flags,
            ))),
            None,
        );
        let service = agent_code_mode_core::UserCodeModeService::new(
            runs.clone(),
            runs.clone(),
            runs.clone(),
        )
        .with_permissions(agent_code_mode_core::UserPermissions {
            sessions: rows.clone(),
            turns: turns.clone(),
            kinds: Arc::new(kinds),
            gate: None,
        });
        let external = app(Arc::new(service));
        let managed = external.clone().layer(axum::Extension(
            mcp_auth_proxy::inbound::middleware::ManagedAgentSession(uuid::Uuid::now_v7()),
        ));
        let agent = Some(ToolCaller::Agent(BotId::TEST_A));

        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(SNAPSHOT);
        let expected: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(
            handshake_and_list(managed.clone(), agent.clone()).await,
            expected,
            "flag {flag:?}: a managed session's handshake or tools differ from main's"
        );

        let call = serde_json::json!({
            "name": "ExecuteCode",
            "arguments": {"source": "export async function main() { return { data: 42 }; }"},
        });
        let mut ran = rpc_as(managed, USER, agent, "tools/call", call.clone()).await;
        let mut outside = rpc(external, USER, "tools/call", call).await;
        for response in [&mut ran, &mut outside] {
            let shown = response.to_string();
            let receipt = &mut response["result"]["structuredContent"];
            assert_eq!(receipt["status"], "succeeded", "flag {flag:?}: {shown}");
            assert!(receipt.get("permission").is_none(), "{shown}");
            receipt["executionId"] = serde_json::Value::Null;
            response["result"]["content"] = serde_json::Value::Null;
        }
        assert_eq!(ran, outside, "flag {flag:?}");
        assert_eq!(*runs.0.lock().unwrap(), [false, false], "no run is gated");
        let read = |counter: &Unreadable| counter.0.load(std::sync::atomic::Ordering::SeqCst);
        assert_eq!(
            read(&rows),
            0,
            "flag {flag:?}: the session's row is never read"
        );
        assert_eq!(
            read(&stores),
            0,
            "flag {flag:?}: no code-mode store is touched"
        );
        assert!(
            read(&turns) > 0,
            "flag {flag:?}: the failing turn read was tried"
        );
    }
}
