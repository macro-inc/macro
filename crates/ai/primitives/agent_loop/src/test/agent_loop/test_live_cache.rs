//! How much of each request a real provider reads back from its prompt cache
//! over a scripted three-turn session that loads tools on demand.
//!
//! Ignored: it calls the provider. Run it with a dev key:
//!
//! ```sh
//! OPENAI_API_KEY=… LIVE_CACHE_MODEL=openai/gpt-6.2-sol \
//!   cargo test -p agent_loop live_cache -- --ignored --nocapture
//! ```
//!
//! `LIVE_CACHE_MODEL` also takes a shared-client `google/…` model (not
//! `gemini-4-neon` or `gemini-4-carbon`, which require the dedicated client),
//! with `GOOGLE_GENERATIVE_AI_API_KEY`; Gemini runs here measure unsigned
//! history replay. It prints one row per model call: the turn, the prompt
//! tokens and the tokens read from the cache.

use super::util;
use crate::model::anthropic_prompt_layout::AnthropicPromptLayout;
use crate::model::router::ModelRouter;
use crate::types::{ChatMessage, ChatMessageContent, Role};
use crate::{ReasoningEffort, StreamAccumulator, SystemPrompt};
use ai_toolset::tool_search::{LoadToolsResponse, SearchToolsResponse, ToolMatch};
use ai_toolset::{
    AsyncTool, AsyncToolCollection, RequestContext, RequestSchema, SearchableTool, ServiceContext,
    ToolAnnotated, ToolAnnotations, ToolResult, ToolSet as AiToolSet, ToolSetError,
};
use async_trait::async_trait;
use bytes::Bytes;
use futures::StreamExt;
use rig_core::http_client::{
    self, HttpClientExt, LazyBody, MultipartForm, Request, Response, StreamingResponse,
};
use rig_core::providers::{anthropic, gemini, openai};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};
use std::pin::Pin;
use std::sync::{Arc, Mutex};

/// Prompt and cached tokens of one model call.
#[derive(Debug, Clone, Copy)]
struct CallUsage {
    prompt: u64,
    cached: u64,
}

/// Forwards to a real client and reads each streamed response's usage.
#[derive(Clone, Debug, Default)]
struct UsageTap {
    inner: http_client::ReqwestClient,
    calls: Arc<Mutex<Vec<CallUsage>>>,
}

/// The usage in one SSE `data:` payload, from an OpenAI Responses
/// `response.completed` event or a Gemini chunk.
fn usage_of(data: &Value) -> Option<CallUsage> {
    if let Some(usage) = data.pointer("/response/usage").filter(|u| !u.is_null()) {
        return Some(CallUsage {
            prompt: usage["input_tokens"].as_u64()?,
            cached: usage["input_tokens_details"]["cached_tokens"]
                .as_u64()
                .unwrap_or(0),
        });
    }
    let usage = data.get("usageMetadata")?;
    Some(CallUsage {
        prompt: usage["promptTokenCount"].as_u64()?,
        cached: usage["cachedContentTokenCount"].as_u64().unwrap_or(0),
    })
}

impl HttpClientExt for UsageTap {
    fn send<T, U>(
        &self,
        request: Request<T>,
    ) -> impl Future<Output = http_client::Result<Response<LazyBody<U>>>> + Send + 'static
    where
        T: Into<Bytes> + Send,
        U: From<Bytes> + Send + 'static,
    {
        self.inner.send(request)
    }

    fn send_multipart<U>(
        &self,
        request: Request<MultipartForm>,
    ) -> impl Future<Output = http_client::Result<Response<LazyBody<U>>>> + Send + 'static
    where
        U: From<Bytes> + Send + 'static,
    {
        self.inner.send_multipart(request)
    }

