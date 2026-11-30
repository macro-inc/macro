//! The HTTP opener for the native cache's streamed sync
//! (`graphql_cache_plugin::sync`): a reqwest client on the HTTP plugin's
//! cookie jar, so the stream carries the same session as the webview's
//! requests (see README "Native authentication cookies").
//!
//! Each stream builds its own client. A stream is one long request, so a
//! pool buys nothing, and a pooled connection kept across sleep or a mobile
//! suspension can be dead without notice: a stream sent on it would hang
//! until the run's stall timeout, on every retry. (The HTTP plugin's own
//! client resets its pool on resume; its builder is not public.)

use async_trait::async_trait;
use graphql_cache_plugin::sync::{
    SyncHttpError, SyncHttpRequest, SyncHttpResponse, SyncResponseBody, SyncStreamOpener,
};
use reqwest::cookie::CookieStore;
use reqwest::header::{HeaderMap, HeaderName, HeaderValue, RETRY_AFTER};
use std::sync::Arc;
use std::time::Duration;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);

pub(crate) struct CookieSyncOpener<C> {
    /// The HTTP plugin's jar (`tauri_plugin_http::Http::cookies_jar`).
    cookies: Arc<C>,
}

impl<C: CookieStore + 'static> CookieSyncOpener<C> {
    pub(crate) fn new(cookies: Arc<C>) -> Self {
        Self { cookies }
    }

    /// A client for one stream. No total or read timeout: a stream runs for
    /// minutes, and the run gives up a silent one itself (its stall timeout).
    /// It asks for gzip and decodes it (the `gzip` feature), so the body it
    /// hands over is the NDJSON itself.
    fn client(&self) -> Result<reqwest::Client, SyncHttpError> {
        reqwest::Client::builder()
            .cookie_provider(Arc::clone(&self.cookies))
            .connect_timeout(CONNECT_TIMEOUT)
            .build()
            .map_err(transport_error)
    }
}

#[async_trait]
impl<C: CookieStore + 'static> SyncStreamOpener for CookieSyncOpener<C> {
    async fn open(&self, request: SyncHttpRequest) -> Result<SyncHttpResponse, SyncHttpError> {
        let url = reqwest::Url::parse(&request.url)
            .map_err(|error| SyncHttpError(format!("invalid stream URL: {error}")))?;
        if !matches!(url.scheme(), "https" | "http") {
            return Err(SyncHttpError("stream URL must be http(s)".to_owned()));
        }
        let mut headers = HeaderMap::new();
        for (name, value) in request.headers {
            let name = HeaderName::from_bytes(name.as_bytes())
                .map_err(|error| SyncHttpError(format!("invalid header name: {error}")))?;
            // The error never contains the value, which may be a bearer token.
            let value = HeaderValue::from_str(&value)
                .map_err(|error| SyncHttpError(format!("invalid `{name}` header: {error}")))?;
            headers.append(name, value);
        }
        let response = self
            .client()?
            .post(url)
            .headers(headers)
            .body(request.body)
            .send()
            .await
            .map_err(transport_error)?;
        let retry_after_seconds = response
            .headers()
            .get(RETRY_AFTER)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.trim().parse().ok());
        Ok(SyncHttpResponse {
            status: response.status().as_u16(),
            retry_after_seconds,
            body: Box::new(ResponseBody(response)),
        })
    }
}

struct ResponseBody(reqwest::Response);

#[async_trait]
impl SyncResponseBody for ResponseBody {
    async fn next_chunk(&mut self) -> Result<Option<Vec<u8>>, SyncHttpError> {
        Ok(self
            .0
            .chunk()
            .await
            .map_err(transport_error)?
            .map(Vec::from))
    }
}

/// reqwest's message plus its causes (connect, TLS, timeout), which its
/// `Display` leaves out.
fn transport_error(error: reqwest::Error) -> SyncHttpError {
    let mut message = error.to_string();
    let mut source = std::error::Error::source(&error);
    while let Some(cause) = source {
        message.push_str(": ");
        message.push_str(&cause.to_string());
        source = cause.source();
    }
    SyncHttpError(message)
}
