//! Running a pooled session's requests in its caller's span.
//!
//! rmcp sends from its own task, outside any span, so a request the egress
//! proxy serves in process (the handshake, a listing, a tool call to an app,
//! which carries no `_meta` trace context) would start a trace of its own.
//! [`InSpan`] runs each request in the span of the turn that last took the
//! session from the pool ([`Origin`]).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use futures::stream::BoxStream;
use http::{HeaderName, HeaderValue};
use rmcp::model::ClientJsonRpcMessage;
use rmcp::transport::streamable_http_client::{
    SseError, StreamableHttpClient, StreamableHttpError, StreamableHttpPostResponse,
};
use sse_stream::Sse;
use tracing::Instrument as _;

/// The span a pooled session's requests run in.
#[derive(Clone)]
pub(super) struct Origin(Arc<Mutex<tracing::Span>>);

impl Origin {
    /// An origin in the current span.
    pub(super) fn current() -> Self {
        Self(Arc::new(Mutex::new(tracing::Span::current())))
    }

    /// Run the session's requests in the current span from now on.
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

/// `inner` with every request run in `origin`'s span.
#[derive(Clone)]
pub(super) struct InSpan<Client> {
    pub(super) inner: Client,
    pub(super) origin: Origin,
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
        self.inner
            .post_message(uri, message, session_id, auth_header, custom_headers)
            .instrument(self.origin.span())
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
        self.inner
            .post_message_with_max_sse_event_size(
                uri,
                message,
                session_id,
                auth_header,
                custom_headers,
                max_sse_event_size,
            )
            .instrument(self.origin.span())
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
