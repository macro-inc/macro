#![deny(missing_docs)]
//! The `codex_cloud_agents` family: re-exports its layers as `domain`,
//! `inbound` and `outbound`. Depend on a layer crate directly when you need
//! only one:
//! - `codex_cloud_agents_core`: the domain: models, ports and services. No I/O.
//! - `codex_cloud_agents_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `codex_cloud_agents_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// OAuth orchestration and credential contracts.
pub use codex_cloud_agents_core as domain;

/// ACP protocol adapters.
pub use codex_cloud_agents_inbound as inbound;

/// OpenAI HTTP and optional PostgreSQL storage adapters.
pub use codex_cloud_agents_outbound as outbound;