    async fn send_streaming<T>(&self, request: Request<T>) -> http_client::Result<StreamingResponse>
    where
        T: Into<Bytes> + Send,
    {
        let response = self.inner.send_streaming(request).await?;
        let (parts, body) = response.into_parts();
        let calls = self.calls.clone();
        let mut buffered = String::new();
        let mut last: Option<CallUsage> = None;
        let body = body.map(move |chunk| {
            if let Ok(bytes) = &chunk {
                buffered.push_str(&String::from_utf8_lossy(bytes));
                while let Some(end) = buffered.find('\n') {
                    let line: String = buffered.drain(..=end).collect();
                    if let Some(data) = line.trim().strip_prefix("data:")
                        && let Ok(data) = serde_json::from_str::<Value>(data.trim())
                        && let Some(usage) = usage_of(&data)
                    {
                        // Gemini repeats usage on every chunk; the last counts.
                        let mut calls = calls.lock().unwrap();
                        if last.is_some() && data.get("usageMetadata").is_some() {
                            calls.pop();
                        }
                        calls.push(usage);
                        last = Some(usage);
                    }
                }
            }
            chunk
        });
        Ok(Response::from_parts(
            parts,
            Box::pin(body) as http_client::sse::BoxedStream,
        ))
    }
}

/// A large integration's catalog, loaded on demand.
fn catalog() -> Vec<SearchableTool> {
    let tool = |name: &str, description: &str, properties: Value, required: Value| SearchableTool {
        name: format!("mcp__analytics__{name}"),
        description: description.to_owned(),
        schema: serde_json::from_value(json!({
            "type": "object",
            "properties": properties,
            "required": required,
        }))
        .unwrap(),
    };
    let page = json!({
        "limit": {"type": "integer", "description": "Most rows to return, 1 to 500."},
        "offset": {"type": "integer", "description": "Rows to skip before the first returned."},
    });
    let with_page = |mut properties: Value| {
        properties
            .as_object_mut()
            .unwrap()
            .extend(page.as_object().unwrap().clone());
        properties
    };
    vec![
        tool(
            "query_insight",
            "Run a saved analytics insight and return its rows. Rows are grouped by the \
             insight's breakdown and ordered by its first series.",
            with_page(json!({
                "insight_id": {"type": "string", "description": "Short id of the insight."},
                "date_from": {"type": "string", "description": "ISO date the range starts on."},
                "date_to": {"type": "string", "description": "ISO date the range ends on; today when absent."},
            })),
            json!(["insight_id", "date_from"]),
        ),
        tool(
            "list_insights",
            "List saved insights, newest first, with their ids, names and owners.",
            with_page(json!({
                "search": {"type": "string", "description": "Words the insight name contains."},
            })),
            json!([]),
        ),
        tool(
            "get_dashboard",
            "Read a dashboard: its tiles, the insight behind each tile, and its filters.",
            json!({"dashboard_id": {"type": "integer", "description": "Numeric dashboard id."}}),
            json!(["dashboard_id"]),
        ),
        tool(
            "create_annotation",
            "Annotate a date on every chart of the project, e.g. a release.",
            json!({
                "date": {"type": "string", "description": "ISO date to annotate."},
                "content": {"type": "string", "description": "The note shown on charts."},
            }),
            json!(["date", "content"]),
        ),
        tool(
            "list_feature_flags",
            "List feature flags with their keys, rollout percentages and filters.",
            with_page(json!({
                "active": {"type": "boolean", "description": "Only flags that are on."},
            })),
            json!([]),
        ),
        tool(
            "get_person",
            "Read one person's properties and their most recent events.",
            json!({
                "distinct_id": {"type": "string", "description": "The person's distinct id."},
                "events": {"type": "integer", "description": "How many recent events to include."},
            }),
            json!(["distinct_id"]),
        ),
    ]
}

/// Finds catalog tools by keyword and loads the top matches, like
/// `agent_tools::SearchTools`.
#[derive(Deserialize, JsonSchema)]
#[schemars(
    title = "SearchTools",
    description = "Find tools from connected integrations by keyword. The top matches are \
                   loaded, with their parameters: call them on your next step, by exact name \
                   when they are in your tool list and otherwise through `CallLoadedTool`."
)]
struct SearchToolsStandIn {
    query: String,
}

impl ToolAnnotated for SearchToolsStandIn {
    const ANNOTATIONS: ToolAnnotations = ToolAnnotations::read_only("Search tools");
}

