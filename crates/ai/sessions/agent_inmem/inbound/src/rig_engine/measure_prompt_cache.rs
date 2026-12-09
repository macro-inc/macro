//! Measures prompt-cache reads and writes per model call, against the real
//! Anthropic and OpenAI APIs, with Macro's real tools and system prompt
//! routed through the production agent loop. Tool calls other than
//! `LoadTools` answer `ok` without running, so nothing touches a workspace.
//!
//! ```text
//! doppler run --project agent-harness-service --config dev -- \
//!   cargo test -p agent_inmem_inbound measure_prompt_cache -- --ignored --nocapture
//! ```

use super::*;
use ai_toolset::{RequestSchema, SearchableTool, ToolResult, ToolSetError};
use futures::StreamExt as _;
use std::pin::Pin;
use std::sync::Mutex;
use {
    ai_usage_core::AiFeature, ai_usage_core::FinancialFuture, ai_usage_core::TrackedInvocation,
    ai_usage_core::UsageContext, ai_usage_core::UsageTracking,
};
use {
    ai_usage_core::financial::FinalizeInvocation, ai_usage_core::financial::UsageEvidence,
    ai_usage_core::financial::WriteDisposition,
};

const ANTHROPIC_MODEL: &str = "anthropic/claude-sonnet-5-5";
/// Auto's mid model, on the OpenAI Responses API.
const OPENAI_MODEL: &str = "openai/gpt-6.2-sol";

/// Every model call's reported usage, in order.
#[derive(Default)]
struct RecordedUsage(Mutex<Vec<UsageEvidence>>);

impl UsageTracking for RecordedUsage {
    fn begin(&self, _: TrackedInvocation) -> FinancialFuture<'_, WriteDisposition> {
        Box::pin(async { Ok(WriteDisposition::Inserted) })
    }

    fn finalize(
        &self,
        evidence: FinalizeInvocation,
        _: ai_usage_core::CallDiagnostics,
    ) -> FinancialFuture<'_, WriteDisposition> {
        self.0.lock().unwrap().push(evidence.usage);
        Box::pin(async { Ok(WriteDisposition::Inserted) })
    }
}

/// The agent session's tools as production defers them; `LoadTools` loads,
/// every other call answers without running.
struct InertTools(Arc<dyn AiToolSet<InMemToolContext> + Send + Sync>);

impl AiToolSet<()> for InertTools {
    fn dispatch_tool_call<'a>(
        &'a self,
        _: (),
        request_context: ai_toolset::RequestContext,
        tool_name: &'a str,
        json: &'a serde_json::Value,
    ) -> Pin<
        Box<dyn Future<Output = Result<ToolResult<serde_json::Value>, ToolSetError>> + 'a + Send>,
    > {
        Box::pin(async move {
            if tool_name == "LoadTools" {
                let names: Vec<String> =
                    serde_json::from_value(json["names"].clone()).unwrap_or_default();
                let loaded: Vec<SearchableTool> = request_context
                    .searchable_tools
                    .iter()
                    .filter(|tool| names.contains(&tool.name))
                    .cloned()
                    .collect();
                if let Some(loader) = &request_context.tool_loader {
                    loader.load(loaded);
                }
                return Ok(Ok(serde_json::json!({ "loaded": names })));
            }
            Ok(Ok(serde_json::json!({ "ok": true })))
        })
    }

    fn request_schemas(&self) -> Option<Vec<RequestSchema>> {
        self.0.request_schemas()
    }

    fn searchable_catalog(&self) -> Vec<SearchableTool> {
        self.0.searchable_catalog()
    }

    fn searchable_toolset_names(&self) -> Vec<String> {
        self.0.searchable_toolset_names()
    }
}

