use super::*;
use agent_runtime_protocol_core::channel::Channel;
use agent_runtime_protocol_core::connection::ServerChannel;
use {
    agent_runtime_protocol_core::schema::v0::AcpMessage,
    agent_runtime_protocol_core::schema::v0::ToRuntimeMessage,
    agent_runtime_protocol_core::schema::v0::ToServerMessage,
};

fn harness(command: &str) -> Harness {
    Harness {
        command: command.to_owned(),
        args: Vec::new(),
        env: Default::default(),
    }
}

/// Drain the system events the service side observed, in order.
fn events(mut service: ServerChannel) -> Vec<SystemEvent> {
    let mut seen = Vec::new();
    while let Ok(message) = service.rx.try_recv() {
        match message {
            ToServerMessage::Event { event } => seen.push(event),
            other => panic!("only system events expected, got {other:?}"),
        }
    }
    seen
}

#[tokio::test]
async fn unspawnable_harness_reports_failure() {
    let (runtime, service) = Channel::duplex();

    let error = bridge(
        &harness("macro-no-such-harness-binary"),
        std::path::Path::new("/"),
        runtime,
        None,
        &ActiveTurns::default(),
        None,
        &mut Handoffs::channel().0,
        None,
        &tokio::sync::Notify::new(),
    )
    .await
    .expect_err("a harness that cannot be spawned must not look like success");

    assert!(matches!(error, BridgeError::Harness(_)), "got {error:?}");
    // The service is told the transport is done even though the child never
    // existed, so it is never left waiting on a session that cannot start.
    assert_eq!(
        events(service),
        vec![SystemEvent::AcpReady, SystemEvent::Disconnected],
    );
}

#[tokio::test]
async fn harness_that_exits_immediately_disconnects() {
    let (runtime, service) = Channel::duplex();

    // `true` spawns cleanly and closes its stdio at once, which is the
    // shutdown path rather than the spawn-failure path above.
    let _ = bridge(
        &harness("true"),
        std::path::Path::new("/"),
        runtime,
        None,
        &ActiveTurns::default(),
        None,
        &mut Handoffs::channel().0,
        None,
        &tokio::sync::Notify::new(),
    )
    .await;

    assert_eq!(
        events(service),
        vec![SystemEvent::AcpReady, SystemEvent::Disconnected],
    );
}

#[tokio::test]
async fn dropped_service_channel_does_not_panic_the_bridge() {
    let (runtime, service) = Channel::duplex();
    drop(service);

    // Announcing readiness into a closed channel is a failure to announce, not
    // a harness failure: nothing was ever spawned.
    let error = bridge(
        &harness("true"),
        std::path::Path::new("/"),
        runtime,
        None,
        &ActiveTurns::default(),
        None,
        &mut Handoffs::channel().0,
        None,
        &tokio::sync::Notify::new(),
    )
    .await
    .expect_err("announcing into a closed channel must fail");

    assert!(matches!(error, BridgeError::Announce(_)), "got {error:?}");
}

#[tokio::test]
async fn model_probe_process_failures_are_safely_redacted() {
    let probes = HarnessModelProbes {
        process: ProbeSubprocess {
            command: "macro-no-such-harness-binary".into(),
            args: vec!["secret-argument".to_owned()],
            cwd: "/".into(),
            env: Default::default(),
        },
    };

    let error = probes
        .probe()
        .await
        .expect_err("unspawnable probe must fail");

    assert_eq!(error, "the ACP model probe process failed");
    assert!(!error.contains("secret-argument"));
}

