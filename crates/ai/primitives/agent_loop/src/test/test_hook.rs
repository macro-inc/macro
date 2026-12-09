use crate::hook::*;
use crate::stream::{StreamPart, ToolResponse};
use ai_toolset::SearchableTool;
use rig_agent::agent::{InvalidToolCallAction, ToolCallAction, ToolResultAction};
use rig_agent::tool::ToolOutput;
use schemars::Schema;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::Mutex;
use tokio_util::sync::CancellationToken;

fn searchable(name: &str) -> SearchableTool {
    SearchableTool {
        name: name.to_string(),
        description: "desc".to_string(),
        schema: Schema::default(),
    }
}

/// A register fn that records the names it was handed.
fn recording_register() -> (RegisterFn, Arc<Mutex<Vec<String>>>) {
    let recorded = Arc::new(Mutex::new(Vec::<String>::new()));
    let sink = recorded.clone();
    let register: RegisterFn = Arc::new(move |tools: Vec<SearchableTool>| {
        let sink = sink.clone();
        Box::pin(async move {
            sink.lock()
                .unwrap()
                .extend(tools.into_iter().map(|t| t.name));
        }) as Pin<Box<dyn Future<Output = ()> + Send>>
    });
    (register, recorded)
}

/// Bridge inputs with no routing and `register` as the registrar; the caller
/// supplies the loaded-tool buffer and, optionally, a user-tool finisher.
fn inputs(
    loaded_buffer: Arc<Mutex<Vec<SearchableTool>>>,
    register: RegisterFn,
    user_tool_finisher: Option<UserToolFinisher>,
) -> BridgeInputs {
    BridgeInputs {
        routing: Arc::new(|_| None),
        loaded_buffer,
        register_loaded: register,
        user_tool_finisher,
        stream_tool_calls: false,
        result_limit: None,
        gemini_replay: None,
        round_model: None,
    }
}

/// A finisher that records what it was handed and answers with `answer`.
fn recording_finisher(
    answer: Option<FinishedUserTool>,
) -> (UserToolFinisher, Arc<Mutex<Vec<PendingUserTool>>>) {
    let recorded = Arc::new(Mutex::new(Vec::new()));
    let sink = recorded.clone();
    let finisher: UserToolFinisher = Arc::new(move |call: PendingUserTool| {
        let sink = sink.clone();
        let answer = answer.clone();
        Box::pin(async move {
            sink.lock().unwrap().push(call);
            answer
        }) as Pin<Box<dyn Future<Output = Option<FinishedUserTool>> + Send>>
    });
    (finisher, recorded)
}

#[tokio::test]
async fn on_tool_result_drains_buffer_and_registers_loaded_tools() {
    let buffer = Arc::new(Mutex::new(vec![
        searchable("mcp__slack__send"),
        searchable("mcp__linear__create_issue"),
    ]));
    let (register, registered) = recording_register();
    let token = CancellationToken::new();
    let (bridge, _rx) = StreamBridge::channel(
        inputs(buffer.clone(), register, None),
        Arc::new(vec![]),
        token,
    );

    bridge
        .handle_tool_result(
            "SearchTools",
            None,
            "call-1",
            "{}",
            &ToolOutput::json(serde_json::json!({"loaded": []})),
            true,
        )
        .await;

    // Buffer drained and both pending tools handed to the registrar.
    assert!(buffer.lock().unwrap().is_empty());
    let mut got = registered.lock().unwrap().clone();
    got.sort();
    assert_eq!(
        got,
        vec![
            "mcp__linear__create_issue".to_string(),
            "mcp__slack__send".to_string()
        ]
    );
}

#[tokio::test]
async fn on_tool_result_registers_nothing_when_buffer_empty() {
    let buffer = Arc::new(Mutex::new(Vec::new()));
    let (register, registered) = recording_register();
    let token = CancellationToken::new();
    let (bridge, _rx) =
        StreamBridge::channel(inputs(buffer, register, None), Arc::new(vec![]), token);

    bridge
        .handle_tool_result(
            "WebSearch",
            None,
            "call-2",
            "{}",
            &ToolOutput::json(serde_json::json!({})),
            true,
        )
        .await;

    assert!(registered.lock().unwrap().is_empty());
}

