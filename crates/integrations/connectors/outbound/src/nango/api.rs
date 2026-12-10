//! Nango Cloud's HTTP API, through `reqwest` (Nango ships no Rust SDK):
//! integrations and providers, connect sessions, connections, the proxy and
//! agent sessions.
//!
//! Every request carries the environment's secret key and the trace
//! context. Spans record the app, integration, method, status and sizes,
//! never the user (an email, which also rides in the tag query), a token
//! or a body; transport errors are recorded without their URL.

use crate::connector::VendorRedirects;
use crate::hosted_apps::API_BODY_LIMIT;
use crate::nango::models::{
    AgentSession, ConnectSession, Integration, IntegrationKey, ListedConnection, NangoApp,
    NangoConnectionId,
};
use bytes::Bytes;
use chrono::{DateTime, Utc};
use connectors_core::models::{
    ApiBytesResponse, ApiRequest, ApiResponse, ConnectorId, ConnectorKey,
};
use connectors_core::ports::SourceRefusal;
use http::{HeaderMap, HeaderName, HeaderValue, StatusCode, header};
use http_body_util::BodyExt as _;
use macro_env::Environment;
use macro_user_id::user_id::MacroUserIdStr;
use mcp_toolset::{McpServer, client_info};
use rmcp::service::ServiceExt as _;
use rmcp::transport::StreamableHttpClientTransport;
use rmcp::transport::streamable_http_client::{
    StreamableHttpClientTransportConfig, StreamableHttpError,
};
use rootcause::Report;
use serde::Deserialize;
use std::time::Duration;
use url::Url;

#[cfg(test)]
mod test;

/// The tag naming the Macro user a connection is for.
pub(crate) const TAG_END_USER: &str = "end_user_id";
/// The tag naming the Macro app a connection is for.
pub(crate) const TAG_APP: &str = "macro_app";
/// The tag naming the Macro environment (local, dev, prod) that made a
/// connection: local stacks share Nango's `dev` environment with hosted dev,
/// and completing a connect deletes the user's other connections it lists.
pub(crate) const TAG_ENVIRONMENT: &str = "macro_env";
/// How long an agent session lives.
const SESSION_TTL: &str = "1d";
/// The header prefix Nango's proxy strips to find a header for the vendor.
const PROXY_HEADER_PREFIX: &str = "nango-proxy-";
/// Nango's error codes that mean the connection's grant no longer works.
const REAUTH_CODES: [&str; 3] = [
    "connection_refresh_backoff",
    "invalid_credentials",
    "unknown_connection",
];
/// Nango's error codes refusing a pinned tool.
const REFUSED_PIN_CODES: [&str; 2] = ["unknown_tool", "tool_not_in_toolset"];

/// How Macro reaches Nango.
#[derive(Clone)]
pub struct NangoConfig {
    /// The Nango environment's secret API key.
    pub secret_key: String,
    /// Nango's API origin (`service_urls::NangoApiUrl`).
    pub api_url: Url,
}

impl std::fmt::Debug for NangoConfig {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("NangoConfig")
            .field("secret_key", &"<redacted>")
            .field("api_url", &self.api_url.as_str())
            .finish()
    }
}

/// What a proxied call is for: one connection to one app.
#[derive(Clone, Debug)]
pub(crate) struct ProxyTarget {
    /// The app, as the refusal names it.
    pub(crate) app: ConnectorId,
    /// The integration the connection was made under.
    pub(crate) integration_key: IntegrationKey,
    /// The connection.
    pub(crate) connection_id: NangoConnectionId,
    /// The app API's base URL; nothing outside it is sent.
    pub(crate) api_base: Url,
}

/// Nango refused an agent session's MCP server (401 or 403): the session
/// ended or expired, so a new one is needed.
#[derive(Debug, thiserror::Error)]
#[error("Nango refused the agent session")]
pub(crate) struct SessionRefused;

/// Nango's HTTP API.
pub(crate) struct NangoClient {
    http: reqwest::Client,
    /// MCP sessions: no overall timeout, since their event streams stay open.
    mcp: reqwest::Client,
    config: NangoConfig,
    environment: &'static str,
    redirects: VendorRedirects,
}

