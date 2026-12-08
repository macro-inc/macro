//! An rmcp HTTP client whose every request is signed by a
//! [`RequestSigner`]: MCP sessions to the connector, whose DPoP-bound tokens
//! need a fresh proof per request and outlive no session. Chat dials with
//! it, and the egress proxy wraps its own client in it.
//!
//! A 401 is retried once when the signer can recover (a nonce in hand, a
//! refused token dropped). Each request carries the W3C trace context of the
//! span the session was opened in, since rmcp sends from its own task.

use connectors_core::models::RequestSigner;
use futures::stream::BoxStream;
use http::{HeaderName, HeaderValue, Method};
use rmcp::model::ClientJsonRpcMessage;
use rmcp::transport::streamable_http_client::{
    AuthRequiredError, SseError, StreamableHttpClient, StreamableHttpError,
    StreamableHttpPostResponse,
};
use sse_stream::Sse;
use std::collections::HashMap;
use std::sync::Arc;
use tracing::Instrument as _;
use url::Url;

/// `inner`, with every request signed by `signer`.
#[derive(Clone)]
pub struct SignedHttpClient<C> {
    inner: C,
    signer: Arc<dyn RequestSigner>,
    origin: tracing::Span,
}

impl<C> SignedHttpClient<C> {
    /// Requests through `inner`, signed by `signer`, in the trace of the
    /// span current now.
    pub fn new(inner: C, signer: Arc<dyn RequestSigner>) -> Self {
        Self {
            inner,
            signer,
            origin: tracing::Span::current(),
        }
    }
}

fn io_error<E: std::error::Error + Send + Sync + 'static>(
    message: &'static str,
) -> StreamableHttpError<E> {
    StreamableHttpError::Io(std::io::Error::other(message))
}

fn challenge<T, E: std::error::Error + Send + Sync + 'static>(
    result: &Result<T, StreamableHttpError<E>>,
) -> Option<String> {
    match result {
        Err(StreamableHttpError::AuthRequired(required)) => {
            Some(required.www_authenticate_header.clone())
        }
        _ => None,
    }
}

impl<C: StreamableHttpClient + Sync> SignedHttpClient<C> {
    async fn signed(
        &self,
        method: &Method,
        uri: &str,
        mut headers: HashMap<HeaderName, HeaderValue>,
    ) -> Result<HashMap<HeaderName, HeaderValue>, StreamableHttpError<C::Error>> {
        let mut trace = http::HeaderMap::new();
        self.origin
            .in_scope(|| macro_tower_layers::inject_trace_headers(&mut trace));
        for (name, value) in &trace {
            headers.entry(name.clone()).or_insert_with(|| value.clone());
        }
        let url = Url::parse(uri).map_err(|_| io_error("the MCP endpoint is not a URL"))?;
        let signed = self.signer.headers(method, &url).await.map_err(|error| {
            tracing::warn!(error = ?error, "could not sign an MCP request");
            io_error("could not sign the request")
        })?;
        for (name, value) in &signed {
            headers.insert(name.clone(), value.clone());
        }
        Ok(headers)
    }

    /// Whether to send a refused request again.
    async fn recover(&self, uri: &str, challenge: &str) -> bool {
        match Url::parse(uri) {
            Ok(url) => self.signer.recover(&url, challenge).await,
            Err(_) => false,
        }
    }
}

/// Send, and once more if the answer is a 401 the signer can recover from.
macro_rules! with_retry {
    ($self:ident, $uri:ident, $method:expr, $headers:ident, |$signed:ident| $send:expr) => {{
        let mut retried = false;
        loop {
            let $signed = $self.signed(&$method, &$uri, $headers.clone()).await?;
            let result = $send;
            let Some(challenge) = challenge(&result).filter(|_| !retried) else {
                if result.is_err() {
                    // The answer is out of reach here (and can't be held
                    // across an await): let the signer check its credential.
                    let signer = $self.signer.clone();
                    tokio::spawn(async move { signer.failed().await }.in_current_span());
                }
                return result;
            };
            drop(result);
            if !$self.recover(&$uri, &challenge).await {
                return Err(StreamableHttpError::AuthRequired(AuthRequiredError::new(
                    challenge,
                )));
            }
            retried = true;
        }
    }};
}

impl<C: StreamableHttpClient + Sync> StreamableHttpClient for SignedHttpClient<C> {
    type Error = C::Error;

    async fn post_message(
        &self,
        uri: Arc<str>,
        message: ClientJsonRpcMessage,
        session_id: Option<Arc<str>>,
        _auth_header: Option<String>,
        custom_headers: HashMap<HeaderName, HeaderValue>,
    ) -> Result<StreamableHttpPostResponse, StreamableHttpError<Self::Error>> {
        with_retry!(self, uri, Method::POST, custom_headers, |headers| {
            self.inner
                .post_message(
                    uri.clone(),
                    message.clone(),
                    session_id.clone(),
                    None,
                    headers,
                )
                .await
        })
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
        with_retry!(self, uri, Method::POST, custom_headers, |headers| {
            self.inner
                .post_message_with_max_sse_event_size(
                    uri.clone(),
                    message.clone(),
                    session_id.clone(),
                    None,
                    headers,
                    max_sse_event_size,
                )
                .await
        })
    }

    async fn delete_session(
        &self,
        uri: Arc<str>,
        session_id: Arc<str>,
        _auth_header: Option<String>,
        custom_headers: HashMap<HeaderName, HeaderValue>,
    ) -> Result<(), StreamableHttpError<Self::Error>> {
        let headers = self.signed(&Method::DELETE, &uri, custom_headers).await?;
        self.inner
            .delete_session(uri, session_id, None, headers)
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
        with_retry!(self, uri, Method::GET, custom_headers, |headers| {
            self.inner
                .get_stream(
                    uri.clone(),
                    session_id.clone(),
                    last_event_id.clone(),
                    None,
                    headers,
                )
                .await
        })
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
        with_retry!(self, uri, Method::GET, custom_headers, |headers| {
            self.inner
                .get_stream_with_max_sse_event_size(
                    uri.clone(),
                    session_id.clone(),
                    last_event_id.clone(),
                    None,
                    headers,
                    max_sse_event_size,
                )
                .await
        })
    }
}
