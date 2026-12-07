//! Running a pooled session's requests in the span that issued them.
//!
//! rmcp sends from its own task, outside any span, so a request the egress
//! proxy serves in process would start a trace of its own. A tool call
//! carries its caller's context in `_meta` (SEP-414; the toolset is told to
//! propagate to every server): [`InSpan`] sends it in a span parented there
//! (the model's `execute_tool`), and for any server but Macro's own takes the
//! keys out first, so nothing of the trace reaches an app. A request without
//! one (the handshake, a listing) runs in the span of the turn that last
//! took the session from the pool ([`Origin`]).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use futures::stream::BoxStream;
use http::{HeaderName, HeaderValue};
use opentelemetry::trace::TraceContextExt as _;
use rmcp::model::ClientJsonRpcMessage;
use rmcp::transport::streamable_http_client::{
    SseError, StreamableHttpClient, StreamableHttpError, StreamableHttpPostResponse,
};
use sse_stream::Sse;
use tracing::Instrument as _;
use tracing_opentelemetry::OpenTelemetrySpanExt as _;

/// The trace a pooled session's requests without context of their own join.
///
/// Holds the taker's OpenTelemetry context, never its `tracing::Span`: a
/// span handle kept in the pool would hold the turn's span open (and its
/// export back) until the next turn took the session or the pool reaped it.
#[derive(Clone)]
pub(super) struct Origin(Arc<Mutex<opentelemetry::Context>>);

impl Origin {
    /// An origin in the current span's trace.
    pub(super) fn current() -> Self {
        Self(Arc::new(Mutex::new(tracing::Span::current().context())))
    }

    /// Join the current span's trace from now on.
    pub(super) fn set_current(&self) {
        if let Ok(mut origin) = self.0.lock() {
            *origin = tracing::Span::current().context();
        }
    }

    /// A fresh span for one request, parented on the origin's context.
    fn span(&self) -> tracing::Span {
        let span = tracing::info_span!("agent.mcp.request");
        if let Ok(origin) = self.0.lock()
            && origin.span().span_context().is_valid()
        {
            let _ = span.set_parent(origin.clone());
        }
        span
    }
}

/// `inner` with every request run in the span that issued it, or else in
/// `origin`'s span.
#[derive(Clone)]
pub(super) struct InSpan<Client> {
    pub(super) inner: Client,
    pub(super) origin: Origin,
    /// Whether the server reads the trace context itself (Macro's own), so
    /// `_meta` keeps it; any other server's requests lose it here.
    pub(super) server_reads_context: bool,
}

/// The `_meta` keys a caller's trace context rides in (SEP-414), and the
/// content-withholding mark beside them.
const TRACE_META_KEYS: [&str; 3] = ["traceparent", "tracestate", "macro.dev/withhold-content"];

impl<Client> InSpan<Client> {
    /// The span to send `message` in, and the message as it leaves: parented
    /// on its `_meta` context when it has one (the keys taken out unless the
    /// server reads them), else the session's origin.
    fn span_for(&self, message: ClientJsonRpcMessage) -> (tracing::Span, ClientJsonRpcMessage) {
        let Ok(mut value) = serde_json::to_value(&message) else {
            return (self.origin.span(), message);
        };
        let Some(meta) = value
            .pointer_mut("/params/_meta")
            .and_then(serde_json::Value::as_object_mut)
        else {
            return (self.origin.span(), message);
        };
        if !meta.contains_key(TRACE_META_KEYS[0]) {
            return (self.origin.span(), message);
        }
        let span = tracing::info_span!("agent.mcp.request");
        genai_telemetry::propagation::set_parent_from_mcp(&span, meta);
        if self.server_reads_context {
            return (span, message);
        }
        for key in TRACE_META_KEYS {
            meta.remove(key);
        }
        match serde_json::from_value(value) {
            Ok(stripped) => (span, stripped),
            // A message that just serialized rebuilds; were it not to, the
            // call still goes, unchanged, rather than fail.
            Err(_) => {
                tracing::warn!("could not take the trace context out of an MCP request");
                (span, message)
            }
        }
    }
}

impl<Client: StreamableHttpClient + Send + Sync> StreamableHttpClient for InSpan<Client> {
    type Error = Client::Error;

    async fn post_message(
        &self,
        uri: Arc<str>,
        message: ClientJsonRpcMessage,
        session_id: Option<Arc<str>>,
        auth_header: Option<String>,
        custom_headers: HashMap<HeaderName, HeaderValue>,
    ) -> Result<StreamableHttpPostResponse, StreamableHttpError<Self::Error>> {
        let (span, message) = self.span_for(message);
        self.inner
            .post_message(uri, message, session_id, auth_header, custom_headers)
            .instrument(span)
            .await
    }

    async fn post_message_with_max_sse_event_size(
        &self,
        uri: Arc<str>,
        message: ClientJsonRpcMessage,
        session_id: Option<Arc<str>>,
        auth_header: Option<String>,
        custom_headers: HashMap<HeaderName, HeaderValue>,
        max_sse_event_size: usize,
    ) -> Result<StreamableHttpPostResponse, StreamableHttpError<Self::Error>> {
        let (span, message) = self.span_for(message);
        self.inner
            .post_message_with_max_sse_event_size(
                uri,
                message,
                session_id,
                auth_header,
                custom_headers,
                max_sse_event_size,
            )
            .instrument(span)
            .await
    }

    async fn delete_session(
        &self,
        uri: Arc<str>,
        session_id: Arc<str>,
        auth_header: Option<String>,
        custom_headers: HashMap<HeaderName, HeaderValue>,
    ) -> Result<(), StreamableHttpError<Self::Error>> {
        self.inner
            .delete_session(uri, session_id, auth_header, custom_headers)
            .instrument(self.origin.span())
            .await
    }

    async fn get_stream(
        &self,
        uri: Arc<str>,
        session_id: Option<Arc<str>>,
        last_event_id: Option<String>,
        auth_header: Option<String>,
        custom_headers: HashMap<HeaderName, HeaderValue>,
    ) -> Result<BoxStream<'static, Result<Sse, SseError>>, StreamableHttpError<Self::Error>> {
        self.inner
            .get_stream(uri, session_id, last_event_id, auth_header, custom_headers)
            .instrument(self.origin.span())
            .await
    }

    async fn get_stream_with_max_sse_event_size(
        &self,
        uri: Arc<str>,
        session_id: Option<Arc<str>>,
        last_event_id: Option<String>,
        auth_header: Option<String>,
        custom_headers: HashMap<HeaderName, HeaderValue>,
        max_sse_event_size: usize,
    ) -> Result<BoxStream<'static, Result<Sse, SseError>>, StreamableHttpError<Self::Error>> {
        self.inner
            .get_stream_with_max_sse_event_size(
                uri,
                session_id,
                last_event_id,
                auth_header,
                custom_headers,
                max_sse_event_size,
            )
            .instrument(self.origin.span())
            .await
    }
}
