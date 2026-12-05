//! Event stream domain: audiences, filters, the catalog, the subscriber
//! registry, fan-out and streams.

/// Audience resolution against current access.
pub mod access;
/// The registry of public event names.
pub mod catalog;
/// Who receives the events this crate publishes (webhook lifecycle).
pub mod events;
/// Fan-out of consumed events to open streams.
pub mod fan_out;
/// The recent events resuming streams replay.
pub mod feed;
/// Subscriber filters shared with persisted webhooks.
pub mod filters;
/// Access facts an event changes.
pub mod invalidations;
/// Domain models.
pub mod models;
/// A broker event's public form.
pub mod normalize;
/// Ports.
pub mod ports;
/// The open-stream registry and its indexes.
pub mod registry;
/// Opening and running one stream.
pub mod stream;
/// Families the stream consumes only once a service flag is on.
pub mod switches;
#[cfg(test)]
pub(crate) mod test_support;
/// Webhook lifecycle events (`macro.webhooks`).
pub mod webhook_lifecycle;
