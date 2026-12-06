//! What every test needs: a fixture profile, an HTTP client, and the OAuth
//! steps Connect takes.

use std::path::{Path, PathBuf};

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use connect_vendor_mock::{MockVendor, Profile, load_profile};
use serde_json::Value;
use sha2::{Digest as _, Sha256};
use url::Url;

pub const REDIRECT_URI: &str = "https://connect.example/v1/oauth/callback";
pub const CLIENT_ID: &str = "mock-own-app";
pub const CLIENT_SECRET: &str = "mock-own-app-secret";
pub const VERIFIER: &str = "mock-verifier-0123456789-0123456789-0123456789";

/// Query or form fields.
pub type Fields<'a> = [(&'a str, &'a str)];

pub fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

pub fn profile(app: &str) -> Profile {
    load_profile(&fixtures().join(format!("profiles/{app}.toml"))).unwrap()
}

/// Starts the mock for a fixture profile.
pub async fn vendor(app: &str) -> MockVendor {
    MockVendor::start(profile(app)).await
}

/// Starts the mock for an `own_app` fixture, with its vendor-side app.
pub async fn vendor_with_app(app: &str) -> MockVendor {
    vendor(app)
        .await
        .with_client(CLIENT_ID, Some(CLIENT_SECRET))
}

/// Like Connect's vendor clients: redirects are answers, not followed.
pub fn http() -> reqwest::Client {
    reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .unwrap()
}

pub fn challenge() -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(VERIFIER.as_bytes()))
}

/// An authorization URL with an S256 challenge for [`VERIFIER`].
pub fn authorization_url(mock: &MockVendor, client_id: &str, scope: &str) -> String {
    authorization_url_with(
        mock,
        &[
            ("response_type", "code"),
            ("client_id", client_id),
            ("redirect_uri", REDIRECT_URI),
            ("scope", scope),
            ("state", "mock-state"),
            ("code_challenge", &challenge()),
            ("code_challenge_method", "S256"),
        ],
    )
}

pub fn authorization_url_with(mock: &MockVendor, params: &[(&str, &str)]) -> String {
    Url::parse_with_params(&mock.authorization_url(), params)
        .unwrap()
        .into()
}

/// A query parameter of a redirect.
pub fn query(url: &str, name: &str) -> Option<String> {
    Url::parse(url)
        .unwrap()
        .query_pairs()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.into_owned())
}

/// Consents to everything asked and returns the code.
pub async fn code(mock: &MockVendor, client_id: &str, scope: &str) -> String {
    let redirect = mock
        .consent(&authorization_url(mock, client_id, scope), None)
        .await;
    query(&redirect, "code").unwrap_or_else(|| panic!("no code in {redirect}"))
}

/// A token request as Connect sends one: a form, asking for JSON.
pub async fn token(mock: &MockVendor, form: &[(&str, &str)]) -> reqwest::Response {
    http()
        .post(mock.token_url())
        .header("accept", "application/json")
        .form(form)
        .send()
        .await
        .unwrap()
}

/// Exchanges a code with the client's credentials in the form
/// (`client_secret_post`), or as a public client when `secret` is `None`.
pub async fn exchange(
    mock: &MockVendor,
    client_id: &str,
    secret: Option<&str>,
    code: &str,
) -> reqwest::Response {
    let mut form = vec![
        ("grant_type", "authorization_code"),
        ("code", code),
        ("redirect_uri", REDIRECT_URI),
        ("client_id", client_id),
        ("code_verifier", VERIFIER),
    ];
    if let Some(secret) = secret {
        form.push(("client_secret", secret));
    }
    token(mock, &form).await
}

pub async fn refresh(
    mock: &MockVendor,
    client_id: &str,
    secret: Option<&str>,
    refresh_token: &str,
) -> reqwest::Response {
    let mut form = vec![
        ("grant_type", "refresh_token"),
        ("refresh_token", refresh_token),
        ("client_id", client_id),
    ];
    if let Some(secret) = secret {
        form.push(("client_secret", secret));
    }
    token(mock, &form).await
}

/// The whole flow for the fixture's vendor-side app: the token response.
pub async fn connect(mock: &MockVendor, scope: &str) -> Value {
    let code = code(mock, CLIENT_ID, scope).await;
    let response = exchange(mock, CLIENT_ID, Some(CLIENT_SECRET), &code).await;
    assert_eq!(response.status(), 200);
    response.json().await.unwrap()
}

/// Registers a public client through DCR: its id.
pub async fn register(mock: &MockVendor) -> String {
    let response = http()
        .post(format!("{}/tenant/register", mock.uri()))
        .json(&serde_json::json!({
            "client_name": "Macro Connect",
            "redirect_uris": [REDIRECT_URI],
            "grant_types": ["authorization_code", "refresh_token"],
            "response_types": ["code"],
            "token_endpoint_auth_method": "none",
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 201);
    let body: Value = response.json().await.unwrap();
    body["client_id"].as_str().unwrap().to_owned()
}

/// Registers a public DCR client and connects it: its id and token response.
pub async fn connect_registered(mock: &MockVendor, scope: &str) -> (String, Value) {
    let client_id = register(mock).await;
    let code = code(mock, &client_id, scope).await;
    let response = exchange(mock, &client_id, None, &code).await;
    assert_eq!(response.status(), 200);
    (client_id, response.json().await.unwrap())
}

/// A JSON-RPC request to the MCP endpoint.
pub async fn mcp(
    mock: &MockVendor,
    token: Option<&str>,
    method: &str,
    params: Value,
) -> reqwest::Response {
    let mut request = http()
        .post(mock.mcp_url())
        .header("accept", "application/json, text/event-stream")
        .json(&serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params}));
    if let Some(token) = token {
        request = request.bearer_auth(token);
    }
    request.send().await.unwrap()
}

pub fn str_field<'a>(body: &'a Value, name: &str) -> &'a str {
    body[name]
        .as_str()
        .unwrap_or_else(|| panic!("no {name} in {body}"))
}
