#![deny(missing_docs)]
//! Facade over the split `import_tracker` crates, kept so imports such as
//! `import_tracker::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `import_tracker_core`: the domain: models, ports and services. No I/O.
//! - `import_tracker_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// Source models and read ports.
pub use import_tracker_core as domain;

/// The transport over a connected app's API.
pub use import_tracker_outbound as outbound;
