#![deny(missing_docs)]
//! Facade over the split `calendar_events` crates, kept so imports such as
//! `calendar_events::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `calendar_events_core`: the domain: models, ports and services. No I/O.
//! - `calendar_events_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `calendar_events_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// Calendar business models, ports, and services.
pub use calendar_events_core as domain;

/// Inbound adapters that expose calendar use cases and accepted formats.
#[cfg(any(feature = "inbound", feature = "dispatch", feature = "ai_tools"))]
pub use calendar_events_inbound as inbound;

/// Database and provider adapters used by service composition roots.
#[cfg(any(
    feature = "google",
    feature = "postgres",
    feature = "dispatch-sqs",
    feature = "notify",
    feature = "mutation-client",
    feature = "gateway-refresh"
))]
pub use calendar_events_outbound as outbound;
