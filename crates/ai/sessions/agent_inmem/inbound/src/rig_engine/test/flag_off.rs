//! With agent permissions off (`CodeModeKind::TypeScript`), a turn shows its
//! model exactly what main showed it: the code-mode tools' names,
//! descriptions and schemas, seen and unseen, and the code-mode prompt text.
//! The snapshot was generated from main's code before the permissions kind
//! existed; regenerate it only for a change that is meant to reach flag-off
//! agents, with `UPDATE_FLAG_OFF_SNAPSHOT=1`.

use super::*;
use ai_toolset::ToolSet;
use mcp_toolset::{ListedServer, RemoteMcpToolSet};
use rmcp::{ServerHandler, ServiceExt};

const SNAPSHOT: &str = "src/rig_engine/test/flag_off_typescript.json";

struct StubServer;
impl ServerHandler for StubServer {}

/// The internal server's code-mode tools as it lists them.
async fn internal_code_tools() -> (
    rmcp::service::RunningService<rmcp::RoleServer, StubServer>,
    RemoteMcpToolSet,
) {
    let (server_io, client_io) = tokio::io::duplex(4096);
    let (server, client) = tokio::join!(
        StubServer.serve(server_io),
        mcp_toolset::client_info().serve(client_io),
    );
    let tools = agent_code_mode_inbound::toolset::toolset()
        .tools
        .iter()
        .map(|(name, tool)| {
            rmcp::model::Tool::new(
                name.clone(),
                tool.description.clone(),
                Arc::new(tool.input_schema.clone()),
            )
        })
        .collect();
    let remote = RemoteMcpToolSet::from_listed(
        vec![ListedServer {
            name: agent_inmem_core::mcp::MACRO_INTERNAL_MCP_NAME.into(),
            client: Arc::new(client.unwrap()),
            tools,
            trace_context: mcp_toolset::TraceContext::Withhold,
        }],
        None,
    );
    (server.unwrap(), remote)
}

fn catalog(tools: Vec<ai_toolset::SearchableTool>) -> serde_json::Value {
    let mut tools: Vec<_> = tools
        .into_iter()
        .map(|tool| {
            serde_json::json!({
                "name": tool.name,
                "description": tool.description,
                "schema": serde_json::Value::from(tool.schema),
            })
        })
        .collect();
    tools.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
    serde_json::Value::Array(tools)
}

#[tokio::test]
async fn flag_off_turns_show_the_model_what_main_showed_it() {
    let (_server, remote) = internal_code_tools().await;
    let kind = agent_code_mode_core::CodeModeKind::TypeScript;
    let native = NativeTools::new();
    let session = AgentSessionId::new_from_uuid(macro_uuid::Uuid::from_u128(1));
    let prompt = |routed: bool, delivery: ReplyDelivery| {
        system_prompt(
            &native.tools_prompt(kind, routed),
            session,
            delivery,
            TurnRole::Agent,
            None,
            None,
            None,
        )
        .to_string()
    };
    let seen = turn_code_tools::TurnCodeTools::new(remote.clone(), kind);
    let unseen = unseen::CodeModeOnly::new(remote);
    let actual = serde_json::json!({
        "eager_internal_tools": eager_internal_tools(kind),
        "code_mode_tools": agent_inmem_core::mcp::CODE_MODE_MCP_TOOLS,
        "seen_turn_code_tools": catalog(ToolSet::<()>::searchable_catalog(&seen)),
        "unseen_turn_code_tools": catalog(ToolSet::<()>::searchable_catalog(&unseen)),
        "system_prompt": prompt(false, ReplyDelivery::Streamed),
        "routed_system_prompt": prompt(true, ReplyDelivery::Streamed),
        "unseen_system_prompt": prompt(false, ReplyDelivery::Unseen),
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
        "a flag-off turn shows its model something other than main did; diff {SNAPSHOT} against UPDATE_FLAG_OFF_SNAPSHOT=1 output"
    );
}
