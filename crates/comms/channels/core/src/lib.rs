#![deny(missing_docs)]
//! Paginated channel messages with thread previews, reactions, and attachments.
//!
//! The domain: models, ports and services. The HTTP routes, AI toolset,
//! attachment adapter and Kafka consumers are `channels_inbound`; the
//! Postgres, gateway, notification and static-file adapters are
//! `channels_outbound`.

/// Requests to join a private or team channel.
pub mod access_requests;
/// Event-to-activity mappings for this domain.
pub mod activity;
pub mod agent_dm;
/// Kafka event models for the `macro.channels` topic.
pub mod broker_events;
/// Agent personas that converse in a channel.
pub mod channel_agents;
/// The viewer-aware channel name port.
pub mod channel_names;
/// Channel reads for search and the search indexer.
pub mod channel_search;
/// Direct-message identity and batch commands.
pub mod dm;
#[cfg(feature = "entity_mutation")]
/// Unified entity-mutation capability impls.
pub mod entity_mutation;
/// Domain events emitted by channel workflows.
pub mod events;
/// Channel audience policy for authored group mentions.
pub mod group_mentions;
/// Silent historical creation commands and shared atomic DM creation policy.
pub mod historical;
/// Legacy channel list service implementation.
#[cfg(feature = "list")]
pub mod list_service;
/// Reserved uploads for images and videos attached to channel messages.
pub mod media_upload;
/// Kafka event models for the `macro.mentions` topic.
pub mod mention_events;
/// Channel side effects for messages committed by the shared message service.
pub mod message_delivery;
/// Domain models for channel messages.
pub mod models;
/// The members a viewer would not know a channel by, for search.
#[cfg(feature = "list")]
pub mod outside_members;
/// Port traits for channel messages.
pub mod ports;
/// Authorization and grants for entities referenced by channel messages.
pub mod reference_sharing;
/// Service orchestration for channel messages.
pub mod service;
/// Domain orchestration for channel side effects.
pub mod side_effects;
mod thread_id;
pub use thread_id::ThreadId;
/// Ensure teammate direct messages from a join payload.
pub mod teammate_dms;

/// Conversions into the Soup wire models.
#[cfg(feature = "list")]
pub mod soup;