impl NangoClient {
    /// A client over `config` for `environment`'s connections, following
    /// vendor redirects with `redirects`.
    pub(crate) fn new(
        config: NangoConfig,
        environment: Environment,
        redirects: VendorRedirects,
    ) -> Result<Self, Report> {
        // Redirects are never followed by reqwest: a vendor's redirect out
        // of the proxy goes through `redirects`, without the secret key.
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(30))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(Report::new)?;
        let mcp = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(Report::new)?;
        let environment = match environment {
            Environment::Local => "local",
            Environment::Develop => "dev",
            Environment::Production => "prod",
        };

        Ok(Self {
            http,
            mcp,
            config,
            environment,
            redirects,
        })
    }

    /// The API URL at `segments` under the origin, each one escaped.
    fn endpoint(&self, segments: &[&str]) -> Result<Url, Report> {
        let mut url = self.config.api_url.clone();
        url.path_segments_mut()
            .map_err(|()| rootcause::report!("the Nango API URL cannot take a path"))?
            .pop_if_empty()
            .extend(segments);
        Ok(url)
    }

    /// `builder` with the secret key and the trace context.
    fn authed(&self, builder: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        let mut trace = HeaderMap::new();
        macro_tower_layers::inject_trace_headers(&mut trace);
        builder.bearer_auth(&self.config.secret_key).headers(trace)
    }

    /// Send `builder`, its transport error stripped of the URL.
    async fn send(
        &self,
        builder: reqwest::RequestBuilder,
        what: &'static str,
    ) -> Result<reqwest::Response, Report> {
        let response = self
            .authed(builder)
            .send()
            .await
            .map_err(|error| rootcause::report!("{what}: {}", error.without_url()))?;
        tracing::Span::current().record("status", response.status().as_u16());
        Ok(response)
    }

    /// The environment's integrations. One whose key Nango could not have
    /// issued is skipped.
    #[tracing::instrument(name = "nango.integrations", skip_all, fields(status = tracing::field::Empty, listed = tracing::field::Empty), err)]
    pub(crate) async fn list_integrations(&self) -> Result<Vec<Integration>, Report> {
        let response = self
            .send(
                self.http.get(self.endpoint(&["integrations"])?),
                "listing Nango integrations",
            )
            .await?;
        let listed: Data<Vec<IntegrationWire>> = success(response).await?;

        let integrations: Vec<Integration> = listed
            .data
            .into_iter()
            .filter_map(
                |integration| match IntegrationKey::parse(&integration.unique_key) {
                    Ok(key) => Some(Integration {
                        key,
                        provider: integration.provider,
                        logo: integration.logo.filter(|logo| {
                            Url::parse(logo).is_ok_and(|url| url.scheme() == "https")
                        }),
                    }),
                    Err(_) => {
                        tracing::warn!("skipping a Nango integration with a malformed key");
                        None
                    }
                },
            )
            .collect();
        tracing::Span::current().record("listed", integrations.len());
        Ok(integrations)
    }

    /// The base URL Nango's proxy calls `provider`'s API under
    /// (`proxy.base_url`), or `None` when the provider has none Macro can
    /// use: no proxy, not https, or one that depends on the connection
    /// (`${...}` templates).
    #[tracing::instrument(name = "nango.provider", skip_all, fields(provider = %provider, status = tracing::field::Empty), err)]
    pub(crate) async fn provider_base(&self, provider: &str) -> Result<Option<Url>, Report> {
        let response = self
            .send(
                self.http.get(self.endpoint(&["providers", provider])?),
                "reading a Nango provider",
            )
            .await?;
        if response.status() == StatusCode::NOT_FOUND {
            return Ok(None);
        }
        let read: Data<ProviderWire> = success(response).await?;

        Ok(read
            .data
            .proxy
            .and_then(|proxy| proxy.base_url)
            .filter(|base| !base.contains("${"))
            .and_then(|base| Url::parse(&base).ok())
            .filter(|base| base.scheme() == "https"))
    }

    /// A short-lived token opening Nango's Connect UI on `app` for `user`,
    /// tagged so the connection it makes can be found again.
    #[tracing::instrument(name = "nango.connect_session", skip_all, fields(app = %app.app, integration = app.integration_key.as_str(), status = tracing::field::Empty), err)]
    pub(crate) async fn create_connect_session(
        &self,
        user: &MacroUserIdStr<'static>,
        app: &NangoApp,
    ) -> Result<ConnectSession, Report> {
        let body = serde_json::json!({
            "tags": {
                TAG_END_USER: user.as_ref(),
                TAG_APP: app.app.as_str(),
                TAG_ENVIRONMENT: self.environment,
            },
            "allowed_integrations": [app.integration_key.as_str()],
        });
        let response = self
            .send(
                self.http
                    .post(self.endpoint(&["connect", "sessions"])?)
                    .json(&body),
                "creating a Nango connect session",
            )
            .await?;
        let created: Data<ConnectSessionWire> = success(response).await?;

        Ok(ConnectSession {
            token: created.data.token,
            expires_at: created.data.expires_at,
            connect_link: created.data.connect_link,
        })
    }

    /// The connections Nango holds for `user` to `app`, under its
    /// integration, in no particular order.
    #[tracing::instrument(name = "nango.list_connections", skip_all, fields(app = %app.app, integration = app.integration_key.as_str(), status = tracing::field::Empty, listed = tracing::field::Empty), err)]
    pub(crate) async fn list_connections(
        &self,
        user: &MacroUserIdStr<'static>,
        app: &NangoApp,
    ) -> Result<Vec<ListedConnection>, Report> {
        let response = self
            .send(
                self.http.get(self.endpoint(&["connections"])?).query(&[
                    (format!("tags[{TAG_END_USER}]"), user.as_ref()),
                    (format!("tags[{TAG_APP}]"), app.app.as_str()),
                    (format!("tags[{TAG_ENVIRONMENT}]"), self.environment),
                ]),
                "listing Nango connections",
            )
            .await?;
        let listed: ConnectionsWire = success(response).await?;

        let connections: Vec<ListedConnection> = listed
            .connections
            .into_iter()
            .filter(|connection| connection.provider_config_key == app.integration_key.as_str())
            .map(|connection| ListedConnection {
                connection_id: connection.connection_id,
                provider_config_key: connection.provider_config_key,
                created: connection.created,
            })
            .collect();
        tracing::Span::current().record("listed", connections.len());
        Ok(connections)
    }

    /// Delete a connection at Nango, which drops its credentials. One Nango
    /// no longer knows counts as deleted.
    #[tracing::instrument(name = "nango.delete_connection", skip_all, fields(integration = integration_key.as_str(), status = tracing::field::Empty), err)]
    pub(crate) async fn delete_connection(
        &self,
        integration_key: &IntegrationKey,
        connection_id: &NangoConnectionId,
    ) -> Result<(), Report> {
        let response = self
            .send(
                self.http
                    .delete(self.endpoint(&["connections", connection_id.as_str()])?)
                    .query(&[("provider_config_key", integration_key.as_str())]),
                "deleting a Nango connection",
            )
            .await?;
        if response.status() == StatusCode::NOT_FOUND {
            return Ok(());
        }
        failure(response).await
    }

    /// An agent session whose MCP server serves `pinned` tools of the
    /// connection's integration and nothing else. When Nango refuses a pin
    /// (a tool renamed or gone), the session is made again with no pins and
    /// Nango's search and execute meta tools on, so the app keeps working.
    #[tracing::instrument(name = "nango.agent_session", skip_all, fields(integration = integration_key.as_str(), pinned = pinned.len(), degraded = tracing::field::Empty, status = tracing::field::Empty), err)]
    pub(crate) async fn create_agent_session(
        &self,
        integration_key: &IntegrationKey,
        connection_id: &NangoConnectionId,
        pinned: &[&str],
    ) -> Result<AgentSession, Report> {
        match self
            .agent_session(integration_key, connection_id, pinned)
            .await?
        {
            SessionAnswer::Created(session) => Ok(session),
            SessionAnswer::PinRefused if !pinned.is_empty() => {
                tracing::warn!(
                    integration = integration_key.as_str(),
                    "pinned tools refused; degraded to meta tools"
                );
                tracing::Span::current().record("degraded", true);
                match self
                    .agent_session(integration_key, connection_id, &[])
                    .await?
                {
                    SessionAnswer::Created(session) => Ok(session),
                    SessionAnswer::PinRefused => Err(rootcause::report!(
                        "Nango refused an agent session with no pinned tools"
                    )),
                }
            }
            SessionAnswer::PinRefused => Err(rootcause::report!(
                "Nango refused an agent session with no pinned tools"
            )),
        }
    }

    async fn agent_session(
        &self,
        integration_key: &IntegrationKey,
        connection_id: &NangoConnectionId,
        pinned: &[&str],
    ) -> Result<SessionAnswer, Report> {
        let key = integration_key.as_str();
        // Pinned tools are the session's whole catalog, so our own tool
        // search and permission policies see real tool names; with no pins
        // the agent finds and runs tools through Nango's meta tools.
        let meta = pinned.is_empty();
        let mut body = serde_json::json!({
            "tenant": { "connections": { "pinned": [
                { "integration_id": key, "connection_id": connection_id.as_str() },
            ] } },
            "toolset": { key: "*" },
            "meta_tools": {
                "nango_tool_search": meta,
                "nango_execute": meta,
                "nango_proxy": false,
            },
            "expires_in": SESSION_TTL,
        });
        if !meta {
            body["pinned_tools"] = serde_json::json!({ key: pinned });
        }

        let response = self
            .send(
                self.http.post(self.endpoint(&["sessions"])?).json(&body),
                "creating a Nango agent session",
            )
            .await?;
        if response.status().is_client_error() {
            let status = response.status();
            let bytes = response
                .bytes()
                .await
                .map_err(|error| rootcause::report!("{}", error.without_url()))?;
            if error_code(&bytes).is_some_and(|code| REFUSED_PIN_CODES.contains(&code.as_str())) {
                return Ok(SessionAnswer::PinRefused);
            }
            return Err(rootcause::report!("Nango answered {status}"));
        }
        let created: Data<AgentSessionWire> = success(response).await?;

        Ok(SessionAnswer::Created(AgentSession {
            session_id: created.data.session_id,
            session_token: created.data.session_token,
            mcp_url: created.data.mcp_url,
            expires_at: created.data.expires_at,
        }))
    }

    /// End an agent session. Best effort: one that is gone already, or
    /// that Nango won't end, expires on its own.
    #[tracing::instrument(name = "nango.end_agent_session", skip_all, fields(status = tracing::field::Empty))]
    pub(crate) async fn delete_agent_session(&self, session_id: &str) {
        let ended = match self.endpoint(&["sessions", session_id]) {
            Ok(url) => self
                .send(self.http.delete(url), "ending a Nango agent session")
                .await
                .map(drop),
            Err(error) => Err(error),
        };
        if let Err(error) = ended {
            tracing::warn!(error = ?error, "could not end a Nango agent session; it expires on its own");
        }
    }

    /// Open an MCP session on `session`'s server. A 401 or 403 is
    /// [`SessionRefused`]; any other failure is the handshake's.
    #[tracing::instrument(name = "nango.dial", skip_all, err)]
    pub(crate) async fn dial(&self, session: &AgentSession) -> Result<McpServer, Report> {
        let config = StreamableHttpClientTransportConfig::with_uri(session.mcp_url.as_str())
            .auth_header(session.session_token.clone());
        let transport = StreamableHttpClientTransport::with_client(self.mcp.clone(), config);

        client_info().serve(transport).await.map_err(|error| {
            if refused(&error) {
                Report::new(SessionRefused).into_dynamic()
            } else {
                rootcause::report!("the Nango MCP handshake failed: {error}")
            }
        })
    }

    /// Call the app's API through Nango's proxy. A non-2xx answer from the
    /// app is a response, not an error; one from Nango saying the grant no
    /// longer works is [`SourceRefusal::NeedsReauth`].
    pub(crate) async fn proxy(
        &self,
        target: &ProxyTarget,
        request: ApiRequest,
    ) -> Result<ApiResponse, Report> {
        let answer = self.proxy_bytes(target, request, API_BODY_LIMIT).await?;
        if answer.over_limit {
            return Err(rootcause::report!(
                "the app's answer is over {API_BODY_LIMIT} bytes"
            ));
        }

        Ok(ApiResponse {
            status: answer.status,
            headers: answer.headers,
            body: String::from_utf8_lossy(&answer.body).into_owned(),
        })
    }

    /// [`proxy`](Self::proxy), keeping the body byte for byte and reading
    /// no more than `limit` bytes of it.
    #[tracing::instrument(name = "nango.proxy", skip_all, fields(app = %target.app, integration = target.integration_key.as_str(), method = %request.method, status = tracing::field::Empty, bytes = tracing::field::Empty, over_limit = tracing::field::Empty), err)]
    pub(crate) async fn proxy_bytes(
        &self,
        target: &ProxyTarget,
        request: ApiRequest,
        limit: u64,
    ) -> Result<ApiBytesResponse, Report> {
        let response = self.send_proxied(target, &request).await?;
        let (parts, mut body) = response.into_parts();
        let span = tracing::Span::current();
        span.record("status", parts.status.as_u16());

        let limit = usize::try_from(limit).unwrap_or(usize::MAX);
        let mut read = bytes::BytesMut::new();
        let mut over_limit = false;
        while let Some(frame) = body.frame().await {
            let frame = frame
                .map_err(|error| rootcause::report!("could not read the app's answer: {error}"))?;
            if let Ok(data) = frame.into_data() {
                if read.len().saturating_add(data.len()) > limit {
                    over_limit = true;
                    break;
                }
                read.extend_from_slice(&data);
            }
        }
        span.record("bytes", read.len());
        span.record("over_limit", over_limit);

        if needs_reauth(parts.status, &read) {
            return Err(Report::new(SourceRefusal::NeedsReauth(ConnectorKey::App(
                target.app.clone(),
            )))
            .into_dynamic());
        }

        Ok(ApiBytesResponse {
            status: parts.status,
            headers: parts.headers,
            body: if over_limit {
                Vec::new()
            } else {
                read.to_vec()
            },
            over_limit,
        })
    }

    /// Send `request` through the proxy and follow the vendor's redirects
    /// without Nango's key: the answer at the end.
    async fn send_proxied(
        &self,
        target: &ProxyTarget,
        request: &ApiRequest,
    ) -> Result<http::Response<connector_client::Body>, Report> {
        if request.headers.contains_key(header::AUTHORIZATION) {
            return Err(rootcause::report!(
                "Nango's proxy injects Authorization; callers may not set it"
            ));
        }
        let asked = Url::parse(&request.url).map_err(Report::new)?;
        let Some(path) = path_under(&target.api_base, &asked) else {
            return Err(Report::new(SourceRefusal::Unsupported(ConnectorKey::App(
                target.app.clone(),
            )))
            .into_dynamic());
        };

        // The segments are already escaped as the caller's URL had them, so
        // they are joined as they are rather than escaped again.
        let mut url = self.endpoint(&["proxy"])?;
        let proxied = format!("{}/{}", url.path(), path.join("/"));
        url.set_path(&proxied);
        url.set_query(asked.query());

        let mut builder = self
            .http
            .request(request.method.clone(), url)
            .header("Provider-Config-Key", target.integration_key.as_str())
            .header("Connection-Id", target.connection_id.as_str());
        for (name, value) in &request.headers {
            let forwarded = HeaderName::try_from(format!("{PROXY_HEADER_PREFIX}{name}"))
                .map_err(Report::new)?;
            builder = builder.header(forwarded, value);
        }
        let body = match &request.body {
            Some(body) => Bytes::from(serde_json::to_vec(body).map_err(Report::new)?),
            None => Bytes::new(),
        };
        if request.body.is_some() {
            builder = builder
                .header(header::CONTENT_TYPE, "application/json")
                .body(body.clone());
        }

        let response = self.send(builder, "calling Nango's proxy").await?;
        let response: http::Response<reqwest::Body> = response.into();
        let (parts, answer) = response.into_parts();
        let answer: connector_client::Body = answer
            .map_err(|error| -> connector_client::BoxError { Box::new(error) })
            .boxed_unsync();

        let mut headers = request.headers.clone();
        if request.body.is_some() {
            headers.insert(
                header::CONTENT_TYPE,
                HeaderValue::from_static("application/json"),
            );
        }
        self.redirects
            .follow(
                &asked,
                &request.method,
                &headers,
                &body,
                http::Response::from_parts(parts, answer),
            )
            .await
    }
}

