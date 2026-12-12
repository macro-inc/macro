use super::*;
use serde_json::json;

fn message(value: Value) -> RawJsonRpcMessage {
    serde_json::from_value(value).unwrap()
}

#[test]
fn renders_every_enabled_capability() {
    let section = render(&SessionFacts {
        workspace: "/home/operator/code".to_owned(),
        mcp_servers: vec!["macro".to_owned(), "linear".to_owned()],
        permission_bypass: true,
    });

    assert_eq!(
        section,
        format!(
            "<macrod-runtime>\n\
             You are running through macrod {}, the Macro agent daemon on the operator's own {} machine. \
             Macro users reach you from Macro (channels, documents, agent sessions); each prompt arrives \
             through macrod, and your replies stream back to Macro.\n\
             - Workspace: you work in `/home/operator/code` on the operator's machine. Changes there are real.\n\
             - MCP servers forwarded from Macro: macro, linear. Use them to read and act in the Macro workspace; \
             for questions about Macro itself, call its SelfKnowledge tool.\n\
             - Permission bypass: Macro approves your tool permission requests automatically; \
             no one is asked before you run commands or edit files.\n\
             </macrod-runtime>",
            crate::update::VERSION,
            std::env::consts::OS,
        )
    );
}

#[test]
fn reports_the_release_version_not_the_crate_version() {
    let section = render(&SessionFacts {
        workspace: String::new(),
        mcp_servers: Vec::new(),
        permission_bypass: false,
    });

    assert!(section.contains(&format!("macrod {},", crate::update::VERSION)));
    if crate::update::RELEASE_TAG.is_some() {
        assert!(!section.contains(&format!("macrod {},", env!("CARGO_PKG_VERSION"))));
    }
}

#[test]
fn leaves_out_capabilities_the_session_does_not_have() {
    let section = render(&SessionFacts {
        workspace: "/home/operator/code".to_owned(),
        mcp_servers: Vec::new(),
        permission_bypass: false,
    });

    assert!(section.contains("Workspace: you work in `/home/operator/code`"));
    assert!(!section.contains("MCP servers"));
    assert!(!section.contains("Permission bypass"));
}

#[test]
fn only_a_new_sessions_first_prompt_carries_the_runtime_section() {
    let mut self_knowledge = SelfKnowledge::default();
    let mut open = message(json!({
        "jsonrpc": "2.0", "id": 1, "method": "session/new",
        "params": {
            "cwd": "/home/operator/code",
            "mcpServers": [{"type": "http", "name": "macro", "url": "https://example.test/mcp", "headers": []}],
            "_meta": {"macro.com/permissionPolicy": "autoAccept"}
        }
    }));
    self_knowledge.outbound(&mut open);
    self_knowledge.inbound(&message(
        json!({"jsonrpc": "2.0", "id": 1, "result": {"sessionId": "acp-1"}}),
    ));

    let mut first = message(json!({
        "jsonrpc": "2.0", "id": 2, "method": "session/prompt",
        "params": {"sessionId": "acp-1", "prompt": [{"type": "text", "text": "hello"}]}
    }));
    self_knowledge.outbound(&mut first);
    let mut second = message(json!({
        "jsonrpc": "2.0", "id": 3, "method": "session/prompt",
        "params": {"sessionId": "acp-1", "prompt": [{"type": "text", "text": "again"}]}
    }));
    self_knowledge.outbound(&mut second);

    let expected = render(&SessionFacts {
        workspace: "/home/operator/code".to_owned(),
        mcp_servers: vec!["macro".to_owned()],
        permission_bypass: true,
    });
    assert_eq!(
        serde_json::to_value(&first).unwrap()["params"]["prompt"],
        json!([{"type": "text", "text": expected}, {"type": "text", "text": "hello"}])
    );
    assert_eq!(
        serde_json::to_value(&second).unwrap()["params"]["prompt"],
        json!([{"type": "text", "text": "again"}])
    );
}

#[test]
fn a_loaded_session_is_not_taught_again() {
    let mut self_knowledge = SelfKnowledge::default();
    let mut load = message(json!({
        "jsonrpc": "2.0", "id": 1, "method": "session/load",
        "params": {"sessionId": "acp-1", "cwd": "/home/operator/code", "mcpServers": []}
    }));
    self_knowledge.outbound(&mut load);
    self_knowledge.inbound(&message(json!({"jsonrpc": "2.0", "id": 1, "result": {}})));

    let mut prompt = message(json!({
        "jsonrpc": "2.0", "id": 2, "method": "session/prompt",
        "params": {"sessionId": "acp-1", "prompt": [{"type": "text", "text": "hello"}]}
    }));
    self_knowledge.outbound(&mut prompt);

    assert_eq!(
        serde_json::to_value(&prompt).unwrap()["params"]["prompt"],
        json!([{"type": "text", "text": "hello"}])
    );
}

#[test]
fn a_failed_session_new_is_forgotten() {
    let mut self_knowledge = SelfKnowledge::default();
    let mut open = message(json!({
        "jsonrpc": "2.0", "id": 1, "method": "session/new",
        "params": {"cwd": "/home/operator/code", "mcpServers": []}
    }));
    self_knowledge.outbound(&mut open);
    self_knowledge.inbound(&message(
        json!({"jsonrpc": "2.0", "id": 1, "error": {"code": -32603, "message": "no"}}),
    ));

    assert!(self_knowledge.opening.is_empty());
}
