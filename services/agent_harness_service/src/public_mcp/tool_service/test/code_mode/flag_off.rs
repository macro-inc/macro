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
