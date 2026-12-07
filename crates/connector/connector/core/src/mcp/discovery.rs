//! Discovery: the unauthenticated probe, protected resource metadata
//! (RFC 9728), authorization server metadata (RFC 8414, else OpenID
//! Connect discovery), and a cache for both.
//!
//! How far a server can send the service: the user picks the server, the
//! server picks its authorization servers (first three tried), and each
//! authorization server names its endpoints. Resource metadata must be on
//! the server's own origin and describe the server; AS metadata must name
//! exactly the issuer it was fetched for. Redirects are never followed.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use bytes::Bytes;
use serde::Deserialize;
use url::Url;

use super::PROTOCOL_VERSION;
use super::challenge::{Challenge, bearer};
use super::server_url::{has_public_host, text};
use crate::model::{Error, Result, Scope};
use crate::ports::outbound::{Clock, Transport};

/// Discovery documents are kept at least this long, at most a day, and an
/// hour when the server says nothing (`Cache-Control: max-age`).
const MIN_TTL_SECS: u64 = 300;
const MAX_TTL_SECS: u64 = 86_400;
const DEFAULT_TTL_SECS: u64 = 3_600;
/// At most this many listed authorization servers are tried.
const MAX_AUTH_SERVERS: usize = 3;
/// At most this many documents of each kind are cached.
const MAX_CACHED: usize = 10_000;

const RESOURCE_SUFFIX: &str = "oauth-protected-resource";
const OAUTH_AS_SUFFIX: &str = "oauth-authorization-server";
const OPENID_SUFFIX: &str = "openid-configuration";
const OFFLINE_ACCESS: &str = "offline_access";
const JSON: &str = "application/json";

/// What the server says about itself, checked.
#[derive(Clone, Debug)]
pub(crate) struct ResourceMetadata {
    /// The server's resource identifier exactly as it wrote it; sent as
    /// `resource` on authorize, token and refresh requests.
    pub(crate) resource: String,
    /// Issuer identifiers, exactly as written.
    pub(crate) authorization_servers: Vec<String>,
    pub(crate) scopes_supported: Vec<Scope>,
}

/// What an authorization server says about itself, checked.
#[derive(Clone, Debug)]
pub(crate) struct AuthServerMetadata {
    /// Exactly as the resource metadata named it (and the document repeats).
    pub(crate) issuer: String,
    pub(crate) authorization_endpoint: Url,
    pub(crate) token_endpoint: Url,
    pub(crate) registration_endpoint: Option<Url>,
    pub(crate) revocation_endpoint: Option<Url>,
    /// OpenID Connect userinfo, where the server lists one.
    pub(crate) userinfo_endpoint: Option<Url>,
    pub(crate) scopes_supported: Vec<Scope>,
    /// With RFC 8414's default (`client_secret_basic`) filled in.
    pub(crate) token_endpoint_auth_methods: Vec<String>,
    pub(crate) client_id_metadata_document_supported: bool,
    pub(crate) iss_parameter_supported: bool,
}

/// Everything found for one server at connect time.
#[derive(Clone, Debug)]
pub(crate) struct Discovered {
    pub(crate) resource: ResourceMetadata,
    pub(crate) auth: AuthServerMetadata,
    /// `scope` from the probe's 401, if any.
    pub(crate) challenged: Vec<Scope>,
}

impl Discovered {
    /// The MCP scope-selection order: the challenge's scopes, else the
    /// server's `scopes_supported`; plus `offline_access` when the
    /// authorization server offers it.
    pub(crate) fn default_scopes(&self) -> Vec<Scope> {
        let mut scopes = if self.challenged.is_empty() {
            self.resource.scopes_supported.clone()
        } else {
            self.challenged.clone()
        };
        let offline = Scope(OFFLINE_ACCESS.into());
        if self.auth.scopes_supported.contains(&offline) && !scopes.contains(&offline) {
            scopes.push(offline);
        }
        scopes
    }
}

#[derive(Deserialize)]
struct RawResource {
    resource: Option<String>,
    #[serde(default)]
    authorization_servers: Vec<String>,
    #[serde(default)]
    scopes_supported: Vec<String>,
}

#[derive(Deserialize)]
struct RawAuthServer {
    issuer: Option<String>,
    authorization_endpoint: Option<String>,
    token_endpoint: Option<String>,
    registration_endpoint: Option<String>,
    revocation_endpoint: Option<String>,
    userinfo_endpoint: Option<String>,
    #[serde(default)]
    scopes_supported: Vec<String>,
    response_types_supported: Option<Vec<String>>,
    code_challenge_methods_supported: Option<Vec<String>>,
    token_endpoint_auth_methods_supported: Option<Vec<String>>,
    #[serde(default)]
    client_id_metadata_document_supported: bool,
    #[serde(default)]
    authorization_response_iss_parameter_supported: bool,
}