/// A bare bridge with no routing, no loaded-tool buffer, and an empty
/// searchable catalog, for exercising [`StreamBridge::handle_tool_call`] in
/// isolation.
fn bare_bridge() -> (
    StreamBridge,
    tokio::sync::mpsc::UnboundedReceiver<Result<StreamPart, crate::AgentError>>,
) {
    let (register, _registered) = recording_register();
    StreamBridge::channel(
        inputs(Arc::new(Mutex::new(Vec::new())), register, None),
        Arc::new(vec![]),
        CancellationToken::new(),
    )
}

/// A bare bridge whose user tools `finisher` finishes.
fn finishing_bridge(
    finisher: UserToolFinisher,
) -> (
    StreamBridge,
    tokio::sync::mpsc::UnboundedReceiver<Result<StreamPart, crate::AgentError>>,
) {
    let (register, _registered) = recording_register();
    StreamBridge::channel(
        inputs(Arc::new(Mutex::new(Vec::new())), register, Some(finisher)),
        Arc::new(vec![]),
        CancellationToken::new(),
    )
}

#[tokio::test]
async fn on_tool_call_parses_object_args() {
    let (bridge, mut rx) = bare_bridge();

    let action = bridge.handle_tool_call("Search", None, "call-1", "{\"query\":\"cats\"}");

    assert!(matches!(action, ToolCallAction::Run));
    let Ok(StreamPart::ToolCall(tool_call)) = rx.try_recv().unwrap() else {
        panic!("expected a tool call");
    };
    assert_eq!(tool_call.json, serde_json::json!({"query": "cats"}));
}

/// Anthropic's Messages API rejects a `tool_use.input` that is not a JSON
/// object. A zero-argument tool call can arrive with an empty or otherwise
/// non-object `args` string; the hook must always hand back an object so a
/// bad value never gets persisted into chat history and replayed later.
#[tokio::test]
async fn on_tool_call_coerces_non_object_args_to_empty_object() {
    for args in ["", "null", "\"oops\"", "[1,2,3]", "not json at all"] {
        let (bridge, mut rx) = bare_bridge();

        let action = bridge.handle_tool_call("ListSkills", None, "call-1", args);

        assert!(matches!(action, ToolCallAction::Run));
        let Ok(StreamPart::ToolCall(tool_call)) = rx.try_recv().unwrap() else {
            panic!("expected a tool call for args {args:?}");
        };
        assert_eq!(
            tool_call.json,
            serde_json::json!({}),
            "args {args:?} must coerce to an empty object, not {:?}",
            tool_call.json
        );
    }
}

#[tokio::test]
async fn invalid_call_to_searchable_tool_loads_it_and_retries() {
    let (register, registered) = recording_register();
    let catalog = Arc::new(vec![searchable("mcp__linear__create_issue")]);
    let bridge_inputs = inputs(Arc::new(Mutex::new(Vec::new())), register, None);
    let (bridge, _rx) = StreamBridge::channel(bridge_inputs, catalog, CancellationToken::new());

    let action = bridge
        .handle_invalid_tool_call("mcp__linear__create_issue")
        .await;

    // The unloaded-but-searchable tool was registered and the turn retries.
    assert_eq!(&*registered.lock().unwrap(), &["mcp__linear__create_issue"]);
    let Some(InvalidToolCallAction::Retry { feedback }) = action else {
        panic!("expected retry, got {action:?}");
    };
    assert!(feedback.contains("mcp__linear__create_issue"));
}

#[tokio::test]
async fn invalid_call_to_unknown_tool_retries_with_feedback_without_loading() {
    let (register, registered) = recording_register();
    let catalog = Arc::new(vec![searchable("mcp__linear__create_issue")]);
    let (bridge, _rx) = StreamBridge::channel(
        inputs(Arc::new(Mutex::new(Vec::new())), register, None),
        catalog,
        CancellationToken::new(),
    );

    let action = bridge
        .handle_invalid_tool_call("mcp__nope__hallucinated")
        .await;

    // Nothing exists to load; the model gets corrective feedback instead of
    // the stream failing.
    assert!(registered.lock().unwrap().is_empty());
    let Some(InvalidToolCallAction::Retry { feedback }) = action else {
        panic!("expected retry, got {action:?}");
    };
    assert!(feedback.contains("mcp__nope__hallucinated"));
}

