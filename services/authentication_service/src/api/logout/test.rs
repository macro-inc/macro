use std::sync::Arc;

use axum::{
    Router,
    body::Body,
    extract::FromRef,
    http::{Request, StatusCode, header},
    routing::post,
};
use fusionauth::FusionAuthClient;
use macro_auth::middleware::decode_jwt::JwtValidationArgs;
use tower::ServiceExt;
use tower_cookies::CookieManagerLayer;
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{body_json, method, path},
};

use super::handler;
use crate::api::utils::{create_access_token_cookie, create_refresh_token_cookie};

const REFRESH_TOKEN: &str = "refresh-token";

#[derive(Clone, FromRef)]
struct LogoutState {
    auth_client: Arc<FusionAuthClient>,
    jwt: JwtValidationArgs,
}

/// FusionAuth's refresh-token revocation, which must be called `calls` times.
async fn fusionauth(response: ResponseTemplate, calls: u64) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("DELETE"))
        .and(path("/api/jwt/refresh"))
        .and(body_json(serde_json::json!({ "token": REFRESH_TOKEN })))
        .respond_with(response)
        .expect(calls)
        .mount(&server)
        .await;
    server
}

/// Posts `/logout` with `cookies` and returns the status and Set-Cookie headers.
async fn post_logout(fusionauth: &MockServer, cookies: &[String]) -> (StatusCode, Vec<String>) {
    post_logout_from(fusionauth, cookies, None).await
}

async fn post_logout_from(
    fusionauth: &MockServer,
    cookies: &[String],
    fetch_site: Option<&str>,
) -> (StatusCode, Vec<String>) {
    let auth_client = FusionAuthClient::new(
        "api-key".into(),
        "client-id".into(),
        "client-secret".into(),
        fusionauth.uri(),
        "http://localhost/oauth/redirect".into(),
        "google-client-id".into(),
        "google-client-secret".into(),
    );
    let mut request = Request::builder().method("POST").uri("/logout");
    if !cookies.is_empty() {
        request = request.header(header::COOKIE, cookies.join("; "));
    }
    if let Some(site) = fetch_site {
        request = request.header("sec-fetch-site", site);
    }
    let response = Router::new()
        .route("/logout", post(handler))
        .layer(CookieManagerLayer::new())
        .with_state(LogoutState {
            auth_client: Arc::new(auth_client),
            jwt: JwtValidationArgs::new_testing(),
        })
        .oneshot(request.body(Body::empty()).unwrap())
        .await
        .unwrap();
    let set_cookies = response
        .headers()
        .get_all(header::SET_COOKIE)
        .iter()
        .map(|value| value.to_str().unwrap().to_owned())
        .collect();
    (response.status(), set_cookies)
}

fn cookie_pair(cookie: &cookie::Cookie<'static>, value: &str) -> String {
    format!("{}={value}", cookie.name())
}

/// Both session cookies are deleted: empty, `Max-Age=0`, same path.
fn assert_clears_session_cookies(set_cookies: &[String]) {
    for name in [
        create_access_token_cookie("").name().to_owned(),
        create_refresh_token_cookie("").name().to_owned(),
    ] {
        let removal = set_cookies
            .iter()
            .find(|cookie| cookie.starts_with(&format!("{name}=;")))
            .unwrap_or_else(|| panic!("no removal for {name} in {set_cookies:?}"));
        assert!(removal.contains("Max-Age=0"), "{removal}");
        assert!(removal.contains("Path=/"), "{removal}");
    }
}

#[tokio::test]
async fn an_expired_or_missing_access_token_still_clears_the_cookies_and_revokes() {
    let fusionauth = fusionauth(ResponseTemplate::new(200), 2).await;
    let access = create_access_token_cookie("");
    let refresh = create_refresh_token_cookie("");

    for cookies in [
        // An access token that no longer verifies.
        vec![
            cookie_pair(&access, "expired.access.token"),
            cookie_pair(&refresh, REFRESH_TOKEN),
        ],
        // Only the refresh token left.
        vec![cookie_pair(&refresh, REFRESH_TOKEN)],
    ] {
        let (status, set_cookies) = post_logout(&fusionauth, &cookies).await;

        assert_eq!(status, StatusCode::OK, "{cookies:?}");
        assert_clears_session_cookies(&set_cookies);
    }
}

#[tokio::test]
async fn no_refresh_token_means_nothing_to_revoke() {
    let fusionauth = fusionauth(ResponseTemplate::new(200), 0).await;

    let (status, set_cookies) = post_logout(&fusionauth, &[]).await;

    assert_eq!(status, StatusCode::OK);
    assert_clears_session_cookies(&set_cookies);
}

#[tokio::test]
async fn a_failed_revocation_still_signs_the_device_out() {
    let fusionauth = fusionauth(ResponseTemplate::new(503), 1).await;
    let refresh = create_refresh_token_cookie("");

    let (status, set_cookies) =
        post_logout(&fusionauth, &[cookie_pair(&refresh, REFRESH_TOKEN)]).await;

    assert_eq!(status, StatusCode::OK);
    assert_clears_session_cookies(&set_cookies);
}

#[tokio::test]
async fn a_cross_site_browser_request_cannot_sign_anyone_out() {
    let fusionauth = fusionauth(ResponseTemplate::new(200), 1).await;
    let refresh = create_refresh_token_cookie("");
    let cookies = [cookie_pair(&refresh, REFRESH_TOKEN)];

    let (status, set_cookies) = post_logout_from(&fusionauth, &cookies, Some("cross-site")).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert!(set_cookies.is_empty(), "{set_cookies:?}");

    // The web app's own requests are same-site.
    let (status, set_cookies) = post_logout_from(&fusionauth, &cookies, Some("same-site")).await;
    assert_eq!(status, StatusCode::OK);
    assert_clears_session_cookies(&set_cookies);
}
