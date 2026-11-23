#![deny(missing_docs)]
//! Facade over the split `import_notion` crates, kept so imports such as
//! `import_notion::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `import_notion_core`: the domain: models, ports and services. No I/O.
//! - `import_notion_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`import_notion_core`).
pub use import_notion_core as domain;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`import_notion_outbound`).
pub use import_notion_outbound as outbound;
