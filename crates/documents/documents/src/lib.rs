#![deny(missing_docs)]
//! The `documents` family: re-exports its layers as `domain`, `inbound` and
//! `outbound`. Depend on a layer crate directly when you need only one:
//! - `documents_core`: the domain: models, ports and services. No I/O.
//! - `documents_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `documents_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`documents_core`).
pub use documents_core as domain;

/// The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core (`documents_inbound`).
#[cfg(any(feature = "inbound", feature = "ai_tools", feature = "attachment"))]
pub use documents_inbound as inbound;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`documents_outbound`).
#[cfg(any(
    feature = "outbound",
    feature = "service",
    feature = "markdown_init",
    feature = "document_create_adapters"
))]
pub use documents_outbound as outbound;
