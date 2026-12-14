//! Gemini 4 end to end on the real API, through the path sessions and
//! subagents take: [`AgentLoop::with_gemini_replay`] on the dedicated
//! [`Gemini4Client`] (Neon, Carbon) or the shared client (Hydrogen), streamed,
//! with tool calls, and a second turn that replays the first one's signatures.
//!
//! Ignored: it calls Google with dev keys. `AgentLoop` also needs the
//! Anthropic and OpenAI keys to build its router.
//!
//! ```sh
//! GOOGLE_GEMINI_FRONTIER_API_KEY=… GOOGLE_GENERATIVE_AI_API_KEY=… \
//!   ANTHROPIC_API_KEY=… OPENAI_API_KEY=… \
//!   cargo test -p agent_loop live_gemini_4 -- --ignored --nocapture
//! ```
//!
//! `LIVE_GEMINI_4_MODELS` (comma separated, default Neon, Carbon and Hydrogen)
//! and `LIVE_GEMINI_4_EFFORTS` (default `low`; subagent tiers run Neon at
//! `low`, `medium` and `high`) pick the runs.

use super::util;
use crate::stream::ToolResponse;
use crate::types::{ChatMessage, ChatMessageContent, Role};
use crate::{
    GEMINI_4_CARBON, GEMINI_4_NEON, Gemini4Client, GeminiReplaySession, ReasoningEffort,
    StreamAccumulator,
};
use ai_toolset::{AsyncTool, RequestContext, ServiceContext, ToolResult};
use ai_toolset::{ToolAnnotated, ToolAnnotations};
use async_trait::async_trait;
use schemars::JsonSchema;
use serde::Deserialize;
use std::sync::Arc;

/// Answers a word with a code only the tool knows, so the reply proves the
/// model read each result.
#[derive(Deserialize, JsonSchema)]
#[schemars(
    title = "lookup_code",
    description = "Returns the secret code for a word."
)]
struct LookupCode {
    word: String,
}

impl ToolAnnotated for LookupCode {
    const ANNOTATIONS: ToolAnnotations = ToolAnnotations::read_only("Lookup code");
}

#[async_trait]
impl AsyncTool<()> for LookupCode {
    type Output = serde_json::Value;

    async fn call(&self, _: ServiceContext<()>, _: RequestContext) -> ToolResult<Self::Output> {
        Ok(serde_json::json!({ "code": code(&self.word) }))
    }
}

fn code(word: &str) -> String {
    format!("{}-{}", word.to_uppercase(), word.len() * 7)
}

fn env(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|value| !value.is_empty())
}

/// Runs one turn and returns its reply and the replay state it recorded.
async fn turn(
    model: &str,
    effort: ReasoningEffort,
    client: &Gemini4Client,
    history: &[ChatMessage],
    replay: GeminiReplaySession,
) -> (util::Collected, Option<crate::GeminiReplay>) {
    replay.start(model);
    let dedicated = crate::requires_gemini_4_client(model).then_some(client);
    let agent_loop = util::test_loop()
        .with_max_tokens(8000)
        .with_model(model)
        .with_reasoning_effort(effort)
        .with_genai_telemetry(false)
        .with_streamed_tool_calls()
        .with_gemini_replay(replay.clone(), dedicated)
        .expect("routes on the Gemini client that serves it");
    let mut session = agent_loop
        .session(
            util::single_tool_set::<LookupCode, ()>(),
            Arc::new(()),
            "You are a terse assistant. Use tools when asked.",
            util::usage_ctx(),
        )
        .await;
    let stream = session
        .send_message(crate::to_rig_messages(history))
        .await
        .expect("starts the stream");
    let collected = util::collect(stream).await;
    (collected, replay.complete())
}

fn user(text: &str) -> ChatMessage {
    ChatMessage {
        content: ChatMessageContent::Text(text.to_owned()),
        role: Role::User,
        attachments: None,
    }
}

fn lookups(collected: &util::Collected) -> usize {
    collected
        .tool_responses()
        .into_iter()
        .filter(
            |response| matches!(response, ToolResponse::Json { name, .. } if name == "lookup_code"),
        )
        .count()
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "calls Google with dev keys; see the module docs"]
async fn live_gemini_4_streams_tool_calls_and_replays_signatures() {
    let key = env("GOOGLE_GEMINI_FRONTIER_API_KEY").expect("GOOGLE_GEMINI_FRONTIER_API_KEY");
    let client = Gemini4Client::new(&key, true).expect("Gemini 4 client");
    let models = env("LIVE_GEMINI_4_MODELS")
        .unwrap_or_else(|| format!("{GEMINI_4_NEON},{GEMINI_4_CARBON},google/gemini-4-hydrogen"));
    let efforts = env("LIVE_GEMINI_4_EFFORTS").unwrap_or_else(|| "low".to_owned());
    for model in models.split(',').map(str::trim) {
        for effort in efforts.split(',').map(str::trim) {
            let effort: ReasoningEffort = effort.parse().expect("a reasoning effort");
            let mut history = vec![user(
                "Look up the code for 'alpha', then the code for 'beta', one call at a time. \
                 Then reply with just both codes, separated by a space.",
            )];
            let (first, replay) = turn(
                model,
                effort,
                &client,
                &history,
                GeminiReplaySession::new(Vec::new()),
            )
            .await;
            assert!(
                first.error.is_none(),
                "{model} {effort:?}: {:?}",
                first.error
            );
            assert!(
                lookups(&first) >= 2,
                "{model} {effort:?}: {:?}",
                first.tool_calls()
            );
            let reply = first.content();
            assert!(
                reply.contains(&code("alpha")) && reply.contains(&code("beta")),
                "{model} {effort:?}: {reply}"
            );
            assert!(
                replay.is_some(),
                "{model} {effort:?} recorded no replay state"
            );
            eprintln!("{model} {effort:?} turn 1: {reply}");

            let mut accumulator = StreamAccumulator::new();
            for part in first.parts {
                accumulator.push(part);
            }
            history.push(ChatMessage {
                content: ChatMessageContent::AssistantMessageParts(accumulator.into_parts()),
                role: Role::Assistant,
                attachments: None,
            });
            history.push(user(
                "Now look up 'gamma' and reply with all three codes, separated by spaces.",
            ));
            let (second, _) = turn(
                model,
                effort,
                &client,
                &history,
                GeminiReplaySession::new(vec![replay]),
            )
            .await;
            assert!(
                second.error.is_none(),
                "{model} {effort:?}: {:?}",
                second.error
            );
            assert!(
                lookups(&second) >= 1,
                "{model} {effort:?}: {:?}",
                second.tool_calls()
            );
            let reply = second.content();
            assert!(
                reply.contains(&code("gamma")),
                "{model} {effort:?}: {reply}"
            );
            eprintln!("{model} {effort:?} turn 2: {reply}");
        }
    }
}
