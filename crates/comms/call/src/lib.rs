#![deny(missing_docs)]
//! The `call` family: re-exports its layers as `domain`, `inbound` and
//! `outbound`. Depend on a layer crate directly when you need only one:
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
pub use call_core::soup;
