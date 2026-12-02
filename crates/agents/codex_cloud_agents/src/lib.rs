#![deny(missing_docs)]
//! Facade over the split `codex_cloud_agents` crates, kept so imports such as
//! `codex_cloud_agents::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `codex_cloud_agents_core`: the domain: models, ports and services. No I/O.
//! - `codex_cloud_agents_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `codex_cloud_agents_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// OAuth orchestration and credential contracts.
pub use codex_cloud_agents_core as domain;

/// ACP protocol adapters.
pub use codex_cloud_agents_inbound as inbound;

/// OpenAI HTTP and optional PostgreSQL storage adapters.
pub use codex_cloud_agents_outbound as outbound;
