//! The prompt-cache invariant, per provider adapter: within a session, what
//! a provider caches of request N (its tools, then its system prompt, then its
//! messages, in the order the provider reads them) is a prefix of request
//! N+1. Providers cache a request as a byte prefix, so a request that changes
//! anything before its newest message invalidates the cache from that point
//! onward and bills everything after it at the uncached price.
//!
//! Each case scripts a session over a provider stand-in that records every
//! decoded request body. Sessions route through a real [`ModelRouter`] and
//! replay earlier turns the way the in-memory runtime does, then compare
//! canonicalized decoded JSON items in provider cache order (raw transport
//! formatting such as equivalent JSON string escapes and provider tokenization
//! are outside decoded-JSON inspection; production telemetry observes actual
//! cache outcomes). The only breaks allowed are the [`Reset`]s a case names.
//! Cases that break the invariant today are ignored with the branch that fixes
//! them; a fix un-ignores its cases.

use super::test_prompt_cache::LoadToolsStandIn;
use super::util::{self, ScriptedProvider};
use crate::model::anthropic_prompt_layout::AnthropicPromptLayout;
use crate::model::metering::WireProtocol;
use crate::model::metering_http::MeteredHttpClient;
use crate::model::router::ModelRouter;
use crate::types::{AssistantMessagePart, ChatMessage, ChatMessageContent, Role};
use crate::{
    GeminiReplay, GeminiReplaySession, ModelSpeed, PromptSection, ReasoningEffort, Session,
    SystemPrompt, ToolResultLimit,
};
use ai_toolset::tool_search::{SearchToolsResponse, ToolMatch};
use ai_toolset::{
    AsyncTool, AsyncToolCollection, RequestContext, RequestSchema, SearchableTool, ServiceContext,
    ToolAnnotated, ToolAnnotations, ToolResult, ToolSet as AiToolSet, ToolSetError,
};
use async_trait::async_trait;
use rig_core::providers::{anthropic, gemini, openai};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};
use std::pin::Pin;
use std::sync::Arc;

/// The provider adapters, one per wire protocol.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Provider {
    Anthropic,
    Responses,
    ChatCompletions,
    Gemini,
}

impl Provider {
    /// The model a session starts on, and the one a model switch moves to.
    fn models(self) -> (&'static str, &'static str) {
        match self {
            Provider::Anthropic => ("anthropic/claude-sonnet-5-5", "anthropic/claude-opus-5-5"),
            Provider::Responses => ("openai/gpt-6.2-sol", "openai/gpt-6-astra"),
            Provider::ChatCompletions => ("fireworks/kimi-k3", "fireworks/glm-5"),
            Provider::Gemini => ("google/gemini-4-hydrogen", "google/gemini-3.8-flash"),
        }
    }
}

mod wire;

use wire::{CachedRequest, Reply, render};

/// A break in the prefix a case expects, named by what causes it.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Reset {
    /// A different model has a cache of its own.
    ModelSwitch,
    /// So does each reasoning effort.
    EffortSwitch,
    /// And each OpenAI service tier.
    TierSwitch,
    /// A summary replaces the conversation; tools and system prompt stay.
    Compaction,
}

/// Stand-in for `agent_tools::SearchTools`: loads every catalog tool whose
/// name or description mentions the query, as the real one auto-loads its
/// top matches.
#[derive(Deserialize, JsonSchema)]
#[schemars(title = "SearchTools", description = "Search deferred tools.")]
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
        _service_context: ServiceContext<()>,
        request_context: RequestContext,
    ) -> ToolResult<Self::Output> {
        let query = self.query.to_lowercase();
        let matched: Vec<SearchableTool> = request_context
            .searchable_tools
            .iter()
            .filter(|tool| {
                tool.name.to_lowercase().contains(&query)
                    || tool.description.to_lowercase().contains(&query)
            })
            .cloned()
            .collect();
        let results = matched.iter().map(ToolMatch::of).collect();
        if let Some(loader) = request_context.tool_loader.as_ref() {
            loader.load(matched);
        }
        Ok(SearchToolsResponse {
            results,
            additional_matches: Vec::new(),
            already_available: Vec::new(),
        })
    }
}

