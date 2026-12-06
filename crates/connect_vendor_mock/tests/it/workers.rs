//! A vendor on Cloudflare's workers-oauth-provider
//! (`token.workers_oauth_provider`): `userId:grantId:secret` tokens, and a
//! new consent that revokes the same user's older grants to the same client.

use connect_vendor_mock::MockVendor;
use serde_json::{Value, json};

use crate::support::{
    REDIRECT_URI, authorization_url, authorization_url_with, challenge, exchange, mcp, profile,
    query, refresh, register, str_field,
};

const METADATA_DOCUMENT: &str = "https://connect.example/v1/oauth/client-metadata.json";
const OTHER_DOCUMENT: &str = "https://connect.example/v1/oauth/clients/0123456789abcdef0123456789abcdef/client-metadata.json";

async fn workers_vendor(app: &str) -> MockVendor {
    let mut profile = profile(app);
    profile.token.workers_oauth_provider = true;
    MockVendor::start(profile).await
}

async fn works(mock: &MockVendor, access_token: &str) -> bool {
    let body: Value = mcp(mock, Some(access_token), "ping", json!({}))
        .await
        .json()
        .await
        .unwrap_or_default();
    body.get("result").is_some()
}

/// `user` consents for `client_id` through `redirect_uri`, and the public
/// client exchanges the code: the token response.
async fn connect_as(mock: &MockVendor, user: &str, client_id: &str, redirect_uri: &str) -> Value {
    let challenge = challenge();
    let url = authorization_url_with(
        mock,
        &[
            ("response_type", "code"),
            ("client_id", client_id),
            ("redirect_uri", redirect_uri),
            ("scope", "read"),
            ("state", "mock-state"),
            ("code_challenge", challenge.as_str()),
            ("code_challenge_method", "S256"),
        ],
    );
    let back = mock.try_consent_as(user, &url, None).await.unwrap();
    let code = query(&back, "code").unwrap();
    let response = if redirect_uri == REDIRECT_URI {
        exchange(mock, client_id, None, &code).await
    } else {
        crate::support::token(
            mock,
            &[
                ("grant_type", "authorization_code"),
                ("code", code.as_str()),
                ("redirect_uri", redirect_uri),
                ("client_id", client_id),
                ("code_verifier", crate::support::VERIFIER),
            ],
        )
        .await
    };
    assert_eq!(response.status(), 200);
    response.json().await.unwrap()
}

#[tokio::test]
async fn tokens_name_the_user_and_the_grant() {
    let mock = workers_vendor("acme_cimd").await;
    let body = connect_as(&mock, "user-1", METADATA_DOCUMENT, REDIRECT_URI).await;
    for name in ["access_token", "refresh_token"] {
        let parts: Vec<&str> = str_field(&body, name).split(':').collect();
        assert_eq!(parts.len(), 3, "{name}");
        assert_eq!(parts[0], "user-1", "{name}");
        assert!(parts.iter().all(|part| !part.is_empty()), "{name}");
    }
    let access: Vec<&str> = str_field(&body, "access_token").split(':').collect();
    let refresh: Vec<&str> = str_field(&body, "refresh_token").split(':').collect();
    assert_eq!(access[1], refresh[1], "one grant");
}

#[tokio::test]
async fn a_new_consent_revokes_the_same_users_older_grant_to_the_same_client() {
    let mock = workers_vendor("acme_cimd").await;
    let first = connect_as(&mock, "user-1", METADATA_DOCUMENT, REDIRECT_URI).await;
    let other_user = connect_as(&mock, "user-2", METADATA_DOCUMENT, REDIRECT_URI).await;
    let other_client = connect_as(&mock, "user-1", OTHER_DOCUMENT, REDIRECT_URI).await;
    assert!(works(&mock, str_field(&first, "access_token")).await);

    let second = connect_as(&mock, "user-1", METADATA_DOCUMENT, REDIRECT_URI).await;
    assert!(works(&mock, str_field(&second, "access_token")).await);
    assert!(!works(&mock, str_field(&first, "access_token")).await);
    let response = refresh(
        &mock,
        METADATA_DOCUMENT,
        None,
        str_field(&first, "refresh_token"),
    )
    .await;
    assert_eq!(response.status(), 400);
    // Another user's grant, and the same user's grant to another client, stay.
    assert!(works(&mock, str_field(&other_user, "access_token")).await);
    assert!(works(&mock, str_field(&other_client, "access_token")).await);
}

#[tokio::test]
async fn a_cimd_grant_through_another_redirect_uri_stays() {
    let mock = workers_vendor("acme_cimd").await;
    let other_redirect = "https://connect.example/v1/oauth/callback/elsewhere";
    let first = connect_as(&mock, "user-1", METADATA_DOCUMENT, other_redirect).await;
    connect_as(&mock, "user-1", METADATA_DOCUMENT, REDIRECT_URI).await;
    assert!(works(&mock, str_field(&first, "access_token")).await);
}

#[tokio::test]
async fn a_dcr_client_is_one_client_whatever_its_redirect_uri() {
    let mock = workers_vendor("acme_dcr").await;
    let client_id = register(&mock).await;
    let first = connect_as(&mock, "user-1", &client_id, REDIRECT_URI).await;
    let other_client = register(&mock).await;
    let elsewhere = connect_as(&mock, "user-1", &other_client, REDIRECT_URI).await;
    connect_as(&mock, "user-1", &client_id, REDIRECT_URI).await;
    assert!(!works(&mock, str_field(&first, "access_token")).await);
    assert!(works(&mock, str_field(&elsewhere, "access_token")).await);
}

#[tokio::test]
async fn without_the_flag_consents_leave_older_grants_and_tokens_are_opaque() {
    let mock = MockVendor::start(profile("acme_cimd")).await;
    let url = authorization_url(&mock, METADATA_DOCUMENT, "read");
    let first_code = query(&mock.consent(&url, None).await, "code").unwrap();
    let first: Value = exchange(&mock, METADATA_DOCUMENT, None, &first_code)
        .await
        .json()
        .await
        .unwrap();
    let second_code = query(&mock.consent(&url, None).await, "code").unwrap();
    assert_eq!(
        exchange(&mock, METADATA_DOCUMENT, None, &second_code)
            .await
            .status(),
        200
    );
    assert!(!str_field(&first, "access_token").contains(':'));
    assert!(works(&mock, str_field(&first, "access_token")).await);
}