struct Cached<T> {
    until: u64,
    value: T,
}

type Cache<T> = Mutex<HashMap<String, Cached<T>>>;

/// Fetches and checks discovery documents, and keeps them until they
/// expire. Errors are never cached. One per catalog, shared by its MCP specs.
pub(crate) struct Discovery {
    clock: Arc<dyn Clock>,
    resources: Cache<ResourceMetadata>,
    servers: Cache<AuthServerMetadata>,
}

impl Discovery {
    pub(crate) fn new(clock: Arc<dyn Clock>) -> Self {
        Discovery {
            clock,
            resources: Mutex::default(),
            servers: Mutex::default(),
        }
    }

    /// The whole chain: probe, resource metadata, authorization server
    /// metadata (the first listed server that answers properly).
    #[tracing::instrument(skip_all, fields(server = %text(server_url)))]
    pub(crate) async fn discover(
        &self,
        http: &dyn Transport,
        server_url: &Url,
    ) -> Result<Discovered> {
        let challenge = probe(http, server_url).await?;
        let hint = challenge
            .as_ref()
            .and_then(|c| c.param("resource_metadata"))
            .map(str::to_owned);
        let challenged = challenge.map(|c| c.scopes()).unwrap_or_default();
        let resource = self
            .resource_metadata(http, server_url, hint.as_deref())
            .await?;

        let mut first_error = None;
        for issuer in resource.authorization_servers.iter().take(MAX_AUTH_SERVERS) {
            match self.auth_server(http, issuer).await {
                Ok(auth) => {
                    return Ok(Discovered {
                        resource,
                        auth,
                        challenged,
                    });
                }
                Err(e) => {
                    first_error.get_or_insert(e);
                }
            }
        }
        Err(first_error.unwrap_or_else(|| {
            Error::Invalid("the MCP server lists no authorization server".into())
        }))
    }

    /// RFC 9728: from the URL the 401 named (on the server's origin only),
    /// else the well-known URLs, under the server's path, then at the root.
    async fn resource_metadata(
        &self,
        http: &dyn Transport,
        server_url: &Url,
        hint: Option<&str>,
    ) -> Result<ResourceMetadata> {
        // Keyed by the server and where the document was found: a 401
        // naming a new location (RFC 9728 section 5.2) is fetched afresh.
        let key = format!("{server_url} {}", hint.unwrap_or_default());
        if let Some(hit) = self.hit(&self.resources, &key) {
            return Ok(hit);
        }

        let locations = match hint {
            Some(h) => {
                let url = https("resource_metadata URL", h)?;
                if url.origin() != server_url.origin() {
                    return Err(Error::Invalid(format!(
                        "the MCP server sent its metadata location on another host ({h}); it must be on {}",
                        server_url.host_str().unwrap_or_default()
                    )));
                }
                vec![url]
            }
            None => well_known(server_url, RESOURCE_SUFFIX, false),
        };

        for url in locations {
            let Some((body, ttl)) = get_json(http, &url).await? else {
                continue;
            };
            let doc = check_resource(server_url, &body)?;
            self.put(&self.resources, key, ttl, doc.clone());
            return Ok(doc);
        }
        Err(Error::Invalid(format!(
            "{} doesn't publish OAuth metadata (RFC 9728); check the URL",
            text(server_url)
        )))
    }

    /// RFC 8414, else OpenID Connect discovery, in the order the MCP spec
    /// gives. The document must name the issuer it was fetched for, exactly.
    pub(crate) async fn auth_server(
        &self,
        http: &dyn Transport,
        issuer: &str,
    ) -> Result<AuthServerMetadata> {
        if let Some(hit) = self.hit(&self.servers, issuer) {
            return Ok(hit);
        }
        let issuer_url = https("authorization server", issuer)?;
        if !has_public_host(&issuer_url) {
            return Err(Error::Invalid(format!(
                "authorization server {issuer} isn't on a public host name"
            )));
        }
        if issuer_url.query().is_some() {
            return Err(Error::Invalid(format!(
                "authorization server {issuer} has a query in its issuer"
            )));
        }

        let mut locations = well_known(&issuer_url, OAUTH_AS_SUFFIX, false);
        locations.extend(well_known(&issuer_url, OPENID_SUFFIX, true));
        for url in locations {
            let Some((body, ttl)) = get_json(http, &url).await? else {
                continue;
            };
            let raw: RawAuthServer = serde_json::from_slice(&body)
                .map_err(|_| Error::Invalid(format!("{issuer}'s metadata is not valid JSON")))?;
            let doc = check_auth_server(issuer, raw)?;
            self.put(&self.servers, issuer.to_owned(), ttl, doc.clone());
            return Ok(doc);
        }
        Err(Error::Invalid(format!(
            "authorization server {issuer} publishes no metadata (RFC 8414 or OpenID Connect)"
        )))
    }

