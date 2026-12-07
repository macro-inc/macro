#![deny(missing_docs)]
//! Part of `messages`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

/// Parent-scoped message HTTP API.
pub mod axum_router;
/// Independent Kafka consumer of live channel timeline updates.
#[cfg(feature = "consumer")]
pub mod channel_timeline;
/// RTC-authenticated guest access to a call's discussion.
pub mod guest_chat;
/// AI tools for reading and writing any entity's Discussion.
#[cfg(feature = "ai_tools")]
pub mod toolset;
