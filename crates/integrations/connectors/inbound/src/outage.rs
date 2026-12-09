//! A provider outage told about the app it hit: the 503 body and the agent
//! tool's answer name the app, as users know it, instead of the provider.

use axum::Json;
use axum::http::{HeaderValue, header::RETRY_AFTER};
use axum::response::{IntoResponse, Response};
use connectors_core::catalog::display_name;
use connectors_core::models::ConnectorId;
use upstream_error::{UpstreamError, UpstreamErrorResponse, UpstreamFailure};

#[cfg(test)]
mod test;

/// What was being done to an app when its provider failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppOperation {
    /// Connecting it (starting or completing the connect).
    Connect,
    /// Renaming it or switching it on or off.
    Update,
    /// Removing its connection.
    Remove,
    /// Reading what it offers (the agent's inspection).
    Inspect,
}

impl AppOperation {
    fn cannot(self) -> &'static str {
        match self {
            Self::Connect => "can't be connected",
            Self::Update => "can't be updated",
            Self::Remove => "can't be removed",
            Self::Inspect => "can't be reached",
        }
    }
}

/// The message users see when `error` stopped `operation` on `app`, e.g.
/// "Asana can't be connected right now. Try again in a few minutes."
pub fn app_outage_message(
    error: &UpstreamError,
    app: &ConnectorId,
    operation: AppOperation,
) -> String {
    let wait = match error.failure {
        UpstreamFailure::RateLimited { .. } => "Try again shortly.",
        UpstreamFailure::Unavailable | UpstreamFailure::InvalidResponse => {
            "Try again in a few minutes."
        }
    };
    format!(
        "{} {} right now. {wait}",
        display_name(app),
        operation.cannot()
    )
}

/// The answer to `error` stopping `operation` on `app`: the provider's status,
/// code and `Retry-After`, with a message naming the app.
pub(crate) fn app_outage_response(
    error: UpstreamError,
    app: &ConnectorId,
    operation: AppOperation,
) -> Response {
    let body = UpstreamErrorResponse {
        message: app_outage_message(&error, app, operation),
        code: error.body().code,
    };
    let mut response = (error.status_code(), Json(body)).into_response();
    if let UpstreamFailure::RateLimited {
        retry_after: Some(retry_after),
    } = error.failure
    {
        response
            .headers_mut()
            .insert(RETRY_AFTER, HeaderValue::from(retry_after.as_secs()));
    }
    response
}
