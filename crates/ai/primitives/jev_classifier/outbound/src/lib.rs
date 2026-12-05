#![deny(missing_docs)]
//! Part of `jev_classifier`: the outbound adapters behind the core's ports: storage, queues and external clients.
//!
//! Outbound adapters implementing the Jev ports.

pub mod system_one;

pub use system_one::{SystemOneConfigError, SystemOneJev, TypesafeApiKey};
