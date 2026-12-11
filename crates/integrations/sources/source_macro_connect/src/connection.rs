//! One grant as a connection: its requests signed per request with the
//! grant's DPoP-bound access token, for MCP at
//! `/proxy/<provider>/mcp/<server>` and for the app's REST API at
//! `/proxy/<provider>/api/<path>`.

use super::access::{ConnectorAccess, GrantTokenError};
use super::grants::GrantStatus;
use bytes::Bytes;
use connector_client::{Actor, Error as ClientError, GrantId};
use http::{HeaderMap, HeaderValue, Method, header};
use http_body_util::BodyExt as _;
use integrations_core::models::{
    ApiBytesResponse, ApiRequest, ApiResponse, ConnectorKey, RequestSigner, Upstream,
};
use integrations_core::ports::SourceRefusal;
use integrations_core::served::{ConnectionRef, ServedBy, ServedResult};
use integrations_core::serving::EndpointName;
use integrations_core::source::{ApiConnection, ApiConnectionTraits, Dialed, McpConnection};
use macro_user_id::user_id::MacroUserIdStr;
use mcp_toolset::signed::SignedHttpClient;
use mcp_toolset::{McpServer, client_info};
use rmcp::ServiceExt as _;
use rmcp::transport::StreamableHttpClientTransport;
use rmcp::transport::streamable_http_client::StreamableHttpClientTransportConfig;
use rootcause::Report;
use std::sync::Arc;
use std::time::Duration;
use url::Url;

/// How long opening an MCP session may take.
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(30);

/// The `initialize` [`GrantConnection::diagnose`] sends to read why a
/// session didn't open.
const DIAGNOSE_INITIALIZE: &str = r#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-03-26","capabilities":{},"clientInfo":{"name":"macro","version":"1"}}}"#;

/// The largest answer an API call reads.
const API_BODY_LIMIT: usize = 16 * 1024 * 1024;

/// One of the user's grants.
pub struct GrantConnection {
    access: Arc<ConnectorAccess>,
    user: MacroUserIdStr<'static>,
    grant_id: GrantId,
    key: ConnectorKey,
    /// The grant's provider: the `<provider>` of its proxy paths.
    provider: String,
    /// The MCP servers the grant reaches, by name, as the catalog lists
    /// them for its provider.
    mcp_servers: Vec<String>,
}

impl GrantConnection {
    pub fn new(
        access: Arc<ConnectorAccess>,
        user: MacroUserIdStr<'static>,
        grant_id: GrantId,
        key: ConnectorKey,
        provider: String,
        mcp_servers: Vec<String>,
    ) -> Self {
        Self {
            access,
            user,
            grant_id,
            key,
            provider,
            mcp_servers,
        }
    }

    /// Where the grant's MCP server `server` is reached through the proxy:
    /// `/proxy/<provider>/mcp/<server>`.
    async fn mcp_endpoint(&self, server: &str) -> Result<Url, Report> {
        self.access
            .client()
            .await?
            .mcp_url(&self.provider, server)
            .map_err(|error| Report::new(error).into_dynamic())
    }

    /// The first MCP server the catalog lists for the grant's provider: the
    /// one a single address reaches.
    fn first_server(&self) -> Result<&str, Report> {
        self.mcp_servers.first().map(String::as_str).ok_or_else(|| {
            rootcause::report!("the connector lists no MCP server for this grant's provider")
        })
    }

    /// Open an MCP session on `server`; when it doesn't open, ask the
    /// server once more, by hand, to read why ([`Self::diagnose`]).
    async fn open(self: &Arc<Self>, server: &str) -> Result<McpServer, Report> {
        let url = self.mcp_endpoint(server).await?;
        let opened = self.handshake(&url).await;
        if opened.is_err() {
            self.diagnose(&url).await;
        }
        opened
    }