#[tokio::test]
async fn relay_teaches_a_new_session_on_its_first_prompt() {
    let (runtime, service) = Channel::duplex();
    let ServerChannel {
        tx: to_bridge,
        rx: mut from_bridge,
    } = service;
    // Answers `session/new` with a session id, and every prompt with the
    // prompt blocks it received.
    let agent = Harness {
        command: "python3".to_owned(),
        args: vec![
            "-c".to_owned(),
            r#"
import json, sys
for line in sys.stdin:
    request = json.loads(line)
    if request["method"] == "session/new":
        result = {"sessionId": "acp-1"}
    else:
        result = {"prompt": request["params"]["prompt"]}
    print(json.dumps({"jsonrpc": "2.0", "id": request["id"], "result": result}), flush=True)
"#
            .to_owned(),
        ],
        env: Default::default(),
    };
    let send = |value: serde_json::Value| {
        to_bridge
            .send(ToRuntimeMessage::Acp(AcpMessage(
                serde_json::from_value(value).expect("a valid JSON-RPC message"),
            )))
            .expect("the bridge is running");
    };
    let mut handoffs = Handoffs::channel().0;
    let turns = ActiveTurns::default();
    let agents_changed = tokio::sync::Notify::new();
    let bridge = bridge(
        &agent,
        std::path::Path::new("/"),
        runtime,
        None,
        &turns,
        None,
        &mut handoffs,
        None,
        &agents_changed,
    );
    let conversation = async {
        let mut next_answer = async || loop {
            match from_bridge.recv().await.expect("the bridge is running") {
                ToServerMessage::Acp(AcpMessage(frame)) => {
                    break serde_json::to_value(frame).expect("a serializable message");
                }
                ToServerMessage::Event { .. } => {}
                other => panic!("unexpected message {other:?}"),
            }
        };
        send(serde_json::json!({
            "jsonrpc": "2.0", "id": 1, "method": "session/new",
            "params": {"cwd": "/home/operator/code", "mcpServers": []}
        }));
        next_answer().await;
        send(serde_json::json!({
            "jsonrpc": "2.0", "id": 2, "method": "session/prompt",
            "params": {"sessionId": "acp-1", "prompt": [{"type": "text", "text": "hello"}]}
        }));
        next_answer().await
    };

    let answer = tokio::select! {
        answer = conversation => answer,
        ended = bridge => panic!("the bridge ended early: {ended:?}"),
    };

    let blocks = answer["result"]["prompt"]
        .as_array()
        .expect("the agent echoed the prompt blocks");
    assert_eq!(blocks.len(), 2, "got {answer}");
    assert!(
        blocks[0]["text"]
            .as_str()
            .is_some_and(|text| text.starts_with("<macrod-runtime>")),
        "got {answer}"
    );
    assert_eq!(
        blocks[1],
        serde_json::json!({"type": "text", "text": "hello"})
    );
}

/// A stand-in for an agent that predates session config options: it lists its
/// models only in `session/new`'s `models` catalog, switches them only with
/// `session/set_model`, and refuses every other method.
#[cfg(unix)]
const LEGACY_MODELS_AGENT: &str = r#"
while IFS= read -r line; do
  id=$(printf '%s' "$line" | sed -n 's/.*"id":\([0-9][0-9]*\).*/\1/p')
  case "$line" in
    *'"method":"session/new"'*)
      printf '{"jsonrpc":"2.0","id":%s,"result":{"sessionId":"acp-1","models":{"availableModels":[{"modelId":"custom:fast","name":"Fast"},{"modelId":"custom:good","name":"Good"}],"currentModelId":"custom:fast"}}}\n' "$id" ;;
    *'"method":"session/set_model"'*'"modelId":"custom:good"'*)
      printf '{"jsonrpc":"2.0","id":%s,"result":{}}\n' "$id" ;;
    *)
      printf '{"jsonrpc":"2.0","id":%s,"error":{"code":-32601,"message":"Method not found"}}\n' "$id" ;;
  esac
done
"#;

