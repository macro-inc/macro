//! Metadata, challenges, and where the mock serves them.

use std::time::Duration;

use serde_json::{Value, json};

use crate::support::{http, mcp, vendor};

async fn get(url: String) -> reqwest::Response {
    http().get(url).send().await.unwrap()
}

#[tokio::test]
async fn protected_resource_metadata_is_at_the_vendors_path_on_the_mock() {
    let mock = vendor("acme_dcr").await;
    let origin = mock.uri();

    let response = get(format!(
        "{origin}/.well-known/oauth-protected-resource/v1/mcp"
    ))
    .await;
    assert_eq!(response.status(), 200);
    let metadata: Value = response.json().await.unwrap();
    assert_eq!(metadata["resource"], format!("{origin}/v1/mcp"));
    assert_eq!(
        metadata["authorization_servers"],
        json!([format!("{origin}/tenant")])
    );
    assert_eq!(metadata["scopes_supported"], json!(["read", "write"]));
    // A documentation link is not one of the vendor's endpoints.
    assert_eq!(
        metadata["resource_documentation"],
        "https://docs.acme-dcr.example/mcp"
    );

    // The vendor's challenge names one path; the mock serves no other.
    let root = get(format!("{origin}/.well-known/oauth-protected-resource")).await;
    assert_eq!(root.status(), 404);
}

#[tokio::test]
async fn protected_resource_metadata_is_at_both_rfc_9728_paths_without_a_pointer() {
    let mock = vendor("acme_cimd").await;
    let origin = mock.uri();
    for path in [
        "/.well-known/oauth-protected-resource",
        "/.well-known/oauth-protected-resource/mcp",
    ] {
        let response = get(format!("{origin}{path}")).await;
        assert_eq!(response.status(), 200, "{path}");
        let metadata: Value = response.json().await.unwrap();
        assert_eq!(metadata["resource"], format!("{origin}/mcp"));
    }
}

#[tokio::test]
async fn authorization_server_metadata_is_at_the_rfc_8414_paths_with_rewritten_urls() {
    let mock = vendor("acme_dcr").await;
    let origin = mock.uri();
    for path in [
        "/.well-known/oauth-authorization-server/tenant",
        "/tenant/.well-known/oauth-authorization-server",
    ] {
        let response = get(format!("{origin}{path}")).await;
        assert_eq!(response.status(), 200, "{path}");
        let metadata: Value = response.json().await.unwrap();
        // Three vendor hosts become the one mock origin; paths stay.
        assert_eq!(metadata["issuer"], format!("{origin}/tenant"));
        assert_eq!(
            metadata["authorization_endpoint"],
            format!("{origin}/authorize")
        );
        assert_eq!(metadata["token_endpoint"], format!("{origin}/oauth/token/"));
        assert_eq!(
            metadata["registration_endpoint"],
            format!("{origin}/tenant/register")
        );
        assert_eq!(
            metadata["service_documentation"],
            "https://docs.acme-dcr.example/oauth"
        );
        assert_eq!(
            metadata["code_challenge_methods_supported"],
            json!(["S256"])
        );
    }
    assert_eq!(mock.authorization_url(), format!("{origin}/authorize"));
    assert_eq!(mock.token_url(), format!("{origin}/oauth/token/"));
    assert_eq!(mock.revocation_url(), format!("{origin}/oauth/revoke"));
    assert_eq!(mock.mcp_url(), format!("{origin}/v1/mcp"));

    // An issuer with a path has no metadata at the root, and this
    // observation is not OpenID Provider metadata.
    for path in [
        "/.well-known/oauth-authorization-server",
        "/.well-known/openid-configuration/tenant",
        "/tenant/.well-known/openid-configuration",
    ] {
        assert_eq!(get(format!("{origin}{path}")).await.status(), 404, "{path}");
    }
    let posted = http()
        .post(format!(
            "{origin}/.well-known/oauth-authorization-server/tenant"
        ))
        .send()
        .await
        .unwrap();
    assert_eq!(posted.status(), 405);
}

