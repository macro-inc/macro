#![deny(missing_docs)]
//! The `cursor_cloud_agents` family: re-exports its layers as `domain`,
//! `inbound` and `outbound`. Depend on a layer crate directly when you need
//! only one:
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
