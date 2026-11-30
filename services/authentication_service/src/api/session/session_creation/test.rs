//! Runs against the CI Redis, or set `REDIS_URL` to a private one.
use std::time::{SystemTime, UNIX_EPOCH};

use axum::{
    Router,
    body::{Body, to_bytes},
    extract::FromRef,
    http::{Request, header::AUTHORIZATION, header::CONTENT_TYPE},
    routing::post,
};
use jsonwebtoken::{Algorithm, EncodingKey, Header, encode};
use macro_auth::constant::MACRO_REFRESH_TOKEN_HEADER;
use macro_cache_client::auth::MobileLoginRedemption;
use tower::ServiceExt;

use super::*;

macro_env_var::maybe_env_var! {
    struct RedisUrl;
}

const REFRESH_TOKEN: &str = "fake-refresh-token";
/// RFC 7636, Appendix B.
const CHALLENGE: &str = "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM";

#[derive(Clone, FromRef)]
struct MintState {
    jwt: JwtValidationArgs,
    cache: Arc<MacroCache>,
}

fn cache() -> Arc<MacroCache> {
    let redis_url = RedisUrl::new();
    let url = redis_url
        .as_ref()
        .and_then(RedisUrl::value)
        .unwrap_or("redis://127.0.0.1:6379");
    Arc::new(MacroCache::new(url))
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

/// An access token for `JwtValidationArgs::new_testing()`, expiring at `exp`.
fn access_token(secret: &[u8], exp: u64) -> String {
    let claims = serde_json::json!({
        "aud": "", "exp": exp, "iat": exp - 3600, "iss": "", "sub": "fusion-user",
        "tid": "tenant", "applicationId": "", "roles": [],
        "email": "user@example.com", "fusion_user_id": "fusion-user",
        "macro_user_id": "macro|user@example.com",
    });
    let mut header = Header::new(Algorithm::HS256);
    header.kid = Some("fusionauth-key".into());
    encode(&header, &claims, &EncodingKey::from_secret(secret)).unwrap()
}

fn live_access_token() -> String {
    access_token(b"", now() + 600)
}

async fn mint(
    cache: &Arc<MacroCache>,
    access_token: Option<&str>,
    refresh_token: Option<&str>,
    body: &str,
) -> (StatusCode, serde_json::Value) {
    let mut request = Request::builder()
        .method("POST")
        .uri("/session")
        .header(CONTENT_TYPE, "application/json");
    if let Some(access_token) = access_token {
        request = request.header(AUTHORIZATION, format!("Bearer {access_token}"));
    }
    if let Some(refresh_token) = refresh_token {
        request = request.header(MACRO_REFRESH_TOKEN_HEADER, refresh_token);
    }
    let response = Router::new()
        .route("/session", post(handler))
        .with_state(MintState {
            jwt: JwtValidationArgs::new_testing(),
            cache: cache.clone(),
        })
        .oneshot(request.body(Body::from(body.to_owned())).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap())
}

fn challenge_body(challenge: &str) -> String {
    serde_json::json!({ "challenge": challenge }).to_string()
}

#[tokio::test]
async fn a_live_session_mints_a_code_bound_to_the_challenge() {
    let cache = cache();
    let (status, body) = mint(
        &cache,
        Some(&live_access_token()),
        Some(REFRESH_TOKEN),
        &challenge_body(CHALLENGE),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let code = body["sessionCode"].as_str().unwrap();

    // Without the challenge it stays; with it, it carries the session.
    let refused = cache.take_mobile_login_session(code, None).await.unwrap();
    assert!(
        matches!(refused, MobileLoginRedemption::ChallengeMismatch),
        "{refused:?}"
    );
    let taken = cache
        .take_mobile_login_session(code, Some(CHALLENGE))
        .await
        .unwrap();
    let MobileLoginRedemption::Taken(session) = taken else {
        panic!("{taken:?}");
    };
    assert_eq!(session.refresh_token(), REFRESH_TOKEN);
}

#[tokio::test]
async fn no_live_session_mints_nothing() {
    let cache = cache();
    let expired = access_token(b"", now() - 600);
    let forged = access_token(b"another-secret", now() + 600);
    let live = live_access_token();
    let cases = [
        ("no credentials", None, None),
        ("no access token", None, Some(REFRESH_TOKEN)),
        ("no refresh token", Some(live.as_str()), None),
        (
            "an expired access token",
            Some(expired.as_str()),
            Some(REFRESH_TOKEN),
        ),
        (
            "a forged access token",
            Some(forged.as_str()),
            Some(REFRESH_TOKEN),
        ),
        ("not a JWT", Some("not-a-jwt"), Some(REFRESH_TOKEN)),
    ];

    for (case, access_token, refresh_token) in cases {
        let (status, body) = mint(
            &cache,
            access_token,
            refresh_token,
            &challenge_body(CHALLENGE),
        )
        .await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{case}: {body}");
        assert!(body["message"].is_string(), "{case}: {body}");
        assert!(body.get("sessionCode").is_none(), "{case}: {body}");
    }
}

#[tokio::test]
async fn an_unreadable_request_answers_the_documented_400() {
    let cache = cache();
    let live = live_access_token();
    for body in [
        challenge_body("not-a-challenge"),
        challenge_body(&"a".repeat(44)),
        "{}".to_owned(),
        "{\"challenge\":".to_owned(),
    ] {
        let (status, answer) = mint(&cache, Some(&live), Some(REFRESH_TOKEN), &body).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}: {answer}");
        assert!(answer["message"].is_string(), "{body}: {answer}");
    }
}

#[tokio::test(flavor = "current_thread")]
async fn minting_telemetry_carries_no_token_challenge_or_code() {
    let cache = cache();
    let live = live_access_token();
    let body = challenge_body(CHALLENGE);
    let (traces, _guard) = crate::api::trace_capture::capture_traces();
    let _ = mint(&cache, Some(&live), Some(REFRESH_TOKEN), &body).await;
    let _ = mint(&cache, Some("not-a-jwt"), Some(REFRESH_TOKEN), &body).await;
    traces.rearm();
    let (_, minted) = mint(&cache, Some(&live), Some(REFRESH_TOKEN), &body).await;
    let (_, _) = mint(&cache, Some("not-a-jwt"), Some(REFRESH_TOKEN), &body).await;
    let text = traces.text();

    assert!(text.contains("outcome=\"minted\""), "{text}");
    assert!(text.contains("outcome=\"unauthorized\""), "{text}");
    let code = minted["sessionCode"].as_str().unwrap();
    for secret in [REFRESH_TOKEN, CHALLENGE, live.as_str(), code] {
        assert!(!text.contains(secret), "{secret} reached telemetry: {text}");
    }
}
