//! Which Macro app each of the connector's providers serves.
//!
//! Macro addresses apps by its catalog slugs (`gmail`, `google_drive`); the
//! connector names a provider per auth surface (`notion-mcp` for Notion's
//! MCP server, `notion` for its REST API). A provider serves the app its id
//! names once `-mcp` is dropped and `-` becomes `_`, unless
//! [`PROVIDER_APPS`] says otherwise.

use connector_client::wire::{Provider, ProviderKind};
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

/// The vendor MCP server a REST provider's grant also serves (Linear's,
/// Google Drive's), as the connector's catalog lists it (`mcp_url`).
pub(crate) fn api_mcp_server(provider: &str, catalog: &[Provider]) -> Option<url::Url> {
    catalog
        .iter()
        .find(|listed| listed.id == provider)
        .and_then(|listed| listed.mcp_url.clone())
}

/// Apps whose connection must give their REST API, because Macro's
/// importers (or Granola's sync) read it. Prefer REST when available;
/// otherwise connect over MCP so agents still get tools.
const API_FIRST_APPS: &[&str] = &["attio", "clickup", "granola", "hubspot", "jira"];

/// Apps Macro connects with its own registered OAuth clients (the GitHub
/// account link, email and calendar, Slack's MCP sign-in): they stay
/// Macro's, so the connector never serves them, whatever it lists.
pub(crate) const MACRO_OWNED_APPS: &[&str] = &[
    "github",
    "gmail",
    "google_calendar",
    "microsoft_outlook",
    "microsoft_outlook_calendar",
    "slack",
];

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

/// The surfaces a connection through `provider` gives: MCP for an MCP
/// server, the API for a REST API (and MCP too where its token serves the
/// vendor's MCP server). A provider the catalog no longer lists is read from
/// its id.
pub(crate) fn surfaces_of(provider: &str, catalog: &[Provider]) -> Surfaces {
    let mcp_server = catalog
        .iter()
        .find(|listed| listed.id == provider)
        .map_or(provider.ends_with("-mcp"), |listed| {
            listed.kind == ProviderKind::Mcp
        });
    // A REST provider whose token also serves the vendor's MCP server
    // gives both.
    Surfaces::new(
        mcp_server || api_mcp_server(provider, catalog).is_some(),
        !mcp_server,
    )
}

/// What the connector provides for `app`, or `None` when it serves it not:
/// the surface of the provider a connect goes through ([`connect_provider`]),
/// since one connection is one grant.
pub(crate) fn surfaces(app: &ConnectorId, catalog: &[Provider]) -> Option<Surfaces> {
    connect_provider(app, catalog).map(|provider| surfaces_of(&provider.id, catalog))
}

/// The provider a user connecting `app` goes through: for an app whose API
/// Macro reads ([`API_FIRST_APPS`]) prefer its REST provider; otherwise
/// its MCP provider named like the app, else any MCP provider, else its
/// REST API. Ties go by id.
pub(crate) fn connect_provider<'a>(
    app: &ConnectorId,
    catalog: &'a [Provider],
) -> Option<&'a Provider> {
    if MACRO_OWNED_APPS.contains(&app.as_str()) {
        return None;
    }
    let serving = serving(app, catalog);
    if API_FIRST_APPS.contains(&app.as_str()) {
        let api = |provider: &&&Provider| provider.kind == ProviderKind::Api;
        let rest = serving
            .iter()
            .find(|provider| api(provider) && plain_slug(&provider.id) == app.as_str())
            .or_else(|| serving.iter().find(api))
            .copied();
        if rest.is_some() {
            return rest;
        }
    }
    let mcp = |provider: &&&Provider| provider.kind == ProviderKind::Mcp;
    serving
        .iter()
        .find(|provider| mcp(provider) && plain_slug(&provider.id) == app.as_str())
        .or_else(|| serving.iter().find(mcp))
        .or_else(|| serving.first())
        .copied()
}
