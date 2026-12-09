//! The connector's providers as Macro apps.
//!
//! One provider is one OAuth client and one grant: one catalog entry, one
//! connection, connected, disconnected and reconnected as a whole. Products
//! sharing a client (Google's Drive, Docs and Sheets) are that provider's
//! MCP servers, not apps of their own. So a provider's app is its id
//! (`google`, `notion-mcp`), never a product slug.

use connector_client::wire::Provider;
use connectors_core::models::{ConnectorId, Surfaces};

#[cfg(test)]
mod test;

/// The app `provider` is, or `None` when its id is no app slug.
pub(crate) fn app_of(provider: &str) -> Option<ConnectorId> {
    ConnectorId::parse(provider).ok()
}

/// The provider `app` names, if the catalog lists it.
pub(crate) fn connect_provider<'a>(
    app: &ConnectorId,
    catalog: &'a [Provider],
) -> Option<&'a Provider> {
    catalog
        .iter()
        .find(|provider| app_of(&provider.id).as_ref() == Some(app))
}

/// The MCP servers a grant through `provider` reaches, by name.
pub(crate) fn mcp_servers(provider: &str, catalog: &[Provider]) -> Vec<String> {
    catalog
        .iter()
        .find(|listed| listed.id == provider)
        .map(|listed| listed.mcp.clone())
        .unwrap_or_default()
}

/// The surfaces a connection through `provider` gives: MCP where the
/// catalog lists an MCP server for it, the API where it lists the REST API.
/// A provider the catalog no longer lists gives nothing until it is listed
/// again: without the catalog no server name is known to dial.
pub(crate) fn surfaces_of(provider: &str, catalog: &[Provider]) -> Surfaces {
    catalog
        .iter()
        .find(|listed| listed.id == provider)
        .map_or(Surfaces::new(false, false), |listed| {
            Surfaces::new(!listed.mcp.is_empty(), listed.api)
        })
}

/// What the connector provides for `app`, or `None` when no provider is it.
pub(crate) fn surfaces(app: &ConnectorId, catalog: &[Provider]) -> Option<Surfaces> {
    connect_provider(app, catalog).map(|provider| surfaces_of(&provider.id, catalog))
}