/// One session's turn: each model call's (input, cache read, cache write).
async fn turn(
    native: &NativeTools,
    model: &str,
    run: &str,
    instructions: &str,
    prompt: &str,
) -> Vec<(u64, u64, u64)> {
    let identity = AgentIdentity {
        bot: bot_id::BotId::TEST_A,
        // Unique per run, so every run starts from a cold cache.
        name: format!("Macro {run}"),
        handle: "macro".to_owned(),
    };
    let system_prompt = system_prompt(
        &native.prompt,
        agent_session_core::model::AgentSessionId::new(),
        ReplyDelivery::Streamed,
        Some(&identity),
        Some(instructions),
        None,
    );
    let messages = vec![agent_loop::types::ChatMessage {
        content: agent_loop::types::ChatMessageContent::Text(prompt.to_owned()),
        role: agent_loop::types::Role::User,
        attachments: None,
    }];
    send(native, model, system_prompt, &messages).await.0
}

/// Sends `messages` as one turn, returning each model call's (input, cache
/// read, cache write) and the parts the turn persists.
async fn send(
    native: &NativeTools,
    model: &str,
    system_prompt: SystemPrompt,
    messages: &[agent_loop::types::ChatMessage],
) -> (
    Vec<(u64, u64, u64)>,
    Vec<agent_loop::types::AssistantMessagePart>,
) {
    let tools: Arc<dyn AiToolSet<InMemToolContext> + Send + Sync> = Arc::new(DeferredToolSet::new(
        native.for_turn(false),
        Arc::clone(&native.deferred),
    ));
    let user = MacroUserIdStr::try_from_email("cache-measure@macro.com").unwrap();
    let usage = UsageContext::new(AiFeature::AgentSession, user);
    let recorded = Arc::new(RecordedUsage::default());
    let metering = agent_loop::MeteringContext::tracking_only(recorded.clone(), usage.clone());
    let parts = metering
        .scope(async {
            let mut session = AgentLoop::new(Arc::new(ai_usage_core::NoOpUsageRecorder))
                .with_model(model)
                .session(
                    Arc::new(InertTools(tools)),
                    Arc::new(()),
                    system_prompt,
                    usage,
                )
                .await;
            let mut stream = session
                .send_message(agent_loop::to_rig_messages(messages))
                .await
                .unwrap();
            let mut accumulator = agent_loop::StreamAccumulator::new();
            while let Some(part) = stream.next().await {
                accumulator.push(part.unwrap());
            }
            accumulator.into_parts()
        })
        .await;
    let calls = recorded
        .0
        .lock()
        .unwrap()
        .iter()
        .map(|evidence| match evidence {
            UsageEvidence::Reported(usage) => {
                (usage.input(), usage.cache_read(), usage.cache_write())
            }
            other => panic!("unreported usage: {other:?}"),
        })
        .collect();
    (calls, parts)
}

fn print(label: &str, calls: &[(u64, u64, u64)]) {
    for (index, (input, read, write)) in calls.iter().enumerate() {
        println!(
            "{label} call {}: input {input}, cache read {read}, cache write {write}",
            index + 1
        );
    }
}

#[tokio::test]
#[ignore = "calls the Anthropic API; run under doppler with --nocapture"]
async fn measure_prompt_cache() {
    measure_sessions(ANTHROPIC_MODEL).await;
}

#[tokio::test]
#[ignore = "calls the OpenAI API; run under doppler with --nocapture"]
async fn measure_openai_prompt_cache() {
    measure_sessions(OPENAI_MODEL).await;
}

/// A session that loads a tool, then two sibling sessions with different
/// instructions.
async fn measure_sessions(model: &str) {
    let native = NativeTools::new();
    let run = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos()
        .to_string();
    let task = |id: &str| {
        format!(
            "You've been assigned the original Macro task linked below. Carry out its requested work.\n\
             <m-document-mention>{{\"documentId\":\"{id}\",\"documentName\":\"Original assigned task\"}}</m-document-mention>"
        )
    };

    let load = turn(
        &native,
        model,
        &format!("{run}-load"),
        &task("01a11170-ddae-7975-8fa5-9cf207fd77a6"),
        "Call LoadTools to load ListReminders. Do not call ListReminders or any other tool. \
         After LoadTools answers, reply with the single word done.",
    )
    .await;
    print("LoadTools run", &load);

    let first = turn(
        &native,
        model,
        &format!("{run}-sessions"),
        &task("01a11170-ddae-7975-8fa5-9cf207fd77a6"),
        "Reply with the single word hi. Do not call any tool.",
    )
    .await;
    let second = turn(
        &native,
        model,
        &format!("{run}-sessions"),
        &task("01a11171-1ca6-7a6b-9594-99b4f2b56c34"),
        "Reply with the single word hi. Do not call any tool.",
    )
    .await;
    print("session 1", &first);
    print("session 2", &second);
}

