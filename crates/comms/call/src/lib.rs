#![deny(missing_docs)]
//! Facade over the split `call` crates, kept so imports such as
//! `call::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `call_core`: the domain: models, ports and services. No direct adapter I/O.
//! - `call_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `call_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// Domain layer: models, ports, and service.
pub use call_core as domain;

/// Inbound layer: axum handler, router, and AI toolset.
#[cfg(any(feature = "inbound", feature = "ai_tools"))]
pub use call_inbound as inbound;

/// Outbound layer: LiveKit RTC client adapter.
#[cfg(feature = "outbound")]
pub use call_outbound as outbound;

/// Conversion into the Soup wire model.
pub use call_inbound::soup;
