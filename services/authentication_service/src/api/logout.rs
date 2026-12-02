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
    routing::{get, post},
};
use cookie::Cookie;
use fusionauth::FusionAuthClient;
use model::response::EmptyResponse;
use tower_cookies::{CookieManagerLayer, Cookies};

pub fn router() -> Router<ApiContext> {
    Router::new()
        .route("/", post(handler))
        .route("/", get(handler))
        .layer(CookieManagerLayer::new())
}

/// A cookie that deletes `cookie`: same name, domain and path, an empty
/// value, `Max-Age=0` and an expiry in the past, so a client whose clock runs
/// behind the server's still drops it.
fn removal(mut cookie: Cookie<'static>) -> Cookie<'static> {
    cookie.make_removal();
    cookie
}

/// A browser request from another site that carries no credential of its own:
/// cross-site forgery. Without this, any page could sign a visitor out, since
/// clearing cookies needs no valid access token. Native clients send no
/// `Sec-Fetch-Site`; the web app's requests are same-site.
fn forged_cross_site(headers: &HeaderMap) -> bool {
    headers
        .get("sec-fetch-site")
        .is_some_and(|site| site == "cross-site")
        && !headers.contains_key(header::AUTHORIZATION)
}

/// Signs this device out: clears the session cookies and revokes the refresh
/// token they carried.
///
/// It needs no valid access token. A client usually signs out after its access
/// token expired, and requiring one left both cookies, with a refresh token
/// that still worked, on the device. Holding the refresh token cookie is
/// authority enough to revoke it. A cross-site browser request without a
/// bearer token is refused.
#[utoipa::path(
        post,
        operation_id = "logout",
        path = "/logout",
        responses(
            (status = 200, body= EmptyResponse),
            (status = 403, description = "A cross-site request without a bearer token"),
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
    JwtSessionContext(jwt_session): JwtSessionContext,
    headers: HeaderMap,
    cookies: Cookies,
) -> Response {
    if forged_cross_site(&headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let refresh_cookie_name = create_refresh_token_cookie("").name().to_owned();
    let refresh_token = cookies
        .get(&refresh_cookie_name)
        .map(|cookie| cookie.value().to_owned())
        .filter(|token| !token.is_empty());

    cookies.add(removal(create_access_token_cookie("")));
    cookies.add(removal(create_refresh_token_cookie("")));

    let span = tracing::Span::current();
    let refresh_outcome = match refresh_token {
        None => "absent",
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