/// A retry throws the whole reply away, so a call it had announced never
/// runs: the stream drops it at once instead of leaving it open until the
/// turn ends.
#[tokio::test]
async fn a_retry_drops_the_calls_its_reply_announced() {
    let (register, _registered) = recording_register();
    let catalog = Arc::new(vec![searchable("mcp__github__pull_request_read")]);
    let (bridge, mut rx) = StreamBridge::channel(
        BridgeInputs {
            stream_tool_calls: true,
            ..inputs(Arc::new(Mutex::new(Vec::new())), register, None)
        },
        catalog,
        CancellationToken::new(),
    );

    bridge.handle_tool_call_delta(
        "toolu_run",
        "internal-run",
        Some("ExecuteCode"),
        "{\"source\":",
    );
    let action = bridge
        .handle_invalid_tool_call("mcp__github__pull_request_read")
        .await;
    assert!(
        matches!(action, Some(InvalidToolCallAction::Retry { .. })),
        "{action:?}"
    );

    let summary: Vec<String> = drain(&mut rx)
        .iter()
        .map(|part| match part {
            StreamPart::ToolCallStarted(start) => format!("start {}", start.id),
            StreamPart::ToolCallArgs { id, .. } => format!("args {id}"),
            StreamPart::ToolCallDropped { id } => format!("dropped {id}"),
            other => format!("{other:?}"),
        })
        .collect();
    assert_eq!(
        summary,
        ["start toolu_run", "args toolu_run", "dropped toolu_run"]
    );

    // A later retry drops only what its own reply announced: the call that
    // finished and the one dropped before stay as they are.
    bridge.handle_tool_call_delta("toolu_run2", "internal-run2", Some("ExecuteCode"), "{}");
    bridge.handle_tool_call("ExecuteCode", Some("toolu_run2"), "internal-run2", "{}");
    bridge
        .handle_invalid_tool_call("mcp__github__pull_request_read")
        .await;
    let parts = drain(&mut rx);
    assert!(
        !parts
            .iter()
            .any(|part| matches!(part, StreamPart::ToolCallDropped { .. })),
        "{parts:?}"
    );
}

// --- user tools ---

const PENDING: &str = "\"PendingUserExecution\"";

/// The finisher gets the call as the model made it, and what it returns is
/// what the model reads and what the stream records - the pending answer
/// never leaves the bridge.
#[tokio::test]
async fn a_pending_user_tool_is_finished_before_the_model_reads_it() {
    let created = serde_json::json!({"UserAction": {"eventId": "evt-1", "title": "Sync"}});
    let (finisher, seen) = recording_finisher(Some(FinishedUserTool::Result(created.clone())));
    let (bridge, mut rx) = finishing_bridge(finisher);

    let action = bridge
        .handle_tool_result(
            "CreateCalendarEvent",
            Some("toolu_1"),
            "internal-1",
            "{\"title\":\"Sync\"}",
            &ToolOutput::json(serde_json::Value::String("PendingUserExecution".into())),
            true,
        )
        .await;

    assert_eq!(
        &*seen.lock().unwrap(),
        &[PendingUserTool {
            tool_name: "CreateCalendarEvent".to_owned(),
            tool_call_id: "toolu_1".to_owned(),
            args: serde_json::json!({"title": "Sync"}),
        }]
    );
    let ToolResultAction::Rewrite(shown) = action else {
        panic!("the model's view is rewritten, got {action:?}");
    };
    assert_eq!(shown.as_json(), Some(&created));
    let Ok(StreamPart::ToolResponse(ToolResponse::Json { id, json, name })) =
        rx.try_recv().unwrap()
    else {
        panic!("the stream records the finished result");
    };
    assert_eq!(
        (id.as_str(), name.as_str()),
        ("toolu_1", "CreateCalendarEvent")
    );
    assert_eq!(json, created);
}

