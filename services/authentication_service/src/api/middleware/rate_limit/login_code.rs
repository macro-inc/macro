use crate::{
    api::{context::ApiContext, login_code_email::LoginCodeEmail},
    rate_limit_config::RATE_LIMIT_CONFIG,
};
use axum::{
    extract::{Query, Request, State},
    http::StatusCode,
    middleware::Next,
    response::{IntoResponse, Response},
};
use macro_cache_client::MacroCache;
use macro_middleware::tracking::ClientIp;
use std::collections::HashMap;

#[cfg(test)]
mod test;

/// Rate limit for validating passwordless login code. Counts the same
/// address the handler looks the code up by ([`LoginCodeEmail`]), and counts
/// before comparing, so concurrent requests can't all read one count.
#[tracing::instrument(skip(ctx, req, next, ip_context), fields(client_ip=%ip_context), err(Debug))]
pub(in crate::api) async fn handler(
    State(ctx): State<ApiContext>,
    ip_context: ClientIp,
    req: Request,
    next: Next,
) -> Result<Response, Response> {
    if !super::RATE_LIMIT_ENABLED {
        tracing::trace!("rate limit disabled");
        return Ok(next.run(req).await);
    }

    let email = Query::<HashMap<String, String>>::try_from_uri(req.uri())
        .ok()
        .and_then(|Query(params)| params.get("email").cloned())
        .ok_or_else(|| (StatusCode::BAD_REQUEST, "email required").into_response())?;
    let email = LoginCodeEmail::parse(&email).map_err(|e| {
        tracing::warn!(error=%e, "refused login code email");
        (StatusCode::BAD_REQUEST, "invalid email").into_response()
    })?;
    admit(&*ctx.macro_cache_client, &email.limit_key())
        .await
        .map_err(IntoResponse::into_response)?;

    Ok(next.run(req).await)
}

/// The per-address counters a login-code attempt spends from. Each call counts
/// the attempt and returns the window's count, this one included.
pub(in crate::api) trait LoginCodeAttempts {
    async fn count_minute(&self, limit_key: &str) -> anyhow::Result<u64>;
    async fn count_day(&self, limit_key: &str) -> anyhow::Result<u64>;
}

impl LoginCodeAttempts for MacroCache {
    async fn count_minute(&self, limit_key: &str) -> anyhow::Result<u64> {
        self.count_code_attempt(limit_key, RATE_LIMIT_CONFIG.login_code.1)
            .await
    }

    async fn count_day(&self, limit_key: &str) -> anyhow::Result<u64> {
        self.count_daily_code_attempt(limit_key, RATE_LIMIT_CONFIG.login_code_daily.1)
            .await
    }
}

/// Why a login-code attempt was turned away before the code was compared.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::api) enum Refused {
    /// The address spent its minute or daily attempts.
    Limited,
    /// The counters could not be reached. Refused like a spent limit: an
    /// attempt nobody counted is never let through.
    CounterUnavailable,
}

impl IntoResponse for Refused {
    fn into_response(self) -> Response {
        match self {
            Refused::Limited => (StatusCode::TOO_MANY_REQUESTS, "rate limit exceeded"),
            Refused::CounterUnavailable => (
                StatusCode::INTERNAL_SERVER_ERROR,
                "failed to get rate limit",
            ),
        }
        .into_response()
    }
}

/// Counts the attempt first, then compares, so concurrent attempts each see
/// their own count and any counter error refuses.
pub(in crate::api) async fn admit(
    attempts: &impl LoginCodeAttempts,
    limit_key: &str,
) -> Result<(), Refused> {
    let minute = attempts.count_minute(limit_key).await.map_err(|e| {
        tracing::error!(error=?e, "failed to count login code attempt");
        Refused::CounterUnavailable
    })?;
    if minute > RATE_LIMIT_CONFIG.login_code.0 {
        tracing::warn!(
            rate_limit = RATE_LIMIT_CONFIG.login_code.0,
            count = minute,
            window = "minute",
            "rate_limit_exceeded"
        );
        return Err(Refused::Limited);
    }
    let day = attempts.count_day(limit_key).await.map_err(|e| {
        tracing::error!(error=?e, "failed to count daily login code attempt");
        Refused::CounterUnavailable
    })?;
    if day > RATE_LIMIT_CONFIG.login_code_daily.0 {
        tracing::warn!(
            rate_limit = RATE_LIMIT_CONFIG.login_code_daily.0,
            count = day,
            window = "daily",
            "rate_limit_exceeded"
        );
        return Err(Refused::Limited);
    }
    Ok(())
}
