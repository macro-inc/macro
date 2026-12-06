//! How the HTTP API answers a domain error.

use axum::{Json, http::StatusCode};
use connect_client::wire::ErrorResponse;

use crate::domain::Error;

/// A domain error as the API answers it: its status and error code.
pub fn api_error(error: Error) -> (StatusCode, Json<ErrorResponse>) {
    let (status, code) = match error {
        Error::NotFound => (StatusCode::NOT_FOUND, "not_found"),
        Error::NeedsReauth => (StatusCode::CONFLICT, "needs_reauth"),
        Error::InvalidKey => (StatusCode::UNAUTHORIZED, "invalid_key"),
        Error::InvalidRequest(reason) => (StatusCode::BAD_REQUEST, reason),
        Error::InvalidState => (StatusCode::BAD_REQUEST, "invalid_state"),
        Error::Conflict(reason) => (StatusCode::CONFLICT, reason),
        Error::OAuth => (StatusCode::BAD_GATEWAY, "oauth_failed"),
        Error::Storage(_) | Error::Cipher => (StatusCode::INTERNAL_SERVER_ERROR, "internal_error"),
    };
    (
        status,
        Json(ErrorResponse {
            error: code.to_owned(),
        }),
    )
}
