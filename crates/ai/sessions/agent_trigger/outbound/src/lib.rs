//! Part of `agent_trigger`: the outbound adapters behind the core's ports: storage, queues and external clients.
//!
//! Adapters implementing the trigger's implicit-evaluation ports.

mod bot_repo_agent_lookup;
mod channel_type_lookup;
mod discussion_context;
mod dss_task_assignment_context;
mod image_caption;
mod jev_judge;
mod lexical_explicit_reply_extractor;
mod message_thread_history;
mod people_directory;

pub use bot_repo_agent_lookup::BotRepoAgentLookup;
pub use channel_type_lookup::ChannelRepoTypeLookup;
pub use discussion_context::{MessageDiscussionReader, ParentNameReader};
pub use dss_task_assignment_context::DssTaskAssignmentContext;
pub use image_caption::{ImageCaptioner, VisionImageCaptioner};
pub use jev_judge::JevTriggerJudge;
pub use lexical_explicit_reply_extractor::LexicalExplicitReplyExtractor;
pub use message_thread_history::MessageThreadHistory;
pub use people_directory::PgPeopleDirectory;
