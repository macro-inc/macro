use std::time::{SystemTime, UNIX_EPOCH};

use axum::{
    body::Body,
    extract::FromRef,
    http::{
        Request,
        header::{AUTHORIZATION, COOKIE, SET_COOKIE},
    },
};
use jsonwebtoken::{Algorithm, EncodingKey, Header, encode};
use macro_auth::middleware::decode_jwt::JwtValidationArgs;
use sqlx::PgPool;
use tower::ServiceExt;
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{any, method, path, query_param},
};
use {
    macro_authorization_core::models::InternalAuthConfig,
    macro_authorization_inbound::MacroAuthorizationState,
    macro_authorization_outbound::MacroAuthJwtValidator,
    macro_authorization_outbound::PgUserApiKeyAuthorizationRepo,
    macro_authorization_outbound::PgUserApiKeyAuthorizer,
};

use super::*;

const FUSION_USER_ID: &str = "00000000-0000-0000-0000-00000000f00d";
const SSO_SESSION_ID: &str = "00000000-0000-0000-0000-0000000005e0";
const OTHER_DEVICE_TOKEN_ID: &str = "00000000-0000-0000-0000-00000000de71";

#[derive(Clone, FromRef)]
struct LogoutState {
    auth_client: Arc<FusionAuthClient>,
    jwt: JwtValidationArgs,
    authorization: MacroAuthorizationState<AuthorizationService>,
}

/// A FusionAuth access token that `JwtValidationArgs::new_testing()` accepts.
fn access_token() -> String {
    let exp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
        + 600;
    let claims = serde_json::json!({
        "aud": "", "exp": exp, "iat": exp - 3600, "iss": "", "sub": FUSION_USER_ID,
        "tid": "tenant", "applicationId": "", "roles": [],
        "email": "user@example.com", "fusion_user_id": FUSION_USER_ID,
        "macro_user_id": "macro|user@example.com",
    });
    let mut header = Header::new(Algorithm::HS256);
    header.kid = Some("fusionauth-key".into());
    encode(&header, &claims, &EncodingKey::from_secret(b"")).unwrap()
}

/// Posts to `/logout` as a signed-in device (access token plus refresh token
/// cookie) and answers the status and the cookies the response set.
async fn post_logout(fusionauth: &MockServer) -> (StatusCode, String) {
    let db = PgPool::connect_lazy("postgres://nobody@127.0.0.1:1/none").unwrap();
    let authorization = MacroAuthorizationState::new(Arc::new(AuthorizationService::new(
        MacroAuthJwtValidator::new(JwtValidationArgs::new_testing()),
        InternalAuthConfig {
            api_key: "test-internal-key".to_owned(),
            default_user_id: None,
        },
        macro_authorization_core::ports::NoBotAuthorizer,
        PgUserApiKeyAuthorizer::new(PgUserApiKeyAuthorizationRepo::new(db)),
    )));
    let auth_client = FusionAuthClient::new(
        "api-key".into(),
        "client-id".into(),
        "client-secret".into(),
        fusionauth.uri(),
        "http://localhost/oauth/redirect".into(),
        "google-client-id".into(),
        "google-client-secret".into(),
    );
    let refresh_cookie = create_refresh_token_cookie("").name().to_owned();

    let request = Request::builder()
        .method("POST")
        .uri("/logout")
        .header(AUTHORIZATION, format!("Bearer {}", access_token()))
        .header(COOKIE, format!("{refresh_cookie}=this-device"))
        .body(Body::empty())
        .unwrap();
    let response = Router::new()
        .route("/logout", post(handler))
        .layer(CookieManagerLayer::new())
        .with_state(LogoutState {
            auth_client: Arc::new(auth_client),
            jwt: JwtValidationArgs::new_testing(),
            authorization,
        })
        .oneshot(request)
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

/// Both session cookies are replaced by empty ones that have already expired.
fn assert_cookies_cleared(set_cookies: &str) {
    for name in [
        create_access_token_cookie("").name().to_owned(),
        create_refresh_token_cookie("").name().to_owned(),
    ] {
        let cookie = set_cookies
            .lines()
            .filter_map(|line| tower_cookies::Cookie::parse(line.to_owned()).ok())
            .find(|cookie| cookie.name() == name)
            .unwrap_or_else(|| panic!("{name} not cleared: {set_cookies}"));
        assert_eq!(cookie.value(), "", "{cookie}");
        assert!(
            cookie.expires_datetime().unwrap() <= time::OffsetDateTime::now_utc(),
            "{cookie} is still live"
        );
    }
}

/// Signing out ends the user's SSO session, which the system browser sheet
/// would otherwise reuse to sign the next person in as this account. It
/// revokes no refresh token: this device's is shared with the system
/// browser, and another device's session stays signed in.
#[tokio::test]
async fn sign_out_ends_the_sso_session_only() {
    let fusionauth = MockServer::start().await;
    Mock::given(method("DELETE"))
        .and(path("/api/jwt/refresh"))
        .respond_with(ResponseTemplate::new(200))
        .expect(0)
        .mount(&fusionauth)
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
        .expect(1)
        .mount(&fusionauth)
        .await;
    Mock::given(method("DELETE"))
        .and(path(format!("/api/jwt/refresh/{SSO_SESSION_ID}")))
        .respond_with(ResponseTemplate::new(200))
        .expect(1)
        .mount(&fusionauth)
        .await;
    Mock::given(method("DELETE"))
        .and(path(format!("/api/jwt/refresh/{OTHER_DEVICE_TOKEN_ID}")))
        .respond_with(ResponseTemplate::new(200))
        .expect(0)
        .mount(&fusionauth)
        .await;

    let (status, set_cookies) = post_logout(&fusionauth).await;

    assert_eq!(status, StatusCode::OK);
    assert_cookies_cleared(&set_cookies);
}

/// A FusionAuth outage must not keep the device signed in: the cookies are
/// still cleared.
#[tokio::test]
async fn sign_out_clears_cookies_when_fusionauth_is_down() {
    let fusionauth = MockServer::start().await;
    Mock::given(any())
        .respond_with(ResponseTemplate::new(503))
        .mount(&fusionauth)
        .await;

    let (status, set_cookies) = post_logout(&fusionauth).await;

    assert_eq!(status, StatusCode::OK);
    assert_cookies_cleared(&set_cookies);
}

/// A FusionAuth that never answers must not hold the response, which is what
/// carries the cleared cookies.
#[tokio::test(start_paused = true)]
async fn sign_out_answers_when_fusionauth_stalls() {
    let fusionauth = MockServer::start().await;
    Mock::given(any())
        .respond_with(ResponseTemplate::new(200).set_delay(Duration::from_secs(3600)))
        .mount(&fusionauth)
        .await;

    let (status, set_cookies) = post_logout(&fusionauth).await;

    assert_eq!(status, StatusCode::OK);
    assert_cookies_cleared(&set_cookies);
}