    /// The MCP client hides a refused handshake's answer, so send its
    /// `initialize` again and read the connector's error: a grant lacking
    /// the server's scopes (`missing_scope`) is marked for a step-up, one
    /// that needs reauthorizing is marked so.
    async fn diagnose(&self, url: &Url) {
        let Ok(mut headers) = self.headers(&Method::POST, url).await else {
            return;
        };
        headers.insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/json"),
        );
        headers.insert(
            header::ACCEPT,
            HeaderValue::from_static("application/json, text/event-stream"),
        );
        let Ok(http) = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(HANDSHAKE_TIMEOUT)
            .build()
        else {
            return;
        };
        let Ok(response) = http
            .post(url.clone())
            .headers(headers)
            .body(DIAGNOSE_INITIALIZE)
            .send()
            .await
        else {
            return;
        };
        let kind = response
            .headers()
            .get(connector_client::wire::ERROR_HEADER)
            .and_then(|value| value.to_str().ok())
            .map(str::to_ascii_lowercase);
        match kind.as_deref() {
            Some("missing_scope") => {
                let needed = response
                    .json::<connector_client::wire::ServiceError>()
                    .await
                    .ok()
                    .and_then(|error| match error {
                        connector_client::wire::ServiceError::MissingScope { needed } => {
                            Some(needed)
                        }
                        _ => None,
                    })
                    .unwrap_or_default();
                self.want_scopes(&needed).await;
            }
            Some("needs_reauth") => self.mark_needs_reauth().await,
            _ => {}
        }
    }

    async fn handshake(self: &Arc<Self>, url: &Url) -> Result<McpServer, Report> {
        let http = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(Report::new)?;
        let client = SignedHttpClient::new(http, self.clone() as Arc<dyn RequestSigner>);
        let config = StreamableHttpClientTransportConfig::with_uri(url.as_str());
        let transport = StreamableHttpClientTransport::with_client(client, config);
        match tokio::time::timeout(HANDSHAKE_TIMEOUT, client_info().serve(transport)).await {
            Ok(Ok(server)) => Ok(server),
            Ok(Err(error)) => Err(Report::new(error).into_dynamic()),
            Err(_) => Err(rootcause::report!(
                "the MCP session did not open within {HANDSHAKE_TIMEOUT:?}"
            )),
        }
    }

    /// The grant's access token, a refused refresh as the source's refusal.
    async fn token(&self) -> Result<connector_client::Secret, Report> {
        self.access
            .grant_token(&self.user, &self.grant_id)
            .await
            .map_err(
                |error| match error.downcast_current_context::<GrantTokenError>() {
                    Some(_) => {
                        Report::new(SourceRefusal::NeedsReauth(self.key.clone())).into_dynamic()
                    }
                    None => error,
                },
            )
    }

    /// Record that a call was refused for missing scopes (`needed`): the
    /// next connect to this provider is a step-up merged into this grant.
    async fn want_scopes(&self, needed: &[String]) {
        let _ = self
            .access
            .grants()
            .want_scopes(&self.grant_id, needed)
            .await
            .inspect_err(
                |error| tracing::warn!(error = ?error, "could not record the scopes a call needed"),
            );
        tracing::info!(grant_id = %self.grant_id, needed = needed.len(), "the connector says the grant lacks a scope; the next connect steps it up");
    }

    /// Mark the grant as needing reauthorization and stop using its token.
    async fn mark_needs_reauth(&self) {
        self.access.drop_token(&self.grant_id);
        let _ = self
            .access
            .grants()
            .set_status(&self.grant_id, GrantStatus::NeedsReauth, None)
            .await
            .inspect_err(|error| tracing::warn!(error = ?error, "could not mark a grant as needing reauthorization"));
        tracing::info!(grant_id = %self.grant_id, "the connector says the grant needs reauthorizing");
    }
}

#[async_trait::async_trait]
impl RequestSigner for GrantConnection {
    fn identity(&self) -> &str {
        self.grant_id.as_str()
    }

    async fn headers(&self, method: &Method, url: &Url) -> Result<HeaderMap, Report> {
        let token = self.token().await?;
        let proof = self
            .access
            .client()
            .await?
            .resource_proof(method, url, &token, &Actor::default())
            .await
            .map_err(|error| Report::new(error).into_dynamic())?;
        let mut authorization =
            HeaderValue::try_from(format!("DPoP {}", token.expose())).map_err(Report::new)?;
        authorization.set_sensitive(true);
        let mut proof = HeaderValue::try_from(proof).map_err(Report::new)?;
        proof.set_sensitive(true);
        let mut headers = HeaderMap::new();
        headers.insert(header::AUTHORIZATION, authorization);
        headers.insert("dpop", proof);
        Ok(headers)
    }