/// An eager tool that echoes the name it was asked about.
#[derive(Deserialize, JsonSchema)]
#[schemars(title = "Lookup", description = "Look up a named item.")]
struct Lookup {
    name: String,
}

impl ToolAnnotated for Lookup {
    const ANNOTATIONS: ToolAnnotations = ToolAnnotations::read_only("Lookup");
}

#[async_trait]
impl AsyncTool<()> for Lookup {
    type Output = String;

    async fn call(&self, _: ServiceContext<()>, _: RequestContext) -> ToolResult<Self::Output> {
        Ok(format!("found {}", self.name))
    }
}

/// `Lookup`, `SearchTools` and `LoadTools` upfront; the catalog behind them,
/// with one more tool per connected integration.
struct SessionTools {
    eager: AsyncToolCollection<()>,
    integrations: Vec<String>,
}

impl SessionTools {
    fn new(integrations: Vec<String>) -> Self {
        Self {
            eager: AsyncToolCollection::<()>::new()
                .add_tool::<Lookup, ()>()
                .add_tool::<SearchToolsStandIn, ()>()
                .add_tool::<LoadToolsStandIn, ()>(),
            integrations,
        }
    }
}

fn catalog_tool(name: &str, description: &str) -> SearchableTool {
    SearchableTool {
        name: name.to_owned(),
        description: description.to_owned(),
        schema: serde_json::from_value(json!({
            "type": "object",
            "properties": {"id": {"type": "string"}}
        }))
        .unwrap(),
    }
}

impl AiToolSet<()> for SessionTools {
    fn dispatch_tool_call<'a>(
        &'a self,
        context: (),
        request_context: RequestContext,
        tool_name: &'a str,
        json: &'a Value,
    ) -> Pin<Box<dyn Future<Output = Result<ToolResult<Value>, ToolSetError>> + 'a + Send>> {
        if self
            .searchable_catalog()
            .iter()
            .any(|tool| tool.name == tool_name)
        {
            return Box::pin(async { Ok(Ok(json!({ "ok": true }))) });
        }
        self.eager
            .dispatch_tool_call(context, request_context, tool_name, json)
    }

    fn request_schemas(&self) -> Option<Vec<RequestSchema>> {
        self.eager.request_schemas()
    }

    fn searchable_catalog(&self) -> Vec<SearchableTool> {
        let mut catalog = vec![
            catalog_tool("EditPresentation", "Edit a presentation."),
            catalog_tool("QueryCrm", "Query the CRM."),
        ];
        for integration in &self.integrations {
            catalog.push(catalog_tool(
                &format!("{integration}Query"),
                &format!("Query {integration}."),
            ));
        }
        catalog
    }

    fn searchable_toolset_names(&self) -> Vec<String> {
        self.integrations.clone()
    }
}

const COMPACTION_NOTICE: &str =
    "The earlier conversation was summarized to keep it within your context.";
const COMPACTION_SUMMARY: &str = "The user looked up a.";

/// A scripted session: each turn opens a fresh agent-loop session over the
/// replayed history, as the in-memory runtime does, and every request any
/// turn sends is kept for [`Conversation::assert_prefix_kept`].
struct Conversation {
    provider: Provider,
    transport: ScriptedProvider,
    responses: usize,
    model: &'static str,
    effort: ReasoningEffort,
    speed: ModelSpeed,
    memory: &'static str,
    integrations: Vec<String>,
    history: Vec<ChatMessage>,
    /// Gemini's saved signatures, one entry per earlier prompt.
    gemini_saved: Vec<Option<GeminiReplay>>,
    /// Cuts long results, live and replayed, as the runtime does.
    tool_results: ToolResultLimit,
    requests: Vec<CachedRequest>,
    /// The resets the case expects, by the index of the request they precede.
    resets: Vec<(usize, Reset)>,
}

