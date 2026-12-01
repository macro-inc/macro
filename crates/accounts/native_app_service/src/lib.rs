#![deny(missing_docs)]
//! Facade over the split `native_app_service` crates, kept so imports such as
//! `native_app_service::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `native_app_service_core`: the domain: models, ports and services. No I/O.
//! - `native_app_service_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `native_app_service_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// contains domain level business logic
pub use native_app_service_core as domain;

/// the outbound implementations of ports
pub use native_app_service_inbound as inbound;

/// adapter for incoming data into the service
pub use native_app_service_outbound as outbound;