/// Three turns of one code-mode session, each replaying the persisted
/// history the way production does, with SDK documentation that differs per
/// turn on each request. Turns 2 and 3 should read most of their input from
/// the cache.
#[tokio::test]
#[ignore = "calls the Anthropic API; run under doppler with --nocapture"]
async fn measure_prompt_cache_turns() {
    measure_turns(ANTHROPIC_MODEL).await;
}

#[tokio::test]
#[ignore = "calls the OpenAI API; run under doppler with --nocapture"]
async fn measure_openai_prompt_cache_turns() {
    measure_turns(OPENAI_MODEL).await;
}

async fn measure_turns(model: &str) {
    let native = NativeTools::new();
    let run = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos()
        .to_string();
    let identity = AgentIdentity {
        bot: bot_id::BotId::TEST_A,
        name: format!("Macro {run}-turns"),
        handle: "macro".to_owned(),
    };
    let session_id = agent_session_core::model::AgentSessionId::new();
    let session_docs = agent_inmem_core::turn_docs::SessionDocs::default();
    let prompts = [
        "Call ExecuteCode once with source `export async function main() { return {data: 1}; }`. \
         After it answers, reply with the single word done.",
        "Reply with the single word hi. Do not call any tool.",
        "Reply with the single word bye. Do not call any tool.",
    ];
    // A long first request stands in for the history a real session carries
    // into its later turns.
    let history = "The quarterly plan covers documents, tasks and email threads.\n".repeat(2000);
    let mut messages: Vec<agent_loop::types::ChatMessage> = Vec::new();
    let mut requests: Vec<String> = Vec::new();
    for (index, prompt) in prompts.iter().enumerate() {
        let prompt = if index == 0 {
            format!("{history}{prompt}")
        } else {
            (*prompt).to_owned()
        };
        // Stands in for `select_documentation`, which picks different SDK
        // references for each request.
        let sdk_docs = agent_code_mode_core::SelectedDocumentation {
            catalog: None,
            entities: vec![format!(
                "Turn {index} reference.\n{}",
                "documents.search(query) returns an async iterator of documents.\n"
                    .repeat(60 * (index + 1))
            )],
        };
        let system_prompt = system_prompt(
            &native.prompt,
            session_id,
            ReplyDelivery::Streamed,
            Some(&identity),
            None,
            None,
        );
        requests.push(prompt.clone());
        messages.push(agent_loop::types::ChatMessage {
            content: agent_loop::types::ChatMessageContent::Text(prompt),
            role: agent_loop::types::Role::User,
            attachments: None,
        });
        let received = session_docs.add(session_id, &requests, sdk_docs);
        // The model's copy, as each turn rebuilds it from the log.
        let mut model_copy: Vec<agent_loop::types::ChatMessage> = messages
            .iter()
            .map(|message| agent_loop::types::ChatMessage {
                content: message.content.clone(),
                role: message.role,
                attachments: None,
            })
            .collect();
        agent_inmem_core::turn_docs::inject(&mut model_copy, &received);
        let (calls, parts) = send(&native, model, system_prompt, &model_copy).await;
        print(&format!("turn {}", index + 1), &calls);
        if index > 0 {
            let (input, read, write) = calls[0];
            println!(
                "turn {} first call: {}% of input read from cache",
                index + 1,
                read * 100 / (input + read + write)
            );
        }
        messages.push(agent_loop::types::ChatMessage {
            content: agent_loop::types::ChatMessageContent::AssistantMessageParts(parts),
            role: agent_loop::types::Role::Assistant,
            attachments: None,
        });
    }
}
