#![deny(missing_docs)]
//! The connector service's private API over HTTP, for whoever calls the
//! service from outside its process (Macro, the `connector` CLI).
//!
//! [`ConnectorClient`] implements the service's inbound port traits
//! ([`Connect`], [`Connections`], [`Proxy`]) over the routes
//! `connector_inbound::private_router` serves, so code written against the
//! traits runs on the service in process or across the network unchanged.
//! [`events::verify_delivery`] checks the signature on the service's event
//! webhooks.
//!
//! # How each call crosses
//!
//! - Every request carries `Authorization: Bearer <token>` from a
//!   [`BearerTokens`] for the caller (the user the call acts for; with
//!   `Proxy::call_as`, also its agent and routine), and the current span's
//!   W3C trace context (`macro_tower_layers::inject_trace_headers`).
//!   `Connect::providers` names no user: it acts for the client's
//!   providers caller ([`ConnectorClient::with_providers_caller`]), or use
//!   [`ConnectorClient::providers_as`].
//! - `Connect` and `Connections`: the JSON routes. Each call is bounded by
//!   [`ClientOptions::call_timeout`].
//! - `Proxy`: `ANY /connections/{id}/proxy{path}`, the request's headers and
//!   body as given (its `Authorization` replaced by the Macro token), the
//!   path and query sent byte for byte. An absolute URI becomes the path
//!   plus `Base-Url-Override: {scheme}://{authority}`. The response comes
//!   back once its head is in; its body then streams, bounded only by
//!   [`ClientOptions::idle_timeout`] between reads. Redirects are never
//!   followed and bodies never decompressed: the provider's answer comes
//!   back as it sent it, minus hop-by-hop headers.
//! - A path the URL type would rewrite (dot segments, raw or
//!   percent-encoded, a backslash, characters it percent-encodes) is refused
//!   with `Invalid` and nothing is sent: sent as rewritten, it could name
//!   another route on the service. The service refuses dot segments anyway.
//!
//! # Errors
//!
//! An answer marked with the `connector-error` header is the service's own
//! error: its JSON body is the `Error`, read back as it was sent (by its kind
//! alone if the body doesn't parse). Unmarked answers:
//!
//! - On a JSON route, 404 and 405 (a path that routes nowhere, e.g. an empty
//!   ID) are `NotFound`; 429 is `RateLimited` (its `Retry-After`, else 1 s);
//!   anything else unsuccessful (a proxy in front of the service failing) is
//!   `Unavailable`, as is a success whose body isn't the route's JSON.
//! - On the proxy, every unmarked answer is the provider's, returned as is.
//!
//! The service unreachable, a timeout or a failed token mint is
//! `Unavailable`. Logs and spans carry statuses and error kinds, never a
//! body, token, path or query.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use bytes::Bytes;
use connector_core::model::{
    Body, BoxError, Caller, ConnectOptions, ConnectSession, ConnectTarget, Connection,
    ConnectionId, ERROR_HEADER, Error, MacroUserId, Provider, Result, Secret, SessionId,
    SessionOutcome,
};
use connector_core::ports::inbound::{Connect, Connections, Proxy};
use http::{HeaderMap, HeaderName, Method, StatusCode, header};
use http_body_util::BodyExt;
use serde::Serialize;
use serde::de::DeserializeOwned;
use tracing::field::Empty;
use tracing::{Instrument, Span};
use url::{Position, Url};

pub use connector_core as core;

pub mod events;

#[cfg(test)]
mod test;

/// The proxy route's base-URL override header, as the service names it.
pub const BASE_URL_OVERRIDE: &str = "base-url-override";

/// The span field each call records its outcome in (`ok` or an error kind).
const OUTCOME: &str = "connector.outcome";

/// Hop-by-hop headers (RFC 9110 §7.6.1), dropped from proxied answers.
const HOP_BY_HOP: [&str; 9] = [
    "connection",
    "keep-alive",
    "proxy-connection",
    "proxy-authenticate",
    "proxy-authorization",
    "te",
    "trailer",
    "transfer-encoding",
    "upgrade",
];