impl Conversation {
    fn new(provider: Provider) -> Self {
        Self {
            provider,
            transport: ScriptedProvider::default(),
            responses: 0,
            model: provider.models().0,
            effort: ReasoningEffort::Default,
            speed: ModelSpeed::Standard,
            memory: "Prefers short answers.",
            integrations: Vec::new(),
            history: Vec::new(),
            gemini_saved: Vec::new(),
            tool_results: ToolResultLimit::default(),
            requests: Vec::new(),
            resets: Vec::new(),
        }
    }

    /// The next request starts over for `reset`.
    fn expect(&mut self, reset: Reset) {
        self.resets.push((self.requests.len(), reset));
    }

    fn system_prompt(&self) -> SystemPrompt {
        let mut prompt = SystemPrompt::default();
        prompt.push_shared(PromptSection::Identity, "# Identity\nYou are Macro.\n");
        prompt.push(
            PromptSection::SessionInstructions,
            "\n<session_instructions>\nHelp with decks.\n</session_instructions>",
        );
        prompt.push(
            PromptSection::Memory,
            &format!("\n<user_memory>\n{}\n</user_memory>", self.memory),
        );
        prompt
    }

    /// Run one turn: `prompt`, answered by `replies` in order.
    async fn turn(&mut self, prompt: &str, replies: Vec<Reply>) {
        let scripted = replies.len();
        let rendered: Vec<String> = replies
            .iter()
            .map(|reply| {
                self.responses += 1;
                render(self.provider, self.responses, reply)
            })
            .collect();
        self.transport.script(rendered);
        let sent_before = self.transport.requests().len();

        let mut agent_loop = util::test_loop()
            .with_streamed_tool_calls()
            .with_model(self.model)
            .with_reasoning_effort(self.effort)
            .with_speed(self.speed)
            .unwrap()
            .with_tool_result_limit(self.tool_results.clone());
        let toolset: Arc<dyn AiToolSet<()> + Send + Sync> =
            Arc::new(SessionTools::new(self.integrations.clone()));
        let gemini_replay = (self.provider == Provider::Gemini).then(|| {
            let replay = GeminiReplaySession::new(self.gemini_saved.clone());
            replay.start(self.model);
            replay
        });
        let mut session: Session = match &gemini_replay {
            Some(replay) => {
                agent_loop = agent_loop.test_with_gemini_replay(replay.clone());
                agent_loop
                    .test_routed_session(
                        &gemini_router(&self.transport, replay.clone()),
                        toolset,
                        Arc::new(()),
                        self.system_prompt(),
                        util::usage_ctx(),
                    )
                    .await
            }
            None => {
                agent_loop
                    .test_routed_session(
                        &router(&self.transport),
                        toolset,
                        Arc::new(()),
                        self.system_prompt(),
                        util::usage_ctx(),
                    )
                    .await
            }
        };

        self.history.push(ChatMessage {
            content: ChatMessageContent::Text(prompt.to_owned()),
            role: Role::User,
            attachments: None,
        });
        let stream = session
            .send_message(crate::to_rig_messages_limited(
                &self.history,
                &self.tool_results,
            ))
            .await
            .unwrap();
        let collected = util::collect(stream).await;
        assert!(collected.error.is_none(), "{:?}", collected.error);
        assert_eq!(self.transport.unanswered(), 0, "the turn ended early");
        let requests = self.transport.requests();
        assert_eq!(requests.len() - sent_before, scripted);
        for (path, body) in &requests[sent_before..] {
            self.requests
                .push(CachedRequest::of(self.provider, path, body));
        }

        // Persist the turn as the runtime does: the prompt, then the
        // assistant's parts, split into Gemini's signed rounds when there
        // are signatures to replay.
        let mut accumulator = crate::StreamAccumulator::new();
        for part in collected.parts {
            accumulator.push(part);
        }
        let parts = accumulator.into_parts();
        let saved = gemini_replay.and_then(|replay| replay.complete());
        let rounds = saved
            .as_ref()
            .and_then(|saved| saved.assistant_rounds(&parts));
        match rounds {
            Some(rounds) => {
                self.history.extend(rounds.into_iter().map(assistant));
                self.gemini_saved.push(saved);
            }
            None => {
                self.history.push(assistant(parts));
                self.gemini_saved.push(None);
            }
        }
    }