    /// The connector naming this grant as needing reauthorization (its
    /// `connector-error: needs_reauth` answer) marks it so, so the user is
    /// asked to reconnect instead of meeting a failure each call.
    async fn answered(&self, _status: http::StatusCode, headers: &HeaderMap) {
        let kind = headers
            .get(connector_client::wire::ERROR_HEADER)
            .and_then(|value| value.to_str().ok())
            .map(str::to_ascii_lowercase);
        match kind.as_deref() {
            Some("needs_reauth") => self.mark_needs_reauth().await,
            // The body naming the scopes isn't read here: the step-up asks
            // for what the next refusal it can read names, or the defaults.
            Some("missing_scope") => self.want_scopes(&[]).await,
            _ => {}
        }
    }

    /// An MCP request that failed unseen: ask the connector for the grant's
    /// status (Grant Management) and mark it if it needs reauthorizing.
    async fn failed(&self) {
        if let Ok(Some(GrantStatus::NeedsReauth)) = self.access.grant_status(&self.grant_id).await {
            self.mark_needs_reauth().await;
        }
    }

    /// A nonce demand: probe for the nonce (rmcp keeps the refusal's
    /// headers). A refused token: drop it, so the retry refreshes.
    async fn recover(&self, url: &Url, www_authenticate: &str) -> bool {
        let challenge = www_authenticate.trim().to_ascii_lowercase();
        // Only a DPoP challenge is the connector's; an app's own 401 is its
        // answer.
        if !challenge.starts_with("dpop") {
            return false;
        }
        if challenge.contains("use_dpop_nonce") {
            let Ok(token) = self.token().await else {
                return false;
            };
            let Ok(client) = self.access.client().await else {
                return false;
            };
            return client.probe_nonce(url, &token).await.unwrap_or(false);
        }
        if challenge.contains("invalid_token") {
            self.access.drop_token(&self.grant_id);
            return true;
        }
        false
    }
}

/// The grant as a connection: MCP and the API through the proxy.
pub struct ConnectorApp(pub Arc<GrantConnection>);

/// The header the connector's proxy names its request by, passed back.
const REQUEST_ID_HEADER: &str = "x-request-id";

impl ConnectorApp {
    /// Who serves calls through the grant: the connector, its provider and
    /// the grant.
    fn served_by(&self) -> ServedBy {
        ServedBy::new(
            crate::ID,
            integrations_outbound::served_app(&self.0.provider),
            ConnectionRef::new(self.0.grant_id.to_string()),
        )
    }

    /// Who served an answer with `headers`: [`Self::served_by`], naming the
    /// proxy's request id where it sent one.
    fn answered_by(&self, headers: &HeaderMap) -> ServedBy {
        self.served_by().with_upstream_request_id(
            headers
                .get(REQUEST_ID_HEADER)
                .and_then(|value| value.to_str().ok())
                .map(str::to_owned),
        )
    }
}

#[async_trait::async_trait]
impl McpConnection<McpServer> for ConnectorApp {
    /// Every MCP server the provider lists, each its own session (one
    /// unnamed when it lists one); one that fails to open is left out, and
    /// only all failing is an error.
    #[tracing::instrument(name = "connector.dial", skip_all, fields(grant_id = %self.0.grant_id, servers = self.0.mcp_servers.len()), err)]
    async fn dial(&self) -> Result<Vec<Dialed<McpServer>>, Report> {
        // A dead grant is refused here, not as a failed handshake.
        self.0.token().await?;
        if self.0.mcp_servers.len() <= 1 {
            let server = self.0.open(self.0.first_server()?).await?;
            return Ok(vec![Dialed {
                server: None,
                session: self.served_by().serve(server),
            }]);
        }
        let opened = futures::future::join_all(
            self.0
                .mcp_servers
                .iter()
                .map(|server| async move { (server.clone(), self.0.open(server).await) }),
        )
        .await;
        let mut servers = Vec::new();
        let mut failure = None;
        for (name, opened) in opened {
            match (opened, EndpointName::parse(&name)) {
                (Ok(session), Ok(server)) => servers.push(Dialed {
                    server: Some(server),
                    session: self.served_by().serve(session),
                }),
                (Ok(_), Err(error)) => {
                    tracing::warn!(server = %name, error = ?error, "the connector names an MCP server Macro can't name; leaving it out");
                }
                (Err(error), _) => {
                    tracing::warn!(server = %name, error = ?error, "could not open one of the provider's MCP servers; leaving it out");
                    failure = Some(error);
                }
            }
        }
        match (servers.is_empty(), failure) {
            (true, Some(error)) => Err(error),
            _ => Ok(servers),
        }
    }

