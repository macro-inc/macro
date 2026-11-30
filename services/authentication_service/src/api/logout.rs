use std::sync::Arc;

use super::{
    context::{ApiContext, AuthorizationService},
    jwt_session::JwtSessionContext,
};
use crate::api::utils::{create_access_token_cookie, create_refresh_token_cookie};
use axum::{
    Json, Router,
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
};
use decode_jwt::JwtContext;
use fusionauth::FusionAuthClient;
use macro_authorization::{MacroAuthorizationExtractor, UserOrInternal};
use model::response::EmptyResponse;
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
/// signed out (a sign-up the native app opened) relies on it. Only `POST`
/// takes no credential, so another site cannot sign a browser out with a
/// plain link or image.
#[utoipa::path(
        post,
        operation_id = "logout",
        path = "/logout",
        responses(
            (status = 200, body= EmptyResponse),
        )
    )]
#[tracing::instrument(
    name = "auth.logout",
    skip_all,
    fields(fusionauth_session = Empty)
)]
pub(in crate::api) async fn handler(
    State(auth_client): State<Arc<FusionAuthClient>>,
    JwtSessionContext(jwt_session): JwtSessionContext,
    cookies: Cookies,
) -> Response {
    tracing::Span::current().record("fusionauth_session", jwt_session.is_some());
    end_session(&auth_client, jwt_session, &cookies).await;
    (StatusCode::OK, Json(EmptyResponse::default())).into_response()
}

/// `GET /logout`, which requires a valid credential.
#[tracing::instrument(skip(ctx, authorization, jwt_session, cookies), fields(user_id=%authorization.authorization.user.user_context.user_id, organization_id=?authorization.authorization.user.user_context.organization_id))]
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
