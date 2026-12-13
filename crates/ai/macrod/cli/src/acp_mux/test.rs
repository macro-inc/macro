//! Integration tests for [`AcpMux`] multiplexing an optional primary ACP
//! subprocess alongside [`AdoptedSessionManager`].

use std::path::PathBuf;
use std::time::Duration;

use agent_client_protocol::schema::v1::{RequestId, Response as RpcResponse, StopReason};
use agent_client_protocol::{Error, ErrorCode, RawJsonRpcMessage};
use agent_runtime_protocol_core::channel::Channel;
use agent_runtime_protocol_core::connection::ServerChannel;
use agent_runtime_protocol_core::schema::v0::{
    AcpMessage, ModelProbeResult, SystemEvent, ToRuntimeMessage, ToServerMessage,
};
use macrod_core::adopted::AdoptRegistration;
use macrod_core::domain::{
    AdoptedRequestId, HarnessKind, NativeSessionId, SteeringTarget, TerminalAddress,
};
use serde_json::{Value, json};

use super::*;
use crate::adopted::FsAdoptedStore;
use crate::config::Harness;
use crate::harness::{Handoffs, bridge};
use crate::turns::ActiveTurns;

fn frame(value: Value) -> RawJsonRpcMessage {
    serde_json::from_value(value).expect("valid JSON-RPC frame")
}

fn to_value(frame: RawJsonRpcMessage) -> Value {
    serde_json::to_value(frame).expect("frame serializes")
}

fn test_manager(dir: &std::path::Path) -> Arc<AdoptedSessionManager> {
    AdoptedSessionManager::new(FsAdoptedStore(dir.to_path_buf()), None)
}

fn req(id: i64, method: &str, params: Value) -> RawJsonRpcMessage {
    serde_json::from_value(json!({
        "jsonrpc": "2.0",
        "id": id,
        "method": method,
        "params": params,
    }))
    .unwrap()
}

#[tokio::test]
async fn mcp_only_mode_handles_initialize_list_and_refuses_new_session() {
    let dir = tempfile::tempdir().unwrap();
    let adopted = test_manager(dir.path());
    let reg = adopted
        .register_adopted(AdoptRegistration {
            harness_kind: HarnessKind::ClaudeCode,
            native_session_id: Some(NativeSessionId::try_new("native-1").unwrap()),
            transcript_path: None,
            cwd: PathBuf::from("/work/repo"),
            title: Some("Investigate".to_owned()),
            steering: SteeringTarget::ObserveOnly,
        })
        .unwrap();

    let mut mux = AcpMux::new(Arc::clone(&adopted), false);
    assert!(adopted.is_connected_to_gateway());

    // initialize served directly with macrod-adopted capabilities.
    assert!(matches!(
        mux.route_from_service(req(1, "initialize", json!({"protocolVersion": 1}))),
        RouteAction::Handled
    ));
    let init_frame = mux.next_outbound().await.unwrap();
    let init_val = serde_json::to_value(&init_frame).unwrap();
    assert_eq!(init_val["result"]["agentInfo"]["name"], "macrod-adopted");
    assert_eq!(
        init_val["result"]["agentCapabilities"]["loadSession"],
        json!(true)
    );

    // session/list returns adopted sessions.
    assert!(matches!(
        mux.route_from_service(req(2, "session/list", json!({}))),
        RouteAction::Handled
    ));
    let list_frame = tokio::time::timeout(Duration::from_secs(2), mux.next_outbound())
        .await
        .unwrap()
        .unwrap();
    let list_val = serde_json::to_value(&list_frame).unwrap();
    let sessions = list_val["result"]["sessions"].as_array().unwrap();
    assert_eq!(sessions.len(), 1);
    assert_eq!(
        sessions[0]["sessionId"],
        json!(reg.record.acp_session_id.as_wire_string())
    );

    // session/new is refused cleanly with MethodNotFound.
    assert!(matches!(
        mux.route_from_service(req(
            3,
            "session/new",
            json!({"cwd": "/work/repo", "mcpServers": []})
        )),
        RouteAction::Handled
    ));
    let new_frame = mux.next_outbound().await.unwrap();
    assert!(matches!(
        new_frame,
        RawJsonRpcMessage::Response(RpcResponse::Error { ref error, .. })
            if error.code == ErrorCode::MethodNotFound
    ));

    drop(mux);
    assert!(!adopted.is_connected_to_gateway());
}