    /// The provider's MCP server for the egress proxy, named; a provider
    /// with more than one stands for all of them
    /// ([`Upstream::with_endpoints`]), so the proxy serves every server's
    /// tools at the one address a session reaches the integration by, not
    /// only the first's. A server Macro can't name is left out.
    async fn upstream(&self) -> Result<Upstream, Report> {
        self.0.token().await?;
        let first = self.0.first_server()?;
        let primary = self.addressed(first).await?;
        if self.0.mcp_servers.len() <= 1 {
            return Ok(primary);
        }
        let mut endpoints = Vec::with_capacity(self.0.mcp_servers.len());
        for server in &self.0.mcp_servers {
            if EndpointName::parse(server).is_err() {
                tracing::warn!(server = %server, "the connector names an MCP server Macro can't name; leaving it out");
                continue;
            }
            endpoints.push(self.addressed(server).await?);
        }
        Ok(primary.with_endpoints(endpoints))
    }
}

impl ConnectorApp {
    /// The grant's MCP server `server` as an upstream, signed per request
    /// and named by its endpoint where Macro can name it.
    async fn addressed(&self, server: &str) -> Result<Upstream, Report> {
        let url = self.0.mcp_endpoint(server).await?;
        let upstream = Upstream::signed(
            url,
            self.0.clone() as Arc<dyn RequestSigner>,
            HeaderMap::new(),
            self.served_by(),
        );
        Ok(match EndpointName::parse(server) {
            Ok(endpoint) => upstream.at_endpoint(endpoint),
            Err(_) => upstream,
        })
    }
}

impl ConnectorApp {
    /// Send `request` through the proxy, a refused token refreshed and tried
    /// once more, and follow the vendor's redirects
    /// ([`VendorRedirects`](integrations_outbound::redirects::VendorRedirects)): the answer at the end.
    async fn send(
        &self,
        request: &ApiRequest,
    ) -> Result<http::Response<connector_client::Body>, Report> {
        let client = self.0.access.client().await?;
        let body = match &request.body {
            Some(body) => Bytes::from(serde_json::to_vec(body).map_err(Report::new)?),
            None => Bytes::new(),
        };
        let mut headers = request.headers.clone();
        if request.body.is_some() {
            headers.insert(
                header::CONTENT_TYPE,
                HeaderValue::from_static("application/json"),
            );
        }
        let mut retried = false;
        let response =
            loop {
                let mut outgoing = http::Request::builder()
                    .method(request.method.clone())
                    .uri(request.url.as_str());
                if let Some(sent) = outgoing.headers_mut() {
                    sent.extend(headers.clone());
                }
                let outgoing = outgoing.body(body.clone()).map_err(Report::new)?;
                let token = self.0.token().await?;
                match client
                    .proxy(&token, &Actor::default(), &self.0.provider, outgoing)
                    .await
                {
                    Err(ClientError::InvalidToken) if !retried => {
                        self.0.access.drop_token(&self.0.grant_id);
                        retried = true;
                    }
                    Err(ClientError::MissingScope { needed }) => {
                        self.0.want_scopes(&needed).await;
                        return Err(Report::new(SourceRefusal::NeedsScope(self.0.key.clone()))
                            .into_dynamic());
                    }
                    Err(ClientError::NeedsReauth) => {
                        self.0.mark_needs_reauth().await;
                        return Err(Report::new(SourceRefusal::NeedsReauth(self.0.key.clone()))
                            .into_dynamic());
                    }
                    Err(error) => return Err(Report::new(error).into_dynamic()),
                    Ok(response) => break response,
                }
            };
        let asked = Url::parse(&request.url).map_err(Report::new)?;
        self.0
            .access
            .redirects()
            .follow(&asked, &request.method, &headers, &body, response)
            .await
    }
}

