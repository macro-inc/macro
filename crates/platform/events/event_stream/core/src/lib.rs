#![deny(missing_docs)]
//! Public event streams: one core for live streams (SSE) and the audience
//! and filter rules persisted webhooks share.
//!
//! Broker events become public through their declared access
//! ([`normalize`]). Each API process consumes the public topics from
//! now on with its own ungrouped consumer, keeps the last two minutes of
//! events for streams that resume ([`feed`]), and resolves an event's
//! audience once for all its open streams ([`fan_out`]). See
//! the family `AGENTS.md`. Adapters live in `event_stream_inbound` and
//! `event_stream_outbound`.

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
/// Stream metrics.
pub mod metrics;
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
/// The topics the stream consumes.
pub mod topics;
/// Webhook lifecycle events (`macro.webhooks`).
pub mod webhook_lifecycle;