#[tokio::test]
async fn a_user_tool_the_finisher_fails_reads_as_a_tool_error() {
    let (finisher, _seen) = recording_finisher(Some(FinishedUserTool::Error(
        "the user is already being asked something".to_owned(),
    )));
    let (bridge, mut rx) = finishing_bridge(finisher);

    let action = bridge
        .handle_tool_result(
            "SendEmail",
            Some("toolu_2"),
            "internal-2",
            "{}",
            &ToolOutput::text(PENDING),
            true,
        )
        .await;

    let ToolResultAction::Rewrite(shown) = action else {
        panic!("the model's view is rewritten, got {action:?}");
    };
    assert_eq!(
        shown.as_text(),
        Some("the user is already being asked something")
    );
    let Ok(StreamPart::ToolResponse(ToolResponse::Err { description, .. })) =
        rx.try_recv().unwrap()
    else {
        panic!("the stream records the failure");
    };
    assert_eq!(description, "the user is already being asked something");
}

/// A finisher that declines to act, and a bridge with no finisher at all,
/// both leave the pending answer for the host to finish later - chat's flow.
#[tokio::test]
async fn an_unfinished_user_tool_keeps_its_pending_answer() {
    let (finisher, seen) = recording_finisher(None);
    for (bridge, mut rx) in [finishing_bridge(finisher), bare_bridge()] {
        let action = bridge
            .handle_tool_result(
                "SendEmail",
                None,
                "internal-3",
                "{}",
                &ToolOutput::text(PENDING),
                true,
            )
            .await;
        assert!(matches!(action, ToolResultAction::Keep), "got {action:?}");
        let Ok(StreamPart::ToolResponse(ToolResponse::Json { json, .. })) = rx.try_recv().unwrap()
        else {
            panic!("the stream records the pending answer");
        };
        assert_eq!(json, serde_json::json!("PendingUserExecution"));
    }
    assert_eq!(
        seen.lock().unwrap().len(),
        1,
        "the declining finisher was asked once"
    );
}

/// Only the pending answer is a user tool's: every other result, and every
/// failure, passes the finisher by.
#[tokio::test]
async fn results_other_than_pending_never_reach_the_finisher() {
    let (finisher, seen) =
        recording_finisher(Some(FinishedUserTool::Result(serde_json::json!("never"))));
    let (bridge, mut rx) = finishing_bridge(finisher);

    bridge
        .handle_tool_result(
            "ListCalendars",
            None,
            "internal-4",
            "{}",
            &ToolOutput::json(serde_json::json!({"calendars": []})),
            true,
        )
        .await;
    bridge
        .handle_tool_result(
            "CreateCalendarEvent",
            None,
            "internal-5",
            "{}",
            &ToolOutput::text(PENDING),
            false,
        )
        .await;

    assert!(seen.lock().unwrap().is_empty());
    assert!(matches!(
        rx.try_recv().unwrap(),
        Ok(StreamPart::ToolResponse(ToolResponse::Json { .. }))
    ));
    assert!(matches!(
        rx.try_recv().unwrap(),
        Ok(StreamPart::ToolResponse(ToolResponse::Err { .. }))
    ));
}

/// A bare bridge that streams tool calls.
fn streaming_bridge() -> (
    StreamBridge,
    tokio::sync::mpsc::UnboundedReceiver<Result<StreamPart, crate::AgentError>>,
) {
    let (register, _registered) = recording_register();
    StreamBridge::channel(
        BridgeInputs {
            stream_tool_calls: true,
            ..inputs(Arc::new(Mutex::new(Vec::new())), register, None)
        },
        Arc::new(vec![]),
        CancellationToken::new(),
    )
}

fn drain(
    rx: &mut tokio::sync::mpsc::UnboundedReceiver<Result<StreamPart, crate::AgentError>>,
) -> Vec<StreamPart> {
    std::iter::from_fn(|| rx.try_recv().ok())
        .map(|part| part.expect("no error parts"))
        .collect()
}