#[tokio::test]
async fn primary_mode_enriches_initialize_merges_list_and_falls_back_on_primary_error() {
    let dir = tempfile::tempdir().unwrap();
    let adopted = test_manager(dir.path());
    let reg = adopted
        .register_adopted(AdoptRegistration {
            harness_kind: HarnessKind::Codex,
            native_session_id: Some(NativeSessionId::try_new("codex-1").unwrap()),
            transcript_path: None,
            cwd: PathBuf::from("/work/repo"),
            title: None,
            steering: SteeringTarget::ObserveOnly,
        })
        .unwrap();

    let mut mux = AcpMux::new(Arc::clone(&adopted), true);

    // Forward initialize to primary and enrich its response.
    assert!(matches!(
        mux.route_from_service(req(10, "initialize", json!({"protocolVersion": 1}))),
        RouteAction::ForwardToPrimary(_)
    ));
    let primary_init = RawJsonRpcMessage::response(
        RequestId::Number(10),
        Ok(json!({"protocolVersion": 1, "agentCapabilities": {}})),
    );
    let enriched = mux
        .intercept_primary_frame(primary_init)
        .expect("initialize response forwarded immediately");
    let enriched_val = serde_json::to_value(&enriched).unwrap();
    assert_eq!(
        enriched_val["result"]["agentCapabilities"]["loadSession"],
        json!(true)
    );
    assert_eq!(
        enriched_val["result"]["agentCapabilities"]["sessionCapabilities"]["list"],
        json!({})
    );

    // Forward session/list and merge adopted session into primary result.
    assert!(matches!(
        mux.route_from_service(req(11, "session/list", json!({}))),
        RouteAction::ForwardToPrimary(_)
    ));
    let primary_list = RawJsonRpcMessage::response(
        RequestId::Number(11),
        Ok(json!({"sessions": [{"sessionId": "primary-1", "cwd": "/work/repo"}]})),
    );
    assert!(mux.intercept_primary_frame(primary_list).is_none());
    let merged = tokio::time::timeout(Duration::from_secs(2), mux.next_outbound())
        .await
        .unwrap()
        .unwrap();
    let merged_val = serde_json::to_value(&merged).unwrap();
    let ids: Vec<&str> = merged_val["result"]["sessions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["sessionId"].as_str().unwrap())
        .collect();
    assert_eq!(
        ids,
        vec![
            "primary-1",
            reg.record.acp_session_id.as_wire_string().as_str()
        ]
    );

    // Primary error on session/list still surfaces live adopted sessions.
    assert!(matches!(
        mux.route_from_service(req(12, "session/list", json!({}))),
        RouteAction::ForwardToPrimary(_)
    ));
    let primary_err = RawJsonRpcMessage::response(
        RequestId::Number(12),
        Err(Error::new(ErrorCode::MethodNotFound.into(), "no list")),
    );
    assert!(mux.intercept_primary_frame(primary_err).is_none());
    let fallback = tokio::time::timeout(Duration::from_secs(2), mux.next_outbound())
        .await
        .unwrap()
        .unwrap();
    let fallback_val = serde_json::to_value(&fallback).unwrap();
    assert_eq!(
        fallback_val["result"]["sessions"].as_array().unwrap().len(),
        1
    );
}

#[tokio::test]
async fn routes_adopted_request_responses_back_to_adopted_manager() {
    let dir = tempfile::tempdir().unwrap();
    let adopted = test_manager(dir.path());
    let mut mux = AcpMux::new(Arc::clone(&adopted), true);

    let req_id = AdoptedRequestId::new(7).to_request_id();
    let response: RawJsonRpcMessage = serde_json::from_value(json!({
        "jsonrpc": "2.0",
        "id": req_id,
        "result": {"outcome": {"outcome": "selected", "optionId": "allow"}},
    }))
    .unwrap();
    assert!(matches!(
        mux.route_from_service(response),
        RouteAction::Handled
    ));

    // Non-adopted response forwards to primary.
    let primary_resp: RawJsonRpcMessage = serde_json::from_value(json!({
        "jsonrpc": "2.0",
        "id": "primary-req-1",
        "result": {},
    }))
    .unwrap();
    assert!(matches!(
        mux.route_from_service(primary_resp),
        RouteAction::ForwardToPrimary(_)
    ));
}

#[tokio::test]
async fn bridge_mcp_only_mode_serves_adopted_sessions_without_primary_subprocess() {
    let root = tempfile::tempdir().unwrap();
    let transcript = root.path().join("claude.jsonl");
    std::fs::write(
        &transcript,
        format!(
            "{}\n",
            json!({
                "type": "assistant",
                "uuid": "u1",
                "message": {
                    "stop_reason": "end_turn",
                    "content": [{"type": "text", "text": "Hello from local session."}]
                }
            })
        ),
    )
    .unwrap();

    let adopted = test_manager(&root.path().join("adopted"));
    let reg = adopted
        .register_adopted(AdoptRegistration {
            harness_kind: HarnessKind::ClaudeCode,
            native_session_id: Some(NativeSessionId::try_new("mcp-only-1").unwrap()),
            transcript_path: Some(transcript),
            cwd: root.path().to_owned(),
            title: Some("MCP-only session".to_owned()),
            steering: SteeringTarget::ObserveOnly,
        })
        .unwrap();
    let acp_id = reg.record.acp_session_id.as_wire_string();

    let (runtime, service) = Channel::duplex();
    let ServerChannel {
        tx: to_bridge,
        rx: mut from_bridge,
    } = service;
    let mut handoffs = Handoffs::channel().0;
    let turns = ActiveTurns::default();
    let agents_changed = tokio::sync::Notify::new();

    let guard = crate::guard::RuntimeGuard::new(root.path());

    let bridge_fut = bridge(
        None,
        root.path(),
        &guard,
        runtime,
        None,
        &turns,
        None,
        &mut handoffs,
        None,
        &agents_changed,
        Arc::clone(&adopted),
    );

    let send_acp = |value: Value| {
        to_bridge
            .send(ToRuntimeMessage::Acp(AcpMessage(frame(value))))
            .unwrap();
    };

    let conversation = async {
        let ready = from_bridge.recv().await.unwrap();
        assert!(matches!(
            ready,
            ToServerMessage::Event {
                event: SystemEvent::AcpReady
            }
        ));

        // Model probe in MCP-only mode succeeds with empty options.
        to_bridge.send(ToRuntimeMessage::ModelProbeRequest).unwrap();
        let probe = from_bridge.recv().await.unwrap();
        assert!(matches!(
            probe,
            ToServerMessage::ModelProbeResponse {
                result: ModelProbeResult::Available { ref config_options }
            } if config_options.is_empty()
        ));

        let mut next_acp = async || loop {
            match from_bridge.recv().await.unwrap() {
                ToServerMessage::Acp(AcpMessage(frame)) => break to_value(frame),
                ToServerMessage::Event { .. } => {}
                other => panic!("unexpected message {other:?}"),
            }
        };

        // 1. initialize
        send_acp(json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {"protocolVersion": 1}
        }));
        let init = next_acp().await;
        assert_eq!(init["result"]["agentInfo"]["name"], "macrod-adopted");
        assert_eq!(init["result"]["agentCapabilities"]["loadSession"], true);

        // 2. session/new returns clean JSON-RPC error in MCP-only mode
        send_acp(json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "session/new",
            "params": {"cwd": root.path(), "mcpServers": []}
        }));
        let new_err = next_acp().await;
        assert_eq!(new_err["id"], 2);
        assert!(
            new_err["error"]["message"]
                .as_str()
                .unwrap()
                .contains("no primary ACP harness")
        );

        // 3. session/list returns our adopted session
        send_acp(json!({"jsonrpc": "2.0", "id": 3, "method": "session/list", "params": {}}));
        let listed = next_acp().await;
        assert_eq!(listed["result"]["sessions"][0]["sessionId"], acp_id);

        // 4. session/load replays transcript history before returning result
        send_acp(json!({
            "jsonrpc": "2.0",
            "id": 4,
            "method": "session/load",
            "params": {"sessionId": acp_id, "cwd": root.path(), "mcpServers": []}
        }));
        let mut saw_history = false;
        loop {
            let msg = next_acp().await;
            if msg["method"] == "session/update"
                && msg["params"]["update"]["content"]["text"] == "Hello from local session."
            {
                saw_history = true;
            }
            if msg["id"] == 4 {
                assert!(msg["result"].is_object());
                break;
            }
        }
        assert!(saw_history, "history must replay during session/load");

        // 5. session/prompt on ObserveOnly returns crisp notice + EndTurn
        send_acp(json!({
            "jsonrpc": "2.0",
            "id": 5,
            "method": "session/prompt",
            "params": {"sessionId": acp_id, "prompt": [{"type": "text", "text": "ping"}]}
        }));
        let mut saw_notice = false;
        loop {
            let msg = next_acp().await;
            if msg["method"] == "session/update"
                && msg["params"]["update"]["content"]["text"]
                    .as_str()
                    .is_some_and(|text| text.contains("observe-only"))
            {
                saw_notice = true;
            }
            if msg["id"] == 5 {
                assert_eq!(msg["result"]["stopReason"], json!(StopReason::EndTurn));
                break;
            }
        }
        assert!(saw_notice);
    };

    tokio::select! {
        result = tokio::time::timeout(Duration::from_secs(10), conversation) => {
            result.expect("mcp-only conversation timed out");
        }
        ended = bridge_fut => panic!("bridge ended early: {ended:?}"),
    }
    adopted.shutdown();
}

