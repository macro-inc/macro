//! The tenant and account-made connection shape recorded for Zendesk.

use connect_vendor_mock::manifest::{CUSTOMER_CLIENT_ID, CUSTOMER_CLIENT_SECRET};
use connect_vendor_mock::{MockVendor, load_profile, profiles_dir};
use serde_json::{Value, json};

use crate::support::{REDIRECT_URI, VERIFIER, authorization_url, http, query};

#[tokio::test]
async fn account_connection_requires_its_confidential_client_and_own_mcp_url() {
    let profile = load_profile(&profiles_dir().join("zendesk.toml")).unwrap();
    let mock = MockVendor::start(profile).await;
    let origin = mock.uri();
    let connection = mock.connection_url().unwrap();
    assert_eq!(mock.mcp_url_template(), format!("{origin}/{{tenant}}/mcp"));
    assert!(connection.starts_with(&format!("{origin}/mock-tenant/mcp/")));

    let metadata: Value = http()
        .get(format!(
            "{origin}/.well-known/oauth-protected-resource/mock-tenant/mcp/01M76TVG5Z88BAPP8TJFE9XEKM"
        ))
        .send().await.unwrap().json().await.unwrap();
    assert_eq!(metadata["resource"], connection);
    assert_eq!(
        metadata["authorization_servers"],
        json!([format!("{origin}/mcp/oauth")])
    );

    let initialize = json!({"jsonrpc":"2.0","id":1,"method":"initialize"});
    assert_eq!(
        http()
            .post(&connection)
            .json(&initialize)
            .send()
            .await
            .unwrap()
            .status(),
        401
    );

    let cimd = authorization_url(
        &mock,
        "https://connect.example/v1/oauth/client-metadata.json",
        "read",
    );
    assert!(
        mock.try_consent(&cimd, None)
            .await
            .unwrap_err()
            .contains("Invalid Authorization Request: No such client")
    );
    assert_eq!(http().get(&cimd).send().await.unwrap().status(), 400);

    let authorization = authorization_url(&mock, CUSTOMER_CLIENT_ID, "read write");
    let redirect = mock.consent(&authorization, None).await;
    let code = query(&redirect, "code").unwrap();
    let exchanged: Value = http()
        .post(mock.token_url())
        .basic_auth(CUSTOMER_CLIENT_ID, Some(CUSTOMER_CLIENT_SECRET))
        .form(&[
            ("grant_type", "authorization_code"),
            ("code", &code),
            ("redirect_uri", REDIRECT_URI),
            ("code_verifier", VERIFIER),
        ])
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(exchanged["expires_in"], 1800);
    let access = exchanged["access_token"].as_str().unwrap();
    let refresh = exchanged["refresh_token"].as_str().unwrap();
    assert_eq!(
        http()
            .post(&connection)
            .bearer_auth(access)
            .json(&initialize)
            .send()
            .await
            .unwrap()
            .status(),
        200
    );
    let bare = http()
        .post(mock.mcp_url())
        .bearer_auth(access)
        .json(&initialize)
        .send()
        .await
        .unwrap();
    assert_eq!(bare.status(), 403);
    assert_eq!(
        bare.text().await.unwrap(),
        "No Headless agent identity found in the verified access token"
    );

    let wrong_secret = http()
        .post(mock.token_url())
        .basic_auth(CUSTOMER_CLIENT_ID, Some("wrong"))
        .form(&[("grant_type", "refresh_token"), ("refresh_token", refresh)])
        .send()
        .await
        .unwrap();
    assert_eq!(wrong_secret.status(), 401);
    assert_eq!(
        wrong_secret.json::<Value>().await.unwrap()["error"],
        "invalid_client"
    );

    let refreshed: Value = http()
        .post(mock.token_url())
        .form(&[
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh),
            ("client_id", CUSTOMER_CLIENT_ID),
            ("client_secret", CUSTOMER_CLIENT_SECRET),
        ])
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_ne!(refreshed["refresh_token"], exchanged["refresh_token"]);
    let invalid = http()
        .post(mock.token_url())
        .basic_auth(CUSTOMER_CLIENT_ID, Some(CUSTOMER_CLIENT_SECRET))
        .form(&[
            ("grant_type", "refresh_token"),
            ("refresh_token", "bad-refresh"),
        ])
        .send()
        .await
        .unwrap();
    assert_eq!(invalid.status(), 400);
    assert_eq!(
        invalid.json::<Value>().await.unwrap()["error"],
        "invalid_grant"
    );
}
