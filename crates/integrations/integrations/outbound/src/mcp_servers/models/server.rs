use crate::mcp_servers::persisting_credential_store::PersistingCredentialStore;
use crate::mcp_servers::store::{McpConnector, McpServerHttp, McpServerStore};
use integrations_core::models::StaticServerAuth;
use macro_user_id::user_id::MacroUserIdStr;
use mcp_toolset::{McpServer, client_info};
use rmcp::service::{ClientInitializeError, ServiceExt};
use rmcp::transport::StreamableHttpClientTransport;
use rmcp::transport::auth::{AuthClient, StoredCredentials};
use rmcp::transport::streamable_http_client::StreamableHttpClientTransportConfig;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

#[cfg(test)]
mod test;

/// How long a server gets to answer the MCP initialize handshake.
///
/// A turn connects all of a user's servers concurrently and waits for every
/// one, so a server that accepts the request and never answers would hold up
/// tool loading for the whole turn. Initialize is a single small request that
/// a healthy server answers in well under a second. OAuth requests made before
/// it are bounded separately by the OAuth client's own timeouts.
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);

/// The server accepted the connection but did not finish the initialize
/// handshake within [`HANDSHAKE_TIMEOUT`].
#[derive(Debug, thiserror::Error)]
#[error("MCP server did not complete the initialize handshake within {0:?}")]
pub struct HandshakeTimedOut(pub Duration);

/// Run the initialize handshake under [`HANDSHAKE_TIMEOUT`], recording its
/// outcome on the current span. Only the handshake is bounded; the session it
/// returns stays open for as long as the caller keeps it.
async fn handshake(
    initialize: impl Future<Output = Result<McpServer, ClientInitializeError>>,
) -> anyhow::Result<McpServer> {
    let (outcome, result) = match tokio::time::timeout(HANDSHAKE_TIMEOUT, initialize).await {
        Ok(Ok(server)) => ("completed", Ok(server)),
        Ok(Err(error)) => ("failed", Err(error.into())),
        Err(_) => (
            "timed_out",
            Err(HandshakeTimedOut(HANDSHAKE_TIMEOUT).into()),
        ),
    };
    tracing::Span::current().record("handshake", outcome);
    result
}

/// A persisted MCP server entry with connection info and credentials.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct McpServerRecord {
    /// The user who owns these credentials.
    pub user_id: MacroUserIdStr<'static>,
    /// The server URL these credentials authenticate against.
    pub url: String,
    /// Name of the MCP server.
    pub server_name: String,
    /// The OAuth credentials.
    #[serde(skip)]
    pub credentials: Option<StoredCredentials>,
    /// Static API-key / Bearer-token credentials for a custom MCP server.
    #[serde(skip)]
    pub static_auth: Option<StaticServerAuth>,
    /// Whether the user has this toolset enabled.
    pub enabled: bool,
    /// The icon the server names in its MCP `serverInfo`, recorded when
    /// Macro first dials it; `None` until then, or when it names none.
    #[serde(default)]
    pub icon_url: Option<String>,
}

/// Open an MCP session to `url` with a fixed bearer token: a grant that
/// lives elsewhere (the GitHub account link) and is never refreshed here.
#[tracing::instrument(skip_all, err, fields(handshake = tracing::field::Empty))]
pub async fn dial_with_bearer(
    http: &impl McpServerHttp,
    url: &url::Url,
    bearer: &str,
) -> anyhow::Result<McpServer> {
    http.check_url(url)?;
    let config = StreamableHttpClientTransportConfig::with_uri(url.as_str()).auth_header(bearer);
    let transport = StreamableHttpClientTransport::with_client(http.transport(), config);
    handshake(client_info().serve(transport)).await
}

impl McpConnector for McpServerRecord {
    #[tracing::instrument(skip_all, err, fields(handshake = tracing::field::Empty))]
    async fn connect<S: McpServerStore>(
        &self,
        http: &impl McpServerHttp,
        server_store: Arc<S>,
    ) -> anyhow::Result<McpServer> {
        http.check_url(&url::Url::parse(&self.url)?)?;
        if let Some(static_auth) = &self.static_auth {
            let config = match static_auth.header_name() {
                None => StreamableHttpClientTransportConfig::with_uri(&*self.url)
                    .auth_header(static_auth.api_key()),
                Some(header_name) => {
                    let name = http::header::HeaderName::from_bytes(header_name.as_bytes())?;
                    let mut value = http::HeaderValue::from_str(static_auth.api_key())?;
                    value.set_sensitive(true);
                    let mut headers = HashMap::new();
                    headers.insert(name, value);
                    StreamableHttpClientTransportConfig::with_uri(&*self.url)
                        .custom_headers(headers)
                }
            };
            let transport = StreamableHttpClientTransport::with_client(http.transport(), config);
            let server = handshake(client_info().serve(transport)).await?;
            self.record_icon(&server, &*server_store).await;
            return Ok(server);
        }

        let config = StreamableHttpClientTransportConfig::with_uri(&*self.url);
        match &self.credentials {
            Some(credentials) => {
                let mut auth_manager = http.authorization_manager(&self.url).await?;
                let store = PersistingCredentialStore::new(self.clone(), server_store.clone());
                store.seed(credentials.clone()).await?;
                auth_manager.set_credential_store(store);
                auth_manager.initialize_from_store().await?;

                let auth_client = AuthClient::new(http.transport(), auth_manager);
                let transport = StreamableHttpClientTransport::with_client(auth_client, config);

                let server = handshake(client_info().serve(transport)).await?;
                self.record_icon(&server, &*server_store).await;
                Ok(server)
            }
            None => {
                let transport =
                    StreamableHttpClientTransport::with_client(http.transport(), config);
                let server = handshake(client_info().serve(transport)).await?;
                self.record_icon(&server, &*server_store).await;
                Ok(server)
            }
        }
    }
}

impl McpServerRecord {
    /// Store the icon `server` names in its `serverInfo` when it differs
    /// from the one on record. A failed write is logged, never failing the
    /// dial: the icon is display data.
    async fn record_icon<S: McpServerStore>(&self, server: &McpServer, store: &S) {
        let Some(icon) = server
            .peer_info()
            .and_then(|info| info.server_info.as_ref().and_then(server_info_icon))
        else {
            return;
        };
        if self.icon_url.as_deref() == Some(icon.as_str()) {
            return;
        }
        if let Err(error) = store.set_icon(&self.user_id, &self.url, &icon).await {
            tracing::warn!(?error, "could not record the server's icon");
        }
    }
}

/// The icon a server names in `server_info` that a connector may show: the
/// first `https:` or inline image one, preferring one for any theme.
pub fn server_info_icon(server_info: &rmcp::model::Implementation) -> Option<String> {
    let shown = |src: &str| {
        let lower = src.trim().to_ascii_lowercase();
        lower.starts_with("https://") || lower.starts_with("data:image/")
    };
    let icons = server_info.icons.as_deref().unwrap_or_default();
    icons
        .iter()
        .filter(|icon| shown(&icon.src))
        .min_by_key(|icon| icon.theme.is_some())
        .map(|icon| icon.src.trim().to_owned())
}