/// Seconds a `RateLimited` waits when the answer gave no `Retry-After`.
const DEFAULT_RETRY_AFTER_SECS: u64 = 1;

/// Mints the bearer token the service accepts for a caller (a connector
/// token; the service verifies it and takes the user, and for the audit the
/// agent, routine and token ID, from it).
///
/// `#[async_trait]`: held as `Arc<dyn BearerTokens>`, so the client isn't
/// generic over how tokens are made.
#[async_trait]
pub trait BearerTokens: Send + Sync {
    /// A token naming `caller.user`, and `caller.agent_id` and
    /// `caller.routine_id` when set. `caller.token_id` is a minter's to
    /// honour or replace (a minter that makes its own `jti` ignores it).
    /// Every port call but `Proxy::call_as` passes the user alone
    /// (`Caller::user`). An error fails the call before anything is sent;
    /// return `Unavailable` for an outage.
    async fn token(&self, caller: &Caller) -> Result<Secret>;
}

/// The same token for every call, whatever user it names: a CLI given
/// `--token`, where the token decides the user.
pub struct StaticToken(pub Secret);

#[async_trait]
impl BearerTokens for StaticToken {
    async fn token(&self, _caller: &Caller) -> Result<Secret> {
        Ok(self.0.clone())
    }
}

/// Timeouts. The defaults suit a caller in the service's network.
#[derive(Clone, Copy, Debug)]
pub struct ClientOptions {
    /// Opening a connection to the service.
    pub connect_timeout: Duration,
    /// A whole JSON call (`Connect`, `Connections`), answer read.
    pub call_timeout: Duration,
    /// The longest wait for the next bytes of a response (a proxied head or
    /// body chunk). A proxied body has no overall limit: it streams for as
    /// long as the provider sends.
    pub idle_timeout: Duration,
}

impl Default for ClientOptions {
    fn default() -> Self {
        ClientOptions {
            connect_timeout: Duration::from_secs(5),
            call_timeout: Duration::from_secs(60),
            idle_timeout: Duration::from_secs(300),
        }
    }
}

/// Why a [`ConnectorClient`] couldn't be built.
#[derive(Debug, thiserror::Error)]
pub enum BuildError {
    /// The base URL can't take path segments (e.g. `mailto:`) or isn't http(s).
    #[error("the connector service's base URL must be an http(s) URL")]
    BaseUrl,
    /// reqwest couldn't build its client (its TLS backend failed to load).
    #[error("the HTTP client could not be built")]
    Http(#[source] reqwest::Error),
}

/// The service's private API over HTTP: see the [crate docs](crate).
#[derive(Clone)]
pub struct ConnectorClient {
    http: reqwest::Client,
    base: Url,
    tokens: Arc<dyn BearerTokens>,
    providers_caller: Option<MacroUserId>,
    call_timeout: Duration,
}

impl ConnectorClient {
    /// A client for the service whose private API is at `base` (e.g.
    /// `http://connector:8080`, maybe with a path prefix), with `tokens`
    /// minting each call's bearer token, and the default [`ClientOptions`].
    pub fn new(base: Url, tokens: Arc<dyn BearerTokens>) -> std::result::Result<Self, BuildError> {
        ConnectorClient::with_options(base, tokens, ClientOptions::default())
    }

    /// [`ConnectorClient::new`] with `options`.
    pub fn with_options(
        mut base: Url,
        tokens: Arc<dyn BearerTokens>,
        options: ClientOptions,
    ) -> std::result::Result<Self, BuildError> {
        if !matches!(base.scheme(), "http" | "https") || base.cannot_be_a_base() {
            return Err(BuildError::BaseUrl);
        }
        base.set_query(None);
        base.set_fragment(None);
        let http = reqwest::Client::builder()
            .connect_timeout(options.connect_timeout)
            .read_timeout(options.idle_timeout)
            .redirect(reqwest::redirect::Policy::none())
            .no_gzip()
            .no_brotli()
            .no_deflate()
            .no_zstd()
            .build()
            .map_err(BuildError::Http)?;
        Ok(ConnectorClient {
            http,
            base,
            tokens,
            providers_caller: None,
            call_timeout: options.call_timeout,
        })
    }