#[async_trait]
impl AsyncTool<()> for SearchToolsStandIn {
    type Output = SearchToolsResponse;

    async fn call(
        &self,
        _: ServiceContext<()>,
        request_context: RequestContext,
    ) -> ToolResult<Self::Output> {
        let catalog = &request_context.searchable_tools;
        let matches: Vec<SearchableTool> =
            ai_toolset::tool_search::rank(catalog, &self.query, |t| (&t.name, &t.description))
                .into_iter()
                .take(3)
                .cloned()
                .collect();
        if let Some(loader) = &request_context.tool_loader {
            loader.load(matches.clone());
        }
        Ok(SearchToolsResponse {
            results: matches.iter().map(ToolMatch::loaded).collect(),
            additional_matches: Vec::new(),
            already_available: Vec::new(),
        })
    }
}

/// Loads catalog tools by name, like `agent_tools::LoadTools`.
#[derive(Deserialize, JsonSchema)]
#[schemars(title = "LoadTools", description = "Load tools by exact name.")]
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
        _: ServiceContext<()>,
        request_context: RequestContext,
    ) -> ToolResult<Self::Output> {
        let mut tools = Vec::new();
        let mut not_found = Vec::new();
        for name in &self.names {
            match request_context
                .searchable_tools
                .iter()
                .find(|tool| &tool.name == name)
            {
                Some(tool) => tools.push(tool.clone()),
                None => not_found.push(name.clone()),
            }
        }
        if let Some(loader) = &request_context.tool_loader {
            loader.load(tools.clone());
        }
        Ok(LoadToolsResponse {
            loaded: tools.iter().map(ToolMatch::loaded).collect(),
            not_found,
        })
    }
}

/// The search tools upfront, and a catalog that answers every call with
/// canned rows.
struct AnalyticsToolSet {
    eager: AsyncToolCollection<()>,
    catalog: Vec<SearchableTool>,
}

impl AiToolSet<()> for AnalyticsToolSet {
    fn dispatch_tool_call<'a>(
        &'a self,
        context: (),
        request_context: RequestContext,
        tool_name: &'a str,
        json: &'a Value,
    ) -> Pin<Box<dyn Future<Output = Result<ToolResult<Value>, ToolSetError>> + 'a + Send>> {
        if self.catalog.iter().any(|tool| tool.name == tool_name) {
            let rows = json!({"rows": [
                {"day": "2026-11-01", "signups": 412},
                {"day": "2026-11-02", "signups": 388},
                {"day": "2026-11-03", "signups": 451},
            ], "called_with": json});
            return Box::pin(async move { Ok(Ok(rows)) });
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

/// A system prompt long enough to cache (providers cache from 1,024 tokens).
fn system_prompt() -> SystemPrompt {
    let guide: String = (0..120)
        .map(|n| {
            format!(
                "Guideline {n}: answer with the numbers the tools return, name the tool and \
                 the date range you used, and never invent a row.\n"
            )
        })
        .collect();
    SystemPrompt::from(format!(
        "You are an analytics assistant. Tools for the analytics integration are not in \
         your tool list: find them with SearchTools.\n{guide}"
    ))
}

#[expect(
    clippy::disallowed_methods,
    reason = "a manual test reads the developer's key from its own shell"
)]
fn env(name: &str) -> Option<String> {
    std::env::var(name).ok()
}

fn router(tap: &UsageTap) -> ModelRouter<UsageTap> {
    let anthropic = anthropic::Client::builder()
        .api_key("unused")
        .http_client(AnthropicPromptLayout::new(tap.clone()))
        .build()
        .unwrap();
    let openai = openai::Client::builder()
        .api_key(env("OPENAI_API_KEY").unwrap_or_default())
        .http_client(tap.clone())
        .build()
        .unwrap();
    let mut router = ModelRouter::new(anthropic, openai);
    if let Some(key) = env("GOOGLE_GENERATIVE_AI_API_KEY") {
        router = router.with_gemini_client(
            gemini::Client::builder()
                .api_key(key)
                .http_client(tap.clone())
                .build()
                .unwrap(),
        );
    }
    router
}

