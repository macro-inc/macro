#![deny(missing_docs)]
//! Facade over the split `agent_harness` crates, kept so imports such as
//! `agent_harness::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `agent_harness_core`: the domain: models, ports and services. No I/O.
//! - `agent_harness_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `agent_harness_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// Harness commands, orchestration, and required outbound ports.
pub use agent_harness_core as domain;

/// The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core (`agent_harness_inbound`).
pub use agent_harness_inbound as inbound;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`agent_harness_outbound`).
pub use agent_harness_outbound as outbound;

/// Test doubles for the ports.
pub use agent_harness_core::testing;

/// Install the process-wide TLS provider used by outbound clients.
pub fn install_tls_provider() {
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
}
