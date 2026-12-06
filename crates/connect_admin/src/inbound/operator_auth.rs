//! The operator API's gate: an operator key and the current TOTP code.

use std::sync::Arc;

use axum::{
    extract::{Request, State},
    http::{StatusCode, header},
    middleware::Next,
    response::{IntoResponse, Response},
};

use crate::domain::operator::OperatorAuth;

/// The header carrying the operator's second factor: the current TOTP code.
pub const OPERATOR_OTP_HEADER: &str = "x-connect-operator-otp";

/// Gates `/v1/operator/*` on two factors: an operator key as the bearer token
/// and the current TOTP code in `x-connect-operator-otp`. A deployment
/// without both configured has no operator API at all, so it answers as any
/// unknown path does.
pub async fn operator_auth(
    State(operator): State<Arc<OperatorAuth>>,
    request: Request,
    next: Next,
) -> Response {
    if !operator.has_operator_api() {
        return StatusCode::NOT_FOUND.into_response();
    }
    let headers = request.headers();
    let key = headers
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "));
    let otp = headers
        .get(OPERATOR_OTP_HEADER)
        .and_then(|value| value.to_str().ok());
    match (key, otp) {
        (Some(key), Some(otp)) if operator.is_operator(key, otp) => next.run(request).await,
        _ => StatusCode::UNAUTHORIZED.into_response(),
    }
}
