//! A run attributed to a managed session follows that session's turn: on a
//! permissions turn the public MCP lists and runs the `{sdk, module?}`
//! ExecuteCode; a caller with no session sees today's tools.

use super::*;
use agent_code_mode_core::{CodeModeKind, PERMISSIONS_ONLY_PROGRAM};

/// Code mode whose managed sessions' turns are all permissions turns;
/// records the programs it runs.
#[derive(Default)]
struct PermissionRuns(Mutex<Vec<(Option<uuid::Uuid>, String)>>);

#[async_trait::async_trait]
impl UserCodeMode for PermissionRuns {
    async fn execute(
        &self,
        _: &MacroUserIdStr<'static>,
        _: &ToolCaller,
        session: Option<uuid::Uuid>,
        request: ProgramRequest,
        _: CancellationToken,
    ) -> Result<UserExecutionReceipt, CodeModeError> {
        let program = match request.program {
            Program::Sdk(program) => format!("sdk:{}", program.sdk),
            Program::Source(source) => format!("source:{source}"),
            Program::Revision(_) => "revise".into(),
        };
        self.0.lock().unwrap().push((session, program));
        Ok(UserExecutionReceipt {
            execution_id: ExecutionId::mint(),
            status: ExecutionStatus::Succeeded,
            activity: vec![],
            activity_truncated: false,
            result: Some(serde_json::json!({"data": 1})),
            error: None,
            permission: None,
        })
    }

    async fn code_mode_kind(
        &self,
        _: &MacroUserIdStr<'static>,
        session: Option<uuid::Uuid>,
    ) -> CodeModeKind {
        match session {
            Some(_) => CodeModeKind::Permissions,
            None => CodeModeKind::TypeScript,
        }
    }
}

