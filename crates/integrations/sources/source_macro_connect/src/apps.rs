//! The connector's providers as Macro apps.
//!
//! One provider is one OAuth client and one grant: one catalog entry, one
//! connection, connected, disconnected and reconnected as a whole. Products
//! sharing a client (Google's Drive, Docs and Sheets) are that provider's
//! MCP servers, not apps of their own. So a provider's app is its id
//! (`google`, `notion-mcp`), never a product slug.

use connector_client::wire::Provider;
use integrations_core::models::Surfaces;

#[cfg(test)]
mod test;

/// The provider `id` names, if the catalog lists it.
pub fn connect_provider<'a>(id: &str, catalog: &'a [Provider]) -> Option<&'a Provider> {
    catalog.iter().find(|provider| provider.id == id)
}

/// The MCP servers a grant through `provider` reaches, by name.
pub fn mcp_servers(provider: &str, catalog: &[Provider]) -> Vec<String> {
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
pub fn surfaces_of(provider: &str, catalog: &[Provider]) -> Surfaces {
    catalog
        .iter()
        .find(|listed| listed.id == provider)
        .map_or(Surfaces::new(false, false), |listed| {
            Surfaces::new(!listed.mcp.is_empty(), listed.api)
        })
}
