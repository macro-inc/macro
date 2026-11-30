use std::sync::Arc;

use axum::{
    Json,
    extract::{State, rejection::JsonRejection},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use macro_auth::{
    headers::{AccessTokenExtractor, RefreshTokenExtractor},
    middleware::decode_jwt::{JwtValidationArgs, validate_macro_access_token},
};
use macro_cache_client::MacroCache;
use tracing::field::Empty;
use utoipa::ToSchema;

use crate::api::{session::code_challenge::CodeChallenge, utils::generate_session_code};

use model::response::ErrorResponse;

#[cfg(test)]
mod test;

/// What a page asks for when it hands its session to an app.
#[derive(serde::Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SessionCreationRequest {
    /// `BASE64URL(SHA-256(verifier))` (PKCE `S256`) of the verifier the
    /// redeeming app holds.
    pub challenge: String,
}

/// A session code for the caller's session, redeemable once, within five
/// minutes, with the verifier behind the request's challenge.
#[derive(serde::Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SessionCreationResponse {
    pub session_code: String,
}

/// Mints a session code for the caller's session, bound to the app that will
/// redeem it.
///
/// A browser that finished sign-up hands its session to the native app this
/// way: the code travels in a `macro://` link, which another app could
/// claim, so it redeems only with the verifier the app kept
/// (`POST /session/login`).
///
/// The caller must hold a live Macro access token as well as the refresh
/// token the code will carry: an expired one answers 401, so the browser
/// refreshes its session and asks again.
#[utoipa::path(
        post,
        operation_id = "session_creation",
        path = "/session",
        request_body = SessionCreationRequest,
        responses(
            (status = 200, body = SessionCreationResponse),
            (status = 400, body = ErrorResponse),
            (status = 401, body = ErrorResponse),
            (status = 500, body = ErrorResponse),
        )
    )]
#[tracing::instrument(name = "auth.session_code.mint", skip_all, fields(outcome = Empty))]
pub(in crate::api) async fn handler(
    State(jwt): State<JwtValidationArgs>,
    State(cache): State<Arc<MacroCache>>,
    access_token: Result<AccessTokenExtractor, StatusCode>,
    refresh_token: Result<RefreshTokenExtractor, StatusCode>,
    request: Result<Json<SessionCreationRequest>, JsonRejection>,
) -> Result<Response, Response> {
    let span = tracing::Span::current();
    let refuse = |status: StatusCode, outcome: &str, message: String| {
        span.record("outcome", outcome);
        (
            status,
            Json(ErrorResponse {
                message: message.into(),
            }),
        )
            .into_response()
    };
    // Only a live session hands itself on: a forged, expired or non-session
    // credential mints nothing, and the refresh token it would carry must
    // come with it.
    let (Ok(access_token), Ok(refresh_token)) = (access_token, refresh_token) else {
        return Err(refuse(
            StatusCode::UNAUTHORIZED,
            "unauthorized",
            "no session to hand on".into(),
        ));
    };
    validate_macro_access_token(access_token.as_ref(), &jwt).map_err(|_| {
        refuse(
            StatusCode::UNAUTHORIZED,
            "unauthorized",
            "invalid or expired access token".into(),
        )
    })?;
    // An unreadable request (no JSON, no challenge, a malformed one) answers
    // the documented 400 rather than the extractor's own rejection.
    let Json(request) =
        request.map_err(|e| refuse(StatusCode::BAD_REQUEST, "invalid_request", e.to_string()))?;
    let challenge = CodeChallenge::parse(&request.challenge)
        .map_err(|e| refuse(StatusCode::BAD_REQUEST, "invalid_request", e.to_string()))?;

    let session_code = generate_session_code();
    cache
        .set_bound_mobile_login_session(&session_code, refresh_token.as_ref(), challenge.as_str())
        .await
        .map_err(|e| {
            tracing::error!(
                auth_handoff_failure = "session_code_store_failed",
                error = ?e,
                "unable to store bound mobile login session"
            );
            refuse(
                StatusCode::INTERNAL_SERVER_ERROR,
                "store_failed",
                "unable to store session code".into(),
            )
        })?;

    span.record("outcome", "minted");
    Ok(Json(SessionCreationResponse { session_code }).into_response())
}
