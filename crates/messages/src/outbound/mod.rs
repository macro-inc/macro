/// Broker envelopes and message publication.
#[cfg(feature = "broker")]
pub mod broker;

/// Kafka transport for live channel timeline updates.
#[cfg(feature = "broker")]
pub mod channel_timeline;
/// Authorized websocket delivery.
#[cfg(feature = "delivery")]
pub mod connection_gateway;
/// Current audience capabilities from the entity access service.
#[cfg(feature = "outbound")]
pub mod entity_access_audience;
/// Contextual notification transport.
#[cfg(feature = "delivery")]
pub mod notification_sender;
/// Parent and thread audience facts.
#[cfg(feature = "delivery")]
pub mod pg_discussion_context;
/// Postgres persistence for the shared message store.
#[cfg(feature = "outbound")]
pub mod pg_message_repo;
/// Discussions and mentions that follow a merged CRM record.
#[cfg(feature = "outbound")]
pub mod record_merge;
/// Displayed sizes of uploaded images and videos, read from their files.
#[cfg(feature = "static_media")]
pub mod static_media_sizes;
