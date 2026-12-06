#![deny(missing_docs)]
//! Part of `channel_bots`: the outbound adapters behind the core's ports: storage, queues and external clients.
//!
//! Outbound adapters for channel bot dependencies.

mod agent_loop_responder;
mod calendar_time_zones;
/// Current parent capabilities for built-in agent replies.
pub mod conversation;
mod fast_model_trigger_classifier;
mod lexical_comment_marks;

pub use agent_loop_responder::AgentLoopResponder;
pub use calendar_time_zones::CalendarTimeZones;
pub use fast_model_trigger_classifier::FastModelTriggerClassifier;
pub use lexical_comment_marks::LexicalCommentMarks;
