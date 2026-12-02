#[cfg(test)]
mod test;

use std::sync::Arc;

use super::{context::ApiContext, jwt_session::JwtSessionContext};
use crate::api::utils::{create_access_token_cookie, create_refresh_token_cookie};
use axum::{
    Json, Router,
    extract::State,
    http::{HeaderMap, StatusCode, header},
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

/// A browser request from a page that may not call this service: cross-site
/// forgery. Without this, any site could sign a visitor out with a form post,
/// since clearing cookies needs no valid access token. Browsers send `Origin`
/// on every POST; native clients send none.
fn forged_origin(headers: &HeaderMap) -> bool {
    headers
        .get(header::ORIGIN)
        .is_some_and(|origin| match origin.to_str() {
            Ok(origin) => !macro_cors::is_allowed_origin(origin),
            Err(_) => true,
        })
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
    cookies: Cookies,
) -> Response {
    if forged_origin(&headers) {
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
    let refresh_outcome = match refresh_token {
        None => "absent",
        Some(_) if !issued => "unverified",
        Some(token) => match auth_client.revoke_refresh_token(&token).await {
            Ok(()) => "revoked",
            Err(error) => {
                tracing::warn!(error = ?error, "could not revoke the refresh token at logout");
                "revoke_failed"
            }
        },
    };
    span.record("logout.refresh_token", refresh_outcome);
    span.record("logout.fusionauth_session", jwt_session.is_some());

    // Logout of fusionauth when the request used a FusionAuth session.
    if let Some(jwt_context) = jwt_session
        && let Err(e) = auth_client.logout(&jwt_context.tid).await
    {
        tracing::warn!(error=?e, "error logging out");
    }

    (StatusCode::OK, Json(EmptyResponse::default())).into_response()
}
