//! Fast-model adapter for inferred trigger classification.

use std::fmt::Write as _;
use std::sync::Arc;

use agent_loop::structured_output::{DynamicSchema, dynamic_structured_completion};
use agent_loop::{Message, PredefinedModel};
use async_trait::async_trait;
use macro_user_id::user_id::MacroUserIdStr;
use serde::Deserialize;
use serde_json::json;

use channel_bots_core::models::TranscriptMessage;
use channel_bots_core::ports::InferredTriggerClassifier;

static SYSTEM_PROMPT: &str = r#"You decide whether the latest message in a channel thread expects a response from Macro, an AI agent participating in the thread. The agent normally only responds when explicitly @-mentioned; your job is to catch messages that are clearly directed at the agent without a mention.

Answer true only when the latest message is addressed to the agent, for example:
- it asks the agent a question or gives it an instruction
- it answers a question the agent just asked, including a short agreement ("yes", "yeah", "please", "go ahead") to an offer to share something with the channel
- it reacts to the agent's last message in a way that invites a reply (a correction, a complaint about the agent's answer, a follow-up)

Answer false when:
- the message is addressed to another person in the thread
- the message is general discussion between people that the agent happens to be able to see
- the message closes the conversation and invites no reply (e.g. "thanks", "got it")
- it is ambiguous who the message is addressed to

When in doubt, answer false: an unwanted agent reply is worse than a missed one."#;

/// [`InferredTriggerClassifier`] backed by a one-shot completion on the fast
/// model.
pub struct FastModelTriggerClassifier {
    model: PredefinedModel,
    recorder: Arc<dyn ai_usage_core::UsageRecorder>,
}

#[derive(Debug, Deserialize)]
struct ClassifierOutput {
    expects_response: bool,
    reason: String,
}

impl FastModelTriggerClassifier {
    /// Create a classifier using the fast agent model.
    pub fn new(recorder: Arc<dyn ai_usage_core::UsageRecorder>) -> Self {
        Self {
            model: PredefinedModel::Fast,
            recorder,
        }
    }
}

fn render_thread(thread: &[TranscriptMessage]) -> String {
    let mut rendered = String::new();
    for message in thread {
        let role = if message.from_agent {
            " (the agent)"
        } else {
            ""
        };
        let _ = writeln!(rendered, "{}{role}: {}", message.sender, message.content);
    }
    rendered
}

#[async_trait]
impl InferredTriggerClassifier for FastModelTriggerClassifier {
    #[tracing::instrument(
        skip(self, requesting_user, thread),
        err,
        fields(
            thread.message_count = thread.len(),
            channel_bot.expects_response = tracing::field::Empty,
        )
    )]
    async fn expects_response(
        &self,
        requesting_user: &MacroUserIdStr<'static>,
        thread: &[TranscriptMessage],
    ) -> anyhow::Result<bool> {
        let prompt = format!(
            "Thread (oldest to newest; the last message is the one to judge):\n\n{}",
            render_thread(thread)
        );
        let schema = DynamicSchema {
            name: "InferredTriggerOutput".to_string(),
            description: Some(
                "Judgement for whether the latest thread message expects an agent response."
                    .to_string(),
            ),
            schema: json!({
                "type": "object",
                "additionalProperties": false,
                "required": ["expects_response", "reason"],
                "properties": {
                    "expects_response": {
                        "type": "boolean",
                        "description": "True only if the latest message is addressed to the agent and expects it to respond."
                    },
                    "reason": {
                        "type": "string",
                        "description": "A concise reason for the judgement."
                    }
                }
            }),
        };

        let value = dynamic_structured_completion(
            self.model,
            SYSTEM_PROMPT,
            vec![Message::user(prompt)],
            schema,
            self.recorder.as_ref(),
            ai_usage_core::UsageContext::new(
                ai_usage_core::AiFeature::ChannelBot,
                requesting_user.clone(),
            ),
        )
        .await?;

        let output: ClassifierOutput = serde_json::from_value(value)?;
        // The outcome is searchable on the span; the model's reason can quote
        // the message, so it stays at debug.
        tracing::Span::current().record("channel_bot.expects_response", output.expects_response);
        tracing::debug!(
            expects_response = output.expects_response,
            reason = %output.reason,
            "inferred trigger classification"
        );
        Ok(output.expects_response)
    }
}

#[cfg(test)]
mod test {
    #[test]
    fn agreeing_to_a_share_offer_expects_a_response() {
        let prompt = super::SYSTEM_PROMPT;
        assert!(prompt.contains("\"yes\""));
        assert!(prompt.contains("share something with the channel"));
        assert!(prompt.contains("\"thanks\""));
    }
}
