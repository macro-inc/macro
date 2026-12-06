//! Domain layer for webhooks.

#[cfg(feature = "ports")]
/// Addresses and hosts webhook endpoints must never reach.
pub(crate) mod blocked_address;
#[cfg(feature = "ports")]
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
#[cfg(feature = "ports")]
/// MCP Events webhook subscriptions.
pub mod mcp;
/// Webhook domain models.
pub mod models;
#[cfg(test)]
mod models_test;
#[cfg(feature = "ports")]
/// Webhook ports.
pub mod ports;
#[cfg(feature = "ports")]
/// Webhook service implementation.
pub mod service;
