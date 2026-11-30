use std::time::{SystemTime, UNIX_EPOCH};

use axum::{
    body::Body,
    extract::FromRef,
    http::{
        Request,
        header::{AUTHORIZATION, COOKIE, ORIGIN, SET_COOKIE},
    },
};
use jsonwebtoken::{Algorithm, EncodingKey, Header, encode};
use macro_auth::middleware::decode_jwt::JwtValidationArgs;
use tower::ServiceExt;
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{method, path},
};

use super::*;

#[derive(Clone, FromRef)]
struct LogoutState {
    auth_client: Arc<FusionAuthClient>,
    jwt: JwtValidationArgs,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

/// An access token for `JwtValidationArgs::new_testing()`, expiring at `exp`.
fn access_token(exp: u64) -> String {
    let claims = serde_json::json!({
        "aud": "", "exp": exp, "iat": exp - 3600, "iss": "", "sub": "fusion-user",
        "tid": "tenant", "applicationId": "", "roles": [],
        "email": "user@example.com", "fusion_user_id": "fusion-user",
        "macro_user_id": "macro|user@example.com",
    });
    let mut header = Header::new(Algorithm::HS256);
    header.kid = Some("fusionauth-key".into());
    encode(&header, &claims, &EncodingKey::from_secret(b"")).unwrap()
}

/// FusionAuth's `/oauth2/logout`, which must be called exactly `calls` times.
async fn fusionauth(calls: u64) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/oauth2/logout"))
        .respond_with(ResponseTemplate::new(200))
        .expect(calls)
        .mount(&server)
        .await;
    server
}

/// Posts to `/logout` with `headers`, and answers the status and the
/// cookies the response set.
async fn post_logout(fusionauth: &MockServer, headers: &[(&str, String)]) -> (StatusCode, String) {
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
    for (name, value) in headers {
        request = request.header(*name, value);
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
        .get_all(SET_COOKIE)
        .iter()
        .map(|value| value.to_str().unwrap())
        .collect::<Vec<_>>()
        .join("\n");
    (response.status(), set_cookies)
}

/// Both session cookies are replaced by empty ones that have already
/// expired.
fn assert_cookies_cleared(set_cookies: &str, case: &str) {
    for name in [
        create_access_token_cookie("").name().to_owned(),
        create_refresh_token_cookie("").name().to_owned(),
    ] {
        let cookie = set_cookies
            .lines()
            .filter_map(|line| tower_cookies::Cookie::parse(line.to_owned()).ok())
            .find(|cookie| cookie.name() == name)
            .unwrap_or_else(|| panic!("{case}: {name} not cleared: {set_cookies}"));
        assert_eq!(cookie.value(), "", "{case}: {cookie}");
        let expires = cookie
            .expires_datetime()
            .unwrap_or_else(|| panic!("{case}: {cookie} has no expiry"));
        assert!(
            expires <= time::OffsetDateTime::now_utc(),
            "{case}: {cookie} is still live"
        );
    }
}

#[tokio::test]
async fn a_browser_without_a_session_is_signed_out() {
    let fusionauth = fusionauth(0).await;

    let (status, set_cookies) = post_logout(&fusionauth, &[]).await;

    assert_eq!(status, StatusCode::OK);
    assert_cookies_cleared(&set_cookies, "no cookies");
}

#[tokio::test]
async fn an_expired_or_invalid_session_is_still_signed_out() {
    let fusionauth = fusionauth(0).await;
    let access_cookie = create_access_token_cookie("").name().to_owned();
    let refresh_cookie = create_refresh_token_cookie("").name().to_owned();
    let expired = access_token(now() - 600);
    let cases = [
        (
            "an expired access cookie beside a refresh cookie",
            vec![(
                COOKIE.as_str(),
                format!("{access_cookie}={expired}; {refresh_cookie}=refresh-token"),
            )],
        ),
        (
            "only a refresh cookie",
            vec![(COOKIE.as_str(), format!("{refresh_cookie}=refresh-token"))],
        ),
        (
            "a bearer that is not a JWT",
            vec![(AUTHORIZATION.as_str(), "Bearer not-a-jwt".to_owned())],
        ),
    ];

    for (case, headers) in cases {
        let (status, set_cookies) = post_logout(&fusionauth, &headers).await;
        assert_eq!(status, StatusCode::OK, "{case}");
        assert_cookies_cleared(&set_cookies, case);
    }
}

#[tokio::test]
async fn a_request_from_macro_signs_out() {
    let fusionauth = fusionauth(0).await;

    for origin in [
        "https://www.macro.com",
        "https://macro.com",
        "tauri://localhost",
    ] {
        let (status, set_cookies) =
            post_logout(&fusionauth, &[(ORIGIN.as_str(), origin.to_owned())]).await;
        assert_eq!(status, StatusCode::OK, "{origin}");
        assert_cookies_cleared(&set_cookies, origin);
    }
}

#[tokio::test]
async fn another_site_cannot_sign_a_browser_out() {
    let fusionauth = fusionauth(0).await;
    let refresh_cookie = create_refresh_token_cookie("").name().to_owned();

    // A form another site posts carries its own origin (or `null` from a
    // sandboxed frame). A browser would store expired cookies even then.
    for origin in ["https://attacker.example", "null"] {
        let (status, set_cookies) = post_logout(
            &fusionauth,
            &[
                (ORIGIN.as_str(), origin.to_owned()),
                (COOKIE.as_str(), format!("{refresh_cookie}=refresh-token")),
            ],
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{origin}");
        assert_eq!(set_cookies, "", "{origin} touched cookies");
    }
}

#[tokio::test]
async fn a_live_session_also_ends_in_fusionauth() {
    let fusionauth = fusionauth(1).await;
    let live = access_token(now() + 600);

    let (status, set_cookies) = post_logout(
        &fusionauth,
        &[(AUTHORIZATION.as_str(), format!("Bearer {live}"))],
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    assert_cookies_cleared(&set_cookies, "live session");
}
