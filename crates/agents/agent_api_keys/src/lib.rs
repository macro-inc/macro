#![deny(missing_docs)]
//! Facade over the split `agent_api_keys` crates, kept so imports such as
//! `agent_api_keys::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `agent_api_keys_core`: the domain: models, ports and services. No I/O.
//! - `agent_api_keys_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// Models, ports and the policy around saving and using keys.
pub use agent_api_keys_core as domain;

/// Postgres, KMS and plan adapters for the domain ports.
pub use agent_api_keys_outbound as outbound;
