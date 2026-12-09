#![deny(missing_docs)]

//! Agent crate — agentic loop

mod accumulator;
mod agent_loop;
mod assistant_rounds;
mod completion;
mod connected_toolsets;
mod convert;
mod error;
mod hook;
mod loaded_tool_call;
mod model;
mod stream;
/// Structured output via prompted JSON generation.
pub mod structured_output;
mod system_prompt;
mod telemetry;
mod text_tool_call;
mod tool_adapter;
mod tool_media;
mod tool_result_limit;

#[cfg(test)]
mod test;
pub mod types;

pub use accumulator::StreamAccumulator;
pub use agent_loop::{AgentLoop, Session};
pub use assistant_rounds::{AssistantRounds, ModelRound};
pub use completion::{
    complete, complete_about_image, complete_with_history, complete_with_history_and_params,
    complete_without_truncation,
};
pub use connected_toolsets::render as render_connected_integrations;
pub use convert::{
    merge_consecutive_parts, to_rig_messages, to_rig_messages_limited, to_rig_messages_replaying,
};
pub use error::AgentError;
pub use hook::{FinishedUserTool, PendingUserTool, UserToolFinisher};
pub use model::gemini::{GEMINI_4_CARBON, GEMINI_4_NEON, Gemini4Client, requires_gemini_4_client};
pub use model::gemini_replay::{
    GeminiReplay, GeminiReplayApplied, GeminiReplaySession, GeminiReplayStart,
    MAX_GEMINI_SESSION_REPLAY_BYTES, MAX_GEMINI_TURN_REPLAY_BYTES, is_gemini_model,
};
pub use model::metering::{
    MeteringContext, MeteringError, PricedCall, ProviderSupport, WireProtocol, price_call,
};
pub use model::metering_http::passthrough::PassthroughUsage;
pub use model::{
    Membership, ModelChannel, ModelSpeed, PredefinedModel, ReasoningEffort, channel_of,
    current_model, latest_in_channel, line_of, provider_retired,
};
pub use stream::{
    ChatCompletionStream, McpInfo, StreamPart, ToolCall, ToolCallStart, ToolResponse, Usage,
};
pub use system_prompt::{PromptSection, SystemPrompt};
pub use tool_adapter::{DynToolSetAdapter, ToolsetToolAdapter, normalize_request_schema};
pub use tool_result_limit::{ReadToolResult, ToolResultLimit};

pub use rig_core::completion::CompletionError;
pub use rig_core::message::Message;