    /// Replace the conversation so far with a summary of it.
    fn compact(&mut self) {
        self.history = vec![
            ChatMessage {
                content: ChatMessageContent::Text(COMPACTION_NOTICE.to_owned()),
                role: Role::User,
                attachments: None,
            },
            assistant(vec![AssistantMessagePart::Text {
                text: COMPACTION_SUMMARY.to_owned(),
            }]),
        ];
        self.gemini_saved = vec![None];
        self.expect(Reset::Compaction);
    }

    /// Every request extends the one before it, except where the case expects
    /// a reset, and each expected reset is real.
    fn assert_prefix_kept(&self) {
        let mut seen = std::collections::HashSet::new();
        for (position, reset) in &self.resets {
            assert!(
                *position > 0 && *position < self.requests.len(),
                "{reset:?} expected at invalid request index {position} (must be in 1..{})",
                self.requests.len()
            );
            assert!(
                seen.insert(*position),
                "duplicate reset declared at request index {position} ({reset:?})"
            );
        }
        for (index, pair) in self.requests.windows(2).enumerate() {
            let (earlier, later) = (&pair[0], &pair[1]);
            let at = index + 1;
            let context = format!("{:?}, request {index} → {at}", self.provider);
            let reset = self
                .resets
                .iter()
                .find(|(position, _)| *position == at)
                .map(|(_, reset)| *reset);
            match reset {
                Some(Reset::ModelSwitch) => {
                    assert_ne!(
                        earlier.model_setting(),
                        later.model_setting(),
                        "{context}: expected a ModelSwitch, but the wire model did not change"
                    );
                }
                Some(Reset::EffortSwitch) => {
                    assert_ne!(
                        earlier.effort_setting(),
                        later.effort_setting(),
                        "{context}: expected an EffortSwitch, but the wire effort setting did not change"
                    );
                    assert_eq!(
                        earlier.settings_without_effort(),
                        later.settings_without_effort(),
                        "{context}: EffortSwitch changed an unrelated request setting"
                    );
                }
                Some(Reset::TierSwitch) => {
                    assert_ne!(
                        earlier.tier_setting(),
                        later.tier_setting(),
                        "{context}: expected a TierSwitch, but the wire tier setting did not change"
                    );
                    assert_eq!(
                        earlier.settings_without_tier(),
                        later.settings_without_tier(),
                        "{context}: TierSwitch changed an unrelated request setting"
                    );
                }
                Some(Reset::Compaction) => {
                    assert_eq!(earlier.settings, later.settings, "{context}");
                    assert_eq!(
                        earlier.standing(),
                        later.standing(),
                        "{context}: compaction may rewrite only the conversation"
                    );
                    assert_ne!(
                        earlier.conversation(),
                        later.conversation(),
                        "{context}: expected compaction to rewrite the conversation on the wire"
                    );
                    assert!(
                        !later.conversation().starts_with(earlier.conversation()),
                        "{context}: compaction must replace earlier conversation rather than append"
                    );
                    assert_eq!(
                        later.conversation_entry(0),
                        Some(("user".to_owned(), COMPACTION_NOTICE.to_owned())),
                        "{context}: compacted user notice missing or wrong role on the wire"
                    );
                    let assistant_role = match self.provider {
                        Provider::Gemini => "model",
                        _ => "assistant",
                    };
                    assert_eq!(
                        later.conversation_entry(1),
                        Some((assistant_role.to_owned(), COMPACTION_SUMMARY.to_owned())),
                        "{context}: compacted assistant summary missing or wrong role on the wire"
                    );
                }
                None => {
                    assert_eq!(
                        earlier.settings, later.settings,
                        "{context}: a setting that picks the cache changed"
                    );
                    assert_extends(&context, earlier, later);
                }
            }
        }
    }
}

fn assistant(parts: Vec<AssistantMessagePart>) -> ChatMessage {
    ChatMessage {
        content: ChatMessageContent::AssistantMessageParts(parts),
        role: Role::Assistant,
        attachments: None,
    }
}

