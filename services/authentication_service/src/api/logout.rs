#[cfg(test)]
mod test;

use std::sync::Arc;

use super::{context::ApiContext, jwt_session::JwtSessionContext};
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
use macro_auth::middleware::decode_jwt::{
    JwtValidationArgs, validate_fusionauth_access_token_allow_expired,
};
use model::response::EmptyResponse;
use tower_cookies::{CookieManagerLayer, Cookies};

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
/// since clearing cookies needs no valid access token. Browsers send `Origin`
/// on every POST; one that sends none but says the request is cross-site is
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

/// Whether the request's access token cookie was issued by FusionAuth for
/// this application, expired or not. Revoking needs one, so a request with
/// only a made-up refresh token costs no FusionAuth call.
fn carries_issued_access_token(cookies: &Cookies, jwt: &JwtValidationArgs) -> bool {
    let name = create_access_token_cookie("").name().to_owned();
    cookies.get(&name).is_some_and(|cookie| {
        validate_fusionauth_access_token_allow_expired(cookie.value(), jwt).is_ok()
    })
}

/// Signs this device out: clears the session cookies and revokes the refresh
/// token they carried.
///
/// It needs no valid access token. A client usually signs out after its access
/// token expired, and requiring one left both cookies, with a refresh token
/// that still worked, on the device. Holding the refresh token cookie is
/// authority enough to revoke it, alongside the access token FusionAuth issued
/// with it. A browser request from a page outside Macro's origins is refused.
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
    skip_all,
    fields(
        logout.refresh_token = tracing::field::Empty,
        logout.fusionauth_session = tracing::field::Empty,
    )
)]
pub async fn handler(
    State(auth_client): State<Arc<FusionAuthClient>>,
    State(jwt): State<JwtValidationArgs>,
    JwtSessionContext(jwt_session): JwtSessionContext,
    headers: HeaderMap,
    uri: Uri,
    cookies: Cookies,
) -> Response {
    if forged_origin(&headers, &uri) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let refresh_cookie_name = create_refresh_token_cookie("").name().to_owned();
    let refresh_token = cookies
        .get(&refresh_cookie_name)
        .map(|cookie| cookie.value().to_owned())
        .filter(|token| !token.is_empty());
    // Read before the removal cookies below replace it in the jar.
    let issued = carries_issued_access_token(&cookies, &jwt);

    cookies.add(removal(create_access_token_cookie("")));
    cookies.add(removal(create_refresh_token_cookie("")));

    let span = tracing::Span::current();
    span.record("logout.fusionauth_session", jwt_session.is_some());
    // Concurrently: the cookies are cleared only once both have answered.
    let revoke = async {
        match refresh_token {
            None => "absent",
            Some(_) if !issued => "unverified",
            Some(token) => match auth_client.revoke_refresh_token(&token).await {
                Ok(()) => "revoked",
                Err(error) => {
                    tracing::warn!(error = ?error, "could not revoke the refresh token at logout");
                    "revoke_failed"
                }
            },
        }
    };
    // Logout of fusionauth when the request used a FusionAuth session.
    let end_session = async {
        if let Some(jwt_context) = jwt_session
            && let Err(e) = auth_client.logout(&jwt_context.tid).await
        {
            tracing::warn!(error=?e, "error logging out");
        }
    };
    let (refresh_outcome, ()) = tokio::join!(revoke, end_session);
    span.record("logout.refresh_token", refresh_outcome);

    (StatusCode::OK, Json(EmptyResponse::default())).into_response()
}
