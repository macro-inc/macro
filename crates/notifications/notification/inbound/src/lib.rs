//! Inbound adapters for notifications: HTTP, AI tools, queue workers,
//! database events, and Kafka realtime delivery.

#![deny(missing_docs)]

#[cfg(feature = "ai_tool")]
pub mod ai_tool;
pub mod http;
/// Worker for processing notification requests from the ingress queue.
pub mod ingress_worker;
/// Independent Kafka consumer for WebSocket notification delivery requests.
#[cfg(feature = "kafka")]
pub mod notification_consumer;
/// Listener for notification database events emitted via Postgres NOTIFY.
pub mod notification_events_listener;
/// Worker for processing push notification delivery events.
pub mod push_notification_event_worker;
/// Worker for delivering notifications from the delivery queue.
pub mod worker;
