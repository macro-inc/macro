#![deny(missing_docs)]
//! Part of `calcom_webhooks`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//!
//! Inbound adapters for the cal.com integration.

pub mod cal_webhook_router;

use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use model_error_response::ErrorResponse;

use calcom_webhooks_core::models::CalError;

/// HTTP rejection for a cal.com webhook failure.
///
/// Domain errors stay independent of HTTP; this adapter preserves the existing
/// status codes and deliberately hides internal failures from the caller.
#[derive(Debug)]
pub struct CalApiError(CalError);

impl From<CalError> for CalApiError {
    fn from(error: CalError) -> Self {
        Self(error)
    }
}

impl IntoResponse for CalApiError {
    fn into_response(self) -> Response {
        let (status, message): (StatusCode, &str) = match &self.0 {
            CalError::InvalidWebhookSignature => (StatusCode::UNAUTHORIZED, "unauthenticated"),
            CalError::InvalidPayload => {
                tracing::warn!("cal webhook: invalid payload");
                (StatusCode::BAD_REQUEST, "invalid webhook payload")
            }
            // Unsupported events get a 2xx so cal.com doesn't retry them.
            CalError::UnsupportedEvent(_) => return StatusCode::NO_CONTENT.into_response(),
            CalError::Internal(e) => {
                tracing::error!(error=?e, "cal webhook: internal error");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "internal server error occurred",
                )
            }
        };

        (
            status,
            Json(ErrorResponse {
                message: message.into(),
            }),
        )
            .into_response()
    }
}

#[cfg(test)]
mod test;
