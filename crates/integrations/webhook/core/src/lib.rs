#![deny(missing_docs)]
//! Domain layer for webhooks.

/// Addresses and hosts webhook endpoints must never reach.
pub mod blocked_address;
/// Webhook event delivery state machine and retry policy.
pub mod delivery;
/// Webhook lifecycle event contracts and deliverable event payloads.
pub mod events;
#[cfg(feature = "ingestion")]
/// Webhook event ingestion service.
pub mod ingestion;
#[cfg(feature = "ingestion")]
/// The "does any webhook name this event" probe, cached per process.
pub mod interest;
/// MCP Events webhook subscriptions.
pub mod mcp;
/// Webhook domain models.
pub mod models;
#[cfg(test)]
mod models_test;
/// Webhook ports.
pub mod ports;
/// Webhook service implementation.
pub mod service;
