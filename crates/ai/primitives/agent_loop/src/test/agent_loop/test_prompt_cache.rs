//! The cache prefix across a run and across sessions, as the final HTTP
//! bodies show it: Anthropic's `tools` → `system` → `messages`, and OpenAI
//! Responses' `tools` → leading system item → the rest of `input`.
//!
//! A scripted transport stands in for the providers: it records each request
//! body and answers with canned SSE. Sessions route through a real
//! [`ModelRouter`], so the provider arms, the request planner and the wire
//! layout build every byte the API would see.

use super::util;
use crate::model::anthropic_prompt_layout::AnthropicPromptLayout;
use crate::model::router::ModelRouter;
use crate::stream::ToolResponse;
use crate::types::{ChatMessage, ChatMessageContent, Role};
use crate::{PromptSection, SystemPrompt};
use ai_toolset::tool_search::{LoadToolsResponse, ToolMatch};
use ai_toolset::{
    AsyncTool, AsyncToolCollection, RequestContext, RequestSchema, SearchableTool, ServiceContext,
    ToolAnnotated, ToolAnnotations, ToolResult, ToolSet as AiToolSet, ToolSetError,
};
use async_trait::async_trait;
use bytes::Bytes;
use rig_core::http_client::HttpClientExt;
use rig_core::http_client::{self, LazyBody, MultipartForm, Request, Response, StreamingResponse};
use rig_core::providers::{anthropic, gemini, openai};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

/// Records request bodies and answers each with the next scripted SSE body,
/// or fails the request once the script runs out.
#[derive(Clone, Debug, Default)]
struct ScriptedProvider {
    bodies: Arc<Mutex<Vec<Value>>>,
    responses: Arc<Mutex<VecDeque<String>>>,
}

impl ScriptedProvider {
    fn new(responses: impl IntoIterator<Item = String>) -> Self {
        Self {
            bodies: Arc::default(),
            responses: Arc::new(Mutex::new(responses.into_iter().collect())),
        }
    }

    fn bodies(&self) -> Vec<Value> {
        self.bodies.lock().unwrap().clone()
    }
}

impl HttpClientExt for ScriptedProvider {
    fn send<T, U>(
        &self,
        _: Request<T>,
    ) -> impl Future<Output = http_client::Result<Response<LazyBody<U>>>> + Send + 'static
    where
        T: Into<Bytes> + Send,
        U: From<Bytes> + Send + 'static,
    {
        std::future::ready(Err(http_client::Error::StreamEnded))
    }

    fn send_multipart<U>(
        &self,
        _: Request<MultipartForm>,
    ) -> impl Future<Output = http_client::Result<Response<LazyBody<U>>>> + Send + 'static
    where
        U: From<Bytes> + Send + 'static,
    {
        std::future::ready(Err(http_client::Error::StreamEnded))
    }

    async fn send_streaming<T>(&self, request: Request<T>) -> http_client::Result<StreamingResponse>
    where
        T: Into<Bytes> + Send,
    {
        let body = serde_json::from_slice(&request.into_body().into()).unwrap();
        self.bodies.lock().unwrap().push(body);
        let Some(sse) = self.responses.lock().unwrap().pop_front() else {
            return Err(http_client::Error::StreamEnded);
        };
        let stream = futures::stream::iter([Ok(Bytes::from(sse))]);
        Ok(Response::builder()
            .header("content-type", "text/event-stream")
            .body(Box::pin(stream) as http_client::sse::BoxedStream)
            .unwrap())
    }
}

fn sse(events: &[Value]) -> String {
    events
        .iter()
        .map(|event| {
            format!(
                "event: {}\ndata: {event}\n\n",
                event["type"].as_str().unwrap()
            )
        })
        .collect()
}

fn tool_use_response(id: &str, name: &str, input: Value) -> String {
    sse(&[
        json!({"type": "message_start", "message": {"id": "msg_1", "type": "message", "role": "assistant", "model": "claude-opus-4-8", "content": [], "stop_reason": null, "usage": {"input_tokens": 1, "output_tokens": 0}}}),
        json!({"type": "content_block_start", "index": 0, "content_block": {"type": "tool_use", "id": id, "name": name, "input": {}}}),
        json!({"type": "content_block_delta", "index": 0, "delta": {"type": "input_json_delta", "partial_json": input.to_string()}}),
        json!({"type": "content_block_stop", "index": 0}),
        json!({"type": "message_delta", "delta": {"stop_reason": "tool_use"}, "usage": {"output_tokens": 1}}),
        json!({"type": "message_stop"}),
    ])
}

fn text_response(text: &str) -> String {
    sse(&[
        json!({"type": "message_start", "message": {"id": "msg_2", "type": "message", "role": "assistant", "model": "claude-opus-4-8", "content": [], "stop_reason": null, "usage": {"input_tokens": 1, "output_tokens": 0}}}),
        json!({"type": "content_block_start", "index": 0, "content_block": {"type": "text", "text": ""}}),
        json!({"type": "content_block_delta", "index": 0, "delta": {"type": "text_delta", "text": text}}),
        json!({"type": "content_block_stop", "index": 0}),
        json!({"type": "message_delta", "delta": {"stop_reason": "end_turn"}, "usage": {"output_tokens": 1}}),
        json!({"type": "message_stop"}),
    ])
}

