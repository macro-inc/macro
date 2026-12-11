#![deny(missing_docs)]
//! Part of `messages`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// Broker envelopes and message publication.
#[cfg(feature = "broker")]
pub mod broker;
/// Authorized websocket delivery.
#[cfg(feature = "delivery")]
pub mod connection_gateway;
/// Current audience capabilities from the entity access service.
pub mod entity_access_audience;
/// Contextual notification transport.
#[cfg(feature = "delivery")]
pub mod notification_sender;
/// Postgres persistence for PDF annotation geometry.
#[cfg(feature = "annotations")]
pub mod pg_annotation_repo;
/// Postgres reads of channel messages for the search index.
pub mod pg_channel_message_search;
/// Parent and thread audience facts.
#[cfg(feature = "delivery")]
pub mod pg_discussion_context;
/// Postgres storage of the entity mentions messages and documents record.
pub mod pg_entity_mentions;
/// Postgres persistence for the shared message store.
pub mod pg_message_repo;
/// Discussions and mentions that follow a merged CRM record.
pub mod record_merge;
/// Discussions that wait in the CRM Trash with a deleted CRM record.
pub mod record_removal;
/// Raw channel message writers for seed data and tests.
pub mod seed;
/// Displayed sizes of uploaded images and videos, read from their files.
#[cfg(feature = "static_media")]
pub mod static_media_sizes;