/// Two calls written at once - parallel tool calls stream interleaved - each
/// keep the id they opened under through their finished call and result,
/// even when the provider names the finished call by a `call_id` of its own.
#[tokio::test]
async fn interleaved_streamed_calls_keep_their_announced_ids() {
    let (bridge, mut rx) = streaming_bridge();

    bridge.handle_tool_call_delta("", "internal-a", Some("Search"), "");
    bridge.handle_tool_call_delta("", "internal-b", Some("Read"), "");
    bridge.handle_tool_call_delta("", "internal-b", None, "{\"id\":");
    bridge.handle_tool_call_delta("", "internal-a", None, "{\"query\":\"cats\"}");
    bridge.handle_tool_call_delta("", "internal-b", None, "\"doc\"}");
    bridge.handle_tool_call("Read", Some("call_b"), "internal-b", "{\"id\":\"doc\"}");
    bridge.handle_tool_call(
        "Search",
        Some("call_a"),
        "internal-a",
        "{\"query\":\"cats\"}",
    );
    bridge
        .handle_tool_result(
            "Read",
            Some("call_b"),
            "internal-b",
            "{}",
            &ToolOutput::json(serde_json::json!({"text": "hi"})),
            true,
        )
        .await;

    let parts = drain(&mut rx);
    let summary: Vec<String> = parts
        .iter()
        .map(|part| match part {
            StreamPart::ToolCallStarted(start) => format!("start {} {}", start.id, start.name),
            StreamPart::ToolCallArgs { id, delta } => format!("args {id} {delta}"),
            StreamPart::ToolCall(call) => format!("call {} {}", call.id, call.json),
            StreamPart::ToolResponse(ToolResponse::Json { id, .. }) => format!("result {id}"),
            other => format!("{other:?}"),
        })
        .collect();
    assert_eq!(
        summary,
        vec![
            "start internal-a Search",
            "start internal-b Read",
            "args internal-b {\"id\":",
            "args internal-a {\"query\":\"cats\"}",
            "args internal-b \"doc\"}",
            "call internal-b {\"id\":\"doc\"}",
            "call internal-a {\"query\":\"cats\"}",
            "result internal-b",
        ]
    );
}

/// A finished call with a different correlation id can still match its
/// announcement by the provider id, without guessing from its tool name.
#[tokio::test]
async fn a_finished_call_without_its_delta_id_claims_the_open_announcement() {
    let (bridge, mut rx) = streaming_bridge();

    bridge.handle_tool_call_delta("provider-id", "delta-id", Some("Search"), "{}");
    bridge.handle_tool_call("Search", Some("provider-id"), "final-id", "{}");
    bridge
        .handle_tool_result(
            "Search",
            Some("provider-id"),
            "final-id",
            "{}",
            &ToolOutput::json(serde_json::json!({})),
            true,
        )
        .await;

    let ids: Vec<String> = drain(&mut rx)
        .into_iter()
        .filter_map(|part| match part {
            StreamPart::ToolCall(call) => Some(call.id),
            StreamPart::ToolResponse(ToolResponse::Json { id, .. }) => Some(id),
            _ => None,
        })
        .collect();
    assert_eq!(ids, vec!["provider-id", "provider-id"]);
}

/// Without streaming the deltas emit no progress parts and ids are the provider's.
#[tokio::test]
async fn a_bridge_without_streaming_ignores_deltas() {
    let (bridge, mut rx) = bare_bridge();

    bridge.handle_tool_call_delta("", "internal-a", Some("Search"), "{}");
    bridge.handle_tool_call("Search", Some("call_a"), "internal-a", "{}");

    let parts = drain(&mut rx);
    assert_eq!(parts.len(), 1);
    assert!(matches!(&parts[0], StreamPart::ToolCall(call) if call.id == "call_a"));
}