#[tokio::test]
async fn bridge_multiplexes_primary_subprocess_and_adopted_session_together() {
    let root = tempfile::tempdir().unwrap();
    let transcript = root.path().join("claude.jsonl");
    std::fs::write(
        &transcript,
        format!(
            "{}\n",
            json!({
                "type": "assistant",
                "uuid": "u1",
                "message": {
                    "stop_reason": "end_turn",
                    "content": [{"type": "text", "text": "Adopted history."}]
                }
            })
        ),
    )
    .unwrap();

    let adopted = test_manager(&root.path().join("adopted"));
    let reg = adopted
        .register_adopted(AdoptRegistration {
            harness_kind: HarnessKind::ClaudeCode,
            native_session_id: Some(NativeSessionId::try_new("mux-1").unwrap()),
            transcript_path: Some(transcript),
            cwd: root.path().to_owned(),
            title: None,
            steering: SteeringTarget::ObserveOnly,
        })
        .unwrap();
    let adopted_id = reg.record.acp_session_id.as_wire_string();

    let primary = Harness {
        command: "python3".to_owned(),
        args: vec![
            "-c".to_owned(),
            r#"
import json, sys
for line in sys.stdin:
    req = json.loads(line)
    m = req.get("method")
    if m == "initialize":
        res = {"protocolVersion": 1, "agentCapabilities": {}, "agentInfo": {"name": "fake-primary", "version": "0.1"}}
    elif m == "session/list":
        res = {"sessions": [{"sessionId": "primary-s1", "cwd": "/work"}]}
    elif m == "session/new":
        res = {"sessionId": "primary-s2"}
    elif m == "session/prompt":
        res = {"stopReason": "end_turn", "echoSession": req["params"]["sessionId"]}
    else:
        continue
    print(json.dumps({"jsonrpc": "2.0", "id": req["id"], "result": res}), flush=True)
"#
            .to_owned(),
        ],
        env: Default::default(),
    };

    let (runtime, service) = Channel::duplex();
    let ServerChannel {
        tx: to_bridge,
        rx: mut from_bridge,
    } = service;
    let mut handoffs = Handoffs::channel().0;
    let turns = ActiveTurns::default();
    let agents_changed = tokio::sync::Notify::new();

    let guard = crate::guard::RuntimeGuard::new(root.path());

    let bridge_fut = bridge(
        Some(&primary),
        root.path(),
        &guard,
        runtime,
        None,
        &turns,
        None,
        &mut handoffs,
        None,
        &agents_changed,
        Arc::clone(&adopted),
    );

    let send_acp = |value: Value| {
        to_bridge
            .send(ToRuntimeMessage::Acp(AcpMessage(frame(value))))
            .unwrap();
    };

    let conversation = async {
        let mut next_acp = async || loop {
            match from_bridge.recv().await.unwrap() {
                ToServerMessage::Acp(AcpMessage(frame)) => break to_value(frame),
                ToServerMessage::Event { .. } => {}
                other => panic!("unexpected message {other:?}"),
            }
        };

        // 1. initialize gets capabilities injected on primary's response
        send_acp(json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {"protocolVersion": 1}
        }));
        let init = next_acp().await;
        assert_eq!(init["result"]["agentInfo"]["name"], "fake-primary");
        assert_eq!(init["result"]["agentCapabilities"]["loadSession"], true);
        assert_eq!(
            init["result"]["agentCapabilities"]["sessionCapabilities"]["list"],
            json!({})
        );

        // 2. session/list merges primary + adopted
        send_acp(json!({"jsonrpc": "2.0", "id": 2, "method": "session/list", "params": {}}));
        let listed = next_acp().await;
        let ids: Vec<&str> = listed["result"]["sessions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s["sessionId"].as_str().unwrap())
            .collect();
        assert_eq!(ids, vec!["primary-s1", adopted_id.as_str()]);

        // 3. session/new & session/prompt on primary session go untouched to primary
        send_acp(json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "session/new",
            "params": {"cwd": root.path(), "mcpServers": []}
        }));
        let created = next_acp().await;
        assert_eq!(created["result"]["sessionId"], "primary-s2");

        send_acp(json!({
            "jsonrpc": "2.0",
            "id": 4,
            "method": "session/prompt",
            "params": {"sessionId": "primary-s2", "prompt": [{"type": "text", "text": "hi primary"}]}
        }));
        let primary_prompt = next_acp().await;
        assert_eq!(primary_prompt["result"]["echoSession"], "primary-s2");

        // 4. session/load & session/prompt on adopted session stay in-process
        send_acp(json!({
            "jsonrpc": "2.0",
            "id": 5,
            "method": "session/load",
            "params": {"sessionId": adopted_id, "cwd": root.path(), "mcpServers": []}
        }));
        let mut saw_adopted = false;
        loop {
            let msg = next_acp().await;
            if msg["method"] == "session/update"
                && msg["params"]["update"]["content"]["text"] == "Adopted history."
            {
                saw_adopted = true;
            }
            if msg["id"] == 5 {
                break;
            }
        }
        assert!(saw_adopted);
    };

    tokio::select! {
        result = tokio::time::timeout(Duration::from_secs(10), conversation) => {
            result.expect("muxed conversation timed out");
        }
        ended = bridge_fut => panic!("bridge ended early: {ended:?}"),
    }
    adopted.shutdown();
}

