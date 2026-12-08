//! Telling GitHub throttling or failing from a real refusal, shared by the
//! GitHub clients so every call classifies GitHub's answers the same way.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use github_core::models::GithubError;
use reqwest::{
    StatusCode,
    header::{HeaderMap, RETRY_AFTER},
};
use upstream_error::{UpstreamError, UpstreamFailure};

/// GitHub's name in error messages users see.
const GITHUB: &str = "GitHub";

/// GitHub throttling. A 429, or a 403 that carries `Retry-After`, exhausts
/// `x-ratelimit-remaining` (primary limit), or says it hit a secondary rate
/// limit, which GitHub may send without either header; any other 403 is a
/// real refusal.
/// See https://docs.github.com/en/rest/using-the-rest-api/rate-limits-for-the-rest-api
pub(crate) fn throttling(
    status: StatusCode,
    headers: &HeaderMap,
    body: &str,
) -> Option<UpstreamFailure> {
    let quota_exhausted = headers
        .get("x-ratelimit-remaining")
        .is_some_and(|remaining| remaining == "0");
    let throttled = status == StatusCode::TOO_MANY_REQUESTS
        || (status == StatusCode::FORBIDDEN
            && (headers.contains_key(RETRY_AFTER)
                || quota_exhausted
                || body.to_ascii_lowercase().contains("secondary rate limit")));
    // `x-ratelimit-reset` is when the primary quota refills, so it only says
    // when to retry once that quota is spent.
    throttled.then(|| UpstreamFailure::RateLimited {
        retry_after: upstream_error::retry_after(headers)
            .or_else(|| quota_exhausted.then(|| rate_limit_reset(headers)).flatten()),
    })
}

/// How long until `x-ratelimit-reset`, a Unix time in seconds.
fn rate_limit_reset(headers: &HeaderMap) -> Option<Duration> {
    let reset: u64 = headers
        .get("x-ratelimit-reset")?
        .to_str()
        .ok()?
        .parse()
        .ok()?;
    let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs();
    Some(Duration::from_secs(reset.saturating_sub(now)))
}

/// A GitHub failure, as callers see it.
pub(crate) fn upstream(failure: UpstreamFailure) -> GithubError {
    GithubError::Upstream(UpstreamError {
        service: GITHUB,
        failure,
    })
}

/// A request that got no usable answer from GitHub.
pub(crate) fn transport_error(error: reqwest::Error) -> GithubError {
    tracing::error!(error=?error, "request to github failed");
    upstream(UpstreamFailure::from_transport(&error))
}

/// A response the call did not expect: GitHub throttling or failing is
/// upstream; anything else is ours to look into.
pub(crate) async fn unexpected_response(response: reqwest::Response, context: &str) -> GithubError {
    let status = response.status();
    let headers = response.headers().clone();
    let body = response_text(response).await;
    unexpected(status, &headers, body, context)
}

/// [`unexpected_response`] for a call that already read the body.
pub(crate) fn unexpected(
    status: StatusCode,
    headers: &HeaderMap,
    body: String,
    context: &str,
) -> GithubError {
    let failure = throttling(status, headers, &body)
        .or_else(|| UpstreamFailure::from_status(status, headers));
    match failure {
        Some(failure) => {
            tracing::error!(status=%status, body=%body, context, "github is failing");
            upstream(failure)
        }
        None => GithubError::Internal(anyhow::anyhow!("{context} (status {status}): {body}")),
    }
}

pub(crate) async fn response_text(response: reqwest::Response) -> String {
    response
        .text()
        .await
        .unwrap_or_else(|_| "unknown error".to_string())
}
