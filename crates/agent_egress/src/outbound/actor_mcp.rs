//! Preserve MCP state within an account without sharing it between accounts.
use crate::domain::{
    error::EgressError,
    model::{McpCaller, UpstreamCall},
    ports::ActorMcpTransport,
};
use connectors::guarded_http::{self, AddressPolicy};
use macro_user_id::user_id::MacroUserIdStr;
use rmcp::transport::streamable_http_client::{
    StreamableHttpClientTransportConfig, StreamableHttpError,
};
use rmcp::{ServiceExt, model::ClientConfig, transport::StreamableHttpClientTransport};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    num::NonZeroUsize,
    sync::{Arc, Mutex},
};
use tokio::sync::OnceCell;
use tracing::Instrument as _;

mod traced_client;
use traced_client::TracedClient;
#[cfg(test)]
mod test;

type Client = rmcp::service::RunningService<rmcp::RoleClient, ClientConfig>;
type Connection = Arc<OnceCell<Arc<Client>>>;

#[derive(Hash, PartialEq, Eq)]
struct AccountSession {
    caller: McpCaller,
    actor: MacroUserIdStr<'static>,
    endpoint: String,
    credential: [u8; 32],
}

/// A bounded pool isolated by caller, selected user, endpoint, and credential.
pub struct HttpActorMcpTransport {
    policy: AddressPolicy,
    client: TracedClient,
    sessions: Mutex<lru::LruCache<AccountSession, Connection>>,
}

impl HttpActorMcpTransport {
    /// Reuse an HTTP client with bounded requests, no credential-bearing
    /// redirects, and only the addresses `policy` allows.
    pub fn new(policy: AddressPolicy) -> Result<Self, EgressError> {
        let client = guarded_http::client_builder(policy)
            .timeout(std::time::Duration::from_secs(30 * 60))
            .connect_timeout(std::time::Duration::from_secs(15))
            .build()
            .map_err(|error| EgressError::Internal(rootcause::report!(error).into()))?;
        Ok(Self {
            policy,
            client: TracedClient(client),
            sessions: Mutex::new(lru::LruCache::new(
                NonZeroUsize::new(128).expect("pool capacity is positive"),
            )),
        })
    }

    async fn connection(
        &self,
        caller: McpCaller,
        actor: MacroUserIdStr<'static>,
        upstream: UpstreamCall,
    ) -> Result<Arc<Client>, EgressError> {
        guarded_http::check_url(self.policy, upstream.url())
            .map_err(|error| EgressError::Upstream(rootcause::report!(error).into()))?;
        let mut config = StreamableHttpClientTransportConfig::with_uri(upstream.url().to_string());
        for (name, value) in upstream.scope_headers() {
            config.custom_headers.insert(name.clone(), value.clone());
        }
        if let Some(value) = upstream.authorization().header_value()? {
            config
                .custom_headers
                .insert(http::header::AUTHORIZATION, value);
        }
        // Hash credentials for cache discrimination; never store/log plaintext keys.
        let mut fingerprint = Sha256::new();
        let mut headers: Vec<_> = config.custom_headers.iter().collect();
        headers.sort_by_key(|(name, _)| name.as_str());
        for (name, value) in headers {
            fingerprint.update(name.as_str().as_bytes());
            fingerprint.update([0]);
            fingerprint.update(value.as_bytes());
            fingerprint.update([0]);
        }
        let key = AccountSession {
            caller,
            actor,
            endpoint: upstream.url().to_string(),
            credential: fingerprint.finalize().into(),
        };
        let cell = {
            let mut sessions = self.sessions.lock().map_err(|_| {
                EgressError::Internal(rootcause::report!("MCP session pool poisoned"))
            })?;
            if let Some(connection) = sessions.get(&key)
                && !connection.get().is_some_and(|client| client.is_closed())
            {
                Arc::clone(connection)
            } else {
                let cell = Arc::new(OnceCell::new());
                sessions.put(key, Arc::clone(&cell));
                cell
            }
        };
        cell.get_or_try_init(|| {
            // rmcp runs the session's loop under the span `serve` starts in,
            // and a span stays open while a child is, so a pooled session
            // under the call's spans would hold them open (and unexported)
            // until it is evicted. The session gets its own trace, linked
            // from the handshake.
            let session = tracing::info_span!(parent: None, "connected_app.mcp_session", ?caller);
            async move {
                session.follows_from(tracing::Span::current());
                let transport =
                    StreamableHttpClientTransport::with_client(self.client.clone(), config);
                let client = tokio::time::timeout(
                    std::time::Duration::from_secs(30),
                    mcp_toolset::client_info()
                        .serve(transport)
                        .instrument(session),
                )
                .await
                .map_err(|error| EgressError::Upstream(rootcause::report!(error).into()))?
                .map_err(|error| EgressError::Upstream(rootcause::report!(error).into()))?;
                Ok(Arc::new(client))
            }
            // A new upstream session's handshake, within the call it serves.
            .instrument(tracing::info_span!("connected_app.mcp_connect"))
        })
        .await
        .cloned()
    }
}

