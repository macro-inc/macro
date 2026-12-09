#![deny(missing_docs)]
//! Part of `connectors`: the outbound adapters behind the core's ports: storage, queues and external clients.
//!
//! The outbound adapters: one module per source of connections, each
//! implementing the domain's `Source` port, plus the tables, directory and
//! HTTP client they share. Nothing here is visible outside the crate except
//! the address-guarded HTTP client the crate root re-exports.

/// The catalog's directory over the hosted app directory.
pub(crate) mod app_directory;
/// Composio as a source of connections.
pub(crate) mod composio;
/// Builds the services from configuration: the only constructor of the adapters.
pub mod composition;
/// The ConnectV2 rollout flag (`connect-v2`), read through a per-user cache.
pub mod connect_v2_flag;
/// The connector service (ConnectV2) as a source of connections.
pub mod connector;
/// The connector source's connection rows (`connector_connections`).
pub(crate) mod connector_connections;
/// A fake of the services over in-memory sources, for tests (feature `test-fakes`).
#[cfg(any(test, feature = "test-fakes"))]
pub mod fake;
/// GitHub, connected by the user's Macro account link.
pub(crate) mod github_link;
/// Address-guarded HTTP clients for user-chosen servers.
pub mod guarded_http;
/// What the hosted sources share when reading their apps: the cache window
/// and the one-source-per-app rule.
pub(crate) mod hosted_apps;
/// The table hosted sources keep their connections in.
pub(crate) mod hosted_connections;
/// The rmcp client the connectors dial with, and a user's MCP tools.
pub mod mcp_runtime;
/// Nango Cloud as a source of connections.
pub(crate) mod nango;
/// MCP servers users connect to directly by URL.
pub(crate) mod native;
/// The overlay table, for the domain's catalog.
pub(crate) mod overlays;
/// Pipedream as a source of connections.
pub(crate) mod pipedream;
/// The Pipedream outage switch, read through a per-user cache.
pub(crate) mod pipedream_outage_flag;
/// MCP over the connector's proxy, each request signed (DPoP) as it is sent.
pub mod signed_mcp;

use rootcause::Report;
use rootcause::compat::IntoRootcause as _;
use upstream_error::UpstreamError;

/// An adapter's anyhow error as a report. One that a provider's outage
/// caused carries the [`UpstreamError`] as its context, for the service to
/// answer as an outage, with the adapter's error under it.
pub(crate) fn reported(error: anyhow::Error) -> Report {
    let outage = error.downcast_ref::<UpstreamError>().copied();
    let report = error.into_rootcause();
    match outage {
        Some(outage) => report.context(outage).into_dynamic(),
        None => report,
    }
}