    fn hit<T: Clone>(&self, cache: &Cache<T>, key: &str) -> Option<T> {
        let now = self.clock.now();
        let cache = cache.lock().unwrap_or_else(PoisonError::into_inner);
        cache
            .get(key)
            .filter(|c| c.until > now)
            .map(|c| c.value.clone())
    }

    /// Keeps `value` for `ttl` seconds. A full cache drops what has expired
    /// first, and skips caching if that isn't enough.
    fn put<T>(&self, cache: &Cache<T>, key: String, ttl: u64, value: T) {
        let now = self.clock.now();
        let mut cache = cache.lock().unwrap_or_else(PoisonError::into_inner);
        if cache.len() >= MAX_CACHED {
            cache.retain(|_, c| c.until > now);
        }
        if cache.len() < MAX_CACHED {
            let until = now.saturating_add(ttl);
            cache.insert(key, Cached { until, value });
        }
    }
}

/// Checks a resource metadata document against the server it is for.
fn check_resource(server_url: &Url, body: &[u8]) -> Result<ResourceMetadata> {
    let raw: RawResource = serde_json::from_slice(body).map_err(|_| {
        Error::Invalid("the MCP server's resource metadata is not valid JSON".into())
    })?;
    let resource = raw
        .resource
        .ok_or_else(|| Error::Invalid("the MCP server's metadata has no `resource`".into()))?;
    let parsed = https("resource", &resource)?;
    if parsed.query().is_some() || !covers(&parsed, server_url) {
        return Err(Error::Invalid(format!(
            "the MCP server's metadata describes a different resource ({resource}), not {}",
            text(server_url)
        )));
    }
    if raw.authorization_servers.is_empty() {
        return Err(Error::Invalid(
            "the MCP server lists no authorization server".into(),
        ));
    }
    Ok(ResourceMetadata {
        resource,
        authorization_servers: raw.authorization_servers,
        scopes_supported: raw.scopes_supported.into_iter().map(Scope).collect(),
    })
}

/// Checks an authorization server's metadata against the issuer it was
/// fetched for: the same issuer, PKCE S256, the code flow, https endpoints.
fn check_auth_server(issuer: &str, raw: RawAuthServer) -> Result<AuthServerMetadata> {
    let named = raw.issuer.unwrap_or_default();
    if named != issuer {
        return Err(Error::Invalid(format!(
            "authorization server metadata fetched for {issuer} names a different issuer ({named}); refused"
        )));
    }
    let offers_s256 = raw
        .code_challenge_methods_supported
        .unwrap_or_default()
        .iter()
        .any(|m| m == "S256");
    if !offers_s256 {
        return Err(Error::Invalid(format!(
            "{issuer} doesn't support PKCE with S256, which MCP requires"
        )));
    }
    if raw
        .response_types_supported
        .is_some_and(|r| !r.iter().any(|t| t == "code"))
    {
        return Err(Error::Invalid(format!(
            "{issuer} doesn't support the authorization code flow"
        )));
    }

    let required = |what: &str, value: Option<String>| -> Result<Url> {
        let value = value.ok_or_else(|| Error::Invalid(format!("{issuer} has no {what}")))?;
        https(what, &value)
    };
    let optional = |what: &str, value: Option<String>| -> Result<Option<Url>> {
        value.map(|v| https(what, &v)).transpose()
    };
    Ok(AuthServerMetadata {
        authorization_endpoint: required("authorization_endpoint", raw.authorization_endpoint)?,
        token_endpoint: required("token_endpoint", raw.token_endpoint)?,
        registration_endpoint: optional("registration_endpoint", raw.registration_endpoint)?,
        revocation_endpoint: optional("revocation_endpoint", raw.revocation_endpoint)?,
        // Opportunistic: a bad one only means no userinfo.
        userinfo_endpoint: optional("userinfo_endpoint", raw.userinfo_endpoint)
            .ok()
            .flatten(),
        scopes_supported: raw.scopes_supported.into_iter().map(Scope).collect(),
        token_endpoint_auth_methods: raw
            .token_endpoint_auth_methods_supported
            .unwrap_or_else(|| vec!["client_secret_basic".into()]),
        client_id_metadata_document_supported: raw.client_id_metadata_document_supported,
        iss_parameter_supported: raw.authorization_response_iss_parameter_supported,
        issuer: named,
    })
}

/// An https URL with a host, no fragment and no user info.
pub(crate) fn https(what: &str, s: &str) -> Result<Url> {
    match Url::parse(s) {
        Ok(u)
            if u.scheme() == "https"
                && u.host_str().is_some()
                && u.fragment().is_none()
                && u.username().is_empty()
                && u.password().is_none() =>
        {
            Ok(u)
        }
        _ => Err(Error::Invalid(format!(
            "the MCP server's {what} is not an https URL: {s}"
        ))),
    }
}

