#![deny(missing_docs)]
//! Messages and anchored discussions on channels and documents.

/// Agent-to-agent handoff counting for loop limits.
pub mod agent_hops;
/// Existing PDF annotation use cases and authorization.
#[cfg(feature = "annotations")]
pub mod annotations;
/// Common application boundary used by HTTP, agents, and channel adapters.
pub mod api;
/// Channel message reads for the search index.
pub mod channel_message_search;
/// Contextual notifications and permission-aware realtime delivery.
pub mod delivery;
/// A parent's live discussions with all of their replies.
pub mod discussions;
/// Independent delivery of committed facts.
pub mod effects;
/// Entity mentions recorded by messages and documents.
pub mod entity_mentions;
/// Transport-independent committed message facts.
pub mod events;
/// Bounded historical writes, isolated from live message effects.
pub mod historical;
/// Parent-independent mention identities.
pub mod mentions;
/// Shared message and thread models.
pub mod models;
/// Notification audience and semantic policy.
pub mod notification;
/// Repository and delivery boundaries.
pub mod ports;
/// Message authorization and use-case orchestration.
pub mod service;
