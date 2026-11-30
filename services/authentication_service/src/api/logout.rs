use std::sync::Arc;

use super::{
    context::{ApiContext, AuthorizationService},
    jwt_session::JwtSessionContext,
};
use crate::api::utils::{create_access_token_cookie, create_refresh_token_cookie};
use axum::{
    Json, Router,
    extract::State,
    http::{HeaderMap, StatusCode, header::ORIGIN},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use decode_jwt::JwtContext;
use fusionauth::FusionAuthClient;
use macro_authorization::{MacroAuthorizationExtractor, UserOrInternal};
use model::response::{EmptyResponse, ErrorResponse};
use tower_cookies::{CookieManagerLayer, Cookies};
use tracing::field::Empty;

#[cfg(test)]
mod test;

pub fn router() -> Router<ApiContext> {
    Router::new()
        .route("/", post(handler))
        .route("/", get(authorized_handler))
        .layer(CookieManagerLayer::new())
}

/// Ends the caller's session: expires the access and refresh token cookies
/// and, for a live FusionAuth session, ends that too.
///
/// Answers 200 with or without a session, and with an expired or invalid
/// one, so a browser can always be signed out: a page that must start
/// signed out (a sign-up the native app opened) relies on it.
///
/// Because it takes no credential, it refuses (403, cookies untouched) a
/// request whose `Origin` is not one of Macro's own: a browser stores the
/// expired cookies even from a cross-site form post, so any site could
/// otherwise sign its visitors out. A request without an `Origin` (the
/// native apps' HTTP client, a non-browser caller) cannot be forged by
/// another site. Only `POST` takes no credential, so a plain link or image
/// cannot sign anyone out either.
#[utoipa::path(
        post,
        operation_id = "logout",
        path = "/logout",
        responses(
            (status = 200, body = EmptyResponse),
            (status = 403, body = ErrorResponse),
        )
    )]
#[tracing::instrument(
    name = "auth.logout",
    skip_all,
    fields(outcome = Empty, fusionauth_session = Empty)
)]
pub(in crate::api) async fn handler(
    State(auth_client): State<Arc<FusionAuthClient>>,
    headers: HeaderMap,
    JwtSessionContext(jwt_session): JwtSessionContext,
    cookies: Cookies,
) -> Response {
    let span = tracing::Span::current();
    let foreign_origin = headers
        .get(ORIGIN)
        .is_some_and(|origin| !origin.to_str().is_ok_and(macro_cors::is_allowed_origin));
    if foreign_origin {
        span.record("outcome", "foreign_origin");
        return (
            StatusCode::FORBIDDEN,
            Json(ErrorResponse {
                message: "logout must come from Macro".into(),
            }),
        )
            .into_response();
    }
    span.record("outcome", "signed_out");
    span.record("fusionauth_session", jwt_session.is_some());
    end_session(&auth_client, jwt_session, &cookies).await;
    (StatusCode::OK, Json(EmptyResponse::default())).into_response()
}

/// `GET /logout`, which requires a valid credential.
#[tracing::instrument(skip_all, fields(organization_id=?authorization.authorization.user.user_context.organization_id))]
pub(in crate::api) async fn authorized_handler(
    State(ctx): State<ApiContext>,
    authorization: MacroAuthorizationExtractor<AuthorizationService, UserOrInternal>,
    JwtSessionContext(jwt_session): JwtSessionContext,
    cookies: Cookies,
) -> Result<Response, Response> {
    end_session(&ctx.auth_client, jwt_session, &cookies).await;
    Ok((StatusCode::OK, Json(EmptyResponse::default())).into_response())
}

async fn end_session(
    auth_client: &FusionAuthClient,
    jwt_session: Option<JwtContext>,
    cookies: &Cookies,
) {
    // Remove access token cookie
    let mut access_token_cookie = create_access_token_cookie("");
    access_token_cookie.set_expires(Some(time::OffsetDateTime::now_utc()));
    cookies.add(access_token_cookie);

    // Remove refresh token cookie
    let mut refresh_token_cookie = create_refresh_token_cookie("");
    refresh_token_cookie.set_expires(Some(time::OffsetDateTime::now_utc()));
    cookies.add(refresh_token_cookie);

    // Logout of fusionauth when the request used a FusionAuth session.
    if let Some(jwt_context) = jwt_session
        && let Err(e) = auth_client.logout(&jwt_context.tid).await
    {
        tracing::warn!(error=?e, "error logging out");
    }
}