/// The path segments of `url` below `base`, still escaped, or `None` when
/// `url` is not under it: another scheme, host or port, a path outside
/// `base`'s, or credentials in the URL. Nothing outside is ever sent, which
/// also keeps the grant off foreign hosts.
fn path_under(base: &Url, url: &Url) -> Option<Vec<String>> {
    let same_origin = url.scheme() == base.scheme()
        && url.host_str() == base.host_str()
        && url.port_or_known_default() == base.port_or_known_default();
    if !same_origin || !url.username().is_empty() || url.password().is_some() {
        return None;
    }

    let segments = |url: &Url| -> Vec<String> {
        url.path_segments()
            .map(|segments| {
                segments
                    .filter(|segment| !segment.is_empty())
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default()
    };
    let base_segments = segments(base);
    let mut url_segments = segments(url);
    if !url_segments.starts_with(&base_segments) {
        return None;
    }

    Some(url_segments.split_off(base_segments.len()))
}

/// Whether an MCP handshake failed because the server refused the
/// session's token (401 or 403), with or without a challenge.
fn refused(error: &rmcp::service::ClientInitializeError) -> bool {
    let rmcp::service::ClientInitializeError::TransportError { error, .. } = error else {
        return false;
    };
    let Some(error) = error
        .error
        .downcast_ref::<StreamableHttpError<reqwest::Error>>()
    else {
        return false;
    };

    match error {
        StreamableHttpError::AuthRequired(_) | StreamableHttpError::InsufficientScope(_) => true,
        // rmcp reports a refusal without a challenge as `HTTP <status>: ...`.
        StreamableHttpError::UnexpectedServerResponse(message) => {
            message.starts_with("HTTP 401") || message.starts_with("HTTP 403")
        }
        _ => false,
    }
}

/// Whether Nango's own answer says the connection's grant no longer works:
/// a 424 (its refresh is backing off), or a 400, 401 or 404 carrying one of
/// its error codes for a dead or deleted connection. A vendor's own 401 or
/// 404 is the vendor's answer.
fn needs_reauth(status: StatusCode, body: &[u8]) -> bool {
    match status {
        StatusCode::FAILED_DEPENDENCY => true,
        StatusCode::BAD_REQUEST | StatusCode::UNAUTHORIZED | StatusCode::NOT_FOUND => {
            error_code(body).is_some_and(|code| REAUTH_CODES.contains(&code.as_str()))
        }
        _ => false,
    }
}

/// The `error.code` of a Nango error body.
fn error_code(body: &[u8]) -> Option<String> {
    let error: ErrorWire = serde_json::from_slice(body).ok()?;
    Some(error.error.code)
}

/// A successful answer's JSON. A failure names only its status: Nango's
/// body can quote the request, which carries the user.
async fn success<T: serde::de::DeserializeOwned>(response: reqwest::Response) -> Result<T, Report> {
    let status = response.status();
    if !status.is_success() {
        return Err(rootcause::report!("Nango answered {status}"));
    }
    // A fixed message only: the decoder's can quote tokens.
    response
        .json()
        .await
        .map_err(|_| rootcause::report!("Nango's answer had an unexpected shape"))
}

/// A body-less answer's outcome.
async fn failure(response: reqwest::Response) -> Result<(), Report> {
    let status = response.status();
    if status.is_success() {
        return Ok(());
    }
    Err(rootcause::report!("Nango answered {status}"))
}

/// What creating an agent session came to, short of an error.
enum SessionAnswer {
    Created(AgentSession),
    /// Nango refused a pinned tool.
    PinRefused,
}

// -- wire types ---------------------------------------------------------------

#[derive(Deserialize)]
struct Data<T> {
    data: T,
}

#[derive(Deserialize)]
struct IntegrationWire {
    unique_key: String,
    provider: String,
    #[serde(default)]
    logo: Option<String>,
}

#[derive(Deserialize)]
struct ProviderWire {
    #[serde(default)]
    proxy: Option<ProxyWire>,
}

#[derive(Deserialize)]
struct ProxyWire {
    #[serde(default)]
    base_url: Option<String>,
}

#[derive(Deserialize)]
struct ConnectSessionWire {
    token: String,
    expires_at: String,
    connect_link: Url,
}

#[derive(Deserialize)]
struct ConnectionsWire {
    connections: Vec<ConnectionWire>,
}

#[derive(Deserialize)]
struct ConnectionWire {
    connection_id: String,
    provider_config_key: String,
    created: DateTime<Utc>,
}

#[derive(Deserialize)]
struct AgentSessionWire {
    session_id: String,
    session_token: String,
    mcp_url: Url,
    expires_at: DateTime<Utc>,
}

#[derive(Deserialize)]
struct ErrorWire {
    error: ErrorDetail,
}

#[derive(Deserialize)]
struct ErrorDetail {
    code: String,
}
