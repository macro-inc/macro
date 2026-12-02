#![deny(missing_docs)]
//! Facade over the split `ai_chat` crates, kept so imports such as
//! `ai_chat::domain::...` keep working. New code should depend on the layer it
//! needs:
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
