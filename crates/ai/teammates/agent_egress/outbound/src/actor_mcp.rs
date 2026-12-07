//! Preserve MCP state within an account without sharing it between accounts.
use agent_egress_core::{
    error::EgressError,
    model::{McpCaller, TrustedService, UpstreamCall},
    ports::ActorMcpTransport,
};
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
use {connectors_outbound::guarded_http, connectors_outbound::guarded_http::AddressPolicy};

mod traced_client;
use traced_client::{Origin, TracedClient};
#[cfg(test)]
mod test;

type Client = rmcp::service::RunningService<rmcp::RoleClient, ClientConfig>;
/// A pooled session, and the span its requests run in.
struct Pooled {
    client: OnceCell<Arc<Client>>,
    origin: Origin,
}

type Connection = Arc<Pooled>;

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
    /// Macro's own connector service and the client pinned to its host.
    trusted: Option<(TrustedService, TracedClient)>,
    sessions: Mutex<lru::LruCache<AccountSession, Connection>>,
}

impl HttpActorMcpTransport {
    /// Reuse an HTTP client with bounded requests, no credential-bearing
    /// redirects, and only the addresses `policy` allows.
    pub fn new(policy: AddressPolicy) -> Result<Self, EgressError> {
        let client = with_timeouts(guarded_http::client_builder(policy))?;
        Ok(Self {
            policy,
            client: TracedClient::new(client),
            trusted: None,
            sessions: Mutex::new(lru::LruCache::new(
                NonZeroUsize::new(128).expect("pool capacity is positive"),
            )),
        })
    }

    /// Reach Macro's own connector service at `service` on its private
    /// address, for calls resolved as
    /// [`UpstreamCall::trusted_service`]: through a client that resolves
    /// only its host and follows no redirect.
    pub fn with_trusted_service(mut self, service: TrustedService) -> Result<Self, EgressError> {
        let client = with_timeouts(guarded_http::pinned_client_builder(service.host()))?;
        self.trusted = Some((service, TracedClient::new(client)));
        Ok(self)
    }

    /// The client for `upstream`: the pinned one for a trusted call on the
    /// service's origin, the guarded one for every other.
    fn client_for(&self, upstream: &UpstreamCall) -> Result<&TracedClient, EgressError> {
        if !upstream.is_trusted_service() {
            guarded_http::check_url(self.policy, upstream.url())
                .map_err(|error| EgressError::Upstream(rootcause::report!(error).into()))?;
            return Ok(&self.client);
        }
        match &self.trusted {
            Some((service, client)) if service.admits(upstream.url()) => Ok(client),
            _ => Err(EgressError::InsecureUpstream(upstream.url().clone())),
        }
    }

    async fn connection(
        &self,
        caller: McpCaller,
        actor: MacroUserIdStr<'static>,
        upstream: UpstreamCall,
    ) -> Result<Arc<Client>, EgressError> {
        let client = self.client_for(&upstream)?.clone();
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
                && !connection
                    .client
                    .get()
                    .is_some_and(|client| client.is_closed())
            {
                Arc::clone(connection)
            } else {
                let pooled = Arc::new(Pooled {
                    client: OnceCell::new(),
                    origin: Origin::default(),
                });
                sessions.put(key, Arc::clone(&pooled));
                pooled
            }
        };
        // The session's requests, its handshake and listings included, join
        // this exchange's trace.
        cell.origin.set_current();
        let client = client.for_session(cell.origin.clone());
        cell.client
            .get_or_try_init(|| {
                async {
                    let transport = StreamableHttpClientTransport::with_client(client, config);
                    let client = tokio::time::timeout(
                        std::time::Duration::from_secs(30),
                        mcp_toolset::client_info().serve(transport),
                    )
                    .await
                    .map_err(|error| EgressError::Upstream(rootcause::report!(error).into()))?
                    .map_err(|error| EgressError::Upstream(rootcause::report!(error).into()))?;
                    Ok(Arc::new(client))
                }
                // A new upstream session's handshake, apart from the call it serves.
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

/// Bounded requests (an event stream lives as long as its tool call, up to
/// half an hour) and a bounded connect.
fn with_timeouts(builder: reqwest::ClientBuilder) -> Result<reqwest::Client, EgressError> {
    builder
        .timeout(std::time::Duration::from_secs(30 * 60))
        .connect_timeout(std::time::Duration::from_secs(15))
        .build()
        .map_err(|error| EgressError::Internal(rootcause::report!(error).into()))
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