#[tokio::test]
async fn parallel_calls_of_the_same_tool_keep_provider_ids_when_finishing_out_of_order() {
    let (bridge, mut rx) = streaming_bridge();
    bridge.handle_tool_call_delta("provider-a", "internal-a", Some("Search"), "{}");
    bridge.handle_tool_call_delta("provider-b", "internal-b", Some("Search"), "{}");
    bridge.handle_tool_call("Search", Some("provider-b"), "final-b", "{}");
    bridge.handle_tool_call("Search", Some("provider-a"), "final-a", "{}");
    for (provider, internal) in [("provider-b", "final-b"), ("provider-a", "final-a")] {
        bridge
            .handle_tool_result(
                "Search",
                Some(provider),
                internal,
                "{}",
                &ToolOutput::json(serde_json::json!({})),
                true,
            )
            .await;
    }
    let ids: Vec<String> = drain(&mut rx)
        .into_iter()
        .filter_map(|part| match part {
            StreamPart::ToolCall(call) => Some(call.id),
            StreamPart::ToolResponse(ToolResponse::Json { id, .. }) => Some(id),
            _ => None,
        })
        .collect();
    assert_eq!(
        ids,
        ["provider-b", "provider-a", "provider-b", "provider-a"]
    );
}

#[tokio::test]
async fn a_bridge_without_streaming_still_preserves_anthropic_provider_ids() {
    let (bridge, mut rx) = bare_bridge();
    bridge.handle_tool_call_delta("toolu_call", "internal", Some("Search"), "{}");
    bridge.handle_tool_call("Search", None, "internal", "{}");
    bridge
        .handle_tool_result(
            "Search",
            None,
            "internal",
            "{}",
            &ToolOutput::json(serde_json::json!({})),
            true,
        )
        .await;
    let parts = drain(&mut rx);
    assert!(matches!(&parts[0], StreamPart::ToolCall(call) if call.id == "toolu_call"));
    assert!(
        matches!(&parts[1], StreamPart::ToolResponse(ToolResponse::Json { id, .. }) if id == "toolu_call")
    );
    assert_eq!(parts.len(), 2);
}

#[tokio::test]
async fn call_loaded_tool_hooks_and_user_finisher_receive_coerced_arguments() {
    let catalog = Arc::new(vec![SearchableTool {
        name: "mcp__analytics__query_insight".to_owned(),
        description: "Run an insight.".to_owned(),
        schema: serde_json::from_value(serde_json::json!({
            "type": "object",
            "properties": {
                "insight_id": {"type": "string"},
                "limit": {"type": "integer"},
                "labels": {"type": "array", "items": {"type": "string"}},
            },
            "required": ["insight_id"],
        }))
        .unwrap(),
    }]);
    let (register, _) = recording_register();
    let (finisher, finished_calls) = recording_finisher(Some(FinishedUserTool::Result(
        serde_json::json!({"approved": true}),
    )));
    let (bridge, mut rx) = StreamBridge::channel(
        inputs(Arc::new(Mutex::new(Vec::new())), register, Some(finisher)),
        catalog,
        CancellationToken::new(),
    );

    let raw_args = serde_json::json!({
        "name": "mcp__analytics__query_insight",
        "arguments": {
            "insight_id": "a1",
            "limit": "50",
            "labels": "[\"bug\",\"auth\"]",
        },
    })
    .to_string();
    let expected = serde_json::json!({
        "insight_id": "a1",
        "limit": 50,
        "labels": ["bug", "auth"],
    });

    assert!(matches!(
        bridge.handle_tool_call("CallLoadedTool", Some("call-1"), "internal-1", &raw_args),
        ToolCallAction::Run
    ));
    let action = bridge
        .handle_tool_result(
            "CallLoadedTool",
            Some("call-1"),
            "internal-1",
            &raw_args,
            &ToolOutput::json(serde_json::json!("PendingUserExecution")),
            true,
        )
        .await;
    assert!(matches!(action, ToolResultAction::Rewrite(_)));

    let parts = drain(&mut rx);
    // StreamPart::ToolCall preserves raw provider arguments for replay/cache
    // fidelity, while PendingUserTool handed to the review finisher receives
    // the exact schema-normalized dispatch arguments.
    let raw_inner = serde_json::json!({
        "insight_id": "a1",
        "limit": "50",
        "labels": "[\"bug\",\"auth\"]",
    });
    assert!(matches!(
        &parts[0],
        StreamPart::ToolCall(call)
            if call.name == "mcp__analytics__query_insight" && call.json == raw_inner
    ));
    let calls = finished_calls.lock().unwrap();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].tool_name, "mcp__analytics__query_insight");
    assert_eq!(calls[0].args, expected);
}

