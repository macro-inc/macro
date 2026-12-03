#![deny(missing_docs)]
//! The `ai_chat` family: re-exports its layers as `domain`, `inbound` and
//! `outbound`. Depend on a layer crate directly when you need only one:
//! - `ai_chat_core`: the domain: models, ports and services. No I/O.
//! - `ai_chat_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `ai_chat_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// Chat domain layer — ports, models, and service logic.
pub use ai_chat_core as domain;

/// Inbound HTTP handlers.
#[cfg(feature = "inbound")]
pub use ai_chat_inbound as inbound;

/// Outbound adapters (database, etc.).
#[cfg(feature = "outbound")]
pub use ai_chat_outbound as outbound;
