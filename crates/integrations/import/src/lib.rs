#![deny(missing_docs)]
//! The `import` family: re-exports its layers as `domain`, `inbound` and
//! `outbound`. Depend on a layer crate directly when you need only one:
//! - `import_core`: the domain: models, ports and services. No I/O.
//! - `import_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `import_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`import_core`).
pub use import_core as domain;

/// The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core (`import_inbound`).
pub use import_inbound as inbound;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`import_outbound`).
pub use import_outbound as outbound;

pub use import_outbound::source_binding;