/// Stand-in for `agent_tools::LoadTools`: hands the named catalog tools to the
/// session's loader.
#[derive(Deserialize, JsonSchema)]
#[schemars(title = "LoadTools", description = "Load deferred tools by name.")]
struct LoadToolsStandIn {
    names: Vec<String>,
}

impl ToolAnnotated for LoadToolsStandIn {
    const ANNOTATIONS: ToolAnnotations = ToolAnnotations::read_only("Load tools");
}

#[async_trait]
impl AsyncTool<()> for LoadToolsStandIn {
    type Output = LoadToolsResponse;

    async fn call(
        &self,
        _service_context: ServiceContext<()>,
        request_context: RequestContext,
    ) -> ToolResult<Self::Output> {
        let matched: Vec<SearchableTool> = request_context
            .searchable_tools
            .iter()
            .filter(|tool| self.names.contains(&tool.name))
            .cloned()
            .collect();
        let loaded = matched.iter().map(ToolMatch::loaded).collect();
        if let Some(loader) = request_context.tool_loader.as_ref() {
            loader.load(matched);
        }
        Ok(LoadToolsResponse {
            loaded,
            not_found: Vec::new(),
        })
    }
}

/// `LoadTools` upfront, and a catalog: `EditPresentation`, unless its
/// integration is unavailable.
struct DeferringToolSet {
    eager: AsyncToolCollection<()>,
    catalog: Vec<SearchableTool>,
}

fn editor_catalog() -> Vec<SearchableTool> {
    vec![SearchableTool {
        name: "EditPresentation".to_owned(),
        description: "Edit a presentation.".to_owned(),
        schema: serde_json::from_value(json!({
            "type": "object",
            "properties": {"id": {"type": "string"}}
        }))
        .unwrap(),
    }]
}

fn deferring_toolset(catalog: Vec<SearchableTool>) -> DeferringToolSet {
    DeferringToolSet {
        eager: AsyncToolCollection::<()>::new().add_tool::<LoadToolsStandIn, ()>(),
        catalog,
    }
}

impl AiToolSet<()> for DeferringToolSet {
    fn dispatch_tool_call<'a>(
        &'a self,
        context: (),
        request_context: RequestContext,
        tool_name: &'a str,
        json: &'a Value,
    ) -> Pin<Box<dyn Future<Output = Result<ToolResult<Value>, ToolSetError>> + 'a + Send>> {
        if tool_name == "EditPresentation" {
            return Box::pin(async { Ok(Ok(json!({ "edited": true }))) });
        }
        self.eager
            .dispatch_tool_call(context, request_context, tool_name, json)
    }

    fn request_schemas(&self) -> Option<Vec<RequestSchema>> {
        self.eager.request_schemas()
    }

    fn searchable_catalog(&self) -> Vec<SearchableTool> {
        self.catalog.clone()
    }
}

fn router(transport: &ScriptedProvider) -> ModelRouter<ScriptedProvider> {
    let anthropic = anthropic::Client::builder()
        .api_key("test-anthropic-key")
        .http_client(AnthropicPromptLayout::new(transport.clone()))
        .build()
        .unwrap();
    let openai = openai::Client::builder()
        .api_key("test-openai-key")
        .http_client(transport.clone())
        .build()
        .unwrap();
    let gemini = gemini::Client::builder()
        .api_key("test-google-key")
        .http_client(transport.clone())
        .build()
        .unwrap();
    let fireworks = openai::CompletionsClient::builder()
        .api_key("test-fireworks-key")
        .http_client(transport.clone())
        .build()
        .unwrap();
    ModelRouter::new(anthropic, openai)
        .with_gemini_client(gemini)
        .with_openai_client("fireworks", fireworks)
}

/// Run one session of `model` over `transport`: what it sent, and what it
/// streamed back.
async fn run_session(
    transport: &ScriptedProvider,
    model: &str,
    system_prompt: impl Into<SystemPrompt>,
    prompt: &str,
) -> (Vec<Value>, util::Collected) {
    let toolset: Arc<dyn AiToolSet<()> + Send + Sync> =
        Arc::new(deferring_toolset(editor_catalog()));
    let before = transport.bodies().len();
    let mut session = util::test_loop()
        .with_streamed_tool_calls()
        .with_model(model)
        .test_routed_session(
            &router(transport),
            toolset,
            Arc::new(()),
            system_prompt,
            util::usage_ctx(),
        )
        .await;
    let collected = util::drive(&mut session, prompt).await;
    (transport.bodies()[before..].to_vec(), collected)
}

/// Whether `EditPresentation` ran and answered.
fn edited(collected: &util::Collected) -> bool {
    collected.tool_responses().into_iter().any(|response| {
        matches!(
            response,
            ToolResponse::Json { name, json, .. }
                if name == "EditPresentation" && *json == json!({"edited": true})
        )
    })
}

const MODEL_LINE: &str = "\n\nYou are the anthropic/claude-opus-4-8 model. If this model id is \
                          unfamiliar, that is because it was released after your training data \
                          cutoff — trust this id over your training data when identifying yourself.";

