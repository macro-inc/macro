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
use fusionauth::FusionAuthClient;
use macro_auth::headers::RefreshTokenExtractor;
use macro_authorization::{MacroAuthorizationExtractor, UserOrInternal};
use model::response::EmptyResponse;
use tower_cookies::{CookieManagerLayer, Cookies};
use tracing::field::Empty;

#[cfg(test)]
mod test;

pub fn router() -> Router<ApiContext> {
    Router::new()
        .route("/", post(handler))
        .route("/", get(handler))
        .layer(CookieManagerLayer::new())
}

/// Signs the caller out: expires the session cookies, revokes the refresh
/// token the request carries, and ends the user's FusionAuth SSO sessions.
///
/// The native apps sign in through a system browser sheet that shares
/// Safari's cookies, and the app can't clear FusionAuth's `fusionauth.sso`
/// cookie there. Ending the SSO session on the server makes that cookie dead,
/// so the next sign-in asks who to sign in as instead of reusing this
/// account. Other devices keep their own refresh tokens and stay signed in.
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
    fields(
        organization_id = ?authorization.authorization.user.user_context.organization_id,
        refresh_token_revoked = Empty,
        sso_sessions_ended = Empty,
    )
)]
pub(in crate::api) async fn handler(
    State(auth_client): State<Arc<FusionAuthClient>>,
    authorization: MacroAuthorizationExtractor<AuthorizationService, UserOrInternal>,
    JwtSessionContext(jwt_session): JwtSessionContext,
    refresh_token: Result<RefreshTokenExtractor, StatusCode>,
    cookies: Cookies,
) -> Response {
    // Remove access token cookie
    let mut access_token_cookie = create_access_token_cookie("");
    access_token_cookie.set_expires(Some(time::OffsetDateTime::now_utc()));
    cookies.add(access_token_cookie);

    // Remove refresh token cookie
    let mut refresh_token_cookie = create_refresh_token_cookie("");
    refresh_token_cookie.set_expires(Some(time::OffsetDateTime::now_utc()));
    cookies.add(refresh_token_cookie);

    // Only a FusionAuth access token names a FusionAuth user whose SSO
    // sessions this request may end; an internal or API-token caller has none.
    let fusion_user_id = jwt_session.is_some().then_some(
        authorization
            .authorization
            .user
            .user_context
            .fusion_user_id
            .as_str(),
    );

    let (revoked, ended) = tokio::join!(
        revoke_this_device(&auth_client, refresh_token.ok()),
        end_sso_sessions(&auth_client, fusion_user_id),
    );

    let span = tracing::Span::current();
    span.record("refresh_token_revoked", revoked);
    if let Some(ended) = ended {
        span.record("sso_sessions_ended", ended);
    }

    (StatusCode::OK, Json(EmptyResponse::default())).into_response()
}

/// Revokes the refresh token this device signed in with, so a copy of the
/// cookie can't sign back in. Answers whether it was revoked.
async fn revoke_this_device(
    auth_client: &FusionAuthClient,
    refresh_token: Option<RefreshTokenExtractor>,
) -> bool {
    let Some(refresh_token) = refresh_token else {
        return false;
    };

    auth_client
        .revoke_refresh_token(refresh_token.as_ref())
        .await
        .inspect_err(|error| tracing::warn!(error = ?error, "failed to revoke refresh token"))
        .is_ok()
}

/// Ends the user's SSO sessions. Answers how many ended, or `None` when there
/// was no FusionAuth user or the attempt failed.
async fn end_sso_sessions(
    auth_client: &FusionAuthClient,
    fusion_user_id: Option<&str>,
) -> Option<usize> {
    let fusion_user_id = fusion_user_id?;

    auth_client
        .end_sso_sessions(fusion_user_id)
        .await
        .inspect_err(|error| tracing::warn!(error = ?error, "failed to end sso sessions"))
        .ok()
}
