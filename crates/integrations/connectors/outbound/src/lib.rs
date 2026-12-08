#![deny(missing_docs)]
//! Part of `connectors`: the outbound adapters behind the core's ports: storage, queues and external clients.
//!
//! The outbound adapters: one module per source of connections, each
//! implementing the domain's `Source` port, plus the tables, directory and
//! HTTP client they share. Nothing here is visible outside the crate except
//! the address-guarded HTTP client the crate root re-exports.

/// The native and connector app catalog.
pub(crate) mod app_directory;
/// Builds the services from configuration: the only constructor of the adapters.
pub mod composition;
/// The connector service (Macro Connect) as a source of connections, with
/// Macro as its OAuth client.
pub mod connector;
/// The connector connection table.
pub(crate) mod connector_connections;
/// A fake of the services over in-memory sources, for tests (feature `test-fakes`).
#[cfg(any(test, feature = "test-fakes"))]
pub mod fake;
/// GitHub, connected by the user's Macro account link.
pub(crate) mod github_link;
/// Address-guarded HTTP clients for user-chosen servers.
pub mod guarded_http;
/// The Macro Connect rollout flag, read through a per-user cache.
pub mod macro_connect_flag;
/// The rmcp client the connectors dial with, and a user's MCP tools.
pub mod mcp_runtime;
/// MCP servers users connect to directly by URL.
pub(crate) mod native;
/// The overlay table, for the domain's catalog.
pub(crate) mod overlays;
/// An rmcp HTTP client that signs each request (DPoP to the connector).
pub mod signed_mcp;
