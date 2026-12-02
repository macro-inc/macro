#![deny(missing_docs)]
//! Facade over the split `email_api_client` crates. New code should depend on the layer
//! it needs:
//! - `email_api_client_core`: the domain: models, ports and services. No I/O.
//! - `email_api_client_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`email_api_client_core`).
pub use email_api_client_core as domain;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`email_api_client_outbound`).
pub use email_api_client_outbound as outbound;
