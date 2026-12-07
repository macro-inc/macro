//! MCP sessions over the connector service's proxy, for chat and in-process
//! agents.
//!
//! A session can outlive one connector token (five minutes), so the
//! transport mints the bearer for every request it sends rather than once
//! at dial: [`FreshBearer`] wraps the rmcp HTTP client and asks the token
//! cache, which hands back the same token until a minute before it expires.
//!
//! Every request carries W3C trace context so the service's proxy span joins
//! the caller's trace: a message's own `_meta` context where it has one, else
//! the span that dialed (rmcp sends from its own task, outside any span).

use connectors_core::tokens::{ConnectorTokens, TokenSubject};
use futures::stream::BoxStream;
use http::{HeaderName, HeaderValue};
use mcp_toolset::{McpServer, client_info};
use rmcp::ServiceExt as _;
use rmcp::model::ClientJsonRpcMessage;
use rmcp::transport::StreamableHttpClientTransport;
use rmcp::transport::streamable_http_client::{
    SseError, StreamableHttpClient, StreamableHttpClientTransportConfig, StreamableHttpError,
    StreamableHttpPostResponse,
};
use rootcause::Report;
use sse_stream::Sse;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;
use url::Url;

/// The W3C trace context headers, as `_meta` keys too (SEP-414).
const TRACE_HEADERS: [&str; 3] = ["traceparent", "tracestate", "baggage"];

/// How long opening a session (the `initialize` exchange) may take.
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(30);

/// The rmcp HTTP client with a connector token minted for every request.
#[derive(Clone)]
pub(crate) struct FreshBearer {
    http: reqwest::Client,
    tokens: Arc<dyn ConnectorTokens>,
    subject: Arc<TokenSubject>,
    /// The span the session was dialed in, whose trace a request without
    /// its own context joins.
    origin: tracing::Span,
}

impl FreshBearer {
    /// Requests through `http`, each with a token for `subject`, in the
    /// trace of the span current now.
    pub(crate) fn new(
        http: reqwest::Client,
        tokens: Arc<dyn ConnectorTokens>,
        subject: TokenSubject,
    ) -> Self {
        Self {
            http,
            tokens,
            subject: Arc::new(subject),
            origin: tracing::Span::current(),
        }
    }

    /// `headers` with trace context: `message`'s own `_meta` context, else
    /// the dialing span's.
    fn traced(
        &self,
        message: Option<&ClientJsonRpcMessage>,
        mut headers: HashMap<HeaderName, HeaderValue>,
    ) -> HashMap<HeaderName, HeaderValue> {
        let meta = message
            .and_then(|message| serde_json::to_value(message).ok())
            .map(|value| value["params"]["_meta"].clone());
        for name in TRACE_HEADERS {
            if let Some(value) = meta
                .as_ref()
                .and_then(|meta| meta[name].as_str())
                .and_then(|value| HeaderValue::from_str(value).ok())
            {
                headers.insert(HeaderName::from_static(name), value);
            }
        }
        let mut origin = http::HeaderMap::new();
        self.origin
            .in_scope(|| macro_tower_layers::inject_trace_headers(&mut origin));
        for (name, value) in &origin {
            headers.entry(name.clone()).or_insert_with(|| value.clone());
        }
        headers
    }

    /// The bearer for the next request. A failed mint fails the request
    /// (as an I/O error, the one variant that names no HTTP client).
    async fn bearer(&self) -> Result<String, StreamableHttpError<reqwest::Error>> {
        self.tokens
            .token(&self.subject)
            .await
            .map(|token| token.expose().to_owned())
            .map_err(|error| {
                tracing::warn!(error = ?error, "could not mint a connector token for an MCP request");
                StreamableHttpError::Io(std::io::Error::other(
                    "could not mint a connector token",
                ))
            })
    }
}

impl StreamableHttpClient for FreshBearer {
    type Error = reqwest::Error;

