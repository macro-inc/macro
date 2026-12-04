//! The outbound adapters: one module per source of connections, each
//! implementing the domain's `Source` port, plus the tables, directory and
//! HTTP client they share. Nothing here is visible outside the crate except
//! the address-guarded HTTP client the crate root re-exports.

/// The catalog's directory over the hosted app directory.
pub(crate) mod app_directory;
/// GitHub, connected by the user's Macro account link.
pub(crate) mod github_link;
/// Address-guarded HTTP clients for user-chosen servers.
pub mod guarded_http;
/// The table both hosted sources keep their connections in.
pub(crate) mod hosted_connections;
/// Macro Connect as a source of connections.
pub(crate) mod macro_connect;
/// MCP servers users connect to directly by URL.
pub(crate) mod native;
/// The overlay table, for the domain's catalog.
pub(crate) mod overlays;
/// Pipedream as a source of connections.
pub(crate) mod pipedream;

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