#[tokio::test]
#[ignore = "calls a provider with a dev key; see the module docs"]
async fn live_cache_reads_over_a_tool_loading_session() {
    let model = env("LIVE_CACHE_MODEL").unwrap_or_else(|| "openai/gpt-6.2-sol".to_owned());
    assert!(
        !crate::model::gemini::requires_gemini_4_client(&model),
        "{model} requires the dedicated Gemini 4 client, which this shared-client test does not \
         install"
    );
    let tap = UsageTap::default();
    let turns = [
        "Find the analytics tool that runs a saved insight, run insight 'signups7' from \
         2026-11-01, and tell me the busiest day.",
        "Now also list the feature flags that are on, and run insight 'churn3' from \
         2026-11-01. Summarize both in two lines.",
        "Run insight 'signups7' again from 2026-11-02 and compare with before in one line.",
    ];
    let mut history: Vec<ChatMessage> = Vec::new();
    let mut rows: Vec<(usize, CallUsage)> = Vec::new();
    for (turn, prompt) in turns.iter().enumerate() {
        // The third turn starts while one loaded tool's integration is
        // missing from the catalog.
        let mut catalog = catalog();
        if turn == 2 {
            catalog.retain(|tool| !tool.name.ends_with("list_feature_flags"));
        }
        let toolset: Arc<dyn AiToolSet<()> + Send + Sync> = Arc::new(AnalyticsToolSet {
            eager: AsyncToolCollection::<()>::new()
                .add_tool::<SearchToolsStandIn, ()>()
                .add_tool::<LoadToolsStandIn, ()>(),
            catalog,
        });
        history.push(ChatMessage {
            content: ChatMessageContent::Text((*prompt).to_owned()),
            role: Role::User,
            attachments: None,
        });
        let mut session = util::test_loop()
            .with_max_tokens(4000)
            .with_model(&model)
            .with_reasoning_effort(ReasoningEffort::Low)
            .test_routed_session(
                &router(&tap),
                toolset,
                Arc::new(()),
                system_prompt(),
                util::usage_ctx(),
            )
            .await;
        let before = tap.calls.lock().unwrap().len();
        let stream = session
            .send_message(crate::to_rig_messages(&history))
            .await
            .unwrap();
        let collected = util::collect(stream).await;
        assert!(collected.error.is_none(), "{:?}", collected.error);
        let calls: Vec<String> = collected
            .tool_calls()
            .iter()
            .map(|call| call.name.clone())
            .collect();
        let succeeded = |name: &str| {
            collected.tool_responses().into_iter().any(|response| {
                matches!(response, crate::stream::ToolResponse::Json { name: n, .. } if n == name)
            })
        };
        assert!(
            succeeded("mcp__analytics__query_insight"),
            "turn {} did not succeed calling query_insight: calls={calls:?}, responses={:?}",
            turn + 1,
            collected.tool_responses()
        );
        if turn == 0 {
            assert!(
                succeeded("SearchTools") || succeeded("LoadTools"),
                "turn 1 did not load tools before calling them: {calls:?}"
            );
        }
        eprintln!("turn {}: called {calls:?}", turn + 1);
        let mut accumulator = StreamAccumulator::new();
        for part in collected.parts {
            accumulator.push(part);
        }
        history.push(ChatMessage {
            content: ChatMessageContent::AssistantMessageParts(accumulator.into_parts()),
            role: Role::Assistant,
            attachments: None,
        });
        for usage in &tap.calls.lock().unwrap()[before..] {
            rows.push((turn + 1, *usage));
        }
    }
    eprintln!("model {model}\nturn | prompt | cached | uncached");
    let (mut prompt, mut cached) = (0, 0);
    for (turn, usage) in &rows {
        eprintln!(
            "{turn} | {} | {} | {}",
            usage.prompt,
            usage.cached,
            usage.prompt - usage.cached
        );
        prompt += usage.prompt;
        cached += usage.cached;
    }
    eprintln!("total | {prompt} | {cached} | {}", prompt - cached);
}
