use std::time::{SystemTime, UNIX_EPOCH};

use axum::{
    body::Body,
    extract::FromRef,
    http::{Request, header},
};
use jsonwebtoken::{Algorithm, EncodingKey, Header, encode};
use tower::ServiceExt;
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{any, method, path, query_param},
};

use super::*;

const FUSION_USER_ID: &str = "00000000-0000-0000-0000-00000000f00d";
const SSO_SESSION_ID: &str = "00000000-0000-0000-0000-0000000005e0";
const OTHER_DEVICE_TOKEN_ID: &str = "00000000-0000-0000-0000-00000000de71";
const REFRESH_TOKEN: &str = "this-device";

#[derive(Clone, FromRef)]
struct LogoutState {
    auth_client: Arc<FusionAuthClient>,
    jwt: JwtValidationArgs,
}

/// An access token FusionAuth issued for this application (testing secret)
/// `age` seconds ago; it lasts an hour.
fn access_token_issued_ago(age: u64) -> String {
    let issued_at = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
        - age;
    let claims = serde_json::json!({
        "aud": "", "exp": issued_at + 3600, "iat": issued_at, "iss": "", "sub": FUSION_USER_ID,
        "tid": "tenant", "applicationId": "", "roles": [],
        "email": "user@example.com", "fusion_user_id": FUSION_USER_ID,
        "macro_user_id": "macro|user@example.com",
    });
    let mut header = Header::new(Algorithm::HS256);
    header.kid = Some("fusionauth-key".into());
    encode(&header, &claims, &EncodingKey::from_secret(b"")).unwrap()
}

/// An access token FusionAuth issued an hour and a half ago, so it has expired.
fn expired_access_token() -> String {
    access_token_issued_ago(5400)
}

/// FusionAuth with one SSO session and another device's refresh token for the
/// user. Signing out must end the SSO session `calls` times and never revoke a
/// refresh token, by token or by id.
async fn fusionauth(calls: u64) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("DELETE"))
        .and(path("/api/jwt/refresh"))
        .respond_with(ResponseTemplate::new(200))
        .expect(0)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/jwt/refresh"))
        .and(query_param("userId", FUSION_USER_ID))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "refreshTokens": [
                { "id": SSO_SESSION_ID, "token": "sso", "userId": FUSION_USER_ID },
                {
                    "id": OTHER_DEVICE_TOKEN_ID,
                    "applicationId": "00000000-0000-0000-0000-0000000000a9",
                    "token": "other-device",
                    "userId": FUSION_USER_ID,
                },
            ]
        })))
        .expect(calls)
        .mount(&server)
        .await;
    Mock::given(method("DELETE"))
        .and(path(format!("/api/jwt/refresh/{SSO_SESSION_ID}")))
        .respond_with(ResponseTemplate::new(200))
        .expect(calls)
        .mount(&server)
        .await;
    Mock::given(method("DELETE"))
        .and(path(format!("/api/jwt/refresh/{OTHER_DEVICE_TOKEN_ID}")))
        .respond_with(ResponseTemplate::new(200))
        .expect(0)
        .mount(&server)
        .await;
    server
}

/// FusionAuth that answers every request with `response`.
async fn fusionauth_answering(response: ResponseTemplate) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(any())
        .respond_with(response)
        .mount(&server)
        .await;
    server
}

fn cookie_pair(cookie: &Cookie<'static>, value: &str) -> String {
    format!("{}={value}", cookie.name())
}

/// The cookies of a device signed in with `access_token`.
fn session_cookies(access_token: &str) -> Vec<String> {
    vec![
        cookie_pair(&create_access_token_cookie(""), access_token),
        cookie_pair(&create_refresh_token_cookie(""), REFRESH_TOKEN),
    ]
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
    send(fusionauth, request.body(Body::empty()).unwrap()).await
}

