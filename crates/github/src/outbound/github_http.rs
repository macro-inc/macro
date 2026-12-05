//! Shared GitHub HTTP rate-limit classification.

use reqwest::{
    StatusCode,
    header::{HeaderMap, RETRY_AFTER},
};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use upstream_error::UpstreamFailure;

/// Classify primary and secondary throttling before treating a 403 as refusal.
pub(super) fn throttling(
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
    throttled.then(|| UpstreamFailure::RateLimited {
        retry_after: retry_delay(headers, quota_exhausted),
    })
}

/// Prefer Retry-After; a depleted primary quota also supplies its reset time.
pub(super) fn retry_delay(headers: &HeaderMap, primary_limit: bool) -> Option<Duration> {
    upstream_error::retry_after(headers)
        .or_else(|| {
            let date = headers.get(RETRY_AFTER)?.to_str().ok()?;
            let timestamp = chrono::DateTime::parse_from_rfc2822(date).ok()?.timestamp();
            let now = chrono::Utc::now().timestamp();
            Some(Duration::from_secs(
                u64::try_from(timestamp.saturating_sub(now)).unwrap_or(0),
            ))
        })
        .or_else(|| primary_limit.then(|| rate_limit_reset(headers)).flatten())
}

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