/// Whether `resource` is the server or a parent path on its origin.
fn covers(resource: &Url, server: &Url) -> bool {
    let resource_path = resource.path().trim_end_matches('/');
    let server_path = server.path().trim_end_matches('/');
    let under =
        server_path == resource_path || server_path.starts_with(&format!("{resource_path}/"));
    resource.origin() == server.origin() && under
}

/// Well-known URLs for `base`: inserted after the host
/// (`/.well-known/{suffix}/path`); for resource metadata also at the root;
/// with `append` also after the path (`/path/.well-known/{suffix}`, OpenID
/// Connect's form). A root URL has one.
fn well_known(base: &Url, suffix: &str, append: bool) -> Vec<Url> {
    let path = base.path().trim_end_matches('/');
    let at = |p: String| {
        let mut u = base.clone();
        u.set_path(&p);
        u.set_query(None);
        u
    };
    let mut out = vec![at(format!("/.well-known/{suffix}{path}"))];
    if !path.is_empty() {
        if suffix == RESOURCE_SUFFIX {
            out.push(at(format!("/.well-known/{suffix}")));
        } else if append {
            out.push(at(format!("{path}/.well-known/{suffix}")));
        }
    }
    out
}

/// The JSON-RPC `server/discover` request MCP sends first, as bytes.
pub(crate) fn discover_body() -> Bytes {
    let body = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "server/discover",
        "params": { "_meta": {
            "io.modelcontextprotocol/protocolVersion": PROTOCOL_VERSION,
            "io.modelcontextprotocol/clientCapabilities": {},
        }},
    });
    Bytes::from(body.to_string())
}

/// A `server/discover` POST to `uri`, without credentials.
pub(crate) fn discover_request(uri: &str) -> Result<http::Request<Bytes>> {
    http::Request::post(uri)
        .header(http::header::CONTENT_TYPE, JSON)
        .header(http::header::ACCEPT, "application/json, text/event-stream")
        .header("MCP-Protocol-Version", PROTOCOL_VERSION)
        .header("Mcp-Method", "server/discover")
        .body(discover_body())
        .map_err(|_| Error::Invalid(format!("bad MCP server URL {uri}")))
}

/// The unauthenticated first request. Returns the Bearer challenge of a 401;
/// `None` when the server answers something else worth looking past.
async fn probe(http: &dyn Transport, server_url: &Url) -> Result<Option<Challenge>> {
    let res = http.send(discover_request(server_url.as_str())?).await?;
    match res.status().as_u16() {
        401 => Ok(bearer(res.headers())),
        200..=299 => Err(Error::Invalid(
            "this MCP server answers without sign-in; servers that need no authorization aren't supported yet"
                .into(),
        )),
        300..=399 => Err(Error::Invalid(
            "the MCP server URL redirects; paste the URL it redirects to".into(),
        )),
        429 | 500..=599 => Err(Error::Unavailable),
        // Try the well-known URLs anyway.
        _ => Ok(None),
    }
}

/// GETs a JSON document. `None` when it isn't there (any 3xx or 4xx:
/// redirects are never followed). The second value is how long it may be
/// cached.
async fn get_json(http: &dyn Transport, url: &Url) -> Result<Option<(Bytes, u64)>> {
    let req = http::Request::get(url.as_str())
        .header(http::header::ACCEPT, JSON)
        .body(Bytes::new())
        .map_err(|_| Error::Invalid(format!("bad URL {url}")))?;
    let res = http.send(req).await?;
    match res.status().as_u16() {
        200 => Ok(Some((res.body().clone(), ttl(res.headers())))),
        429 | 500..=599 => Err(Error::Unavailable),
        _ => Ok(None),
    }
}

/// `Cache-Control: max-age`, clamped; `no-store` or `no-cache` get the minimum.
fn ttl(headers: &http::HeaderMap) -> u64 {
    let mut max_age = None;
    let mut no_store = false;
    for value in headers.get_all(http::header::CACHE_CONTROL) {
        for directive in value.to_str().unwrap_or_default().split(',') {
            let directive = directive.trim().to_ascii_lowercase();
            if directive == "no-store" || directive == "no-cache" {
                no_store = true;
            } else if let Some(n) = directive.strip_prefix("max-age=") {
                max_age = n.trim_matches('"').parse::<u64>().ok();
            }
        }
    }
    if no_store {
        return MIN_TTL_SECS;
    }
    max_age
        .unwrap_or(DEFAULT_TTL_SECS)
        .clamp(MIN_TTL_SECS, MAX_TTL_SECS)
}

#[cfg(test)]
mod test;
