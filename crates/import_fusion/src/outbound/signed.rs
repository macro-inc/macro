//! Fetching a signed download URL: a plain GET that sends no credentials
//! (the URL grants access by itself) and follows no redirect, so it reaches
//! only where `signeds3download` pointed. Which schemes and hosts may be
//! fetched is decided by `SignedUrl`, not here.

use std::time::Duration;

use async_trait::async_trait;
use http::HeaderMap;

use crate::domain::{FusionError, SignedDownload, SignedUrl};

#[cfg(test)]
mod test;

/// The longest one part may take, end to end: 100 MiB on a slow link.
const TIMEOUT: Duration = Duration::from_secs(5 * 60);
/// How long reaching storage may take.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

/// Fetches signed URLs over one HTTP client.
pub struct HttpSignedDownload {
    http: reqwest::Client,
}

impl HttpSignedDownload {
    /// One client, built once, with a total and a connect timeout and
    /// redirects off.
    pub fn new() -> Result<Self, FusionError> {
        Self::with_timeout(TIMEOUT)
    }

    fn with_timeout(timeout: Duration) -> Result<Self, FusionError> {
        let http = reqwest::Client::builder()
            .timeout(timeout)
            .connect_timeout(CONNECT_TIMEOUT.min(timeout))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|_| FusionError::Transport)?;
        Ok(Self { http })
    }
}

/// A byte count as the limit's type.
fn byte_count(bytes: usize) -> u64 {
    u64::try_from(bytes).unwrap_or(u64::MAX)
}

#[async_trait]
impl SignedDownload for HttpSignedDownload {
    /// Refuses a body that says or turns out to be over `limit` without
    /// holding more than `limit` bytes. Errors drop their cause: a reqwest
    /// error carries the URL, which is a secret.
    #[tracing::instrument(
        name = "import.fusion.fetch_part",
        skip_all,
        fields(status = tracing::field::Empty, bytes = tracing::field::Empty),
        err
    )]
    async fn fetch(&self, url: &SignedUrl, limit: u64) -> Result<Vec<u8>, FusionError> {
        let mut headers = HeaderMap::new();
        macro_tower_layers::inject_trace_headers(&mut headers);
        let mut response = self
            .http
            .get(url.expose().clone())
            .headers(headers)
            .send()
            .await
            .map_err(|_| FusionError::Transport)?;

        let status = response.status();
        let span = tracing::Span::current();
        span.record("status", status.as_u16());
        if status.is_server_error() {
            return Err(FusionError::Unavailable {
                status: status.as_u16(),
            });
        }
        // A redirect is not followed: it would lead somewhere the answer
        // did not name.
        if !status.is_success() {
            return Err(FusionError::Upstream {
                status: status.as_u16(),
            });
        }
        if response
            .content_length()
            .is_some_and(|length| length > limit)
        {
            return Err(FusionError::TooLarge);
        }

        // Read chunk by chunk, so a body with no length (or a wrong one) is
        // cut off at the limit instead of being held whole.
        let mut body = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|_| FusionError::Transport)? {
            if byte_count(body.len()).saturating_add(byte_count(chunk.len())) > limit {
                return Err(FusionError::TooLarge);
            }
            body.extend_from_slice(&chunk);
        }

        span.record("bytes", body.len());
        Ok(body)
    }
}