#[tokio::test]
async fn an_accepted_round_reports_its_replayable_reasoning() {
    let (register, _registered) = recording_register();
    let mut inputs = inputs(Arc::new(Mutex::new(Vec::new())), register, None);
    inputs.round_model = Some("openai/gpt-6.2-sol".to_owned());
    let (bridge, mut rx) =
        StreamBridge::channel(inputs, Arc::new(vec![]), CancellationToken::new());
    let mut signed = rig_core::message::Reasoning::new("");
    signed.id = Some("rs_1".to_owned());
    signed.content = vec![
        rig_core::message::ReasoningContent::Summary("summary".to_owned()),
        rig_core::message::ReasoningContent::Encrypted("enc".to_owned()),
    ];
    // Assembled from deltas alone: nothing a provider accepts back.
    let bare = rig_core::message::Reasoning::new("thought").with_id("rs_2".to_owned());
    let content = rig_core::OneOrMany::many(vec![
        rig_core::message::AssistantContent::Reasoning(signed.clone()),
        rig_core::message::AssistantContent::Reasoning(bare),
        rig_core::message::AssistantContent::text("answer"),
    ])
    .unwrap();

    bridge.handle_model_turn_finished(&content);

    let Ok(StreamPart::ModelRound(round)) = rx.try_recv().unwrap() else {
        panic!("expected the round");
    };
    assert_eq!(round.model, "openai/gpt-6.2-sol");
    assert_eq!(round.reasoning, vec![signed]);
}

#[tokio::test]
async fn an_accepted_round_keeps_anthropic_signed_and_redacted_thinking() {
    let (register, _registered) = recording_register();
    let mut inputs = inputs(Arc::new(Mutex::new(Vec::new())), register, None);
    inputs.round_model = Some("anthropic/claude-sonnet-5-5".to_owned());
    let (bridge, mut rx) =
        StreamBridge::channel(inputs, Arc::new(vec![]), CancellationToken::new());
    let mut signed = rig_core::message::Reasoning::new("");
    signed.content = vec![rig_core::message::ReasoningContent::Text {
        text: "thinking".to_owned(),
        signature: Some("sig_1".to_owned()),
    }];
    let mut redacted = rig_core::message::Reasoning::new("");
    redacted.content = vec![rig_core::message::ReasoningContent::Redacted {
        data: "opaque".to_owned(),
    }];
    let unsigned = rig_core::message::Reasoning::new("unsigned thought");
    let content = rig_core::OneOrMany::many(vec![
        rig_core::message::AssistantContent::Reasoning(signed.clone()),
        rig_core::message::AssistantContent::Reasoning(redacted.clone()),
        rig_core::message::AssistantContent::Reasoning(unsigned),
        rig_core::message::AssistantContent::text("answer"),
    ])
    .unwrap();

    bridge.handle_model_turn_finished(&content);

    let Ok(StreamPart::ModelRound(round)) = rx.try_recv().unwrap() else {
        panic!("expected the round");
    };
    assert_eq!(round.model, "anthropic/claude-sonnet-5-5");
    assert_eq!(round.reasoning, vec![signed, redacted]);
}

#[tokio::test]
async fn a_bridge_without_a_round_model_reports_no_rounds() {
    let (bridge, mut rx) = bare_bridge();
    let content = rig_core::OneOrMany::one(rig_core::message::AssistantContent::text("answer"));

    bridge.handle_model_turn_finished(&content);

    assert!(
        std::iter::from_fn(|| rx.try_recv().ok())
            .all(|part| !matches!(part, Ok(StreamPart::ModelRound(_))))
    );
}
