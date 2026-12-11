#![deny(missing_docs)]

//! Outbound adapters for external services.
//!
//! These modules contain implementations of the domain ports that connect
//! to external services like Redis, PostgreSQL, WebSocket gateways, etc.

/// PostgreSQL reads of a user's active notification ids.
pub mod active_notification_ids;
/// PostgreSQL storage for users' per-session agent notification settings.
pub mod agent_session_settings;
/// PostgreSQL storage for bulk actions and their ledgers.
pub mod bulk_action;
/// PostgreSQL storage for users' per-channel notification settings.
pub mod channel_settings;
pub mod device_registration;
pub mod digest_batcher;
pub mod email;
mod entity_notifications;
/// Notification status update fanout across multiple realtime publishers.
pub mod fanout_notification_realtime;
/// Realtime notification fanout across multiple delivery adapters.
pub mod fanout_realtime;
pub mod item_preferences;
/// Kafka-backed notification status update publication.
#[cfg(feature = "kafka")]
pub mod kafka_notification_realtime;
/// Kafka-backed realtime notification delivery.
#[cfg(feature = "kafka")]
pub mod kafka_realtime;
pub mod last_online_checker;
/// Notifications follow a merged entity to the one that stays.
pub mod merge;
pub mod message_receipt_repository;
pub mod mobile;
/// Postgres LISTEN adapter for notification database events.
pub mod notification_events;
/// PostgreSQL storage for users' account-wide notification opt-outs.
pub mod opt_out;
pub mod push_notification_checker;
pub mod push_notification_event_queue;
pub mod queue;
pub mod rate_limit;
/// Notifications about an entity deleted for good.
pub mod removal;
pub mod repository;
pub mod retention;
/// PostgreSQL storage for users' Chat section notification settings.
pub mod section_settings;
pub mod sns_endpoint;
pub mod user_existence_checker;
pub mod websocket;
/// Durable suppression of superseded notification delivery.
pub mod withdrawal;
