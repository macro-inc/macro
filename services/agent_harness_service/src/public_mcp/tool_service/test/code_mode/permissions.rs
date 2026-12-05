//! A run attributed to a managed session follows that session's turn: on a
//! permissions turn the public MCP lists and runs the `{sdk, module?}`
//! ExecuteCode; a caller with no session sees today's tools.

use super::*;
use agent_code_mode::domain::{CodeModeKind, PERMISSIONS_ONLY_PROGRAM};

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

    async fn code_mode_kind(&self, session: Option<uuid::Uuid>) -> CodeModeKind {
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