#[async_trait::async_trait]
impl ActorMcpTransport for HttpActorMcpTransport {
    // The caller's `connected_app.mcp_exchange` span is the outbound span.
    async fn exchange(
        &self,
        caller: McpCaller,
        actor: MacroUserIdStr<'static>,
        upstream: UpstreamCall,
        request: Value,
    ) -> Result<Value, EgressError> {
        let client = self.connection(caller, actor, upstream).await?;
        match request["method"].as_str() {
            Some("tools/list") => client
                .list_all_tools()
                .await
                .map(|tools| serde_json::json!({"tools": tools}))
                .map_err(|error| EgressError::Upstream(rootcause::report!(error).into())),
            Some("tools/call") => {
                let mut params: rmcp::model::CallToolRequestParams =
                    serde_json::from_value(request["params"].clone())
                        .map_err(|error| EgressError::Internal(rootcause::report!(error).into()))?;
                let mut trace_headers = http::HeaderMap::new();
                macro_tower_layers::inject_trace_headers(&mut trace_headers);
                let meta = params.meta.get_or_insert_with(Default::default);
                for (name, value) in &trace_headers {
                    if let Ok(value) = value.to_str() {
                        meta.0
                            .insert(name.as_str().into(), Value::String(value.into()));
                    }
                }
                client
                    .call_tool(params)
                    .await
                    .map_err(call_error)
                    .and_then(|result| {
                        serde_json::to_value(result).map_err(|error| {
                            EgressError::Internal(rootcause::report!(error).into())
                        })
                    })
            }
            _ => Err(EgressError::Unauthenticated(
                "unsupported actor MCP exchange",
            )),
        }
    }
}

/// A failed call: a 429 the upstream answered is a typed rate limit, since
/// the request did not run and may be sent again; anything else broke the
/// exchange.
fn call_error(error: rmcp::ServiceError) -> EgressError {
    if let rmcp::ServiceError::TransportSend(transport) = &error
        && let Some(StreamableHttpError::HttpStatus(status)) = transport
            .error
            .downcast_ref::<StreamableHttpError<reqwest::Error>>()
        && status.status == http::StatusCode::TOO_MANY_REQUESTS.as_u16()
    {
        return EgressError::RateLimited {
            retry_after: status.retry_after.as_deref().and_then(retry_after),
        };
    }
    EgressError::Upstream(rootcause::report!(error).into())
}

/// A `Retry-After` value as a wait: delay-seconds, or an HTTP date, which
/// counts from now (a date already past is no wait).
fn retry_after(value: &str) -> Option<std::time::Duration> {
    let value = value.trim();
    if let Ok(seconds) = value.parse() {
        return Some(std::time::Duration::from_secs(seconds));
    }
    let at = httpdate::parse_http_date(value).ok()?;
    Some(
        at.duration_since(std::time::SystemTime::now())
            .unwrap_or_default(),
    )
}
