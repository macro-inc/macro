use super::{LATEST_WITH_INITIALIZE, call_of, negotiable_initialize};
use crate::domain::McpCall;

fn initialize(version: &str) -> Vec<u8> {
    serde_json::to_vec(&serde_json::json!({
        "jsonrpc": "2.0", "id": 1, "method": "initialize",
        "params": {"protocolVersion": version, "capabilities": {}},
    }))
    .unwrap()
}

#[test]
fn an_initialize_without_the_handshake_asks_for_the_latest_with_it() {
    let rewritten = negotiable_initialize(&initialize("2026-07-28")).unwrap();
    let value: serde_json::Value = serde_json::from_slice(&rewritten).unwrap();
    assert_eq!(value["params"]["protocolVersion"], LATEST_WITH_INITIALIZE);
    assert_eq!(value["method"], "initialize");
    assert_eq!(value["id"], 1);
}

#[test]
fn an_initialize_with_the_handshake_passes_as_sent() {
    assert_eq!(negotiable_initialize(&initialize("2025-11-25")), None);
    assert_eq!(negotiable_initialize(&initialize("2025-06-18")), None);
}

#[test]
fn only_an_initialize_is_rewritten() {
    let call = br#"{"jsonrpc":"2.0","id":1,"method":"tools/list","params":{"protocolVersion":"2026-07-28"}}"#;
    assert_eq!(negotiable_initialize(call), None);
    assert_eq!(negotiable_initialize(b"not json"), None);
}

#[test]
fn a_tools_call_names_its_method_and_tool() {
    let call = br#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"search"}}"#;
    assert_eq!(
        call_of(call),
        McpCall {
            method: Some("tools/call".to_owned()),
            tool: Some("search".to_owned()),
        }
    );
}

#[test]
fn other_bodies_name_a_method_or_nothing() {
    assert_eq!(
        call_of(br#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#),
        McpCall {
            method: Some("tools/list".to_owned()),
            tool: None,
        }
    );
    assert_eq!(call_of(b"[1, 2]"), McpCall::default());
    assert_eq!(call_of(b"not json"), McpCall::default());
}