    /// Who `Connect::providers` acts for (the route needs a user token; the
    /// port names no user). Without one, `providers` is `Invalid`.
    pub fn with_providers_caller(mut self, user: MacroUserId) -> Self {
        self.providers_caller = Some(user);
        self
    }

    /// The service's base URL.
    pub fn base_url(&self) -> &Url {
        &self.base
    }

    /// The MCP endpoint of connection `id`, an MCP provider: the proxy's
    /// root (`/connections/{id}/proxy/`). Point an MCP client's streamable
    /// HTTP transport here with the bearer token from [`BearerTokens`]; the
    /// service replaces it with the connection's credential.
    pub fn mcp_url(&self, id: &ConnectionId) -> Url {
        self.url(&["connections", &id.0, "proxy", ""])
    }

    /// `GET /providers` as `user`.
    pub async fn providers_as(&self, user: &MacroUserId) -> Result<Vec<Provider>> {
        let span = tracing::info_span!("connector_client.providers", connector.outcome = Empty);
        let url = self.url(&["providers"]);
        traced(span, self.json::<(), _>(user, Method::GET, url, None)).await
    }

    /// `base` with `segments` appended, each percent-encoded as one segment.
    fn url(&self, segments: &[&str]) -> Url {
        let mut url = self.base.clone();
        if let Ok(mut path) = url.path_segments_mut() {
            path.pop_if_empty().extend(segments);
        }
        url
    }

    /// Headers every request carries: the caller's bearer token and the
    /// current span's trace context.
    async fn headers(&self, caller: &Caller) -> Result<HeaderMap> {
        let token = self.tokens.token(caller).await.inspect_err(|error| {
            tracing::warn!(kind = kind(error), "the bearer token could not be minted");
        })?;
        let mut value = http::HeaderValue::try_from(format!("Bearer {}", token.0))
            .map_err(|_| Error::Invalid("the bearer token isn't a valid header value".into()))?;
        value.set_sensitive(true);
        let mut headers = HeaderMap::new();
        headers.insert(header::AUTHORIZATION, value);
        macro_tower_layers::inject_trace_headers(&mut headers);
        Ok(headers)
    }

    /// A JSON route: `body` as JSON, the answer read whole within
    /// `call_timeout`.
    async fn answer<B: Serialize>(
        &self,
        user: &MacroUserId,
        method: Method,
        url: Url,
        body: Option<&B>,
    ) -> Result<Answer> {
        let mut request = self
            .http
            .request(method, url)
            .headers(self.headers(&Caller::user(user.clone())).await?)
            .timeout(self.call_timeout);
        if let Some(body) = body {
            request = request.json(body);
        }
        let response = request.send().await.map_err(transport_error)?;
        let status = response.status();
        let headers = response.headers().clone();
        let body = response.bytes().await.map_err(transport_error)?;
        Ok(Answer {
            status,
            headers,
            body,
        })
    }