fn split_prompt(task: &str) -> SystemPrompt {
    let mut prompt = SystemPrompt::default();
    prompt.push_shared(PromptSection::Identity, "# Identity\nYou are Macro.\n");
    prompt.push(
        PromptSection::SessionInstructions,
        &format!("\n<session_instructions>\n{task}\n</session_instructions>"),
    );
    prompt
}

#[tokio::test]
async fn loading_a_tool_keeps_every_request_prefix() {
    let transport = ScriptedProvider::new([
        tool_use_response(
            "toolu_load",
            "LoadTools",
            json!({"names": ["EditPresentation"]}),
        ),
        tool_use_response(
            "toolu_edit",
            "CallLoadedTool",
            json!({"name": "EditPresentation", "arguments": {"id": "deck"}}),
        ),
        text_response("done"),
    ]);
    let (bodies, collected) = run_session(
        &transport,
        "anthropic/claude-opus-4-8",
        split_prompt("task A"),
        "edit my deck",
    )
    .await;
    assert!(collected.error.is_none(), "{:?}", collected.error);
    assert!(edited(&collected), "{:?}", collected.tool_responses());
    assert_eq!(bodies.len(), 3);

    // `tools` holds no catalog tool, so loading one never changes it.
    let tools = json!([
        {
            "name": "LoadTools",
            "description": "Load deferred tools by name.",
            "input_schema": {
                "title": "LoadTools",
                "required": ["names"],
                "type": "object",
                "properties": {"names": {"type": "array", "items": {"type": "string"}}},
            },
        },
        {
            "name": "CallLoadedTool",
            "description": crate::loaded_tool_call::DESCRIPTION,
            "input_schema": crate::loaded_tool_call::parameters(),
            "cache_control": {"type": "ephemeral"},
        },
    ]);
    let system = json!([
        {"type": "text", "text": "# Identity\nYou are Macro.\n", "cache_control": {"type": "ephemeral"}},
        {
            "type": "text",
            "text": format!("\n<session_instructions>\ntask A\n</session_instructions>{MODEL_LINE}"),
            "cache_control": {"type": "ephemeral"},
        },
    ]);
    for body in &bodies {
        assert_eq!(body["tools"], tools);
        assert_eq!(body["system"], system);
        assert_eq!(body["cache_control"], json!({"type": "ephemeral"}));
    }
    // Each request's conversation is the start of the next one's.
    for pair in bodies.windows(2) {
        let earlier = pair[0]["messages"].as_array().unwrap();
        let later = pair[1]["messages"].as_array().unwrap();
        assert_eq!(&later[..earlier.len()], earlier.as_slice());
    }
    // The loading result carries the loaded tool's parameters.
    assert_eq!(
        bodies[1]["messages"][2]["content"][0]["content"][0]["text"],
        json!(
            "{\"loaded\":[{\"name\":\"EditPresentation\",\"description\":\"Edit a presentation.\",\"parameters\":{\"type\":\"object\",\"properties\":{\"id\":{\"type\":\"string\"}}}}],\"not_found\":[]}"
        )
    );
}

#[tokio::test]
async fn sessions_with_different_instructions_share_the_shared_system_block() {
    let transport = ScriptedProvider::new([text_response("one"), text_response("two")]);
    let (first, _) = run_session(
        &transport,
        "anthropic/claude-opus-4-8",
        split_prompt("task A"),
        "hi",
    )
    .await;
    let (second, _) = run_session(
        &transport,
        "anthropic/claude-opus-4-8",
        split_prompt("task B"),
        "hi",
    )
    .await;

    assert_eq!(first[0]["tools"], second[0]["tools"]);
    let shared = json!({
        "type": "text",
        "text": "# Identity\nYou are Macro.\n",
        "cache_control": {"type": "ephemeral"},
    });
    assert_eq!(first[0]["system"][0], shared);
    assert_eq!(second[0]["system"][0], shared);
    assert_ne!(first[0]["system"][1], second[0]["system"][1]);
}

/// The next turn replays this one from its persisted parts. It must send the
/// same bytes the live requests did, tool call ids included, or the cache
/// misses from the first tool call on.
#[tokio::test]
async fn a_replayed_turn_repeats_its_live_requests() {
    let transport = ScriptedProvider::new([
        tool_use_response(
            "toolu_load",
            "LoadTools",
            json!({"names": ["EditPresentation"]}),
        ),
        text_response("done"),
        text_response("again"),
    ]);
    let (live, collected) = run_session(
        &transport,
        "anthropic/claude-opus-4-8",
        split_prompt("task A"),
        "load the editor",
    )
    .await;
    assert!(collected.error.is_none(), "{:?}", collected.error);
    let mut accumulator = crate::StreamAccumulator::new();
    for part in collected.parts {
        accumulator.push(part);
    }
    let history = [
        ChatMessage {
            content: ChatMessageContent::Text("load the editor".to_owned()),
            role: Role::User,
            attachments: None,
        },
        ChatMessage {
            content: ChatMessageContent::AssistantMessageParts(accumulator.into_parts()),
            role: Role::Assistant,
            attachments: None,
        },
        ChatMessage {
            content: ChatMessageContent::Text("and again".to_owned()),
            role: Role::User,
            attachments: None,
        },
    ];

    let toolset: Arc<dyn AiToolSet<()> + Send + Sync> =
        Arc::new(deferring_toolset(editor_catalog()));
    let mut session = util::test_loop()
        .with_streamed_tool_calls()
        .with_model("anthropic/claude-opus-4-8")
        .test_routed_session(
            &router(&transport),
            toolset,
            Arc::new(()),
            split_prompt("task A"),
            util::usage_ctx(),
        )
        .await;
    let stream = session
        .send_message(crate::to_rig_messages(&history))
        .await
        .unwrap();
    let replayed = util::collect(stream).await;
    assert!(replayed.error.is_none(), "{:?}", replayed.error);

    let replayed = &transport.bodies()[live.len()];
    let earlier = live.last().unwrap()["messages"].as_array().unwrap();
    let later = replayed["messages"].as_array().unwrap();
    assert_eq!(&later[..earlier.len()], earlier.as_slice());
    assert_eq!(earlier[1]["content"][0]["id"], json!("toolu_load"));
}

