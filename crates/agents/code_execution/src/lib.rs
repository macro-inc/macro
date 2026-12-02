#![deny(missing_docs)]
//! Facade over the split `code_execution` crates. New code should depend on the layer
//! it needs:
//! - `code_execution_core`: the domain: models, ports and services. No I/O.
//! - `code_execution_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`code_execution_core`).
pub use code_execution_core as domain;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`code_execution_outbound`).
pub use code_execution_outbound as outbound;
