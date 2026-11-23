#![deny(missing_docs)]
//! Facade over the split `messages` crates, kept so imports such as
//! `messages::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `messages_core`: the domain: models, ports and services. No direct adapter I/O.
//! - `messages_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `messages_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// Transport-independent message models, policies, and services.
pub use messages_core as domain;

/// HTTP and AI tool adapters for the shared message use cases.
#[cfg(any(feature = "inbound", feature = "ai_tools"))]
pub use messages_inbound as inbound;

/// Database and external delivery adapters.
#[cfg(any(feature = "outbound", feature = "broker"))]
pub use messages_outbound as outbound;
