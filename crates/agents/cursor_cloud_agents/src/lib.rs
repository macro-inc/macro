#![deny(missing_docs)]
//! Facade over the split `cursor_cloud_agents` crates, kept so imports such as
//! `cursor_cloud_agents::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `cursor_cloud_agents_core`: the domain: models, ports and services. No I/O.
//! - `cursor_cloud_agents_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `cursor_cloud_agents_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// Domain models, the Cursor→ACP translation, ports, and the session service.
pub use cursor_cloud_agents_core as domain;

/// The Cursor cloud API client: reqwest + SSE, implementing the domain ports.
pub use cursor_cloud_agents_outbound::api;

/// The ACP stdio adapter that drives the domain from a client.
pub use cursor_cloud_agents_inbound as inbound;

/// Driven adapters other than the Cursor API — today, git repo resolution.
pub use cursor_cloud_agents_outbound as outbound;

/// Replaying recorded raw SSE back through decode → translate.
#[cfg(any(test, feature = "test-utils"))]
pub use cursor_cloud_agents_core::replay;

/// In-memory port implementations and recorded fixtures, for tests.
#[cfg(any(test, feature = "test-utils"))]
pub use cursor_cloud_agents_core::testing;
