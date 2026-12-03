#![deny(missing_docs)]
//! The `email_api_client` family: re-exports its layers as `domain` and `outbound`.
//! Depend on a layer crate directly when you need only one:
//! - `email_api_client_core`: the domain: models, ports and services. No I/O.
//! - `email_api_client_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`email_api_client_core`).
pub use email_api_client_core as domain;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`email_api_client_outbound`).
pub use email_api_client_outbound as outbound;
