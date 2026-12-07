//! Which Macro app each of the connector service's providers serves, and
//! the service's catalog read through a short cache.
//!
//! Macro addresses apps by its catalog slugs (`gmail`, `google_drive`,
//! `slack`), the ids importers, tool selection and the web key connections
//! by. The service names providers its own way, one per auth surface:
//! `notion-mcp` is Notion's MCP server and `notion` its REST API, so two
//! providers can serve one app. A provider serves the app its id names once
//! `-mcp` is dropped and `-` becomes `_`, unless [`PROVIDER_APPS`] says
//! otherwise. A connect goes through the app's MCP provider unless it asks
//! for its API ([`ConnectSurface::Api`]: an import, whose importer reads the
//! REST provider); [`connect_provider`] picks. A reconnect (no surface,
//! while the user's connection needs reauthorizing) goes through that
//! connection's own provider instead (`connector_service::reconnecting`).

use connector_core::model::{Provider, ProviderId, ProviderKind};
use connector_core::ports::inbound::Connect;
use connectors_core::models::{ConnectSurface, ConnectorId, Surfaces};
use rootcause::Report;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::Mutex;
use url::Url;

#[cfg(test)]
mod test;

/// How long the service's catalog is reused before it is read again.
const CATALOG_TTL: Duration = Duration::from_secs(300);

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

/// REST providers whose token also serves the vendor's own MCP server, with
/// that server's endpoint: one consent covers both, and the service's proxy
/// reaches the server as a base-URL override (its host is in the provider's
/// `allowed_hosts`). Linear's and Google Drive's definitions say so (Connect's
/// `serves_mcp`); no other provider's does.
const API_MCP_SERVERS: &[(&str, &str)] = &[
    ("google-drive", "https://drivemcp.googleapis.com/mcp/v1"),
    ("linear", "https://mcp.linear.app/mcp"),
];

/// The vendor MCP server a REST provider's token also serves, if any
/// ([`API_MCP_SERVERS`]).
pub(crate) fn api_mcp_server(provider: &ProviderId) -> Option<Url> {
    API_MCP_SERVERS
        .iter()
        .find(|(known, _)| *known == provider.0)
        .and_then(|(_, url)| Url::parse(url).ok())
}

/// Apps whose connect flow starts with a provider other than the default
/// (the MCP provider named like the app): the provider their background
/// work needs. Granola's sync reads its REST API.
const CONNECT_PROVIDERS: &[(&str, &str)] = &[("granola", "granola")];

/// The app `provider` serves, or `None` when its id reads as no app slug.
pub(crate) fn app_of(provider: &ProviderId) -> Option<ConnectorId> {
    let id = provider.0.as_str();
    if let Some((_, app)) = PROVIDER_APPS.iter().find(|(known, _)| *known == id) {
        return ConnectorId::parse(app).ok();
    }
    ConnectorId::parse(&plain_slug(id)).ok()
}

/// A provider id read as a slug: `-mcp` dropped, `-` as `_`.
fn plain_slug(id: &str) -> String {
    id.strip_suffix("-mcp").unwrap_or(id).replace('-', "_")
}

/// Whether a provider is an MCP server: what the catalog says, or for a
/// provider the catalog no longer lists, its id.
pub(crate) fn is_mcp(provider: &ProviderId, catalog: &[Provider]) -> bool {
    catalog
        .iter()
        .find(|listed| listed.id == *provider)
        .map_or(provider.0.ends_with("-mcp"), |listed| {
            listed.kind == ProviderKind::Mcp
        })
}

/// What the service provides for `app`: MCP when one of its providers is
/// an MCP server, the API when one is a REST API.
pub(crate) fn surfaces(app: &ConnectorId, catalog: &[Provider]) -> Option<Surfaces> {
    let serving: Vec<&Provider> = catalog
        .iter()
        .filter(|provider| app_of(&provider.id).as_ref() == Some(app))
        .collect();
    if serving.is_empty() {
        return None;
    }
    let mcp = serving.iter().any(|provider| {
        provider.kind == ProviderKind::Mcp || api_mcp_server(&provider.id).is_some()
    });
    let api = serving
        .iter()
        .any(|provider| provider.kind == ProviderKind::Api);
    Some(Surfaces::new(mcp, api))
}

/// The provider a user connecting `app` is sent through. Asked for a
/// `surface`, the app's provider of that kind (the API's for an import; the
/// MCP one named like the app first), falling back to the default when the
/// app has none. Otherwise the default: the app's configured provider, else
/// its MCP provider named like the app, else any of its MCP providers, else
/// its REST API. Ties are broken by id.
pub(crate) fn connect_provider(
    app: &ConnectorId,
    catalog: &[Provider],
    surface: Option<ConnectSurface>,
) -> Option<ProviderId> {
    let mut serving: Vec<&Provider> = catalog
        .iter()
        .filter(|provider| app_of(&provider.id).as_ref() == Some(app))
        .collect();
    serving.sort_by(|left, right| left.id.cmp(&right.id));

    let named_like_app = |provider: &&&Provider| plain_slug(&provider.id.0) == app.as_str();
    let mcp = |provider: &&&Provider| provider.kind == ProviderKind::Mcp;
    let api = |provider: &&&Provider| provider.kind == ProviderKind::Api;

    let asked = match surface {
        Some(ConnectSurface::Api) => serving
            .iter()
            .find(|provider| api(provider) && named_like_app(provider))
            .or_else(|| serving.iter().find(api)),
        Some(ConnectSurface::Mcp) => serving
            .iter()
            .find(|provider| mcp(provider) && named_like_app(provider))
            .or_else(|| serving.iter().find(mcp)),
        None => None,
    };
    if let Some(provider) = asked {
        return Some(provider.id.clone());
    }

    if let Some((_, configured)) = CONNECT_PROVIDERS
        .iter()
        .find(|(configured_app, _)| *configured_app == app.as_str())
        && let Some(provider) = serving.iter().find(|provider| provider.id.0 == *configured)
    {
        return Some(provider.id.clone());
    }

    serving
        .iter()
        .find(|provider| mcp(provider) && named_like_app(provider))
        .or_else(|| serving.iter().find(mcp))
        .or_else(|| serving.first())
        .map(|provider| provider.id.clone())
}

/// The service's provider catalog, read at most once per [`CATALOG_TTL`].
/// A failed read is not cached.
pub(crate) struct ProviderCatalog {
    service: Arc<dyn Connect>,
    cached: Mutex<Option<(Instant, Arc<Vec<Provider>>)>>,
}

impl ProviderCatalog {
    /// The catalog `service` lists.
    pub(crate) fn new(service: Arc<dyn Connect>) -> Self {
        Self {
            service,
            cached: Mutex::new(None),
        }
    }

    /// Every provider the service lists.
    #[tracing::instrument(name = "connector_service.providers", skip_all, fields(cached = tracing::field::Empty), err)]
    pub(crate) async fn providers(&self) -> Result<Arc<Vec<Provider>>, Report> {
        let mut cached = self.cached.lock().await;
        if let Some((read_at, providers)) = cached.as_ref()
            && read_at.elapsed() < CATALOG_TTL
        {
            tracing::Span::current().record("cached", true);
            return Ok(providers.clone());
        }
        tracing::Span::current().record("cached", false);

        let providers = Arc::new(self.service.providers().await.map_err(Report::new)?);
        *cached = Some((Instant::now(), providers.clone()));
        Ok(providers)
    }
}
