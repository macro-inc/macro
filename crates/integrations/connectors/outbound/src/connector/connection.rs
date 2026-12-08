//! One grant as a connection: its requests signed per request with the
//! grant's DPoP-bound access token, for MCP at
//! `/proxy/<provider>/mcp/<server>` and for the app's REST API at
//! `/proxy/<provider>/api/<path>`.

use super::access::{ConnectorAccess, GrantTokenError};
use super::grants::GrantStatus;
use crate::signed_mcp::SignedHttpClient;
use bytes::Bytes;
use connector_client::{Actor, Error as ClientError, GrantId};
use connectors_core::models::{ApiRequest, ApiResponse, ConnectorKey, RequestSigner, Upstream};
use connectors_core::ports::{ApiConnection, McpConnection, SourceRefusal};
use http::{HeaderMap, HeaderValue, Method, header};
use http_body_util::BodyExt as _;
use macro_user_id::user_id::MacroUserIdStr;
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

/// The largest answer an API call reads.
const API_BODY_LIMIT: usize = 16 * 1024 * 1024;

/// One of the user's grants.
pub(crate) struct GrantConnection {
    access: Arc<ConnectorAccess>,
    user: MacroUserIdStr<'static>,
    grant_id: GrantId,
    key: ConnectorKey,
    /// The grant's provider: the `<provider>` of its proxy paths.
    provider: String,
    /// The MCP server the grant is dialed at, by name; `None` when the
    /// catalog lists none for its provider.
    mcp_server: Option<String>,
}

impl GrantConnection {
    pub(crate) fn new(
        access: Arc<ConnectorAccess>,
        user: MacroUserIdStr<'static>,
        grant_id: GrantId,
        key: ConnectorKey,
        provider: String,
        mcp_server: Option<String>,
    ) -> Self {
        Self {
            access,
            user,
            grant_id,
            key,
            provider,
            mcp_server,
        }
    }

    /// Where the grant's MCP server is reached through the proxy:
    /// `/proxy/<provider>/mcp/<server>`.
    async fn mcp_endpoint(&self) -> Result<Url, Report> {
        let server = self.mcp_server.as_deref().ok_or_else(|| {
            rootcause::report!("the connector lists no MCP server for this grant's provider")
        })?;
        self.access
            .client()
            .await?
            .mcp_url(&self.provider, server)
            .map_err(|error| Report::new(error).into_dynamic())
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
        let needs_reauth = headers
            .get(connector_client::wire::ERROR_HEADER)
            .and_then(|value| value.to_str().ok())
            .is_some_and(|kind| kind.eq_ignore_ascii_case("needs_reauth"));
        if needs_reauth {
            self.mark_needs_reauth().await;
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
pub(crate) struct ConnectorApp(pub(crate) Arc<GrantConnection>);

#[async_trait::async_trait]
impl McpConnection<McpServer> for ConnectorApp {
    #[tracing::instrument(name = "connector.dial", skip_all, fields(grant_id = %self.0.grant_id), err)]
    async fn dial(&self) -> Result<McpServer, Report> {
        let url = self.0.mcp_endpoint().await?;
        // A dead grant is refused here, not as a failed handshake.
        self.0.token().await?;
        let http = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(Report::new)?;
        let client = SignedHttpClient::new(http, self.0.clone() as Arc<dyn RequestSigner>);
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

    async fn upstream(&self) -> Result<Upstream, Report> {
        self.0.token().await?;
        let url = self.0.mcp_endpoint().await?;
        Ok(Upstream::signed(
            url,
            self.0.clone() as Arc<dyn RequestSigner>,
            HeaderMap::new(),
        ))
    }
}

#[async_trait::async_trait]
impl ApiConnection for ConnectorApp {
    /// Through the proxy: the app's URL keeps its path and query, sent under
    /// `/proxy/<provider>/api`, where the connector puts it under the
    /// provider's base URL. A refused token is refreshed and tried once more.
    #[tracing::instrument(name = "connector.api_call", skip_all, fields(grant_id = %self.0.grant_id, method = %request.method, status = tracing::field::Empty), err)]
    async fn call(&self, request: ApiRequest) -> Result<ApiResponse, Report> {
        let client = self.0.access.client().await?;
        let body = match &request.body {
            Some(body) => Bytes::from(serde_json::to_vec(body).map_err(Report::new)?),
            None => Bytes::new(),
        };
        let mut retried = false;
        let response = loop {
            let mut outgoing = http::Request::builder()
                .method(request.method.clone())
                .uri(request.url.as_str());
            if let Some(headers) = outgoing.headers_mut() {
                headers.extend(request.headers.clone());
                if request.body.is_some() {
                    headers.insert(
                        header::CONTENT_TYPE,
                        HeaderValue::from_static("application/json"),
                    );
                }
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
                Err(ClientError::NeedsReauth) => {
                    self.0.mark_needs_reauth().await;
                    return Err(
                        Report::new(SourceRefusal::NeedsReauth(self.0.key.clone())).into_dynamic()
                    );
                }
                Err(error) => return Err(Report::new(error).into_dynamic()),
                Ok(response) => break response,
            }
        };
        let (parts, body) = response.into_parts();
        tracing::Span::current().record("status", parts.status.as_u16());
        let bytes = read_body(body).await?;
        Ok(ApiResponse {
            status: parts.status,
            headers: parts.headers,
            body: String::from_utf8_lossy(&bytes).into_owned(),
        })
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
