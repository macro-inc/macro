use agent_client_protocol::LineDirection::{self, Stderr, Stdin, Stdout};
use agent_client_protocol::schema::v1::PermissionOptionKind;
use serde_json::json;

use super::*;

fn line(value: Value, direction: LineDirection) -> Line {
    Line::read(&value.to_string(), direction)
}

#[test]
fn session_new_answer_opens_the_session_with_its_macro_id() {
    let mut tap = WireTap::default();
    let macro_id = "0195d2dd-5de9-71f2-9d59-5d9734f1adb7";
    let request = line(
        json!({
            "jsonrpc": "2.0", "id": 7, "method": "session/new",
            "params": {"cwd": "/repo", "mcpServers": [], "_meta": {MACRO_AGENT_SESSION_META_KEY: macro_id}}
        }),
        Stdin,
    );
    assert!(tap.observe(&request).is_empty());

    let answer = line(
        json!({"jsonrpc": "2.0", "id": 7, "result": {"sessionId": "acp-1"}}),
        Stdout,
    );
    assert_eq!(
        tap.observe(&answer),
        [TapEvent::Opened {
            session: "acp-1".to_owned(),
            macro_session: Some(AgentSessionId::new_from_uuid(
                uuid::Uuid::parse_str(macro_id).unwrap()
            )),
        }]
    );
}

#[test]
fn session_new_without_meta_opens_an_unnamed_session() {
    let mut tap = WireTap::default();
    tap.observe(&line(
        json!({"jsonrpc": "2.0", "id": "a", "method": "session/new", "params": {"cwd": "/", "mcpServers": []}}),
        Stdin,
    ));
    assert_eq!(
        tap.observe(&line(
            json!({"jsonrpc": "2.0", "id": "a", "result": {"sessionId": "acp-2"}}),
            Stdout
        )),
        [TapEvent::Opened {
            session: "acp-2".to_owned(),
            macro_session: None,
        }]
    );
}

#[test]
fn session_new_with_malformed_params_still_opens_its_session() {
    let mut tap = WireTap::default();
    tap.observe(&line(
        json!({"jsonrpc": "2.0", "id": 3, "method": "session/new", "params": {"cwd": 5}}),
        Stdin,
    ));
    assert_eq!(
        tap.observe(&line(
            json!({"jsonrpc": "2.0", "id": 3, "result": {"sessionId": "acp-4"}}),
            Stdout
        )),
        [TapEvent::Opened {
            session: "acp-4".to_owned(),
            macro_session: None,
        }]
    );
}

#[test]
fn load_names_the_session_directly() {
    let mut tap = WireTap::default();
    let events = tap.observe(&line(
        json!({
            "jsonrpc": "2.0", "id": 1, "method": "session/load",
            "params": {"sessionId": "acp-3", "cwd": "/", "mcpServers": []}
        }),
        Stdin,
    ));
    assert_eq!(
        events,
        [TapEvent::Opened {
            session: "acp-3".to_owned(),
            macro_session: None,
        }]
    );
}

#[test]
fn a_prompt_turn_runs_until_its_answer() {
    let mut tap = WireTap::default();
    let prompt = line(
        json!({
            "jsonrpc": "2.0", "id": 9, "method": "session/prompt",
            "params": {"sessionId": "acp-1", "prompt": [
                {"type": "text", "text": "fix the bug"},
                {"type": "resource_link", "uri": "file:///a", "name": "a"},
                {"type": "text", "text": "please"}
            ]}
        }),
        Stdin,
    );
    assert_eq!(
        tap.observe(&prompt),
        [TapEvent::Prompted {
            session: "acp-1".to_owned(),
            text: "fix the bug\n@/a\nplease".to_owned(),
        }]
    );

    let update = json!({"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": "on it"}});
    assert_eq!(
        tap.observe(&line(
            json!({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": "acp-1", "update": update}}),
            Stdout
        )),
        [TapEvent::Update {
            session: "acp-1".to_owned(),
            update,
        }]
    );

    assert_eq!(
        tap.observe(&line(
            json!({"jsonrpc": "2.0", "id": 9, "result": {"stopReason": "end_turn"}}),
            Stdout
        )),
        [TapEvent::TurnEnded {
            session: "acp-1".to_owned(),
            ended: TurnEnd::Stopped(StopReason::EndTurn),
        }]
    );
}

#[test]
fn a_failed_prompt_ends_the_turn_as_an_error() {
    let mut tap = WireTap::default();
    tap.observe(&line(
        json!({"jsonrpc": "2.0", "id": 2, "method": "session/prompt", "params": {"sessionId": "s", "prompt": []}}),
        Stdin,
    ));
    assert_eq!(
        tap.observe(&line(
            json!({"jsonrpc": "2.0", "id": 2, "error": {"code": -32603, "message": "boom"}}),
            Stdout
        )),
        [TapEvent::TurnEnded {
            session: "s".to_owned(),
            ended: TurnEnd::Failed,
        }]
    );
}

#[test]
fn turn_ends_read_as_acp_spells_them() {
    assert_eq!(
        TurnEnd::Stopped(StopReason::MaxTokens).to_string(),
        "max_tokens"
    );
    assert_eq!(TurnEnd::Failed.to_string(), "error");
}

#[test]
fn a_permission_request_blocks_until_answered() {
    let mut tap = WireTap::default();
    let ask = line(
        json!({
            "jsonrpc": "2.0", "id": 0, "method": "session/request_permission",
            "params": {"sessionId": "acp-1", "toolCall": {"toolCallId": "t", "title": "Run rm -rf"}, "options": [
                {"optionId": "allow", "name": "Allow", "kind": "allow_once"},
                {"optionId": "reject", "name": "Reject", "kind": "reject_once"}
            ]}
        }),
        Stdout,
    );
    assert_eq!(
        tap.observe(&ask),
        [TapEvent::PermissionAsked {
            session: "acp-1".to_owned(),
            request_id: RequestId::Number(0),
            title: Some("Run rm -rf".to_owned()),
            options: vec![
                PermissionOption::new("allow", "Allow", PermissionOptionKind::AllowOnce),
                PermissionOption::new("reject", "Reject", PermissionOptionKind::RejectOnce),
            ],
        }]
    );
    // The agent's own request ids live in a separate space from the
    // client's: the same id answered on stdin is the permission answer.
    assert_eq!(
        tap.observe(&line(
            json!({"jsonrpc": "2.0", "id": 0, "result": {"outcome": {"outcome": "cancelled"}}}),
            Stdin
        )),
        [TapEvent::PermissionAnswered {
            session: "acp-1".to_owned(),
        }]
    );
}

#[test]
fn stderr_and_noise_are_ignored() {
    let mut tap = WireTap::default();
    assert!(
        tap.observe(&Line::read(
            r#"{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"s","update":{}}}"#,
            Stderr
        ))
        .is_empty()
    );
    assert!(tap.observe(&Line::read("not json", Stdout)).is_empty());
    assert!(
        tap.observe(&line(
            json!({"jsonrpc": "2.0", "id": 99, "result": {}}),
            Stdout
        ))
        .is_empty()
    );
}