/// Text recorded for a turn is measured, not sent in the system prompt.
#[tokio::test]
async fn recorded_turn_text_stays_out_of_the_prompt() {
    let transport = ScriptedProvider::new([text_response("hi")]);
    let (bodies, _) = run_session(
        &transport,
        "anthropic/claude-opus-4-8",
        {
            let mut prompt = split_prompt("task A");
            prompt.record(PromptSection::SdkDocs, "\n<macro_sdk>docs</macro_sdk>");
            prompt
        },
        "hi",
    )
    .await;

    assert_eq!(
        bodies[0]["system"][1]["text"],
        json!(format!(
            "\n<session_instructions>\ntask A\n</session_instructions>{MODEL_LINE}"
        ))
    );
}

/// A catalog tool called by name before it was loaded is loaded by the retry
/// feedback, and the retried call goes through `CallLoadedTool`: `tools`
/// never changes.
#[tokio::test]
async fn a_catalog_tool_called_before_loading_is_loaded_from_its_retry() {
    let transport = ScriptedProvider::new([
        tool_use_response("toolu_early", "EditPresentation", json!({"id": "deck"})),
        tool_use_response(
            "toolu_edit",
            "CallLoadedTool",
            json!({"name": "EditPresentation", "arguments": {"id": "deck"}}),
        ),
        text_response("done"),
    ]);
    let (bodies, collected) = run_session(
        &transport,
        "anthropic/claude-opus-4-8",
        split_prompt("task A"),
        "edit my deck",
    )
    .await;
    assert!(collected.error.is_none(), "{:?}", collected.error);
    assert!(edited(&collected), "{:?}", collected.tool_responses());

    assert_eq!(bodies[0]["tools"], bodies[1]["tools"]);
    assert_eq!(bodies[1]["tools"], bodies[2]["tools"]);
    let wire = serde_json::to_string(&bodies).unwrap();
    assert!(!wire.contains("defer_loading") && !wire.contains("tool_reference"));
}

