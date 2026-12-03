#![deny(missing_docs)]
//! The `messages` family: re-exports its layers as `domain`, `inbound` and
//! `outbound`. Depend on a layer crate directly when you need only one:
//! - `messages_core`: the domain: models, ports and services. No direct adapter I/O.
//! - `messages_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `messages_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// Transport-independent message models, policies, and services.
pub use messages_core as domain;

/// HTTP and AI tool adapters for the shared message use cases.
#[cfg(any(feature = "inbound", feature = "ai_tools"))]
pub use messages_inbound as inbound;

/// Database and external delivery adapters.
#[cfg(any(feature = "outbound", feature = "broker", feature = "static_media"))]
pub use messages_outbound as outbound;