#[async_trait::async_trait]
impl ApiConnection for ConnectorApp {
    /// File contents come back byte for byte: a download the vendor answers
    /// with a pre-signed URL on another host is followed there. The
    /// credential's identity is the grant.
    fn traits(&self) -> ApiConnectionTraits<'_> {
        ApiConnectionTraits {
            identity: Some(self.0.grant_id.as_str()),
            downloads: true,
        }
    }

    /// Through the proxy: the app's URL keeps its path and query, sent under
    /// `/proxy/<provider>/api`, where the connector puts it under the
    /// provider's base URL. A refused token is refreshed and tried once more,
    /// and a vendor's redirect is followed without the grant's credentials.
    #[tracing::instrument(name = "connector.api_call", skip_all, fields(grant_id = %self.0.grant_id, method = %request.method, status = tracing::field::Empty), err)]
    async fn call(&self, request: ApiRequest) -> ServedResult<ApiResponse> {
        let response = self
            .send(&request)
            .await
            .map_err(|error| self.served_by().serve(error))?;
        let (parts, body) = response.into_parts();
        tracing::Span::current().record("status", parts.status.as_u16());
        let by = self.answered_by(&parts.headers);
        let bytes = match read_body(body).await {
            Ok(bytes) => bytes,
            Err(error) => return Err(by.serve(error)),
        };
        Ok(by.serve(ApiResponse {
            status: parts.status,
            headers: parts.headers,
            body: String::from_utf8_lossy(&bytes).into_owned(),
        }))
    }

    /// As [`call`](Self::call), keeping the body byte for byte up to `limit`.
    #[tracing::instrument(name = "connector.api_call_bytes", skip_all, fields(grant_id = %self.0.grant_id, method = %request.method, status = tracing::field::Empty, over_limit = tracing::field::Empty), err)]
    async fn call_bytes(&self, request: ApiRequest, limit: u64) -> ServedResult<ApiBytesResponse> {
        let response = self
            .send(&request)
            .await
            .map_err(|error| self.served_by().serve(error))?;
        let (parts, mut body) = response.into_parts();
        tracing::Span::current().record("status", parts.status.as_u16());
        let by = self.answered_by(&parts.headers);
        let limit = usize::try_from(limit).unwrap_or(usize::MAX);
        let mut read = bytes::BytesMut::new();
        let mut over_limit = false;
        while let Some(frame) = body.frame().await {
            let frame = match frame {
                Ok(frame) => frame,
                Err(error) => {
                    return Err(by.serve(rootcause::report!(
                        "could not read the app's answer: {error}"
                    )));
                }
            };
            if let Ok(data) = frame.into_data() {
                if read.len().saturating_add(data.len()) > limit {
                    over_limit = true;
                    break;
                }
                read.extend_from_slice(&data);
            }
        }
        tracing::Span::current().record("over_limit", over_limit);
        Ok(by.serve(ApiBytesResponse {
            status: parts.status,
            headers: parts.headers,
            body: if over_limit {
                Vec::new()
            } else {
                read.to_vec()
            },
            over_limit,
        }))
    }
}

/// A proxied answer's body, up to [`API_BODY_LIMIT`].
async fn read_body(mut body: connector_client::Body) -> Result<Bytes, Report> {
    let mut read = bytes::BytesMut::new();
    while let Some(frame) = body.frame().await {
        let frame = frame
            .map_err(|error| rootcause::report!("could not read the app's answer: {error}"))?;
        if let Ok(data) = frame.into_data() {
            read.extend_from_slice(&data);
            if read.len() > API_BODY_LIMIT {
                return Err(rootcause::report!(
                    "the app's answer is over {API_BODY_LIMIT} bytes"
                ));
            }
        }
    }
    Ok(read.freeze())
}
