#![deny(missing_docs)]
//! Public event streams: one core for live streams (SSE) and the audience
//! and filter rules persisted webhooks share.
//!
//! Broker events become public through their declared access
//! ([`domain::normalize`]). Each API process consumes the public topics from
//! now on with its own ungrouped consumer, keeps the last two minutes of
//! events for streams that resume ([`domain::feed`]), and resolves an event's
//! audience once for all its open streams ([`domain::fan_out`]). See
//! `AGENTS.md`.

pub mod domain;
pub mod inbound;
pub mod metrics;
pub mod outbound;
pub mod topics;
