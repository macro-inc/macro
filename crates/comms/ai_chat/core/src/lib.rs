#![deny(missing_docs)]
//! Chat domain crate — hex-architecture abstraction over the Chat and ChatMessage tables.

/// Event-to-activity mappings for this domain.
pub mod activity;
/// Kafka event models for the `macro.chats` topic.
pub mod events;
/// Types used by the chat domain ports.
pub mod models;
/// Port traits defining the chat domain boundaries.
pub mod ports;
/// Default service implementation.
pub mod service;
