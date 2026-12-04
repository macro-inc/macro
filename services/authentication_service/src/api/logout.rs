#[cfg(test)]
mod test;

use std::{sync::Arc, time::Duration};

use super::context::ApiContext;
use crate::api::utils::{create_access_token_cookie, create_refresh_token_cookie};
use axum::{
    Json, Router,
    extract::State,
    http::{HeaderMap, StatusCode, Uri, header},
    response::{IntoResponse, Response},
    routing::post,
};
use cookie::Cookie;
use fusionauth::FusionAuthClient;
use macro_auth::headers::AccessTokenExtractor;
use macro_auth::middleware::decode_jwt::JwtValidationArgs;
use macro_auth::middleware::decode_jwt::fusionauth_user_of_access_token_allow_expired;
use shared_types::response::EmptyResponse;
use tower_cookies::{CookieManagerLayer, Cookies};
use tracing::field::Empty;
use {
    macro_authorization_inbound::MacroAuthorizationExtractor,
    macro_authorization_inbound::UserOrInternal,
};

/// How long sign-out waits for FusionAuth before answering anyway. Its client
/// has no timeout, and the cleared cookies go out only with the response.
const END_SSO_SESSIONS_DEADLINE: Duration = Duration::from_secs(10);

/// POST only: a GET could be set off by any page on the site (an image, a
/// link), and signing out needs no valid access token.
pub fn router() -> Router<ApiContext> {
    Router::new()
        .route("/", post(handler))
        .layer(CookieManagerLayer::new())
}

/// A cookie that deletes `cookie`: same name, domain and path, an empty
/// value, `Max-Age=0` and an expiry in the past, so a client whose clock runs
/// behind the server's still drops it.
fn removal(mut cookie: Cookie<'static>) -> Cookie<'static> {
    cookie.make_removal();
    cookie
}

/// The origins of Macro's own webviews, which the native HTTP plugin sends as
/// `Origin`: iOS and macOS (WKWebView), macOS on CEF, and Android and Windows,
/// which serve the app over https.
const NATIVE_APP_ORIGINS: [&str; 3] = [
    "tauri://localhost",
    "http://tauri.localhost",
    "https://tauri.localhost",
];

/// A browser request from a page that may not call this service: cross-site
/// forgery. Without this, any site could sign a visitor out with a form post,
/// since signing out needs no valid access token. Browsers send `Origin` on
/// every POST; one that sends none but says the request is cross-site is
/// refused too. Allowed: Macro's web origins (`macro_cors`), its native
/// webviews, a page served from this request's own host (a local stack's
/// proxy or a tunnel to it), and callers that are not browsers.
fn forged_origin(headers: &HeaderMap, uri: &Uri) -> bool {
    let Some(origin) = headers.get(header::ORIGIN) else {
        return headers
            .get("sec-fetch-site")
            .is_some_and(|site| site.as_bytes().eq_ignore_ascii_case(b"cross-site"));
    };
    let Ok(origin) = origin.to_str() else {
        return true;
    };
    if macro_cors::is_allowed_origin(origin) || NATIVE_APP_ORIGINS.contains(&origin) {
        return false;
    }
    let authority = origin
        .strip_prefix("https://")
        .or_else(|| origin.strip_prefix("http://"));
    // HTTP/2 carries the host in the request's authority, not a Host header.
    let host = headers
        .get(header::HOST)
        .and_then(|host| host.to_str().ok())
        .or_else(|| uri.authority().map(|authority| authority.as_str()));
    let same_host = authority
        .zip(host)
        .is_some_and(|(origin, host)| origin.eq_ignore_ascii_case(host));
    !same_host
}

/// Signs this device out and tries to end the user's single sign-on sessions.
///
/// It needs no valid access token. A client usually signs out after its access
/// token expired, and requiring one left both cookies, with a refresh token
/// that still worked, on the device. The cookies are always cleared. The SSO
/// sessions end only for the FusionAuth user an access token FusionAuth issued
/// for this application names, expired or not: anyone can send a cookie, but
/// only FusionAuth can sign one. A browser request from a page outside
/// Macro's origins is refused.
#[utoipa::path(
        post,
        operation_id = "logout",
        path = "/logout",
        responses(
            (status = 200, body= EmptyResponse),
            (status = 403, description = "A browser request from an origin outside Macro's"),
        )
    )]
#[tracing::instrument(
    name = "auth.logout",
    skip_all,
    fields(
        fusion_user_id = Empty,
        sso_sessions_ended = Empty,
    )
)]
pub(in crate::api) async fn handler(
    State(auth_client): State<Arc<FusionAuthClient>>,
    State(jwt): State<JwtValidationArgs>,
    access_token: Result<AccessTokenExtractor, StatusCode>,
    headers: HeaderMap,
    uri: Uri,
    cookies: Cookies,
) -> Response {
    if forged_origin(&headers, &uri) {
        return StatusCode::FORBIDDEN.into_response();
    }

    cookies.add(removal(create_access_token_cookie("")));
    cookies.add(removal(create_refresh_token_cookie("")));

    // The iOS sign-in sheet shares Safari's cookies, and the app can't clear
    // FusionAuth's `fusionauth.sso` cookie there. Ending the SSO session on
    // the server makes that cookie dead, so the next sign-in asks who to sign
    // in as instead of reusing this account.
    //
    // The refresh token is left alone: a native sign-in hands the app the
    // same token the system browser got in its cookies, so revoking it would
    // also sign out the other holder. Other devices keep their own refresh
    // tokens and stay signed in.
    let fusion_user_id = access_token
        .ok()
        .and_then(|token| fusionauth_user_of_access_token_allow_expired(token.as_ref(), &jwt).ok());
    let span = tracing::Span::current();
    // An opaque FusionAuth UUID, so a user's sign-outs can be found by it.
    if let Some(fusion_user_id) = &fusion_user_id {
        span.record("fusion_user_id", fusion_user_id.as_str());
    }

    if let Some(ended) = end_sso_sessions(&auth_client, fusion_user_id.as_deref()).await {
        span.record("sso_sessions_ended", ended);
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