/// `later` starts with every canonicalized item of `earlier`, in order.
fn assert_extends(context: &str, earlier: &CachedRequest, later: &CachedRequest) {
    for (index, (label, value)) in earlier.items.iter().enumerate() {
        let Some((later_label, later_value)) = later.items.get(index) else {
            panic!("{context}: the cached prefix lost {label} and everything after it");
        };
        assert!(
            label == later_label && value == later_value,
            "{context}: the cached prefix changed at {label}\n  was {label}: {value}\n  now {later_label}: {later_value}"
        );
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
    let fireworks = openai::CompletionsClient::builder()
        .api_key("test-fireworks-key")
        .base_url("https://fireworks.test/v1")
        .http_client(transport.clone())
        .build()
        .unwrap();
    ModelRouter::new(anthropic, openai).with_openai_client("fireworks", fireworks)
}

/// Gemini signatures replay below rig, in the metered transport, so Gemini
/// runs on it as in production.
fn gemini_router(
    transport: &ScriptedProvider,
    replay: GeminiReplaySession,
) -> ModelRouter<MeteredHttpClient<ScriptedProvider>> {
    let metered =
        |provider: &str, protocol| MeteredHttpClient::new(transport.clone(), provider, protocol);
    let anthropic = anthropic::Client::builder()
        .api_key("test-anthropic-key")
        .http_client(AnthropicPromptLayout::new(metered(
            "anthropic",
            WireProtocol::Anthropic,
        )))
        .build()
        .unwrap();
    let openai = openai::Client::builder()
        .api_key("test-openai-key")
        .http_client(metered("openai", WireProtocol::Responses))
        .build()
        .unwrap();
    let gemini = gemini::Client::builder()
        .api_key("test-google-key")
        .base_url(service_urls::GoogleGenerativeAiApiUrl::dev().as_str())
        .http_client(metered("google", WireProtocol::Gemini).with_gemini_replay(replay))
        .build()
        .unwrap();
    ModelRouter::new(anthropic, openai).with_gemini_client(gemini)
}

fn lookup(id: &'static str, name: &str) -> (&'static str, &'static str, Value) {
    (id, "Lookup", json!({"name": name}))
}

// Scenarios. Each runs one session on `provider` and checks the invariant.

async fn multi_call_turn(provider: Provider) {
    let mut conversation = Conversation::new(provider);
    conversation
        .turn(
            "look up a, then b",
            vec![
                Reply::Calls(vec![lookup("call_a", "a")]),
                Reply::Calls(vec![lookup("call_b", "b")]),
                Reply::Text("Both found."),
            ],
        )
        .await;
    conversation.assert_prefix_kept();
}

async fn parallel_tool_calls(provider: Provider) {
    let mut conversation = Conversation::new(provider);
    conversation
        .turn(
            "look up a and b",
            vec![
                Reply::Calls(vec![lookup("call_a", "a"), lookup("call_b", "b")]),
                Reply::Calls(vec![lookup("call_c", "c")]),
                Reply::Text("All found."),
            ],
        )
        .await;
    conversation.assert_prefix_kept();
}

/// The turn that loads tools, as `SearchTools` and `LoadTools` both do.
fn loading_replies() -> Vec<Reply> {
    vec![
        Reply::Calls(vec![(
            "call_search",
            "SearchTools",
            json!({"query": "presentation"}),
        )]),
        Reply::Calls(vec![(
            "call_load",
            "LoadTools",
            json!({"names": ["QueryCrm"]}),
        )]),
        Reply::Calls(vec![(
            "call_edit",
            "EditPresentation",
            json!({"id": "deck"}),
        )]),
        Reply::Text("Edited."),
    ]
}

async fn tools_loaded_mid_turn(provider: Provider) {
    let mut conversation = Conversation::new(provider);
    conversation
        .turn("edit my deck and check the crm", loading_replies())
        .await;
    conversation.assert_prefix_kept();
}

async fn second_turn(provider: Provider) {
    let mut conversation = Conversation::new(provider);
    conversation
        .turn(
            "look up a",
            vec![
                Reply::Calls(vec![lookup("call_a", "a")]),
                Reply::Text("Found a."),
            ],
        )
        .await;
    conversation
        .turn(
            "and b",
            vec![
                Reply::Calls(vec![lookup("call_b", "b")]),
                Reply::Text("Found b."),
            ],
        )
        .await;
    conversation.assert_prefix_kept();
}

/// The next turn reloads what the last one loaded: `tools` must come back
/// as the last request sent them.
async fn second_turn_after_tools_loaded(provider: Provider) {
    let mut conversation = Conversation::new(provider);
    conversation
        .turn("edit my deck and check the crm", loading_replies())
        .await;
    conversation
        .turn(
            "edit it again",
            vec![
                Reply::Calls(vec![(
                    "call_again",
                    "EditPresentation",
                    json!({"id": "deck"}),
                )]),
                Reply::Text("Edited again."),
            ],
        )
        .await;
    conversation.assert_prefix_kept();
}

async fn integration_connected_between_turns(provider: Provider) {
    let mut conversation = Conversation::new(provider);
    conversation.turn("hi", vec![Reply::Text("Hello.")]).await;
    conversation.integrations.push("PostHog".to_owned());
    conversation
        .turn("what can posthog do?", vec![Reply::Text("Analytics.")])
        .await;
    conversation.assert_prefix_kept();
}

async fn memory_changed_between_turns(provider: Provider) {
    let mut conversation = Conversation::new(provider);
    conversation.turn("hi", vec![Reply::Text("Hello.")]).await;
    conversation.memory = "Prefers long answers.";
    conversation
        .turn("remember that", vec![Reply::Text("Noted.")])
        .await;
    conversation.assert_prefix_kept();
}

async fn model_switched_between_turns(provider: Provider) {
    let mut conversation = Conversation::new(provider);
    conversation.turn("hi", vec![Reply::Text("Hello.")]).await;
    conversation.model = provider.models().1;
    conversation.expect(Reset::ModelSwitch);
    conversation
        .turn(
            "look up a",
            vec![
                Reply::Calls(vec![lookup("call_a", "a")]),
                Reply::Text("Found a."),
            ],
        )
        .await;
    conversation.assert_prefix_kept();
}

async fn effort_switched_between_turns(provider: Provider) {
    let mut conversation = Conversation::new(provider);
    conversation.effort = ReasoningEffort::Low;
    conversation.turn("hi", vec![Reply::Text("Hello.")]).await;
    conversation.effort = ReasoningEffort::High;
    conversation.expect(Reset::EffortSwitch);
    conversation
        .turn(
            "look up a",
            vec![
                Reply::Calls(vec![lookup("call_a", "a")]),
                Reply::Text("Found a."),
            ],
        )
        .await;
    conversation.assert_prefix_kept();
}

async fn tier_switched_between_turns(provider: Provider) {
    let mut conversation = Conversation::new(provider);
    conversation.speed = ModelSpeed::Ultrafast;
    conversation.turn("hi", vec![Reply::Text("Hello.")]).await;
    conversation.speed = ModelSpeed::Standard;
    conversation.expect(Reset::TierSwitch);
    conversation
        .turn(
            "look up a",
            vec![
                Reply::Calls(vec![lookup("call_a", "a")]),
                Reply::Text("Found a."),
            ],
        )
        .await;
    conversation.assert_prefix_kept();
}

async fn compacted_between_turns(provider: Provider) {
    let mut conversation = Conversation::new(provider);
    conversation
        .turn(
            "look up a",
            vec![
                Reply::Calls(vec![lookup("call_a", "a")]),
                Reply::Text("Found a."),
            ],
        )
        .await;
    conversation.compact();
    conversation
        .turn(
            "and b",
            vec![
                Reply::Calls(vec![lookup("call_b", "b")]),
                Reply::Text("Found b."),
            ],
        )
        .await;
    conversation.assert_prefix_kept();
}

// Anthropic Messages.

#[tokio::test]
async fn anthropic_multi_call_turn() {
    multi_call_turn(Provider::Anthropic).await;
}

#[tokio::test]
async fn anthropic_parallel_tool_calls() {
    parallel_tool_calls(Provider::Anthropic).await;
}

#[tokio::test]
async fn anthropic_tools_loaded_mid_turn() {
    tools_loaded_mid_turn(Provider::Anthropic).await;
}

#[tokio::test]
#[ignore = "fixed by wolf/cache-reasoning-replay: replay drops reasoning and merges tool rounds into one message"]
async fn anthropic_second_turn() {
    second_turn(Provider::Anthropic).await;
}

#[tokio::test]
#[ignore = "fixed by wolf/cache-reasoning-replay: replay drops reasoning and merges tool rounds into one message"]
async fn anthropic_second_turn_after_tools_loaded() {
    second_turn_after_tools_loaded(Provider::Anthropic).await;
}

#[tokio::test]
#[ignore = "fixed by wolf/cache-fixed-tools and wolf/cache-reasoning-replay: the deferred catalog grows in `tools`, and connected_integrations rewrites the system prompt between turns"]
async fn anthropic_integration_connected_between_turns() {
    integration_connected_between_turns(Provider::Anthropic).await;
}

#[tokio::test]
#[ignore = "fixed by wolf/cache-reasoning-replay: the memory section rewrites the system prompt between turns; flip by passing the frozen value and announcing the change in the prompt"]
async fn anthropic_memory_changed_between_turns() {
    memory_changed_between_turns(Provider::Anthropic).await;
}

#[tokio::test]
async fn anthropic_model_switched_between_turns() {
    model_switched_between_turns(Provider::Anthropic).await;
}

#[tokio::test]
async fn anthropic_effort_switched_between_turns() {
    effort_switched_between_turns(Provider::Anthropic).await;
}

#[tokio::test]
async fn anthropic_compacted_between_turns() {
    compacted_between_turns(Provider::Anthropic).await;
}

// OpenAI Responses.

#[tokio::test]
async fn responses_multi_call_turn() {
    multi_call_turn(Provider::Responses).await;
}

#[tokio::test]
async fn responses_parallel_tool_calls() {
    parallel_tool_calls(Provider::Responses).await;
}

#[tokio::test]
#[ignore = "fixed by wolf/cache-fixed-tools: SearchTools/LoadTools register loaded tools into `tools` mid-turn"]
async fn responses_tools_loaded_mid_turn() {
    tools_loaded_mid_turn(Provider::Responses).await;
}

#[tokio::test]
#[ignore = "fixed by wolf/cache-reasoning-replay: replay drops reasoning and merges tool rounds into one message"]
async fn responses_second_turn() {
    second_turn(Provider::Responses).await;
}

#[tokio::test]
#[ignore = "fixed by wolf/cache-fixed-tools: SearchTools/LoadTools register loaded tools into `tools` mid-turn"]
async fn responses_second_turn_after_tools_loaded() {
    second_turn_after_tools_loaded(Provider::Responses).await;
}

#[tokio::test]
#[ignore = "fixed by wolf/cache-reasoning-replay: connected_integrations rewrites the system prompt between turns; flip by passing the frozen value and announcing the change in the prompt"]
async fn responses_integration_connected_between_turns() {
    integration_connected_between_turns(Provider::Responses).await;
}

#[tokio::test]
#[ignore = "fixed by wolf/cache-reasoning-replay: the memory section rewrites the system prompt between turns; flip by passing the frozen value and announcing the change in the prompt"]
async fn responses_memory_changed_between_turns() {
    memory_changed_between_turns(Provider::Responses).await;
}

#[tokio::test]
async fn responses_model_switched_between_turns() {
    model_switched_between_turns(Provider::Responses).await;
}

#[tokio::test]
async fn responses_effort_switched_between_turns() {
    effort_switched_between_turns(Provider::Responses).await;
}

#[tokio::test]
async fn responses_tier_switched_between_turns() {
    tier_switched_between_turns(Provider::Responses).await;
}

#[tokio::test]
async fn responses_compacted_between_turns() {
    compacted_between_turns(Provider::Responses).await;
}

// OpenAI-compatible Chat Completions.

#[tokio::test]
async fn chat_completions_multi_call_turn() {
    multi_call_turn(Provider::ChatCompletions).await;
}

#[tokio::test]
async fn chat_completions_parallel_tool_calls() {
    parallel_tool_calls(Provider::ChatCompletions).await;
}

#[tokio::test]
#[ignore = "fixed by wolf/cache-fixed-tools: SearchTools/LoadTools register loaded tools into `tools` mid-turn"]
async fn chat_completions_tools_loaded_mid_turn() {
    tools_loaded_mid_turn(Provider::ChatCompletions).await;
}

#[tokio::test]
async fn chat_completions_second_turn() {
    second_turn(Provider::ChatCompletions).await;
}

#[tokio::test]
#[ignore = "fixed by wolf/cache-fixed-tools: SearchTools/LoadTools register loaded tools into `tools` mid-turn"]
async fn chat_completions_second_turn_after_tools_loaded() {
    second_turn_after_tools_loaded(Provider::ChatCompletions).await;
}

#[tokio::test]
#[ignore = "fixed by wolf/cache-reasoning-replay: connected_integrations rewrites the system prompt between turns; flip by passing the frozen value and announcing the change in the prompt"]
async fn chat_completions_integration_connected_between_turns() {
    integration_connected_between_turns(Provider::ChatCompletions).await;
}

#[tokio::test]
#[ignore = "fixed by wolf/cache-reasoning-replay: the memory section rewrites the system prompt between turns; flip by passing the frozen value and announcing the change in the prompt"]
async fn chat_completions_memory_changed_between_turns() {
    memory_changed_between_turns(Provider::ChatCompletions).await;
}

#[tokio::test]
async fn chat_completions_model_switched_between_turns() {
    model_switched_between_turns(Provider::ChatCompletions).await;
}

#[tokio::test]
async fn chat_completions_compacted_between_turns() {
    compacted_between_turns(Provider::ChatCompletions).await;
}

// Gemini GenerateContent.

#[tokio::test]
async fn gemini_multi_call_turn() {
    multi_call_turn(Provider::Gemini).await;
}

#[tokio::test]
async fn gemini_parallel_tool_calls() {
    parallel_tool_calls(Provider::Gemini).await;
}

#[tokio::test]
#[ignore = "fixed by wolf/cache-fixed-tools: SearchTools/LoadTools register loaded tools into `tools` mid-turn"]
async fn gemini_tools_loaded_mid_turn() {
    tools_loaded_mid_turn(Provider::Gemini).await;
}

#[tokio::test]
#[ignore = "fixed by wolf/cache-reasoning-replay: a string tool result replays JSON-encoded again (convert.rs), so Gemini reads it quoted where the live turn sent it bare"]
async fn gemini_second_turn() {
    second_turn(Provider::Gemini).await;
}

#[tokio::test]
#[ignore = "fixed by wolf/cache-fixed-tools: SearchTools/LoadTools register loaded tools into `tools` mid-turn"]
async fn gemini_second_turn_after_tools_loaded() {
    second_turn_after_tools_loaded(Provider::Gemini).await;
}

#[tokio::test]
#[ignore = "fixed by wolf/cache-reasoning-replay: connected_integrations rewrites the system prompt between turns; flip by passing the frozen value and announcing the change in the prompt"]
async fn gemini_integration_connected_between_turns() {
    integration_connected_between_turns(Provider::Gemini).await;
}

#[tokio::test]
#[ignore = "fixed by wolf/cache-reasoning-replay: the memory section rewrites the system prompt between turns; flip by passing the frozen value and announcing the change in the prompt"]
async fn gemini_memory_changed_between_turns() {
    memory_changed_between_turns(Provider::Gemini).await;
}

#[tokio::test]
async fn gemini_model_switched_between_turns() {
    model_switched_between_turns(Provider::Gemini).await;
}

#[tokio::test]
async fn gemini_compacted_between_turns() {
    compacted_between_turns(Provider::Gemini).await;
}
