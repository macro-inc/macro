//! Remote MCP servers: MCP authorization, revision 2026-07-28.
//!
//! A server the user names by URL is its own provider, `mcp:host/path`; a
//! catalog definition with connect `mcp_oauth` is the server at
//! `api.base_url` + `api.mcp_endpoint` under the definition's own ID. Either
//! way the spec is built without network. When the user connects, the
//! connect method probes the server, reads its protected resource metadata
//! (RFC 9728) and its authorization server's metadata (RFC 8414 or OpenID
//! Connect), picks a client (the service's Client ID Metadata Document, else
//! a dynamic registration, RFC 7591, kept per issuer in `ClientRegistry`),
//! and redirects with PKCE S256 (RFC 7636), `resource` (RFC 8707) and the
//! challenged scopes. The callback checks `state` and `iss` (RFC 9207)
//! before the code goes anywhere.
//!
//! - `server_url`: the canonical form of a pasted URL and the provider ID.
//! - `challenge`: `WWW-Authenticate` parsing.
//! - `discovery`: the probe, both metadata documents, and their cache.
//! - `client`: choosing or registering the client at an issuer.
//! - `oauth`: PKCE and token-endpoint requests.
//! - `connect`: the connect method.
//! - `parts`: identify, endpoints, signer, classify, refresher, revoker.

mod challenge;
mod client;
mod connect;
mod discovery;
mod oauth;
mod parts;
mod server_url;

#[cfg(test)]
mod fakes;

use std::collections::BTreeMap;
use std::sync::Arc;

use bytes::Bytes;
use url::Url;

use crate::catalog::CatalogEnv;
use crate::model::{
    ConnectionConfig, Error, Provider, ProviderId, ProviderKind, Result, ScopeInfo,
};
use crate::ports::outbound::{ClientRegistry, Clock};
use crate::provider::ProviderSpec;
use crate::provider_def::{AuthDef, ConnectDef, ProviderDef};

pub use server_url::{canonical_server_url, mcp_provider_id, server_url_of};

use connect::{Asks, McpConnect, ServerOf, subdomain_field};
use discovery::Discovery;
use parts::{McpClassify, McpEndpoints, McpIdentify, McpRefresher, McpRevoker, McpSigner};

/// The MCP revision this module follows; sent on the discovery probe.
pub const PROTOCOL_VERSION: &str = "2026-07-28";

/// Config keys an MCP connection saves.
pub const SERVER_URL: &str = "server_url";
pub const RESOURCE: &str = "resource";
pub const ISSUER: &str = "issuer";
/// The client the grant was issued to: the pipelines' issuing-client key.
pub const CLIENT_ID: &str = crate::conventions::ISSUING_CLIENT_KEY;

/// Where the service hosts its Client ID Metadata Document, under its public origin.
const CLIENT_METADATA_PATH: &str = "/v1/oauth/client-metadata.json";
/// The service's OAuth callback, under its public origin.
const CALLBACK_PATH: &str = "/v1/oauth/callback";
/// The `hooks` entry naming a definition's connect variant.
const CONNECT_HOOK: &str = "connect";
/// Asks for the Zendesk subdomain before MCP authorization.
const ZENDESK_SUBDOMAIN: &str = "zendesk_subdomain";
const ZENDESK_SUBDOMAIN_LABEL: &str = "Zendesk subdomain";
const ZENDESK_SUBDOMAIN_NOTE: &str =
    "The first part of your Zendesk address: for yourcompany.zendesk.com, enter yourcompany.";
/// The name authorization servers show on consent screens.
const CLIENT_NAME: &str = "Macro Connect";

/// What every MCP part shares. Cheap to clone.
#[derive(Clone)]
pub(crate) struct McpDeps {
    /// The service's client ID at every authorization server that takes
    /// Client ID Metadata Documents: the document's URL.
    pub(crate) cimd_client_id: Url,
    pub(crate) discovery: Arc<Discovery>,
    pub(crate) clients: Arc<dyn ClientRegistry>,
    pub(crate) clock: Arc<dyn Clock>,
}

/// Builds MCP provider specs. One per catalog: it holds the discovery cache
/// every MCP spec shares.
pub struct Mcp {
    deps: McpDeps,
}

impl Mcp {
    /// Takes the client registry and clock from `env`, and derives the CIMD
    /// client ID from its public origin. No secrets are needed.
    pub fn new(env: &CatalogEnv) -> Result<Mcp> {
        let cimd_client_id = at_origin(&env.public_origin, CLIENT_METADATA_PATH)?;
        Ok(Mcp {
            deps: McpDeps {
                cimd_client_id,
                discovery: Arc::new(Discovery::new(env.clock.clone())),
                clients: env.clients.clone(),
                clock: env.clock.clone(),
            },
        })
    }

    /// The spec to connect a server the user named by URL, and the provider
    /// ID it is stored under. A URL that isn't a public https server is
    /// `Invalid`, with nothing fetched.
    pub fn for_server(&self, url: &Url) -> Result<(ProviderId, Arc<ProviderSpec>)> {
        let server = canonical_server_url(url.as_str())?;
        let id = mcp_provider_id(&server);
        let host = server.host_str().unwrap_or_default().to_owned();
        let info = Provider {
            id: id.clone(),
            name: host,
            kind: ProviderKind::Mcp,
            icon_url: None,
            scopes: Vec::new(),
        };
        Ok((
            id,
            Arc::new(self.spec(info, ServerOf::Fixed(server), Asks::default())),
        ))
    }