#[cfg(unix)]
#[tokio::test]
async fn session_list_merge_stays_bounded_when_an_adopted_herdr_target_hangs() {
    use std::os::unix::fs::PermissionsExt as _;

    let root = tempfile::tempdir().unwrap();
    let hung_hc = root.path().join("hc");
    std::fs::write(&hung_hc, "#!/bin/sh\nsleep 30\n").unwrap();
    std::fs::set_permissions(&hung_hc, std::fs::Permissions::from_mode(0o700)).unwrap();

    let adopted = test_manager(&root.path().join("adopted"));
    adopted
        .register_adopted(AdoptRegistration {
            harness_kind: HarnessKind::ClaudeCode,
            native_session_id: Some(NativeSessionId::try_new("hung-mux-1").unwrap()),
            transcript_path: None,
            cwd: root.path().to_owned(),
            title: None,
            steering: SteeringTarget::HerdrCore {
                bin: hung_hc,
                terminal_id: TerminalAddress::try_new("t-hung-mux").unwrap(),
                socket: None,
            },
        })
        .unwrap();

    let mut mux = AcpMux::new(Arc::clone(&adopted), true);
    assert!(matches!(
        mux.route_from_service(frame(json!({
            "jsonrpc": "2.0",
            "id": 99,
            "method": "session/list",
            "params": {}
        }))),
        RouteAction::ForwardToPrimary(_)
    ));
    let intercepted = mux.intercept_primary_frame(frame(json!({
        "jsonrpc": "2.0",
        "id": 99,
        "result": {
            "sessions": [{"sessionId": "primary-still-alive", "cwd": "/repo"}]
        }
    })));
    assert!(intercepted.is_none());

    let merged = to_value(
        tokio::time::timeout(Duration::from_secs(6), mux.next_outbound())
            .await
            .expect("session/list merge must not stall on a wedged Herdr target")
            .unwrap(),
    );
    assert_eq!(merged["id"], 99);
    assert_eq!(
        merged["result"]["sessions"][0]["sessionId"],
        "primary-still-alive"
    );
    adopted.shutdown();
}
