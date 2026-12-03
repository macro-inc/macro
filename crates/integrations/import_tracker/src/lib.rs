#![deny(missing_docs)]
//! The `import_tracker` family: re-exports its layers as `domain` and
//! `outbound`. Depend on a layer crate directly when you need only one:
//! - `import_tracker_core`: the domain: models, ports and services. No I/O.
//! - `import_tracker_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// Source models and read ports.
pub use import_tracker_core as domain;

/// The transport over a connected app's API.
pub use import_tracker_outbound as outbound;
