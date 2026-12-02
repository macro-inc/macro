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

/// An access token FusionAuth issued for this application (testing secret)
/// an hour and a half ago, so it has expired.
fn expired_access_token() -> String {
    use jsonwebtoken::{Algorithm, EncodingKey, Header, encode};
    let issued_at = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
        - 5400;
    let claims = serde_json::json!({
        "aud": "", "exp": issued_at + 3600, "iat": issued_at, "iss": "", "sub": "fusion-user",
        "tid": "tenant", "applicationId": "", "roles": [],
    });
    let mut header = Header::new(Algorithm::HS256);
    header.kid = Some("fusionauth-key".into());
    encode(&header, &claims, &EncodingKey::from_secret(b"")).unwrap()
}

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

async fn post_logout_at(
    fusionauth: &MockServer,
    origin: Option<&str>,
    host: &str,
) -> (StatusCode, Vec<String>) {
    post_logout_with(fusionauth, &[], origin, Some(host)).await
}

async fn post_logout_from(
    fusionauth: &MockServer,
    cookies: &[String],
    origin: Option<&str>,
) -> (StatusCode, Vec<String>) {
    post_logout_with(fusionauth, cookies, origin, None).await
}

async fn post_logout_with(
    fusionauth: &MockServer,
    cookies: &[String],
    origin: Option<&str>,
    host: Option<&str>,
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
    if let Some(origin) = origin {
        request = request.header(header::ORIGIN, origin);
    }
    if let Some(host) = host {
        request = request.header(header::HOST, host);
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
async fn an_expired_access_token_still_clears_the_cookies_and_revokes() {
    let fusionauth = fusionauth(ResponseTemplate::new(200), 1).await;
    let access = create_access_token_cookie("");
    let refresh = create_refresh_token_cookie("");

    let (status, set_cookies) = post_logout(
        &fusionauth,
        &[
            cookie_pair(&access, &expired_access_token()),
            cookie_pair(&refresh, REFRESH_TOKEN),
        ],
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    assert_clears_session_cookies(&set_cookies);
}

#[tokio::test]
async fn an_access_token_fusionauth_did_not_issue_clears_without_revoking() {
    let fusionauth = fusionauth(ResponseTemplate::new(200), 0).await;
    let access = create_access_token_cookie("");
    let refresh = create_refresh_token_cookie("");

    for cookies in [
        vec![
            cookie_pair(&access, "made.up.token"),
            cookie_pair(&refresh, REFRESH_TOKEN),
        ],
        // Only a refresh token: anyone could send one.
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
    let access = create_access_token_cookie("");
    let refresh = create_refresh_token_cookie("");

    let (status, set_cookies) = post_logout(
        &fusionauth,
        &[
            cookie_pair(&access, &expired_access_token()),
            cookie_pair(&refresh, REFRESH_TOKEN),
        ],
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    assert_clears_session_cookies(&set_cookies);
}

#[tokio::test]
async fn a_page_outside_macro_cannot_sign_anyone_out() {
    let fusionauth = fusionauth(ResponseTemplate::new(200), 1).await;
    let access = create_access_token_cookie("");
    let refresh = create_refresh_token_cookie("");
    let cookies = [
        cookie_pair(&access, &expired_access_token()),
        cookie_pair(&refresh, REFRESH_TOKEN),
    ];

    let (status, set_cookies) =
        post_logout_from(&fusionauth, &cookies, Some("https://elsewhere.example")).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert!(set_cookies.is_empty(), "{set_cookies:?}");

    // The web app's own origin.
    let (status, set_cookies) =
        post_logout_from(&fusionauth, &cookies, Some("https://macro.com")).await;
    assert_eq!(status, StatusCode::OK);
    assert_clears_session_cookies(&set_cookies);
}

#[tokio::test]
async fn macro_apps_and_same_host_pages_can_sign_out() {
    let fusionauth = fusionauth(ResponseTemplate::new(200), 0).await;

    // The native HTTP plugin sends each webview's origin: iOS and macOS
    // (WKWebView), macOS on CEF, Android and Windows.
    for origin in [
        "tauri://localhost",
        "http://tauri.localhost",
        "https://tauri.localhost",
        "https://dev.macro.com",
        "https://pr-1.preview.macro.com",
        "http://localhost:3000",
    ] {
        let (status, set_cookies) = post_logout_from(&fusionauth, &[], Some(origin)).await;
        assert_eq!(status, StatusCode::OK, "{origin}");
        assert_clears_session_cookies(&set_cookies);
    }

    // A local stack's proxy or a tunnel serves the app and the API from one host.
    for (origin, host) in [
        ("http://localhost:8090", "localhost:8090"),
        (
            "https://example.trycloudflare.com",
            "example.trycloudflare.com",
        ),
    ] {
        let (status, _) = post_logout_at(&fusionauth, Some(origin), host).await;
        assert_eq!(status, StatusCode::OK, "{origin}");
    }
    let (status, _) = post_logout_at(
        &fusionauth,
        Some("https://elsewhere.example"),
        "localhost:8090",
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}
