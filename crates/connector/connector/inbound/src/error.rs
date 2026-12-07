//! The service's own errors over HTTP: a status, the `Error` as JSON and the
//! `connector-error` header, so a caller never mistakes one for a provider's
//! answer.

use std::future::Future;

use axum::Json;
use axum::response::{IntoResponse, Response};
use connector_core::model::{ERROR_HEADER, Error, Result};
use http::{HeaderValue, StatusCode, header};
use tracing::{Instrument, Span};

/// The span field each port call records its outcome in.
pub(crate) const OUTCOME_FIELD: &str = "connector.outcome";

/// `error` as the service answers it: its status, the error as JSON and the
/// `connector-error` header (whose value is the error's kind).
pub(crate) fn error_response(error: &Error) -> Response {
    error_response_with_status(status(error), error)
}

/// The status the service answers `error` with.
pub(crate) fn status(error: &Error) -> StatusCode {
    match error {
        Error::NotFound => StatusCode::NOT_FOUND,
        Error::NeedsReauth(_) => StatusCode::CONFLICT,
        Error::MissingScope { .. } => StatusCode::FORBIDDEN,
        Error::RateLimited { .. } => StatusCode::TOO_MANY_REQUESTS,
        Error::Invalid(_) => StatusCode::BAD_REQUEST,
        Error::Unavailable => StatusCode::SERVICE_UNAVAILABLE,
    }
}

/// `error` with a status of the edge's choosing (401 for a refused Macro
/// token, 413 for a request body over the cap).
pub(crate) fn error_response_with_status(status: StatusCode, error: &Error) -> Response {
    let mut response = (status, Json(error)).into_response();
    add_error_headers(&mut response, error);
    response
}

/// The `connector-error` header naming `error`'s kind, and `Retry-After`
/// when it is `RateLimited`.
pub(crate) fn add_error_headers(response: &mut Response, error: &Error) {
    let headers = response.headers_mut();
    headers.insert(ERROR_HEADER, HeaderValue::from_static(kind(error)));
    if let Error::RateLimited { retry_after_secs } = error {
        headers.insert(header::RETRY_AFTER, HeaderValue::from(*retry_after_secs));
    }
}

/// A fixed name for `error`, safe for spans and headers: never the message
/// of `Invalid`, which can quote the request.
pub(crate) fn kind(error: &Error) -> &'static str {
    match error {
        Error::NotFound => "not_found",
        Error::NeedsReauth(_) => "needs_reauth",
        Error::MissingScope { .. } => "missing_scope",
        Error::RateLimited { .. } => "rate_limited",
        Error::Invalid(_) => "invalid",
        Error::Unavailable => "unavailable",
    }
}

/// Runs one port call inside `span` and records how it ended on it (`ok` or
/// the error's kind). `span` declares [`OUTCOME_FIELD`] as `Empty`.
pub(crate) async fn traced<T>(span: Span, call: impl Future<Output = Result<T>>) -> Result<T> {
    let result = call.instrument(span.clone()).await;
    let outcome = match &result {
        Ok(_) => "ok",
        Err(error) => kind(error),
    };
    span.record(OUTCOME_FIELD, outcome);
    result
}