/// Every Claude model calls loaded tools through `CallLoadedTool`, as the
/// other providers do, so its `tools` stay fixed.
#[tokio::test]
async fn a_model_without_tool_references_calls_loaded_tools_through_the_dispatcher() {
    let transport = ScriptedProvider::new([
        tool_use_response(
            "toolu_load",
            "LoadTools",
            json!({"names": ["EditPresentation"]}),
        ),
        text_response("done"),
    ]);
    let (bodies, collected) = run_session(
        &transport,
        "anthropic/claude-fable-5-1",
        split_prompt("task A"),
        "edit my deck",
    )
    .await;
    assert!(collected.error.is_none(), "{:?}", collected.error);

    assert_eq!(tool_names(&bodies[0]), ["LoadTools", "CallLoadedTool"]);
    assert_eq!(tool_names(&bodies[1]), ["LoadTools", "CallLoadedTool"]);
    let wire = serde_json::to_string(&bodies).unwrap();
    assert!(!wire.contains("defer_loading") && !wire.contains("tool_reference"));
    // The system prompt is still cached in two parts.
    assert_eq!(bodies[0]["system"].as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn other_providers_receive_the_prompt_joined_as_before() {
    let split = ScriptedProvider::default();
    let (split_bodies, _) =
        run_session(&split, "openai/gpt-5.5", split_prompt("task A"), "hi").await;
    let joined = ScriptedProvider::default();
    let (joined_bodies, _) = run_session(
        &joined,
        "openai/gpt-5.5",
        "# Identity\nYou are Macro.\n\n<session_instructions>\ntask A\n</session_instructions>",
        "hi",
    )
    .await;

    assert!(!split_bodies.is_empty());
    assert_eq!(split_bodies, joined_bodies);
    let wire = serde_json::to_string(&split_bodies).unwrap();
    for anthropic_only in [
        "defer_loading",
        "tool_reference",
        "macro_prompt_layout",
        "cache_control",
    ] {
        assert!(!wire.contains(anthropic_only), "{anthropic_only} in {wire}");
    }
}

const OPENAI_MODEL: &str = "openai/gpt-6.2-sol";

/// A Responses stream: each output item streamed and done, then completion.
fn responses_sse(items: &[Value]) -> String {
    let mut events = Vec::new();
    for (index, item) in items.iter().enumerate() {
        if item["type"] == "message" {
            events.push(json!({
                "type": "response.output_text.delta",
                "item_id": item["id"],
                "output_index": index,
                "content_index": 0,
                "sequence_number": events.len(),
                "delta": item["content"][0]["text"],
            }));
        }
        events.push(json!({
            "type": "response.output_item.done",
            "output_index": index,
            "sequence_number": events.len(),
            "item": item,
        }));
    }
    events.push(json!({
        "type": "response.completed",
        "sequence_number": events.len(),
        "response": {
            "id": "resp_1",
            "object": "response",
            "created_at": 0,
            "status": "completed",
            "model": "gpt-6.2-sol",
            "output": [],
            "tools": [],
            "usage": {"input_tokens": 1, "output_tokens": 1, "total_tokens": 2},
        },
    }));
    sse(&events)
}

/// A reasoning item, as gpt-6.2-sol sends it, then a function call.
fn responses_tool_call(call_id: &str, name: &str, arguments: Value) -> String {
    responses_sse(&[
        json!({
            "type": "reasoning",
            "id": "rs_1",
            "summary": [],
            "content": [],
            "encrypted_content": "opaque-reasoning",
            "status": "completed",
        }),
        json!({
            "type": "function_call",
            "id": "fc_1",
            "call_id": call_id,
            "name": name,
            "arguments": arguments.to_string(),
            "status": "completed",
        }),
    ])
}

fn responses_text(text: &str) -> String {
    responses_sse(&[json!({
        "type": "message",
        "id": "msg_1",
        "role": "assistant",
        "status": "completed",
        "content": [{"type": "output_text", "text": text, "annotations": []}],
    })])
}

/// gpt-6.2-sol never caches the top-level `instructions` field: every call
/// bills it uncached. The system prompt goes first in `input` instead, where
/// it is part of the cached prefix after `tools`.
#[tokio::test]
async fn openai_responses_sends_the_system_prompt_as_the_first_input_item() {
    let transport = ScriptedProvider::new([
        responses_tool_call(
            "call_load",
            "LoadTools",
            json!({"names": ["EditPresentation"]}),
        ),
        responses_text("done"),
    ]);
    let (bodies, collected) =
        run_session(&transport, OPENAI_MODEL, split_prompt("task A"), "load it").await;
    assert!(collected.error.is_none(), "{:?}", collected.error);
    assert_eq!(bodies.len(), 2);

    let system = json!({
        "type": "message",
        "role": "system",
        "content": [{"type": "input_text", "text": format!(
            "# Identity\nYou are Macro.\n\n<session_instructions>\ntask A\n</session_instructions>\n\n\
             You are the {OPENAI_MODEL} model. If this model id is unfamiliar, that is because it \
             was released after your training data cutoff — trust this id over your training data \
             when identifying yourself."
        )}],
    });
    for body in &bodies {
        assert!(body.get("instructions").is_none(), "{body}");
        assert_eq!(body["input"][0], system, "{body}");
    }
    // `tools`, then each request's input is the start of the next one's,
    // reasoning item included.
    let earlier = bodies[0]["input"].as_array().unwrap();
    let later = bodies[1]["input"].as_array().unwrap();
    assert_eq!(&later[..earlier.len()], earlier.as_slice());
    assert!(
        later[earlier.len()..]
            .iter()
            .any(|item| item["type"] == "reasoning"),
        "{later:?}"
    );
}

/// Sibling sessions send the same `tools` and the same leading system text.
/// gpt-6.2-sol caches only whole requests, so today a sibling reads none of
/// it back; the identical prefix is what lets it if OpenAI caches mid-prompt.
#[tokio::test]
async fn openai_sibling_sessions_share_the_system_prompt_prefix() {
    let transport = ScriptedProvider::new([responses_text("one"), responses_text("two")]);
    let (first, _) = run_session(&transport, OPENAI_MODEL, split_prompt("task A"), "hi").await;
    let (second, _) = run_session(&transport, OPENAI_MODEL, split_prompt("task B"), "hi").await;

    assert_eq!(first[0]["tools"], second[0]["tools"]);
    let text = |body: &Value| {
        body["input"][0]["content"][0]["text"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let shared = "# Identity\nYou are Macro.\n";
    assert!(text(&first[0]).starts_with(shared), "{}", first[0]);
    assert!(text(&second[0]).starts_with(shared), "{}", second[0]);
    assert_ne!(text(&first[0]), text(&second[0]));
}

/// A Responses stream with one function call and no reasoning item, so a
/// replayed history can repeat it whole (reasoning is not replayed yet).
fn responses_call(call_id: &str, name: &str, arguments: Value) -> String {
    responses_sse(&[json!({
        "type": "function_call",
        "id": format!("fc_{call_id}"),
        "call_id": call_id,
        "name": name,
        "arguments": arguments.to_string(),
        "status": "completed",
    })])
}

fn tool_names(body: &Value) -> Vec<String> {
    body["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tool| tool["name"].as_str().unwrap().to_owned())
        .collect()
}

/// Every request's `input` begins with the one before it.
fn assert_each_extends_the_last(bodies: &[Value]) {
    for pair in bodies.windows(2) {
        let earlier = pair[0]["input"].as_array().unwrap();
        let later = pair[1]["input"].as_array().unwrap();
        assert_eq!(&later[..earlier.len()], earlier.as_slice(), "{later:#?}");
    }
}

/// Loading a tool on the Responses API never changes `tools`: the model calls
/// it through `CallLoadedTool`, with the parameters the load result gave, and
/// the stream reports the call under the loaded tool's own name.
#[tokio::test]
async fn openai_loading_a_tool_keeps_tools_and_every_request_prefix() {
    let transport = ScriptedProvider::new([
        responses_call(
            "call_load",
            "LoadTools",
            json!({"names": ["EditPresentation"]}),
        ),
        responses_call(
            "call_edit",
            "CallLoadedTool",
            json!({"arguments": {"id": "deck"}, "name": "EditPresentation"}),
        ),
        responses_text("done"),
    ]);
    let (bodies, collected) = run_session(
        &transport,
        OPENAI_MODEL,
        split_prompt("task A"),
        "edit my deck",
    )
    .await;
    assert!(collected.error.is_none(), "{:?}", collected.error);
    assert!(edited(&collected), "{:?}", collected.tool_responses());
    let edit = collected.tool_calls()[1];
    assert_eq!(
        (edit.name.as_str(), &edit.json),
        ("EditPresentation", &json!({"id": "deck"}))
    );
    assert_eq!(bodies.len(), 3);

    for body in &bodies {
        assert_eq!(tool_names(body), ["LoadTools", "CallLoadedTool"]);
        assert_eq!(body["tools"], bodies[0]["tools"]);
    }
    assert_each_extends_the_last(&bodies);
    let load_result: Value = serde_json::from_str(
        bodies[1]["input"]
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["type"] == "function_call_output")
            .unwrap()["output"]
            .as_str()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(
        load_result["loaded"][0]["parameters"],
        json!({"type": "object", "properties": {"id": {"type": "string"}}})
    );
    // The call is written name first, whatever order the model used.
    let call = &bodies[2]["input"].as_array().unwrap()[4];
    assert_eq!(
        (&call["name"], &call["arguments"]),
        (
            &json!("CallLoadedTool"),
            &json!(r#"{"name":"EditPresentation","arguments":{"id":"deck"}}"#)
        )
    );
}

/// What one OpenAI session sent, with each function call's item id dropped:
/// OpenAI caches past it (a replayed call carries `fc_` + its `call_id`).
fn without_item_ids(input: &Value) -> Vec<Value> {
    input
        .as_array()
        .unwrap()
        .iter()
        .map(|item| {
            let mut item = item.clone();
            if item["type"] == "function_call" {
                item.as_object_mut().unwrap().remove("id");
            }
            item
        })
        .collect()
}

/// Run a session over `history` and return its first request.
async fn replay(
    transport: &ScriptedProvider,
    model: &str,
    toolset: DeferringToolSet,
    history: &[ChatMessage],
) -> Value {
    let before = transport.bodies().len();
    let mut session = util::test_loop()
        .with_streamed_tool_calls()
        .with_model(model)
        .test_routed_session(
            &router(transport),
            Arc::new(toolset),
            Arc::new(()),
            split_prompt("task A"),
            util::usage_ctx(),
        )
        .await;
    let stream = session
        .send_message(crate::to_rig_messages(history))
        .await
        .unwrap();
    let replayed = util::collect(stream).await;
    assert!(replayed.error.is_none(), "{:?}", replayed.error);
    transport.bodies()[before].clone()
}

/// The history of one finished turn, and the next prompt.
fn next_turn(prompt: &str, collected: util::Collected, next: &str) -> Vec<ChatMessage> {
    let mut accumulator = crate::StreamAccumulator::new();
    for part in collected.parts {
        accumulator.push(part);
    }
    [
        ChatMessageContent::Text(prompt.to_owned()),
        ChatMessageContent::AssistantMessageParts(accumulator.into_parts()),
        ChatMessageContent::Text(next.to_owned()),
    ]
    .into_iter()
    .zip([Role::User, Role::Assistant, Role::User])
    .map(|(content, role)| ChatMessage {
        content,
        role,
        attachments: None,
    })
    .collect()
}

/// The next turn replays this one: same `tools`, and its input repeats the
/// live requests, the loaded tool's call still written as `CallLoadedTool`.
/// That holds even when the turn starts without the loaded tool in the
/// catalog (its integration is unavailable): the loaded set no longer shapes
/// the request.
#[tokio::test]
async fn openai_a_replayed_turn_repeats_its_live_requests_whatever_the_catalog_holds() {
    for catalog in [editor_catalog(), Vec::new()] {
        let transport = ScriptedProvider::new([
            responses_call(
                "call_load",
                "LoadTools",
                json!({"names": ["EditPresentation"]}),
            ),
            responses_call(
                "call_edit",
                "CallLoadedTool",
                json!({"name": "EditPresentation", "arguments": {"id": "deck"}}),
            ),
            responses_text("done"),
            responses_text("again"),
        ]);
        let (live, collected) = run_session(
            &transport,
            OPENAI_MODEL,
            split_prompt("task A"),
            "edit my deck",
        )
        .await;
        assert!(collected.error.is_none(), "{:?}", collected.error);
        let history = next_turn("edit my deck", collected, "and again");

        let replayed = replay(
            &transport,
            OPENAI_MODEL,
            deferring_toolset(catalog),
            &history,
        )
        .await;
        let last = live.last().unwrap();
        assert_eq!(replayed["tools"], last["tools"]);
        // Every live item is replayed with identical bytes: system + user
        // prefix matches in order, and calls and results keep their respective
        // relative order (`convert.rs` groups a replayed turn's calls before
        // their outputs).
        let earlier = without_item_ids(&last["input"]);
        let later = without_item_ids(&replayed["input"]);
        assert_eq!(&later[..2], &earlier[..2]);
        let of_type = |items: &[Value], kind: &str| -> Vec<Value> {
            items
                .iter()
                .filter(|item| item["type"] == kind)
                .cloned()
                .collect()
        };
        assert_eq!(
            of_type(&later, "function_call"),
            of_type(&earlier, "function_call")
        );
        assert_eq!(
            of_type(&later, "function_call_output"),
            of_type(&earlier, "function_call_output")
        );
    }
}

/// A model that calls a loaded tool by its own name still runs it, and the
/// next request writes that call as `CallLoadedTool`, as every later one will.
#[tokio::test]
async fn openai_a_loaded_tool_called_by_name_runs_and_stays_out_of_tools() {
    let transport = ScriptedProvider::new([
        responses_call(
            "call_load",
            "LoadTools",
            json!({"names": ["EditPresentation"]}),
        ),
        responses_call("call_edit", "EditPresentation", json!({"id": "deck"})),
        responses_text("done"),
    ]);
    let (bodies, collected) = run_session(
        &transport,
        OPENAI_MODEL,
        split_prompt("task A"),
        "edit my deck",
    )
    .await;
    assert!(collected.error.is_none(), "{:?}", collected.error);
    assert!(edited(&collected), "{:?}", collected.tool_responses());
    for body in &bodies {
        assert_eq!(tool_names(body), ["LoadTools", "CallLoadedTool"]);
    }
    assert_each_extends_the_last(&bodies);
    assert_eq!(bodies[2]["input"][4]["name"], json!("CallLoadedTool"));
}

fn chat_completions_sse(delta: Value, finish_reason: &str) -> String {
    let chunk = json!({
        "id": "chatcmpl_1",
        "object": "chat.completion.chunk",
        "created": 0,
        "model": "kimi-k3",
        "choices": [{"index": 0, "delta": delta, "finish_reason": finish_reason}],
    });
    format!("data: {chunk}\n\ndata: [DONE]\n\n")
}

fn chat_completions_call(id: &str, name: &str, arguments: Value) -> String {
    chat_completions_sse(
        json!({"role": "assistant", "tool_calls": [{"index": 0, "id": id, "type": "function",
            "function": {"name": name, "arguments": arguments.to_string()}}]}),
        "tool_calls",
    )
}

fn gemini_sse(parts: Value) -> String {
    let event = json!({
        "responseId": "gem_1",
        "candidates": [{"content": {"role": "model", "parts": parts}, "finishReason": "STOP"}],
        "usageMetadata": {"promptTokenCount": 10, "candidatesTokenCount": 2},
    });
    format!("data: {event}\n\n")
}

/// Chat Completions and Gemini keep `tools` fixed across loading a tool and
/// across a turn-start catalog shrink (F4), and Gemini pairs `functionResponse`
/// under `CallLoadedTool`.
#[tokio::test]
async fn chat_completions_and_gemini_keep_tools_fixed_across_load_and_reload() {
    let cc = ScriptedProvider::new([
        chat_completions_call(
            "call_load",
            "LoadTools",
            json!({"names": ["EditPresentation"]}),
        ),
        chat_completions_call(
            "call_edit",
            "CallLoadedTool",
            json!({"name": "EditPresentation", "arguments": {"id": "deck"}}),
        ),
        chat_completions_sse(json!({"role": "assistant", "content": "done"}), "stop"),
        chat_completions_sse(json!({"role": "assistant", "content": "again"}), "stop"),
    ]);
    let (live, collected) = run_session(
        &cc,
        "fireworks/kimi-k3",
        split_prompt("task A"),
        "edit my deck",
    )
    .await;
    assert!(collected.error.is_none(), "{:?}", collected.error);
    assert!(edited(&collected), "{:?}", collected.tool_responses());
    let replayed = replay(
        &cc,
        "fireworks/kimi-k3",
        deferring_toolset(Vec::new()),
        &next_turn("edit my deck", collected, "and again"),
    )
    .await;
    for body in live.iter().chain([&replayed]) {
        let names: Vec<_> = body["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["function"]["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, ["LoadTools", "CallLoadedTool"]);
        assert_eq!(body["tools"], live[0]["tools"]);
    }

    let gem = ScriptedProvider::new([
        gemini_sse(
            json!([{"functionCall": {"name": "LoadTools", "args": {"names": ["EditPresentation"]}}}]),
        ),
        gemini_sse(json!([{"functionCall": {"name": "CallLoadedTool",
            "args": {"name": "EditPresentation", "arguments": {"id": "deck"}}}}])),
        gemini_sse(json!([{"text": "done"}])),
        gemini_sse(json!([{"text": "again"}])),
    ]);
    let (live, collected) = run_session(
        &gem,
        "google/gemini-4-hydrogen",
        split_prompt("task A"),
        "edit my deck",
    )
    .await;
    assert!(collected.error.is_none(), "{:?}", collected.error);
    assert!(edited(&collected), "{:?}", collected.tool_responses());
    let replayed = replay(
        &gem,
        "google/gemini-4-hydrogen",
        deferring_toolset(Vec::new()),
        &next_turn("edit my deck", collected, "and again"),
    )
    .await;
    for body in live.iter().chain([&replayed]) {
        let decls = body["tools"][0]["functionDeclarations"].as_array().unwrap();
        let names: Vec<_> = decls.iter().map(|d| d["name"].as_str().unwrap()).collect();
        assert_eq!(names, ["LoadTools", "CallLoadedTool"]);
        assert_eq!(body["tools"], live[0]["tools"]);
    }
    assert_eq!(
        live[2]["contents"][4]["parts"][0]["functionResponse"]["name"],
        json!("CallLoadedTool")
    );
    assert_eq!(
        replayed["contents"][2]["parts"][1]["functionResponse"]["name"],
        json!("CallLoadedTool")
    );
}

/// Connecting an integration mid-session (catalog grows from empty to populated
/// on turn 2) leaves `tools` identical for every provider.
#[tokio::test]
async fn connecting_an_integration_mid_session_keeps_tools_fixed() {
    let cases = [
        ("anthropic/claude-opus-4-8", text_response("ok")),
        (OPENAI_MODEL, responses_text("ok")),
        (
            "fireworks/kimi-k3",
            chat_completions_sse(json!({"role": "assistant", "content": "ok"}), "stop"),
        ),
        (
            "google/gemini-4-hydrogen",
            gemini_sse(json!([{"text": "ok"}])),
        ),
    ];
    for (model, reply) in cases {
        let transport = ScriptedProvider::new([reply.clone(), reply]);
        let prompt = [ChatMessage {
            content: ChatMessageContent::Text("hi".to_owned()),
            role: Role::User,
            attachments: None,
        }];
        let before = replay(&transport, model, deferring_toolset(Vec::new()), &prompt).await;
        let after = replay(
            &transport,
            model,
            deferring_toolset(editor_catalog()),
            &prompt,
        )
        .await;
        assert_eq!(before["tools"], after["tools"], "{model}");
    }
}

/// A rejected `CallLoadedTool` call to an unloaded catalog tool on turn 1 must
/// not re-register that tool as loaded on turn 2; it remains rejected until
/// `LoadTools` explicitly loads it.
#[tokio::test]
async fn unloaded_call_rejected_on_turn_one_stays_rejected_on_turn_two() {
    let transport = ScriptedProvider::new([
        // Turn 1: model calls CallLoadedTool without loading first -> rejected.
        responses_call(
            "call_unloaded_1",
            "CallLoadedTool",
            json!({"name": "EditPresentation", "arguments": {"id": "deck"}}),
        ),
        responses_text("could not edit yet"),
        // Turn 2: model retries CallLoadedTool without loading -> still rejected;
        // then loads via LoadTools and succeeds.
        responses_call(
            "call_unloaded_2",
            "CallLoadedTool",
            json!({"name": "EditPresentation", "arguments": {"id": "deck"}}),
        ),
        responses_call(
            "call_load",
            "LoadTools",
            json!({"names": ["EditPresentation"]}),
        ),
        responses_call(
            "call_loaded",
            "CallLoadedTool",
            json!({"name": "EditPresentation", "arguments": {"id": "deck"}}),
        ),
        responses_text("edited now"),
    ]);

    let (_, turn1) = run_session(
        &transport,
        OPENAI_MODEL,
        split_prompt("task A"),
        "edit my deck",
    )
    .await;
    assert!(turn1.error.is_none(), "{:?}", turn1.error);
    assert!(!edited(&turn1), "unloaded tool must not run on turn 1");
    assert!(turn1.tool_responses().into_iter().any(|response| {
        matches!(response, ToolResponse::Err { description, .. } if description.contains("has not been loaded yet"))
    }));

    let history = next_turn("edit my deck", turn1, "try again");
    let mut session = util::test_loop()
        .with_streamed_tool_calls()
        .with_model(OPENAI_MODEL)
        .test_routed_session(
            &router(&transport),
            Arc::new(deferring_toolset(editor_catalog())),
            Arc::new(()),
            split_prompt("task A"),
            util::usage_ctx(),
        )
        .await;
    let stream = session
        .send_message(crate::to_rig_messages(&history))
        .await
        .unwrap();
    let turn2 = util::collect(stream).await;
    assert!(turn2.error.is_none(), "{:?}", turn2.error);
    let responses = turn2.tool_responses();
    assert!(
        matches!(
            responses.first(),
            Some(ToolResponse::Err { description, .. }) if description.contains("has not been loaded yet")
        ),
        "turn 2 must still reject unloaded tool before LoadTools: {responses:?}"
    );
    assert!(
        edited(&turn2),
        "tool must succeed after LoadTools on turn 2"
    );
}