#[cfg(unix)]
#[tokio::test]
async fn relay_selects_a_model_on_an_agent_with_a_legacy_catalog() {
    let (runtime, service) = Channel::duplex();
    let ServerChannel {
        tx: to_bridge,
        rx: mut from_bridge,
    } = service;
    let agent = Harness {
        command: "sh".to_owned(),
        args: vec!["-c".to_owned(), LEGACY_MODELS_AGENT.to_owned()],
        env: Default::default(),
    };
    let send = |value: serde_json::Value| {
        to_bridge
            .send(ToRuntimeMessage::Acp(AcpMessage(
                serde_json::from_value(value).expect("a valid JSON-RPC message"),
            )))
            .expect("the bridge is running");
    };
    let mut handoffs = Handoffs::channel().0;
    let turns = ActiveTurns::default();
    let agents_changed = tokio::sync::Notify::new();
    let bridge = bridge(
        &agent,
        std::path::Path::new("/"),
        runtime,
        None,
        &turns,
        None,
        &mut handoffs,
        None,
        &agents_changed,
    );
    let conversation = async {
        let mut next_answer = async || loop {
            match from_bridge.recv().await.expect("the bridge is running") {
                ToServerMessage::Acp(AcpMessage(frame)) => {
                    break serde_json::to_value(frame).expect("a serializable message");
                }
                ToServerMessage::Event { .. } => {}
                other => panic!("unexpected message {other:?}"),
            }
        };
        send(serde_json::json!({
            "jsonrpc": "2.0", "id": 1, "method": "session/new",
            "params": {"cwd": "/home/operator/code", "mcpServers": []}
        }));
        let opened = next_answer().await;
        send(serde_json::json!({
            "jsonrpc": "2.0", "id": 2, "method": "session/set_config_option",
            "params": {"sessionId": "acp-1", "configId": "model", "value": "custom:good"}
        }));
        (opened, next_answer().await)
    };

    let (opened, selected) = tokio::select! {
        answers = conversation => answers,
        ended = bridge => panic!("the bridge ended early: {ended:?}"),
    };

    let offered = &opened["result"]["configOptions"][0];
    assert_eq!(offered["id"], "model", "got {opened}");
    assert_eq!(offered["currentValue"], "custom:fast", "got {opened}");
    assert_eq!(
        offered["options"],
        serde_json::json!([
            {"value": "custom:fast", "name": "Fast"},
            {"value": "custom:good", "name": "Good"}
        ])
    );
    // The agent answered the `session/set_model` it was sent, and Macro got
    // the `session/set_config_option` answer it waits for.
    let chosen = &selected["result"]["configOptions"][0];
    assert_eq!(chosen["id"], "model", "got {selected}");
    assert_eq!(chosen["currentValue"], "custom:good", "got {selected}");
}

/// A stand-in for codex-acp under a host sandbox policy: it opens sessions in
/// its default "agent" (workspace-write) mode and, per prompt, reads the
/// allowed set from `FIXTURE_POLICY`. A forbidden mode is refused the way
/// codex-acp relays Codex's refusal; an allowed one "calls the model", which
/// it records in `FIXTURE_MODEL_CALLS`. A prompt saying `crash` fails without
/// any policy involved.
const SANDBOX_POLICY_AGENT: &str = r#"
import json, os, sys
sessions = 0
for line in sys.stdin:
    request = json.loads(line)
    method = request["method"]
    if method == "session/new":
        sessions += 1
        result = {"sessionId": f"acp-{sessions}", "modes": {"currentModeId": "agent", "availableModes": [
            {"id": "read-only", "name": "Ask for approval"},
            {"id": "agent", "name": "Approve for me"},
            {"id": "agent-full-access", "name": "Full access"}]}}
        print(json.dumps({"jsonrpc": "2.0", "id": request["id"], "result": result}), flush=True)
        continue
    text = request["params"]["prompt"][-1]["text"]
    if text == "crash":
        error = {"code": -32603, "message": "Internal error", "data": {"details": "app-server exited"}}
        print(json.dumps({"jsonrpc": "2.0", "id": request["id"], "error": error}), flush=True)
        continue
    allowed = open(os.environ["FIXTURE_POLICY"]).read().strip()
    if "WorkspaceWrite" not in allowed.split(", "):
        details = ("invalid thread settings override: invalid value for `sandbox_mode`: `WorkspaceWrite` "
                   f"is not in the allowed set [{allowed}] (set by /etc/codex/requirements.toml)")
        error = {"code": -32603, "message": "Internal error", "data": {"details": details}}
        print(json.dumps({"jsonrpc": "2.0", "id": request["id"], "error": error}), flush=True)
        continue
    with open(os.environ["FIXTURE_MODEL_CALLS"], "a") as calls:
        calls.write(request["params"]["sessionId"] + "\n")
    print(json.dumps({"jsonrpc": "2.0", "id": request["id"], "result": {"stopReason": "end_turn"}}), flush=True)
"#;

