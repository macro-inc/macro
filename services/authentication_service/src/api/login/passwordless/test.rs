//! The sign-in-only test that emails a code runs against the CI Redis, or set
//! `REDIS_URL` to a private one.
use super::*;
use macro_cache_client::auth::PasswordlessCodeCheck;
use serde_json::json;
use wiremock::matchers::{method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

macro_env_var::maybe_env_var! {
    struct RedisUrl;
}

const REDIRECT_URI: &str = "https://mcp.example.com/oauth/callback";
const CODE: &str = "Ab3dEf7h";

fn redis() -> MacroCache {
    let redis_url = RedisUrl::new();
    let url = redis_url
        .as_ref()
        .and_then(RedisUrl::value)
        .unwrap_or("redis://127.0.0.1:6379");
    MacroCache::new(url)
}

/// A cache nothing listens on: any use of it fails.
fn unreachable_cache() -> MacroCache {
    MacroCache::new("redis://127.0.0.1:1")
}

fn fusionauth(server: &MockServer) -> FusionAuthClient {
    FusionAuthClient::new(
        "api-key".into(),
        "application-id".into(),
        "client-secret".into(),
        server.uri(),
        "http://localhost:28011/oauth/redirect".into(),
        "google-client-id".into(),
        "google-client-secret".into(),
    )
}

fn address() -> String {
    format!("sign-in-only-{}@example.com", uuid::Uuid::now_v7())
}

async fn account_lookup(server: &MockServer, email: &str, response: ResponseTemplate) {
    Mock::given(method("GET"))
        .and(path("/api/user"))
        .and(query_param("email", email))
        .respond_with(response)
        .expect(1)
        .mount(server)
        .await;
}

/// Fails the test if an account is created or a code is started or sent.
async fn nothing_created_or_sent(server: &MockServer) {
    for route in [
        "/api/user",
        "/api/passwordless/start",
        "/api/passwordless/send",
    ] {
        Mock::given(method("POST"))
            .and(path(route))
            .respond_with(ResponseTemplate::new(500))
            .expect(0)
            .mount(server)
            .await;
    }
}

#[tokio::test]
async fn an_address_without_an_account_gets_no_account_and_no_code() {
    let server = MockServer::start().await;
    let email = address();
    account_lookup(&server, &email, ResponseTemplate::new(404)).await;
    nothing_created_or_sent(&server).await;

    let outcome = send_code_if_account_exists(
        &fusionauth(&server),
        &unreachable_cache(),
        &email,
        REDIRECT_URI,
        None,
    )
    .await;

    assert!(
        matches!(outcome, Ok(ExistingAccountCode::NoAccount)),
        "{outcome:?}"
    );
}

#[tokio::test]
async fn a_failed_account_lookup_sends_nothing() {
    let server = MockServer::start().await;
    let email = address();
    account_lookup(&server, &email, ResponseTemplate::new(503)).await;
    nothing_created_or_sent(&server).await;

    let outcome = send_code_if_account_exists(
        &fusionauth(&server),
        &unreachable_cache(),
        &email,
        REDIRECT_URI,
        None,
    )
    .await;

    assert!(
        matches!(outcome, Err(ExistingAccountCodeError::Lookup(_))),
        "{outcome:?}"
    );
}

#[tokio::test]
async fn an_address_with_an_account_is_emailed_a_code_it_can_redeem() {
    let server = MockServer::start().await;
    let email = address();
    account_lookup(
        &server,
        &email,
        ResponseTemplate::new(200).set_body_json(json!({
            "user": { "id": "existing-user-id", "email": email }
        })),
    )
    .await;
    Mock::given(method("POST"))
        .and(path("/api/user"))
        .respond_with(ResponseTemplate::new(500))
        .expect(0)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/api/passwordless/start"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "code": CODE })))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/api/passwordless/send"))
        .respond_with(ResponseTemplate::new(200))
        .expect(1)
        .mount(&server)
        .await;
    let cache = redis();

    let outcome =
        send_code_if_account_exists(&fusionauth(&server), &cache, &email, REDIRECT_URI, None).await;

    assert!(
        matches!(outcome, Ok(ExistingAccountCode::Sent)),
        "{outcome:?}"
    );
    let check = cache
        .check_passwordless_login_code(&email, CODE)
        .await
        .unwrap();
    assert!(matches!(check, PasswordlessCodeCheck::Matches), "{check:?}");
}
