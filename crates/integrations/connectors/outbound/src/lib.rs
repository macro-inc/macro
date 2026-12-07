#![deny(missing_docs)]
//! Part of `connectors`: the outbound adapters behind the core's ports: storage, queues and external clients.
//!
//! The outbound adapters: one module per source of connections, each
//! implementing the domain's `Source` port, plus the tables, directory and
//! HTTP client they share. Nothing here is visible outside the crate except
//! the address-guarded HTTP client the crate root re-exports.

/// The catalog's directory over the hosted app directory.
pub(crate) mod app_directory;
/// Builds the services from configuration: the only constructor of the adapters.
pub mod composition;
/// The table the connector service's connections are indexed in.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "the connector service source reads it; it lands next"
    )
)]
pub(crate) mod connector_connections;
/// The connector service as a source: Macro's hosted connections.
#[expect(
    dead_code,
    reason = "composition builds it once the source port takes the confirm code; it lands next"
)]
pub(crate) mod connector_service;
/// Minting connector tokens, cached per subject.
#[expect(
    dead_code,
    reason = "the connector service source mints with it; it lands next"
)]
pub(crate) mod connector_tokens;
/// A fake of the services over in-memory sources, for tests (feature `test-fakes`).
#[cfg(any(test, feature = "test-fakes"))]
pub mod fake;
/// GitHub, connected by the user's Macro account link.
pub(crate) mod github_link;
/// Address-guarded HTTP clients for user-chosen servers.
pub mod guarded_http;
/// The table both hosted sources keep their connections in.
pub(crate) mod hosted_connections;
/// Macro Connect as a source of connections.
pub(crate) mod macro_connect;
/// The rmcp client the connectors dial with, and a user's MCP tools.
pub mod mcp_runtime;
/// MCP servers users connect to directly by URL.
pub(crate) mod native;
/// The overlay table, for the domain's catalog.
pub(crate) mod overlays;
/// The Macro Connect rollout flag, read through a per-user cache.
pub mod rollout_flag;
