#![deny(missing_docs)]
//! The `agent_api_keys` family: re-exports its layers as `domain` and
//! `outbound`. Depend on a layer crate directly when you need only one:
//! - `agent_api_keys_core`: the domain: models, ports and services. No I/O.
//! - `agent_api_keys_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// Models, ports and the policy around saving and using keys.
pub use agent_api_keys_core as domain;

/// Postgres, KMS and plan adapters for the domain ports.
pub use agent_api_keys_outbound as outbound;
