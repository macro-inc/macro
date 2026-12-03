#![deny(missing_docs)]
//! The `native_app_service` family: re-exports its layers as `domain`,
//! `inbound` and `outbound`. Depend on a layer crate directly when you need
//! only one:
//! - `native_app_service_core`: the domain: models, ports and services. No I/O.
//! - `native_app_service_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `native_app_service_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// contains domain level business logic
pub use native_app_service_core as domain;

/// the outbound implementations of ports
pub use native_app_service_inbound as inbound;

/// adapter for incoming data into the service
pub use native_app_service_outbound as outbound;