    async fn post_message(
        &self,
        uri: Arc<str>,
        message: ClientJsonRpcMessage,
        session_id: Option<Arc<str>>,
        _auth_header: Option<String>,
        custom_headers: HashMap<HeaderName, HeaderValue>,
    ) -> Result<StreamableHttpPostResponse, StreamableHttpError<Self::Error>> {
        let bearer = self.bearer().await?;
        let custom_headers = self.traced(Some(&message), custom_headers);
        self.http
            .post_message(uri, message, session_id, Some(bearer), custom_headers)
            .await
    }

    async fn post_message_with_max_sse_event_size(
        &self,
        uri: Arc<str>,
        message: ClientJsonRpcMessage,
        session_id: Option<Arc<str>>,
        _auth_header: Option<String>,
        custom_headers: HashMap<HeaderName, HeaderValue>,
        max_sse_event_size: usize,
    ) -> Result<StreamableHttpPostResponse, StreamableHttpError<Self::Error>> {
        let bearer = self.bearer().await?;
        let custom_headers = self.traced(Some(&message), custom_headers);
        self.http
            .post_message_with_max_sse_event_size(
                uri,
                message,
                session_id,
                Some(bearer),
                custom_headers,
                max_sse_event_size,
            )
            .await
    }

    async fn delete_session(
        &self,
        uri: Arc<str>,
        session_id: Arc<str>,
        _auth_header: Option<String>,
        custom_headers: HashMap<HeaderName, HeaderValue>,
    ) -> Result<(), StreamableHttpError<Self::Error>> {
        let bearer = self.bearer().await?;
        let custom_headers = self.traced(None, custom_headers);
        self.http
            .delete_session(uri, session_id, Some(bearer), custom_headers)
            .await
    }

    async fn get_stream(
        &self,
        uri: Arc<str>,
        session_id: Option<Arc<str>>,
        last_event_id: Option<String>,
        _auth_header: Option<String>,
        custom_headers: HashMap<HeaderName, HeaderValue>,
    ) -> Result<BoxStream<'static, Result<Sse, SseError>>, StreamableHttpError<Self::Error>> {
        let bearer = self.bearer().await?;
        let custom_headers = self.traced(None, custom_headers);
        self.http
            .get_stream(uri, session_id, last_event_id, Some(bearer), custom_headers)
            .await
    }

    async fn get_stream_with_max_sse_event_size(
        &self,
        uri: Arc<str>,
        session_id: Option<Arc<str>>,
        last_event_id: Option<String>,
        _auth_header: Option<String>,
        custom_headers: HashMap<HeaderName, HeaderValue>,
        max_sse_event_size: usize,
    ) -> Result<BoxStream<'static, Result<Sse, SseError>>, StreamableHttpError<Self::Error>> {
        let bearer = self.bearer().await?;
        let custom_headers = self.traced(None, custom_headers);
        self.http
            .get_stream_with_max_sse_event_size(
                uri,
                session_id,
                last_event_id,
                Some(bearer),
                custom_headers,
                max_sse_event_size,
            )
            .await
    }
}

/// Open an MCP session at `url` (a connection's MCP endpoint at the
/// service) through `client`, sending `headers` with every request.
#[tracing::instrument(name = "connector_service.dial", skip_all, fields(outcome = tracing::field::Empty), err)]
pub(crate) async fn dial(
    client: FreshBearer,
    url: &Url,
    headers: http::HeaderMap,
) -> Result<McpServer, Report> {
    let mut config = StreamableHttpClientTransportConfig::with_uri(url.as_str());
    for (name, value) in &headers {
        config.custom_headers.insert(name.clone(), value.clone());
    }
    let transport = StreamableHttpClientTransport::with_client(client, config);
    let opened = tokio::time::timeout(HANDSHAKE_TIMEOUT, client_info().serve(transport)).await;
    let (outcome, result) = match opened {
        Ok(Ok(server)) => ("completed", Ok(server)),
        Ok(Err(error)) => ("failed", Err(Report::new(error).into_dynamic())),
        Err(_) => (
            "timed_out",
            Err(rootcause::report!(
                "the MCP session did not open within {HANDSHAKE_TIMEOUT:?}"
            )),
        ),
    };
    tracing::Span::current().record("outcome", outcome);
    result
}
