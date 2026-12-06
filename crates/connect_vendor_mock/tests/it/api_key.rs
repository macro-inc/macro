//! A REST API that takes only keys its users create: the one read Connect
//! checks a key with, on the mock's origin beside its MCP and OAuth.

use std::{fs, path::PathBuf};

use connect_vendor_mock::{ProfileError, load_profile};
use serde_json::{Value, json};

use crate::support::{fixtures, http, mcp, str_field, vendor};

async fn read(url: &str, bearer: Option<&str>) -> (u16, Value) {
    let mut request = http().get(url);
    if let Some(bearer) = bearer {
        request = request.bearer_auth(bearer);
    }
    let response = request.send().await.unwrap();
    let status = response.status().as_u16();
    (status, response.json().await.unwrap_or(Value::Null))
}

#[tokio::test]
async fn the_issued_key_reads_and_anything_else_gets_the_recorded_refusal() {
    let mock = vendor("acme_key").await;
    let key = mock.api_key().unwrap();
    assert!(key.starts_with("ack_"), "{key}");
    let url = mock.api_key_check_url().unwrap();
    assert_eq!(url, format!("{}/v1/records?limit=1", mock.uri()));

    let (status, body) = read(&url, Some(&key)).await;
    assert_eq!(status, 200);
    assert_eq!(
        body,
        json!({"records": [{"id": "mock-record-1"}], "next": null})
    );

    let refused = json!({"code": "INVALID_KEY", "message": "Invalid key"});
    for bearer in [Some("ack_not-the-key"), Some("not-even-the-prefix"), None] {
        assert_eq!(
            read(&url, bearer).await,
            (401, refused.clone()),
            "{bearer:?}"
        );
    }
    let posted = http().post(&url).bearer_auth(&key).send().await.unwrap();
    assert_eq!(posted.status(), 405);
    assert_eq!(mock.recorded().api_key_requests, 4);
    assert_eq!(mock.recorded().api_calls, 0);
}

#[tokio::test]
async fn the_vendors_own_oauth_token_is_refused_by_its_key_api() {
    let mock = vendor("acme_key").await;
    let client_id = "https://connect.example/oauth/client-metadata.json";
    let code = crate::support::code(&mock, client_id, "mock.read").await;
    let response = crate::support::exchange(&mock, client_id, None, &code).await;
    let tokens: Value = response.json().await.unwrap();
    let access_token = str_field(&tokens, "access_token");

    // The token works at the MCP server, and the key only at the API.
    let listed = mcp(&mock, Some(access_token), "tools/list", json!({})).await;
    assert_eq!(listed.status(), 200);
    let key = mock.api_key().unwrap();
    let refused = mcp(&mock, Some(&key), "tools/list", json!({})).await;
    assert_eq!(refused.status(), 401);
    let url = mock.api_key_check_url().unwrap();
    assert_eq!(read(&url, Some(access_token)).await.0, 401);
}

#[tokio::test]
async fn a_vendor_without_a_key_api_issues_no_key() {
    let mock = vendor("acme_cimd").await;
    assert_eq!(mock.api_key(), None);
    assert_eq!(mock.api_key_check_url(), None);
    let response = http()
        .get(format!("{}/v1/records", mock.uri()))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 404);
}

/// The reason an edited `acme_key` profile is invalid.
fn invalid(test: &str, from: &str, to: &str) -> String {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(test);
    fs::create_dir_all(&directory).unwrap();
    let text = fs::read_to_string(fixtures().join("profiles/acme_key.toml")).unwrap();
    assert!(text.contains(from), "the fixture has no {from:?}");
    let path = directory.join("acme_key.toml");
    fs::write(&path, text.replace(from, to)).unwrap();
    match load_profile(&path) {
        Err(ProfileError::Invalid { reason, .. }) => reason,
        other => panic!("{test}: expected an invalid profile, got {other:?}"),
    }
}

#[test]
fn a_key_api_needs_a_prefix_its_own_path_and_its_observation() {
    let reason = invalid("key_prefix", "prefix = \"ack_\"", "prefix = \" \"");
    assert!(reason.contains("api_key.prefix"), "{reason}");

    let reason = invalid(
        "key_observed",
        "acme_key/api_key.json",
        "acme_key/absent.json",
    );
    assert!(reason.contains("absent.json"), "{reason}");

    // An observation that is JSON, but not of a key API.
    let reason = invalid(
        "key_unparsed",
        "acme_key/api_key.json",
        "acme_key/metadata.json",
    );
    assert!(reason.contains("api_key.observed"), "{reason}");
}

#[test]
fn a_key_api_on_the_mcp_path_is_refused() {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("key_path");
    fs::create_dir_all(&directory).unwrap();
    let observed = fixtures().join("observations/acme_key/api_key.json");
    let text = fs::read_to_string(observed).unwrap().replace(
        "https://api.acme-key.example/v1/records?limit=1",
        "https://api.acme-key.example/mcp",
    );
    let observation = directory.join("api_key.json");
    fs::write(&observation, text).unwrap();
    let profile = fs::read_to_string(fixtures().join("profiles/acme_key.toml"))
        .unwrap()
        .replace(
            "crates/connect_vendor_mock/tests/fixtures/observations/acme_key/api_key.json\"\nprefix",
            &format!("{}\"\nprefix", observation.display()),
        );
    let path = directory.join("acme_key.toml");
    fs::write(&path, profile).unwrap();
    let reason = match load_profile(&path) {
        Err(ProfileError::Invalid { reason, .. }) => reason,
        other => panic!("expected an invalid profile, got {other:?}"),
    };
    assert!(reason.contains("check_url's path /mcp"), "{reason}");
}