/// Sends `request` to the logout route and returns the status and Set-Cookie headers.
async fn send(fusionauth: &MockServer, request: Request<Body>) -> (StatusCode, Vec<String>) {
    let auth_client = FusionAuthClient::new(
        "api-key".into(),
        "client-id".into(),
        "client-secret".into(),
        fusionauth.uri(),
        "http://localhost/oauth/redirect".into(),
        "google-client-id".into(),
        "google-client-secret".into(),
    );
    let response = Router::new()
        .route("/logout", post(handler))
        .layer(CookieManagerLayer::new())
        .with_state(LogoutState {
            auth_client: Arc::new(auth_client),
            jwt: JwtValidationArgs::new_testing(),
        })
        .oneshot(request)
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

/// Signing out ends the user's SSO session, which the system browser sheet
/// would otherwise reuse to sign the next person in as this account. It
/// revokes no refresh token: this device's is shared with the system
/// browser, and another device's session stays signed in.
#[tokio::test]
async fn sign_out_ends_the_sso_session_only() {
    let fusionauth = fusionauth(1).await;
    let request = Request::builder()
        .method("POST")
        .uri("/logout")
        .header(
            header::AUTHORIZATION,
            format!("Bearer {}", access_token_issued_ago(60)),
        )
        .header(
            header::COOKIE,
            cookie_pair(&create_refresh_token_cookie(""), REFRESH_TOKEN),
        )
        .body(Body::empty())
        .unwrap();

    let (status, set_cookies) = send(&fusionauth, request).await;

    assert_eq!(status, StatusCode::OK);
    assert_clears_session_cookies(&set_cookies);
}

/// A client usually signs out after its access token expired; the token
/// FusionAuth issued still names whose SSO sessions to end.
#[tokio::test]
async fn an_expired_access_token_still_clears_the_cookies_and_ends_the_sso_session() {
    let fusionauth = fusionauth(1).await;

    let (status, set_cookies) =
        post_logout(&fusionauth, &session_cookies(&expired_access_token())).await;

    assert_eq!(status, StatusCode::OK);
    assert_clears_session_cookies(&set_cookies);
}

#[tokio::test]
async fn a_token_fusionauth_did_not_issue_clears_the_cookies_and_ends_nothing() {
    let fusionauth = fusionauth_answering(ResponseTemplate::new(200)).await;
    let refresh = cookie_pair(&create_refresh_token_cookie(""), REFRESH_TOKEN);

    for cookies in [
        session_cookies("made.up.token"),
        // Only a refresh token: anyone could send one.
        vec![refresh],
        vec![],
    ] {
        let (status, set_cookies) = post_logout(&fusionauth, &cookies).await;

        assert_eq!(status, StatusCode::OK, "{cookies:?}");
        assert_clears_session_cookies(&set_cookies);
    }
    let calls = fusionauth.received_requests().await.unwrap();
    assert!(calls.is_empty(), "{calls:?}");
}

/// A FusionAuth outage must not keep the device signed in: the cookies are
/// still cleared.
#[tokio::test]
async fn sign_out_clears_cookies_when_fusionauth_is_down() {
    let fusionauth = fusionauth_answering(ResponseTemplate::new(503)).await;

    let (status, set_cookies) =
        post_logout(&fusionauth, &session_cookies(&expired_access_token())).await;

    assert_eq!(status, StatusCode::OK);
    assert_clears_session_cookies(&set_cookies);
}

/// A FusionAuth that never answers must not hold the response, which is what
/// carries the cleared cookies.
#[tokio::test(start_paused = true)]
async fn sign_out_answers_when_fusionauth_stalls() {
    let fusionauth =
        fusionauth_answering(ResponseTemplate::new(200).set_delay(Duration::from_secs(3600))).await;

    let (status, set_cookies) =
        post_logout(&fusionauth, &session_cookies(&expired_access_token())).await;

    assert_eq!(status, StatusCode::OK);
    assert_clears_session_cookies(&set_cookies);
}

#[tokio::test]
async fn a_page_outside_macro_cannot_sign_anyone_out() {
    let fusionauth = fusionauth(1).await;
    let cookies = session_cookies(&expired_access_token());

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
    let fusionauth = fusionauth(0).await;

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

#[tokio::test]
async fn a_cross_site_request_without_an_origin_is_refused() {
    let fusionauth = fusionauth(0).await;
    let post = |site: Option<&str>, origin: Option<&str>| {
        let mut request = Request::builder().method("POST").uri("/logout");
        if let Some(site) = site {
            request = request.header("sec-fetch-site", site);
        }
        if let Some(origin) = origin {
            request = request.header(header::ORIGIN, origin);
        }
        request.body(Body::empty()).unwrap()
    };

    let (status, set_cookies) = send(&fusionauth, post(Some("cross-site"), None)).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert!(set_cookies.is_empty(), "{set_cookies:?}");
    // An opaque origin (a sandboxed frame, a redirect) names no allowed page.
    let (status, _) = send(&fusionauth, post(None, Some("null"))).await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    for site in [Some("same-origin"), Some("none"), None] {
        let (status, _) = send(&fusionauth, post(site, None)).await;
        assert_eq!(status, StatusCode::OK, "{site:?}");
    }
}

#[tokio::test]
async fn the_same_host_matches_in_any_case_and_from_an_http2_authority() {
    let fusionauth = fusionauth(0).await;
    let (status, _) = post_logout_at(
        &fusionauth,
        Some("https://Example.trycloudflare.com"),
        "example.trycloudflare.com",
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    // HTTP/2 sends the host as the request's authority, with no Host header.
    let request = Request::builder()
        .method("POST")
        .uri("https://example.trycloudflare.com/logout")
        .header(header::ORIGIN, "https://example.trycloudflare.com")
        .body(Body::empty())
        .unwrap();
    let (status, _) = send(&fusionauth, request).await;
    assert_eq!(status, StatusCode::OK);
}