    /// The spec of a stored connection to a server named by URL. `None` when
    /// `id` isn't an `mcp:` ID; `Invalid` when the connection's saved
    /// `server_url` names another server than the ID.
    pub fn for_stored(
        &self,
        id: &ProviderId,
        config: &ConnectionConfig,
    ) -> Option<Result<Arc<ProviderSpec>>> {
        let from_id = server_url_of(id)?;
        Some(from_id.and_then(|server| {
            if let Some(saved) = config.0.get(SERVER_URL)
                && canonical_server_url(saved)? != server
            {
                return Err(Error::Invalid(
                    "the connection's config names a different MCP server than its provider".into(),
                ));
            }
            self.for_server(&server).map(|(_, spec)| spec)
        }))
    }

    /// The spec of a resolved definition whose connect is `mcp_oauth`: the
    /// server at `api.base_url` + `api.mcp_endpoint`, under `def.id`, asking
    /// for the definition's scopes and authorize parameters. Plain, so the
    /// catalog can swap a part (its own host lock) before sharing it.
    ///
    /// The `connect` hook `zendesk_subdomain` asks for the tenant's
    /// subdomain first, which fills `{subdomain}` in `base_url`; without it
    /// `base_url` can't have placeholders.
    pub fn for_def(&self, def: &ProviderDef) -> Result<ProviderSpec> {
        let bad = |why: &str| Error::Invalid(format!("provider {}: {why}", def.id.0));
        let Some(ConnectDef::McpOauth { scopes, params }) = &def.connect else {
            return Err(bad("connect is not mcp_oauth"));
        };
        let api = def
            .api
            .as_ref()
            .ok_or_else(|| bad("mcp_oauth needs an api section"))?;
        let endpoint = api
            .mcp_endpoint
            .as_deref()
            .ok_or_else(|| bad("mcp_oauth needs api.mcp_endpoint"))?;
        if !matches!(api.auth, AuthDef::Bearer) {
            return Err(bad("an MCP server's api.auth must be bearer"));
        }
        let template = format!("{}{endpoint}", api.base_url.trim_end_matches('/'));

        let server = match def.hooks.get(CONNECT_HOOK).map(String::as_str) {
            None if template.contains('{') => {
                return Err(bad(
                    "an MCP server's base_url can't have placeholders without a connect hook that fills them",
                ));
            }
            None => ServerOf::Fixed(canonical_server_url(&template)?),
            Some(ZENDESK_SUBDOMAIN) => ServerOf::Subdomain {
                template,
                field: subdomain_field(ZENDESK_SUBDOMAIN_LABEL, ZENDESK_SUBDOMAIN_NOTE),
            },
            Some(other) => return Err(bad(&format!("unknown MCP connect hook {other}"))),
        };
        let icon_url = def
            .icon_url
            .as_deref()
            .map(|u| Url::parse(u).map_err(|_| bad("icon_url is not a URL")))
            .transpose()?;
        let info = Provider {
            id: def.id.clone(),
            name: def.name.clone(),
            kind: ProviderKind::Mcp,
            icon_url,
            scopes: scope_infos(&def.scope_descriptions),
        };
        let asks = Asks {
            scopes: scopes.clone(),
            params: params.clone(),
        };
        Ok(self.spec(info, server, asks))
    }

    fn spec(&self, info: Provider, server: ServerOf, asks: Asks) -> ProviderSpec {
        let fixed = match &server {
            ServerOf::Fixed(url) => Some(url.clone()),
            ServerOf::Subdomain { .. } => None,
        };
        ProviderSpec {
            info,
            connect: Box::new(McpConnect::new(server, asks, self.deps.clone())),
            identify: Box::new(McpIdentify::new(fixed.clone())),
            endpoints: Box::new(McpEndpoints::new(fixed)),
            signer: Box::new(McpSigner),
            classify: Box::new(McpClassify),
            refresher: Some(Box::new(McpRefresher::new(self.deps.clone()))),
            revoker: Some(Box::new(McpRevoker::new(self.deps.clone()))),
        }
    }
}

fn scope_infos(descriptions: &BTreeMap<String, String>) -> Vec<ScopeInfo> {
    descriptions
        .iter()
        .map(|(scope, description)| ScopeInfo {
            scope: crate::model::Scope(scope.clone()),
            description: description.clone(),
        })
        .collect()
}

/// `path` on `origin`'s scheme, host and port.
fn at_origin(origin: &Url, path: &str) -> Result<Url> {
    if origin.cannot_be_a_base() || origin.host_str().is_none() {
        return Err(Error::Invalid(format!(
            "the service's public origin is not a URL with a host: {origin}"
        )));
    }
    let mut url = origin.clone();
    url.set_path(path);
    url.set_query(None);
    url.set_fragment(None);
    Ok(url)
}

/// The service's Client ID Metadata Document URL for `public_origin`: its
/// client ID at every authorization server that takes such documents.
pub fn client_metadata_url(public_origin: &Url) -> Result<Url> {
    at_origin(public_origin, CLIENT_METADATA_PATH)
}

/// The Client ID Metadata Document served at [`client_metadata_url`],
/// byte for byte: compact JSON, keys sorted. Static: nothing in it comes from
/// a request. A public client (a published document can't hold a secret);
/// PKCE protects the code.
pub fn client_metadata_document(public_origin: &Url) -> Result<Bytes> {
    let client_id = client_metadata_url(public_origin)?;
    let callback = at_origin(public_origin, CALLBACK_PATH)?;
    // Built in key order: serde_json keeps insertion order in this workspace.
    let doc = serde_json::json!({
        "client_id": client_id.as_str(),
        "client_name": CLIENT_NAME,
        "grant_types": ["authorization_code", "refresh_token"],
        "redirect_uris": [callback.as_str()],
        "response_types": ["code"],
        "token_endpoint_auth_method": "none",
    });
    serde_json::to_vec(&doc)
        .map(Bytes::from)
        .map_err(|_| Error::Unavailable)
}

#[cfg(test)]
mod test;
