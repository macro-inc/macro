//! Carry per-request trace context through rmcp's background transport tasks.
//!
//! rmcp sends from its own task, outside any span, so a request without its
//! own `_meta` context (the handshake, a listing) would start a trace of its
//! own. Each pooled session's client runs its requests in the span of the
//! exchange that last used it ([`Origin`]).

use futures::stream::BoxStream;
use http::{HeaderName, HeaderValue};
use rmcp::model::ClientJsonRpcMessage;
use rmcp::transport::streamable_http_client::{
    SseError, StreamableHttpClient, StreamableHttpError, StreamableHttpPostResponse,
};
use sse_stream::Sse;
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};
use tracing::Instrument as _;

/// The span a pooled session's requests run in: the exchange that last
/// used the session sets it.
#[derive(Clone)]
pub(super) struct Origin(Arc<Mutex<tracing::Span>>);

impl Default for Origin {
    fn default() -> Self {
        Self(Arc::new(Mutex::new(tracing::Span::none())))
    }
}

impl Origin {
    /// Run this session's requests in the current span from now on.
    pub(super) fn set_current(&self) {
        if let Ok(mut origin) = self.0.lock() {
            *origin = tracing::Span::current();
        }
    }

    fn span(&self) -> tracing::Span {
        self.0
            .lock()
            .map_or_else(|_| tracing::Span::none(), |origin| origin.clone())
    }
}

#[derive(Clone)]
pub(super) struct TracedClient {
    http: reqwest::Client,
    origin: Origin,
}

impl TracedClient {
    /// Requests through `http`, outside any exchange's span until one sets
    /// it.
    pub(super) fn new(http: reqwest::Client) -> Self {
        Self {
            http,
            origin: Origin::default(),
        }
    }

    /// The same client for one pooled session, run in `origin`'s span.
    pub(super) fn for_session(&self, origin: Origin) -> Self {
        Self {
            http: self.http.clone(),
            origin,
        }
    }
}

impl StreamableHttpClient for TracedClient {
    type Error = reqwest::Error;

    async fn post_message(
        &self,
        uri: Arc<str>,
        message: ClientJsonRpcMessage,
        session_id: Option<Arc<str>>,
        auth_header: Option<String>,
        mut headers: HashMap<HeaderName, HeaderValue>,
    ) -> Result<StreamableHttpPostResponse, StreamableHttpError<Self::Error>> {
        let value = serde_json::to_value(&message)?;
        for name in ["traceparent", "tracestate", "baggage"] {
            if let Some(value) = value["params"]["_meta"][name].as_str()
                && let Ok(value) = HeaderValue::from_str(value)
            {
                headers.insert(HeaderName::from_static(name), value);
            }
        }
        let origin = self.origin.span();
        self.with_origin_context(&origin, &mut headers);
        self.http
            .post_message(uri, message, session_id, auth_header, headers)
            .instrument(origin)
            .await
    }

    async fn delete_session(
        &self,
        uri: Arc<str>,
        session_id: Arc<str>,
        auth_header: Option<String>,
        mut headers: HashMap<HeaderName, HeaderValue>,
    ) -> Result<(), StreamableHttpError<Self::Error>> {
        let origin = self.origin.span();
        self.with_origin_context(&origin, &mut headers);
        self.http
            .delete_session(uri, session_id, auth_header, headers)
            .instrument(origin)
            .await
    }

    async fn get_stream(
        &self,
        uri: Arc<str>,
        session_id: Option<Arc<str>>,
        last_event_id: Option<String>,
        auth_header: Option<String>,
        mut headers: HashMap<HeaderName, HeaderValue>,
    ) -> Result<BoxStream<'static, Result<Sse, SseError>>, StreamableHttpError<Self::Error>> {
        let origin = self.origin.span();
        self.with_origin_context(&origin, &mut headers);
        self.http
            .get_stream(uri, session_id, last_event_id, auth_header, headers)
            .instrument(origin)
            .await
    }
}

impl TracedClient {
    /// `origin`'s trace context in `headers`, behind any the message carried.
    fn with_origin_context(
        &self,
        origin: &tracing::Span,
        headers: &mut HashMap<HeaderName, HeaderValue>,
    ) {
        let mut trace = http::HeaderMap::new();
        origin.in_scope(|| macro_tower_layers::inject_trace_headers(&mut trace));
        for (name, value) in &trace {
            headers.entry(name.clone()).or_insert_with(|| value.clone());
        }
    }
}