    /// A JSON route whose success is `T` as JSON.
    async fn json<B: Serialize, T: DeserializeOwned>(
        &self,
        user: &MacroUserId,
        method: Method,
        url: Url,
        body: Option<&B>,
    ) -> Result<T> {
        let answer = self.answer(user, method, url, body).await?;
        answer.check()?;
        serde_json::from_slice(&answer.body).map_err(|_| {
            tracing::warn!(
                status = answer.status.as_u16(),
                "the service's answer is not the route's JSON"
            );
            Error::Unavailable
        })
    }
}

/// An answer read whole.
pub(crate) struct Answer {
    pub(crate) status: StatusCode,
    pub(crate) headers: HeaderMap,
    pub(crate) body: Bytes,
}

impl Answer {
    /// `Ok` on a 2xx; else the error it is (see the crate docs).
    pub(crate) fn check(&self) -> Result<()> {
        if let Some(error) = service_error(self.status, &self.headers, &self.body) {
            return Err(error);
        }
        if self.status.is_success() {
            return Ok(());
        }
        tracing::warn!(
            status = self.status.as_u16(),
            "the service answered without {ERROR_HEADER}"
        );
        Err(match self.status {
            StatusCode::NOT_FOUND | StatusCode::METHOD_NOT_ALLOWED => Error::NotFound,
            StatusCode::TOO_MANY_REQUESTS => Error::RateLimited {
                retry_after_secs: retry_after(&self.headers),
            },
            _ => Error::Unavailable,
        })
    }
}

/// The service's own error, if the answer is marked as one: the `Error` its
/// JSON body holds, else the one its `connector-error` kind names (with
/// empty payloads where the kind can't carry them).
pub(crate) fn service_error(status: StatusCode, headers: &HeaderMap, body: &[u8]) -> Option<Error> {
    let marked = headers.get(ERROR_HEADER)?;
    if let Ok(error) = serde_json::from_slice::<Error>(body) {
        return Some(error);
    }
    let kind = marked.to_str().unwrap_or_default();
    tracing::warn!(
        status = status.as_u16(),
        kind,
        "a {ERROR_HEADER} answer without an Error body"
    );
    Some(match kind {
        "not_found" => Error::NotFound,
        "needs_reauth" => Error::NeedsReauth(ConnectionId(String::new())),
        "missing_scope" => Error::MissingScope { needed: Vec::new() },
        "rate_limited" => Error::RateLimited {
            retry_after_secs: retry_after(headers),
        },
        "invalid" => Error::Invalid(format!("the service refused the request ({status})")),
        _ => Error::Unavailable,
    })
}

/// `Retry-After` in seconds, else [`DEFAULT_RETRY_AFTER_SECS`].
fn retry_after(headers: &HeaderMap) -> u64 {
    headers
        .get(header::RETRY_AFTER)
        .and_then(|value| value.to_str().ok()?.parse().ok())
        .unwrap_or(DEFAULT_RETRY_AFTER_SECS)
}

/// A request that never got an answer: the service is unavailable.
fn transport_error(error: reqwest::Error) -> Error {
    tracing::warn!(
        timeout = error.is_timeout(),
        connect = error.is_connect(),
        "the connector service could not be reached"
    );
    Error::Unavailable
}

/// A fixed name for `error`, safe for spans and logs (never `Invalid`'s
/// message), as the service's `connector-error` header spells it.
pub fn kind(error: &Error) -> &'static str {
    match error {
        Error::NotFound => "not_found",
        Error::NeedsReauth(_) => "needs_reauth",
        Error::MissingScope { .. } => "missing_scope",
        Error::RateLimited { .. } => "rate_limited",
        Error::Invalid(_) => "invalid",
        Error::Unavailable => "unavailable",
    }
}

/// Runs `call` in `span` and records its outcome there.
async fn traced<T>(span: Span, call: impl Future<Output = Result<T>>) -> Result<T> {
    let result = call.instrument(span.clone()).await;
    span.record(
        OUTCOME,
        match &result {
            Ok(_) => "ok",
            Err(error) => kind(error),
        },
    );
    result
}

/// The body of `POST /connect` for an MCP server named by URL.
#[derive(Serialize)]
struct BeginMcpServer<'a> {
    mcp_server: &'a Url,
    #[serde(flatten)]
    options: &'a ConnectOptions,
}

/// The body of `POST /sessions/{id}/confirm`.
#[derive(Serialize)]
struct ConfirmBody<'a> {
    code: &'a str,
}

