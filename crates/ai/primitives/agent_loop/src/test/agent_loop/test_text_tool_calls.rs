//! A model that writes a tool call as reply text is asked again.
//!
//! Gemini can answer with its call written out as text
//! (`call:default_api:ExecuteCode{...}`) and no function call. Ending the turn
//! there runs no tool and shows the reader the call as the answer.

use super::util;
use crate::stream::ToolResponse;
use ai_toolset::{
    AsyncTool, RequestContext, ServiceContext, ToolAnnotated, ToolAnnotations, ToolResult,
};
use async_trait::async_trait;
use rig_core::message::{Message, UserContent};
use rig_core::test_utils::{MockCompletionModel, MockStreamEvent};
use schemars::JsonSchema;
use serde::Deserialize;
use std::sync::Arc;

#[derive(Deserialize, JsonSchema)]
#[schemars(title = "echo_tool", description = "Echoes its input back.")]
struct EchoTool {
    value: String,
}

impl ToolAnnotated for EchoTool {
    const ANNOTATIONS: ToolAnnotations = ToolAnnotations::read_only("Echo");
}

#[async_trait]
impl AsyncTool<()> for EchoTool {
    type Output = serde_json::Value;

    async fn call(
        &self,
        _service_context: ServiceContext<()>,
        _request_context: RequestContext,
    ) -> ToolResult<Self::Output> {
        Ok(serde_json::json!({ "echo": self.value }))
    }
}

/// A reply that writes the call as text, streamed in pieces as Gemini does.
fn text_call_turn() -> Vec<MockStreamEvent> {
    vec![
        MockStreamEvent::text("\n\nca"),
        MockStreamEvent::text("ll:default_api:echo_tool{value:"),
        MockStreamEvent::text("hi}"),
        MockStreamEvent::final_response_with_default_usage(),
    ]
}

fn echo_call_turn() -> Vec<MockStreamEvent> {
    vec![
        MockStreamEvent::tool_call("call-1", "echo_tool", serde_json::json!({ "value": "hi" }))
            .with_call_id("call-1"),
        MockStreamEvent::final_response_with_default_usage(),
    ]
}

fn done_turn() -> Vec<MockStreamEvent> {
    vec![
        MockStreamEvent::text("done"),
        MockStreamEvent::final_response_with_default_usage(),
    ]
}

/// Whether a request told the model it wrote a call as text.
fn carries_feedback(request: &rig_core::completion::CompletionRequest) -> bool {
    let feedback = |message: &Message| {
        match message {
        Message::User { content } => content.iter().any(|part| {
            matches!(part, UserContent::Text(text) if text.text.contains("tool call as text"))
        }),
        _ => false,
    }
    };
    request.chat_history.iter().any(feedback)
}

#[tokio::test]
async fn a_call_written_as_text_is_retried_and_never_shown() {
    let model =
        MockCompletionModel::from_stream_turns([text_call_turn(), echo_call_turn(), done_turn()]);
    let mut session = util::session(
        util::single_tool_set::<EchoTool, ()>(),
        Arc::new(()),
        model.clone(),
    )
    .await;

    let collected = util::drive(&mut session, "echo hi").await;

    assert!(collected.error.is_none(), "{:?}", collected.error);
    assert!(matches!(
        collected.tool_response("call-1"),
        Some(ToolResponse::Json { json, .. }) if json == &serde_json::json!({ "echo": "hi" })
    ));
    // The blank lines before the call reached the reader before the call
    // started; the call itself never did.
    assert_eq!(collected.content(), "\n\ndone");
    let requests = model.requests();
    assert_eq!(requests.len(), 3);
    assert!(carries_feedback(&requests[1]));
}

#[tokio::test]
async fn a_model_that_keeps_writing_calls_as_text_keeps_its_reply() {
    let model = MockCompletionModel::from_stream_turns([
        text_call_turn(),
        text_call_turn(),
        text_call_turn(),
    ]);
    let mut session = util::session(
        util::single_tool_set::<EchoTool, ()>(),
        Arc::new(()),
        model.clone(),
    )
    .await;

    let collected = util::drive(&mut session, "echo hi").await;

    assert!(collected.error.is_none(), "{:?}", collected.error);
    assert!(collected.tool_calls().is_empty());
    assert_eq!(model.requests().len(), 3);
    assert!(
        collected
            .content()
            .ends_with("call:default_api:echo_tool{value:hi}")
    );
}

#[tokio::test]
async fn an_ordinary_reply_is_not_retried() {
    let model = MockCompletionModel::from_stream_turns([done_turn()]);
    let mut session = util::session(
        util::single_tool_set::<EchoTool, ()>(),
        Arc::new(()),
        model.clone(),
    )
    .await;

    let collected = util::drive(&mut session, "hi").await;

    assert!(collected.error.is_none(), "{:?}", collected.error);
    assert_eq!(collected.content(), "done");
    assert_eq!(model.requests().len(), 1);
}

/// A reply rig throws away for calling a tool that does not exist never asks
/// whether it stands; the next reply's call text must still be held back.
#[tokio::test]
async fn a_call_written_as_text_after_an_abandoned_reply_is_never_shown() {
    let abandoned = vec![
        MockStreamEvent::text("Checking"),
        MockStreamEvent::tool_call("call-0", "no_such_tool", serde_json::json!({}))
            .with_call_id("call-0"),
        MockStreamEvent::final_response_with_default_usage(),
    ];
    let model = MockCompletionModel::from_stream_turns([
        abandoned,
        // The call starts the reply, with no blank line to end the line
        // the abandoned reply left open.
        vec![
            MockStreamEvent::text("call:default_api:echo_tool{value:hi}"),
            MockStreamEvent::final_response_with_default_usage(),
        ],
        echo_call_turn(),
        done_turn(),
    ]);
    let mut session = util::session(
        util::single_tool_set::<EchoTool, ()>(),
        Arc::new(()),
        model.clone(),
    )
    .await;

    let collected = util::drive(&mut session, "echo hi").await;

    assert!(collected.error.is_none(), "{:?}", collected.error);
    assert!(collected.tool_response("call-1").is_some());
    assert!(
        !collected.content().contains("call:default_api"),
        "{:?}",
        collected.content()
    );
    assert_eq!(model.requests().len(), 4);
}