#[tokio::test]
async fn relay_explains_a_host_sandbox_policy_refusal() {
    let scratch = tempfile::tempdir().expect("a scratch directory");
    let policy = scratch.path().join("policy");
    let model_calls = scratch.path().join("model-calls");
    std::fs::write(&policy, "ReadOnly, DangerFullAccess").expect("write the policy");
    std::fs::write(&model_calls, "").expect("create the model call log");
    let agent = Harness {
        command: "python3".to_owned(),
        args: vec!["-c".to_owned(), SANDBOX_POLICY_AGENT.to_owned()],
        env: [
            ("FIXTURE_POLICY".to_owned(), policy.display().to_string()),
            (
                "FIXTURE_MODEL_CALLS".to_owned(),
                model_calls.display().to_string(),
            ),
        ]
        .into(),
    };
    let (runtime, service) = Channel::duplex();
    let ServerChannel {
        tx: to_bridge,
        rx: mut from_bridge,
    } = service;
    let send = |value: serde_json::Value| {
        to_bridge
            .send(ToRuntimeMessage::Acp(AcpMessage(
                serde_json::from_value(value).expect("a valid JSON-RPC message"),
            )))
            .expect("the bridge is running");
    };
    let mut handoffs = Handoffs::channel().0;
    let turns = ActiveTurns::default();
    let agents_changed = tokio::sync::Notify::new();
    let bridge = bridge(
        &agent,
        std::path::Path::new("/"),
        runtime,
        None,
        &turns,
        None,
        &mut handoffs,
        None,
        &agents_changed,
    );
    let model_calls_read = || std::fs::read_to_string(&model_calls).expect("read the model calls");
    let conversation = async {
        let mut next_answer = async || loop {
            match from_bridge.recv().await.expect("the bridge is running") {
                ToServerMessage::Acp(AcpMessage(frame)) => {
                    break serde_json::to_value(frame).expect("a serializable message");
                }
                ToServerMessage::Event { .. } => {}
                other => panic!("unexpected message {other:?}"),
            }
        };
        let mut request_id = 0;
        let mut ask = async |method: &str, params: serde_json::Value| {
            request_id += 1;
            send(serde_json::json!({
                "jsonrpc": "2.0", "id": request_id, "method": method, "params": params
            }));
            next_answer().await
        };
        let prompt = |session: &str, text: &str| serde_json::json!({"sessionId": session, "prompt": [{"type": "text", "text": text}]});
        let new_session = serde_json::json!({"cwd": "/home/operator/code", "mcpServers": []});

        // Launch: the default mode is advertised and passes through as is.
        let opened = ask("session/new", new_session.clone()).await;
        assert_eq!(opened["result"]["modes"]["currentModeId"], "agent");

        // The first prompt is refused by the policy: a notice, no details.
        let refused = ask("session/prompt", prompt("acp-1", "hello")).await;
        let assert_explained = |answer: &serde_json::Value| {
            assert_eq!(answer["error"]["code"], -32603, "got {answer}");
            assert_eq!(
                answer["error"]["data"]["kind"], "sandbox_mode_not_allowed",
                "got {answer}"
            );
            let body = answer["error"]["data"]["body"]
                .as_str()
                .expect("a notice body");
            assert!(body.contains("allow workspace-write"), "got {answer}");
            assert!(
                body.contains("read-only, danger-full-access"),
                "got {answer}"
            );
            let text = answer.to_string();
            assert!(!text.contains("requirements.toml"), "got {answer}");
            assert!(!text.contains("details"), "got {answer}");
        };
        assert_explained(&refused);

        // Retrying on the same session is refused the same way.
        let retried = ask("session/prompt", prompt("acp-1", "hello again")).await;
        assert_explained(&retried);
        assert_eq!(
            model_calls_read(),
            "",
            "a refused prompt never reaches the model"
        );

        // A failure that is not the policy keeps its own shape.
        let crashed = ask("session/prompt", prompt("acp-1", "crash")).await;
        assert_eq!(
            crashed["error"],
            serde_json::json!({"code": -32603, "message": "Internal error", "data": {"details": "app-server exited"}})
        );

        // The administrator allows workspace-write: the next session works,
        // with nothing remembered from the refusals.
        std::fs::write(&policy, "ReadOnly, WorkspaceWrite, DangerFullAccess")
            .expect("change the policy");
        ask("session/new", new_session).await;
        let answered = ask("session/prompt", prompt("acp-2", "hello")).await;
        assert_eq!(
            answered["result"]["stopReason"], "end_turn",
            "got {answered}"
        );
        assert_eq!(model_calls_read(), "acp-2\n");
    };

    tokio::select! {
        () = conversation => {}
        ended = bridge => panic!("the bridge ended early: {ended:?}"),
    }
}