#[async_trait]
impl Connect for ConnectorClient {
    async fn providers(&self) -> Result<Vec<Provider>> {
        let Some(user) = &self.providers_caller else {
            return Err(Error::Invalid(
                "this client has no providers caller: use providers_as".into(),
            ));
        };
        self.providers_as(user).await
    }

    async fn begin(
        &self,
        user: &MacroUserId,
        target: ConnectTarget,
        opts: ConnectOptions,
    ) -> Result<ConnectSession> {
        match &target {
            ConnectTarget::Provider(provider) => {
                let span = tracing::info_span!(
                    "connector_client.begin",
                    connector.provider = %provider.0,
                    connector.outcome = Empty,
                );
                let url = self.url(&["connect", &provider.0]);
                traced(span, self.json(user, Method::POST, url, Some(&opts))).await
            }
            ConnectTarget::McpServer(server) => {
                let span = tracing::info_span!(
                    "connector_client.begin",
                    connector.mcp_server_host = server.host_str().unwrap_or_default(),
                    connector.outcome = Empty,
                );
                let body = BeginMcpServer {
                    mcp_server: server,
                    options: &opts,
                };
                let url = self.url(&["connect"]);
                traced(span, self.json(user, Method::POST, url, Some(&body))).await
            }
        }
    }

    async fn session(&self, user: &MacroUserId, id: &SessionId) -> Result<SessionOutcome> {
        // The session ID is a capability: never recorded.
        let span = tracing::info_span!("connector_client.session", connector.outcome = Empty);
        let url = self.url(&["sessions", &id.0]);
        traced(span, self.json::<(), _>(user, Method::GET, url, None)).await
    }

    async fn confirm(&self, user: &MacroUserId, id: &SessionId, code: &str) -> Result<Connection> {
        // Neither the session ID nor the code is recorded.
        let span = tracing::info_span!("connector_client.confirm", connector.outcome = Empty);
        let url = self.url(&["sessions", &id.0, "confirm"]);
        let body = ConfirmBody { code };
        traced(span, self.json(user, Method::POST, url, Some(&body))).await
    }
}

#[async_trait]
impl Connections for ConnectorClient {
    async fn list(&self, user: &MacroUserId) -> Result<Vec<Connection>> {
        let span = tracing::info_span!(
            "connector_client.connections.list",
            connector.outcome = Empty
        );
        let url = self.url(&["connections"]);
        traced(span, self.json::<(), _>(user, Method::GET, url, None)).await
    }

    async fn get(&self, user: &MacroUserId, id: &ConnectionId) -> Result<Connection> {
        let span = tracing::info_span!(
            "connector_client.connections.get",
            connector.connection_id = %id.0,
            connector.outcome = Empty,
        );
        let url = self.url(&["connections", &id.0]);
        traced(span, self.json::<(), _>(user, Method::GET, url, None)).await
    }

    /// What became of the grant at the provider (`{"revoke": ...}`).
    async fn disconnect(
        &self,
        user: &MacroUserId,
        id: &ConnectionId,
    ) -> Result<connector_core::model::RevokeOutcome> {
        #[derive(serde::Deserialize)]
        struct Disconnected {
            revoke: connector_core::model::RevokeOutcome,
        }
        let span = tracing::info_span!(
            "connector_client.connections.disconnect",
            connector.connection_id = %id.0,
            connector.outcome = Empty,
        );
        let url = self.url(&["connections", &id.0]);
        let call = async {
            self.json::<(), Disconnected>(user, Method::DELETE, url, None)
                .await
                .map(|d| d.revoke)
        };
        traced(span, call).await
    }
}

#[async_trait]
impl Proxy for ConnectorClient {
    async fn call(
        &self,
        user: &MacroUserId,
        id: &ConnectionId,
        req: http::Request<Bytes>,
    ) -> Result<http::Response<Body>> {
        self.proxy(&Caller::user(user.clone()), id, req).await
    }