#[tokio::test]
async fn openid_provider_metadata_is_also_at_openid_configuration() {
    let mock = vendor("acme_static").await;
    let origin = mock.uri();
    for path in [
        "/.well-known/oauth-authorization-server",
        "/.well-known/openid-configuration",
    ] {
        let response = get(format!("{origin}{path}")).await;
        assert_eq!(response.status(), 200, "{path}");
        let metadata: Value = response.json().await.unwrap();
        assert_eq!(metadata["issuer"], origin);
        assert_eq!(metadata["token_endpoint"], format!("{origin}/token"));
        assert_eq!(metadata["jwks_uri"], format!("{origin}/oauth2/v3/certs"));
    }
}

#[tokio::test]
async fn an_unauthenticated_request_gets_the_recorded_challenge_pointing_at_the_mock() {
    let mock = vendor("acme_dcr").await;
    let origin = mock.uri();
    let expected = format!(
        "Bearer realm=\"OAuth\", resource_metadata=\"{origin}/.well-known/oauth-protected-resource/v1/mcp\", scope=\"read write\""
    );

    let initialize = mcp(&mock, None, "initialize", json!({})).await;
    assert_eq!(initialize.status(), 401);
    assert_eq!(initialize.headers()["www-authenticate"], expected.as_str());

    // rmcp probes with GET before it ever posts.
    let probe = get(mock.mcp_url()).await;
    assert_eq!(probe.status(), 401);
    assert_eq!(probe.headers()["www-authenticate"], expected.as_str());
    assert_eq!(mock.recorded().api_calls, 0);
}

#[tokio::test]
async fn a_vendor_that_challenges_on_tools_call_answers_initialize_without_a_token() {
    let mock = vendor("acme_static").await;

    let initialize = mcp(
        &mock,
        None,
        "initialize",
        json!({"protocolVersion": "2025-06-18", "capabilities": {}}),
    )
    .await;
    assert_eq!(initialize.status(), 200);
    assert!(initialize.headers().get("www-authenticate").is_none());
    let body: Value = initialize.json().await.unwrap();
    assert_eq!(body["result"]["serverInfo"]["name"], "mock-acme_static");

    let list = mcp(&mock, None, "tools/list", json!({})).await;
    assert_eq!(list.status(), 200);

    // No 401 and no 200 on GET, so a client goes on to the well-known paths.
    assert_eq!(get(mock.mcp_url()).await.status(), 405);

    let call = mcp(
        &mock,
        None,
        "tools/call",
        json!({"name": "mock_search", "arguments": {"query": "plan"}}),
    )
    .await;
    assert_eq!(call.status(), 401);
    let body: Value = call.json().await.unwrap();
    assert_eq!(body["error"]["message"], "Invalid Credentials");
    assert_eq!(mock.recorded().api_calls, 0);
}

#[tokio::test]
async fn an_api_connector_has_oauth_metadata_and_no_mcp_endpoint() {
    let mock = vendor("acme_drive").await;
    let origin = mock.uri();
    assert_eq!(mock.mcp_url(), origin);
    assert_eq!(
        mock.authorization_url(),
        format!("{origin}/o/oauth2/v2/auth")
    );
    assert_eq!(mock.token_url(), format!("{origin}/token"));
    assert_eq!(mock.revocation_url(), format!("{origin}/revoke"));

    let metadata = get(format!("{origin}/.well-known/openid-configuration")).await;
    assert_eq!(metadata.status(), 200);
    let resource = get(format!("{origin}/.well-known/oauth-protected-resource")).await;
    assert_eq!(
        resource.status(),
        401,
        "the Drive API answers every other path"
    );
}

#[tokio::test]
async fn dropping_the_mock_stops_the_server() {
    let mock = vendor("acme_dcr").await;
    let url = format!(
        "{}/.well-known/oauth-authorization-server/tenant",
        mock.uri()
    );
    assert_eq!(get(url.clone()).await.status(), 200);

    drop(mock);
    for _ in 0..100 {
        // A fresh client each time: a pooled connection is not a new one.
        if http().get(&url).send().await.is_err() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("the mock still answers after it was dropped");
}
