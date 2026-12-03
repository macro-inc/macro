#![deny(missing_docs)]
//! The `import_notion` family: re-exports its layers as `domain` and
//! `outbound`. Depend on a layer crate directly when you need only one:
//! - `import_notion_core`: the domain: models, ports and services. No I/O.
//! - `import_notion_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`import_notion_core`).
pub use import_notion_core as domain;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`import_notion_outbound`).
pub use import_notion_outbound as outbound;
