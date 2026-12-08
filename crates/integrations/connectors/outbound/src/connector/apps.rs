//! Which Macro app each of the connector's providers serves.
//!
//! Macro addresses apps by its catalog slugs (`gmail`, `google_drive`); the
//! connector names providers by id (`notion-mcp`, `google-drive`), each
//! listing whether a grant reaches the vendor's REST API (`api`) and which
//! vendor MCP servers (`mcp`, by name). A provider serves the app its id
//! names once `-mcp` is dropped and `-` becomes `_`, unless
//! [`PROVIDER_APPS`] says otherwise.

use connector_client::wire::Provider;
use connectors_core::models::{ConnectorId, Surfaces};

#[cfg(test)]
mod test;

/// Providers whose app is not their id's plain reading: the slug Macro has
/// always named that app by.
const PROVIDER_APPS: &[(&str, &str)] = &[
    ("airtable-mcp", "airtable_oauth"),
    ("apollo-mcp", "apollo_io_oauth"),
    ("calendly-mcp", "calendly_v2"),
    ("cloudflare-mcp", "cloudflare_api_key"),
    ("datadog-ap1-mcp", "datadog"),
    ("datadog-ap2-mcp", "datadog"),
    ("datadog-eu-mcp", "datadog"),
    ("datadog-uk1-mcp", "datadog"),
    ("datadog-us3-mcp", "datadog"),
    ("datadog-us5-mcp", "datadog"),
    ("google-bigquery-mcp", "google_cloud"),
    ("google-mail-mcp", "gmail"),
    ("google-sheet-mcp", "google_sheets"),
    ("meta-mcp", "meta_ads"),
    ("quo-mcp", "openphone"),
    ("vercel-mcp", "vercel_token_auth"),
    ("youtube", "youtube_data_api"),
];

/// The MCP server a grant through `provider` is dialed at, by name: the
/// first the catalog lists for it (one connection is one server).
pub(crate) fn mcp_server(provider: &str, catalog: &[Provider]) -> Option<String> {
    catalog
        .iter()
        .find(|listed| listed.id == provider)
        .and_then(|listed| listed.mcp.first().cloned())
}

/// Apps whose connection must give their REST API, because Macro's
/// importers (or Granola's sync) read it. Prefer REST when available;
/// otherwise connect over MCP so agents still get tools.
const API_FIRST_APPS: &[&str] = &["attio", "clickup", "granola", "hubspot", "jira"];

/// The app `provider` serves, or `None` when its id reads as no app slug.
pub(crate) fn app_of(provider: &str) -> Option<ConnectorId> {
    if let Some((_, app)) = PROVIDER_APPS.iter().find(|(known, _)| *known == provider) {
        return ConnectorId::parse(app).ok();
    }
    ConnectorId::parse(&plain_slug(provider)).ok()
}

/// A provider id read as a slug: `-mcp` dropped, `-` as `_`.
fn plain_slug(id: &str) -> String {
    id.strip_suffix("-mcp").unwrap_or(id).replace('-', "_")
}

fn serving<'a>(app: &ConnectorId, catalog: &'a [Provider]) -> Vec<&'a Provider> {
    let mut serving: Vec<&Provider> = catalog
        .iter()
        .filter(|provider| app_of(&provider.id).as_ref() == Some(app))
        .collect();
    serving.sort_by(|left, right| left.id.cmp(&right.id));
    serving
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

/// What the connector provides for `app`, or `None` when it serves it not:
/// the surface of the provider a connect goes through ([`connect_provider`]),
/// since one connection is one grant.
pub(crate) fn surfaces(app: &ConnectorId, catalog: &[Provider]) -> Option<Surfaces> {
    connect_provider(app, catalog).map(|provider| surfaces_of(&provider.id, catalog))
}

/// The provider a user connecting `app` goes through: for an app whose API
/// Macro reads ([`API_FIRST_APPS`]) prefer one with its REST API; otherwise
/// one with an MCP server named like the app, else any with an MCP server,
/// else any. Ties go by id.
pub(crate) fn connect_provider<'a>(
    app: &ConnectorId,
    catalog: &'a [Provider],
) -> Option<&'a Provider> {
    let serving = serving(app, catalog);
    if API_FIRST_APPS.contains(&app.as_str()) {
        let api = |provider: &&&Provider| provider.api;
        let rest = serving
            .iter()
            .find(|provider| api(provider) && plain_slug(&provider.id) == app.as_str())
            .or_else(|| serving.iter().find(api))
            .copied();
        if rest.is_some() {
            return rest;
        }
    }
    let mcp = |provider: &&&Provider| !provider.mcp.is_empty();
    serving
        .iter()
        .find(|provider| mcp(provider) && plain_slug(&provider.id) == app.as_str())
        .or_else(|| serving.iter().find(mcp))
        .or_else(|| serving.first())
        .copied()
}