    /// The token minted for `caller` carries its agent and routine (and,
    /// where the minter honours it, its token ID) to the service's audit.
    async fn call_as(
        &self,
        caller: &Caller,
        id: &ConnectionId,
        req: http::Request<Bytes>,
    ) -> Result<http::Response<Body>> {
        self.proxy(caller, id, req).await
    }
}

impl ConnectorClient {
    /// `Proxy::call_as`: see the crate docs.
    async fn proxy(
        &self,
        caller: &Caller,
        id: &ConnectionId,
        req: http::Request<Bytes>,
    ) -> Result<http::Response<Body>> {
        let (parts, body) = req.into_parts();
        let span = tracing::info_span!(
            "connector_client.proxy",
            connector.connection_id = %id.0,
            http.request.method = %parts.method,
            http.response.status_code = Empty,
            connector.outcome = Empty,
        );
        let call = async {
            // No connection has an empty ID; its route would be another one.
            if id.0.is_empty() {
                return Err(Error::NotFound);
            }
            let url = self.proxy_url(id, &parts.uri)?;
            let mut headers = parts.headers;
            headers.remove(header::AUTHORIZATION);
            headers.remove(header::HOST);
            headers.remove(BASE_URL_OVERRIDE);
            if let (Some(scheme), Some(authority)) = (parts.uri.scheme(), parts.uri.authority()) {
                let value = http::HeaderValue::try_from(format!("{scheme}://{authority}"))
                    .map_err(|_| Error::Invalid("not a base URL a header can carry".into()))?;
                headers.insert(BASE_URL_OVERRIDE, value);
            }
            headers.extend(self.headers(caller).await?);

            let response = self
                .http
                .request(parts.method, url)
                .headers(headers)
                .body(body)
                .send()
                .await
                .map_err(transport_error)?;
            Span::current().record("http.response.status_code", response.status().as_u16());
            if response.headers().contains_key(ERROR_HEADER) {
                let status = response.status();
                let headers = response.headers().clone();
                let body = response.bytes().await.map_err(transport_error)?;
                return Err(service_error(status, &headers, &body).unwrap_or(Error::Unavailable));
            }
            let response: http::Response<reqwest::Body> = response.into();
            let (mut head, body) = response.into_parts();
            strip_hop_by_hop(&mut head.headers);
            let body: Body = body.map_err(|e| -> BoxError { Box::new(e) }).boxed_unsync();
            Ok(http::Response::from_parts(head, body))
        };
        traced(span, call).await
    }
}

impl ConnectorClient {
    /// `/connections/{id}/proxy` then `uri`'s path and query exactly as
    /// given; `Invalid` if the URL type would send anything else.
    pub(crate) fn proxy_url(&self, id: &ConnectionId, uri: &http::Uri) -> Result<Url> {
        let path_and_query = match uri.path_and_query().map(|p| p.as_str()) {
            None | Some("") => "/".to_owned(),
            Some(p) if p.starts_with('/') => p.to_owned(),
            Some(p) => format!("/{p}"),
        };
        let prefix = self.url(&["connections", &id.0, "proxy"]);
        let wanted = format!("{}{path_and_query}", prefix.path());
        let url = Url::parse(&format!("{}{path_and_query}", prefix.as_str()))
            .map_err(|_| Error::Invalid("not a path the proxy takes".into()))?;
        if url[Position::BeforePath..] != wanted {
            return Err(Error::Invalid(
                "the path has a dot segment or characters a URL rewrites; \
                 percent-encode them"
                    .into(),
            ));
        }
        Ok(url)
    }
}

/// Drops the hop-by-hop headers, and any header the `Connection` header names.
fn strip_hop_by_hop(headers: &mut HeaderMap) {
    let named: Vec<HeaderName> = headers
        .get_all(header::CONNECTION)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(','))
        .filter_map(|name| HeaderName::try_from(name.trim()).ok())
        .collect();
    for name in named {
        headers.remove(name);
    }
    for name in HOP_BY_HOP {
        headers.remove(name);
    }
}