fn execute_code_properties(listed: &serde_json::Value) -> Vec<String> {
    let tool = listed["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|tool| tool["name"] == "ExecuteCode")
        .unwrap_or_else(|| panic!("ExecuteCode is listed: {listed}"));
    let mut names: Vec<String> = tool["inputSchema"]["properties"]
        .as_object()
        .unwrap()
        .keys()
        .cloned()
        .collect();
    names.sort();
    names
}

#[tokio::test]
async fn a_managed_permissions_session_lists_and_runs_sdk_programs() {
    let runs = Arc::new(PermissionRuns::default());
    let session = uuid::Uuid::now_v7();
    let external = app(runs.clone());
    let managed = external.clone().layer(axum::Extension(
        mcp_auth_proxy::inbound::middleware::ManagedAgentSession(session),
    ));
    let agent = Some(ToolCaller::Agent(BotId::TEST_A));

    let listed = rpc_as(
        managed.clone(),
        USER,
        agent.clone(),
        "tools/list",
        serde_json::json!({}),
    )
    .await;
    assert_eq!(
        execute_code_properties(&listed),
        ["module", "sdk", "timeout_ms"]
    );
    assert_eq!(
        tool_names(&listed),
        ["DescribeCodeTools", "ExecuteCode", "ReadCodeDocs"]
    );
    let listed = rpc(external.clone(), USER, "tools/list", serde_json::json!({})).await;
    assert_eq!(
        execute_code_properties(&listed),
        ["revise", "source", "timeout_ms"]
    );

    let refused = rpc_as(
        managed.clone(),
        USER,
        agent.clone(),
        "tools/call",
        serde_json::json!({"name": "ExecuteCode", "arguments": {"source": "export async function main() {}"}}),
    )
    .await;
    assert_eq!(refused["result"]["isError"], true, "{refused}");
    assert_eq!(
        refused["result"]["content"][0]["text"],
        PERMISSIONS_ONLY_PROGRAM
    );
    assert!(runs.0.lock().unwrap().is_empty());

    let ran = rpc_as(
        managed,
        USER,
        agent,
        "tools/call",
        serde_json::json!({"name": "ExecuteCode", "arguments": {"sdk": "export async function main() {}"}}),
    )
    .await;
    assert_eq!(
        ran["result"]["structuredContent"]["status"], "succeeded",
        "{ran}"
    );
    let ran = rpc(
        external,
        USER,
        "tools/call",
        serde_json::json!({"name": "ExecuteCode", "arguments": {"source": "export async function main() {}"}}),
    )
    .await;
    assert_eq!(
        ran["result"]["structuredContent"]["status"], "succeeded",
        "{ran}"
    );
    assert_eq!(
        *runs.0.lock().unwrap(),
        [
            (
                Some(session),
                "sdk:export async function main() {}".to_owned()
            ),
            (None, "source:export async function main() {}".to_owned()),
        ]
    );
}

/// What a managed session on a permissions turn is taught must not teach
/// TypeScript code mode: these phrases come from the TypeScript texts.
const TYPESCRIPT_PHRASES: [&str; 4] = [
    "import {Macro}",
    "Handlebars from",
    "ordinary TypeScript freely",
    "runs a TypeScript program",
];

fn assert_no_typescript(what: &str, text: &str) {
    for phrase in TYPESCRIPT_PHRASES {
        assert!(
            !text.contains(phrase),
            "{what} contains {phrase:?}:\n{text}"
        );
    }
}

/// A managed session on a permissions turn (macrod's agents) is taught the
/// SDK language everywhere it looks: the handshake's instructions,
/// DescribeCodeTools (its language topics and their texts) and ExecuteCode's
/// description with the language's rules; outside clients keep today's.
#[tokio::test]
async fn a_managed_permissions_session_is_taught_the_sdk_language() {
    let runs = Arc::new(PermissionRuns::default());
    let external = app(runs.clone());
    let managed = external.clone().layer(axum::Extension(
        mcp_auth_proxy::inbound::middleware::ManagedAgentSession(uuid::Uuid::now_v7()),
    ));
    let agent = Some(ToolCaller::Agent(BotId::TEST_A));
    let initialize = serde_json::json!({
        "protocolVersion": "2025-06-18",
        "capabilities": {},
        "clientInfo": {"name": "test", "version": "1"},
    });

    let initialized = rpc_as(
        managed.clone(),
        USER,
        agent.clone(),
        "initialize",
        initialize.clone(),
    )
    .await;
    let instructions = initialized["result"]["instructions"].as_str().unwrap();
    assert!(
        instructions.contains("Macro's SDK language"),
        "{instructions}"
    );
    assert_no_typescript("initialize instructions", instructions);
    let outside = rpc(external, USER, "initialize", initialize).await;
    assert!(
        outside["result"]["instructions"]
            .as_str()
            .unwrap()
            .contains("runs a TypeScript program")
    );

    let listed = rpc_as(
        managed.clone(),
        USER,
        agent.clone(),
        "tools/list",
        serde_json::json!({}),
    )
    .await;
    let tools = listed["result"]["tools"].as_array().unwrap();
    let tool = |name: &str| {
        tools
            .iter()
            .find(|tool| tool["name"] == name)
            .unwrap_or_else(|| panic!("{name} is listed: {listed}"))
            .clone()
    };
    let topics = tool("DescribeCodeTools")["inputSchema"].to_string();
    for topic in ["language", "errors", "module"] {
        assert!(
            topics.contains(&format!("\"{topic}\"")),
            "{topic}: {topics}"
        );
    }
    let execute_code = tool("ExecuteCode")["description"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(
        execute_code.contains("(1) only macro and module come from outside"),
        "{execute_code}"
    );
    assert_no_typescript("ExecuteCode's description", &execute_code);

    let describe = |arguments: serde_json::Value| {
        let managed = managed.clone();
        let agent = agent.clone();
        async move {
            let described = rpc_as(
                managed,
                USER,
                agent,
                "tools/call",
                serde_json::json!({"name": "DescribeCodeTools", "arguments": arguments}),
            )
            .await;
            assert_ne!(described["result"]["isError"], true, "{described}");
            described["result"].to_string()
        }
    };
    for arguments in [
        serde_json::json!({}),
        serde_json::json!({"topics": ["language", "errors", "examples", "search", "ai"]}),
    ] {
        assert_no_typescript("DescribeCodeTools' output", &describe(arguments).await);
    }
    // The module guide imports Handlebars in the module, which may import;
    // never in the program.
    let module = describe(serde_json::json!({"topics": ["module"]})).await;
    for phrase in TYPESCRIPT_PHRASES
        .iter()
        .filter(|phrase| **phrase != "Handlebars from")
    {
        assert!(
            !module.contains(phrase),
            "the module guide contains {phrase:?}"
        );
    }
    assert!(
        module.contains("```ts\\nimport Handlebars from 'handlebars';"),
        "{module}"
    );
}

/// Code mode whose managed sessions' owner has the flag off: every run is
/// TypeScript's; records the programs it runs.
#[derive(Default)]
struct FlagOffRuns(PermissionRuns);

#[async_trait::async_trait]
impl UserCodeMode for FlagOffRuns {
    async fn execute(
        &self,
        user: &MacroUserIdStr<'static>,
        caller: &ToolCaller,
        session: Option<uuid::Uuid>,
        request: ProgramRequest,
        cancel: CancellationToken,
    ) -> Result<UserExecutionReceipt, CodeModeError> {
        self.0.execute(user, caller, session, request, cancel).await
    }
}

/// The flag went off under a managed session's client that listed the
/// `{sdk, module?}` ExecuteCode: an `sdk` program with no module still
/// reaches code mode (which runs it ungated), one with a module is told how
/// to fix it, and nothing changes for TypeScript calls.
#[tokio::test]
async fn flag_off_a_managed_sessions_sdk_call_without_a_module_still_runs() {
    let runs = Arc::new(FlagOffRuns::default());
    let session = uuid::Uuid::now_v7();
    let managed = app(runs.clone()).layer(axum::Extension(
        mcp_auth_proxy::inbound::middleware::ManagedAgentSession(session),
    ));
    let agent = Some(ToolCaller::Agent(BotId::TEST_A));
    let call = |arguments: serde_json::Value| {
        let managed = managed.clone();
        let agent = agent.clone();
        async move {
            rpc_as(
                managed,
                USER,
                agent,
                "tools/call",
                serde_json::json!({"name": "ExecuteCode", "arguments": arguments}),
            )
            .await
        }
    };

    let ran = call(serde_json::json!({"sdk": "export async function main() {}"})).await;
    assert_eq!(
        ran["result"]["structuredContent"]["status"], "succeeded",
        "{ran}"
    );
    let refused = call(serde_json::json!({
        "sdk": "export async function main() {}",
        "module": "export const f = () => 1;",
    }))
    .await;
    assert_eq!(refused["result"]["isError"], true, "{refused}");
    assert_eq!(
        refused["result"]["content"][0]["text"],
        agent_code_mode_core::TYPESCRIPT_ONLY_PROGRAM
    );
    let ran = call(serde_json::json!({"source": "export async function main() {}"})).await;
    assert_eq!(
        ran["result"]["structuredContent"]["status"], "succeeded",
        "{ran}"
    );
    assert_eq!(
        *runs.0.0.lock().unwrap(),
        [
            (
                Some(session),
                "sdk:export async function main() {}".to_owned()
            ),
            (
                Some(session),
                "source:export async function main() {}".to_owned()
            ),
        ]
    );
}
