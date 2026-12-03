use std::{sync::Arc, time::Duration};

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
use shared_types::response::EmptyResponse;
use tower_cookies::{CookieManagerLayer, Cookies};
use tracing::field::Empty;
use {
    macro_authorization_inbound::MacroAuthorizationExtractor,
    macro_authorization_inbound::UserOrInternal,
};

#[cfg(test)]
mod test;

/// How long sign-out waits for FusionAuth before answering anyway. Its client
/// has no timeout, and the cleared cookies go out only with the response.
const END_SSO_SESSIONS_DEADLINE: Duration = Duration::from_secs(10);

pub fn router() -> Router<ApiContext> {
    Router::new()
        .route("/", post(handler))
        .route("/", get(handler))
        .layer(CookieManagerLayer::new())
}

/// Signs this device out and tries to end the user's single sign-on sessions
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
        sso_sessions_ended = Empty,
    )
)]
pub(in crate::api) async fn handler(
    State(auth_client): State<Arc<FusionAuthClient>>,
    authorization: MacroAuthorizationExtractor<AuthorizationService, UserOrInternal>,
    JwtSessionContext(jwt_session): JwtSessionContext,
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

    // The iOS sign-in sheet shares Safari's cookies, and the app can't clear
    // FusionAuth's `fusionauth.sso` cookie there. Ending the SSO session on
    // the server makes that cookie dead, so the next sign-in asks who to sign
    // in as instead of reusing this account.
    //
    // The refresh token is left alone: a native sign-in hands the app the
    // same token the system browser got in its cookies, so revoking it would
    // also sign out the other holder. Other devices keep their own refresh
    // tokens and stay signed in.
    //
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

    if let Some(ended) = end_sso_sessions(&auth_client, fusion_user_id).await {
        tracing::Span::current().record("sso_sessions_ended", ended);
    }

    (StatusCode::OK, Json(EmptyResponse::default())).into_response()
}

/// Ends the user's SSO sessions. Answers how many ended, or `None` when there
/// was no FusionAuth user or the attempt failed or ran out of time (sessions
/// already ended by then stay ended).
async fn end_sso_sessions(
    auth_client: &FusionAuthClient,
    fusion_user_id: Option<&str>,
) -> Option<usize> {
    let fusion_user_id = fusion_user_id?;

    match tokio::time::timeout(
        END_SSO_SESSIONS_DEADLINE,
        auth_client.end_sso_sessions(fusion_user_id),
    )
    .await
    {
        Ok(Ok(ended)) => Some(ended),
        Ok(Err(error)) => {
            tracing::warn!(error = ?error, "failed to end sso sessions");
            None
        }
        Err(_) => {
            tracing::warn!(
                deadline_secs = END_SSO_SESSIONS_DEADLINE.as_secs(),
                "ending sso sessions timed out"
            );
            None
        }
    }
}
