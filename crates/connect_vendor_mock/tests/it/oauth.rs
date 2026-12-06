//! Client registration (DCR, CIMD, the vendor-side app), authorization, and
//! consent.

use serde_json::{Value, json};

use crate::support::{
    CLIENT_ID, Fields, REDIRECT_URI, authorization_url, authorization_url_with, challenge, code,
    exchange, http, query, register, vendor, vendor_with_app,
};

const METADATA_DOCUMENT: &str = "https://connect.example/oauth/client-metadata.json";

async fn post_registration(mock: &connect_vendor_mock::MockVendor, body: Value) -> (u16, Value) {
    let response = http()
        .post(format!("{}/tenant/register", mock.uri()))
        .json(&body)
        .send()
        .await
        .unwrap();
    let status = response.status().as_u16();
    (status, response.json().await.unwrap())
}

#[tokio::test]
async fn dcr_issues_a_public_client_no_secret() {
    let mock = vendor("acme_dcr").await;
    let (status, body) = post_registration(
        &mock,
        json!({
            "client_name": "Macro Connect",
            "redirect_uris": [REDIRECT_URI],
            "token_endpoint_auth_method": "none",
            "scope": "read write",
        }),
    )
    .await;
    assert_eq!(status, 201);
    assert!(
        body["client_id"]
            .as_str()
            .unwrap()
            .starts_with("mock-client-")
    );
    assert!(body.get("client_secret").is_none());
    assert_eq!(body["token_endpoint_auth_method"], "none");
    assert_eq!(body["redirect_uris"], json!([REDIRECT_URI]));
    assert_eq!(body["client_name"], "Macro Connect");
    assert_eq!(mock.recorded().registrations, 1);
}

#[tokio::test]
async fn dcr_issues_a_secret_when_the_auth_method_needs_one() {
    let mock = vendor("acme_dcr").await;
    // RFC 7591: client_secret_basic when the request names no method.
    for method in [
        None,
        Some("client_secret_basic"),
        Some("client_secret_post"),
    ] {
        let mut request = json!({"client_name": "Macro Connect", "redirect_uris": [REDIRECT_URI]});
        if let Some(method) = method {
            request["token_endpoint_auth_method"] = json!(method);
        }
        let (status, body) = post_registration(&mock, request).await;
        assert_eq!(status, 201);
        assert!(
            body["client_secret"]
                .as_str()
                .unwrap()
                .starts_with("mock-secret-")
        );
        assert_eq!(body["client_secret_expires_at"], 0);
        assert_eq!(
            body["token_endpoint_auth_method"],
            method.unwrap_or("client_secret_basic")
        );
    }
    assert_eq!(mock.recorded().registrations, 3);
}

#[tokio::test]
async fn dcr_rejects_a_request_without_a_required_field() {
    let mock = vendor("acme_dcr").await;
    for (request, error, field) in [
        (
            json!({"redirect_uris": [REDIRECT_URI]}),
            "invalid_client_metadata",
            "client_name",
        ),
        (
            json!({"client_name": "", "redirect_uris": [REDIRECT_URI]}),
            "invalid_client_metadata",
            "client_name",
        ),
        (
            json!({"client_name": "Macro Connect", "redirect_uris": []}),
            "invalid_client_metadata",
            "redirect_uris",
        ),
        (
            json!({"client_name": "Macro Connect", "redirect_uris": ["http://connect.example/cb"]}),
            "invalid_redirect_uri",
            "http://connect.example/cb",
        ),
        (
            json!({
                "client_name": "Macro Connect",
                "redirect_uris": [REDIRECT_URI],
                "token_endpoint_auth_method": "private_key_jwt",
            }),
            "invalid_client_metadata",
            "private_key_jwt",
        ),
    ] {
        let (status, body) = post_registration(&mock, request).await;
        assert_eq!(status, 400);
        assert_eq!(body["error"], error);
        let description = body["error_description"].as_str().unwrap();
        assert!(description.contains(field), "{description}");
    }
    let not_json = http()
        .post(format!("{}/tenant/register", mock.uri()))
        .body("client_name=Macro")
        .send()
        .await
        .unwrap();
    assert_eq!(not_json.status(), 400);
    assert_eq!(mock.recorded().registrations, 0);
}

#[tokio::test]
async fn a_vendor_without_dcr_has_no_registration_endpoint() {
    let mock = vendor("acme_form").await;
    let response = http()
        .post(format!("{}/register", mock.uri()))
        .json(&json!({"redirect_uris": [REDIRECT_URI]}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 404);
}

#[tokio::test]
async fn consent_redirects_with_a_code_and_the_state() {
    let mock = vendor("acme_dcr").await;
    let client_id = register(&mock).await;

    let url = authorization_url(&mock, &client_id, "read write");
    let redirect = mock.consent(&url, None).await;

    assert!(redirect.starts_with(REDIRECT_URI), "{redirect}");
    assert!(query(&redirect, "code").unwrap().starts_with("mock-code-"));
    assert_eq!(query(&redirect, "state").as_deref(), Some("mock-state"));
    assert_eq!(query(&redirect, "error"), None);
    // This vendor does not advertise RFC 9207.
    assert_eq!(query(&redirect, "iss"), None);
    let recorded = mock.recorded();
    assert_eq!(recorded.authorizations, 1);
    assert_eq!(recorded.requested_scopes, ["read write"]);
}

#[tokio::test]
async fn the_redirect_carries_iss_when_the_vendor_advertises_it() {
    let mock = vendor_with_app("acme_form").await;
    let redirect = mock
        .consent(&authorization_url(&mock, CLIENT_ID, "repo"), None)
        .await;
    assert_eq!(
        query(&redirect, "iss"),
        Some(format!("{}/login/oauth", mock.uri()))
    );
}

#[tokio::test]
async fn the_authorization_endpoint_shows_a_consent_page_to_a_known_client() {
    let mock = vendor("acme_dcr").await;
    let client_id = register(&mock).await;
    let response = http()
        .get(authorization_url(&mock, &client_id, "read"))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    // Looking is not consenting.
    assert_eq!(mock.recorded().authorizations, 0);
}

#[tokio::test]
async fn an_unknown_client_gets_an_error_page_not_a_redirect() {
    let mock = vendor("acme_dcr").await;
    let url = authorization_url(&mock, "mock-client-unregistered", "read");

    let response = http().get(&url).send().await.unwrap();
    assert_eq!(response.status(), 400);
    let body: Value = response.json().await.unwrap();
    assert_eq!(body["error"], "invalid_client");

    let error = mock.try_consent(&url, None).await.unwrap_err();
    assert!(error.contains("invalid_client"), "{error}");
    assert_eq!(mock.recorded().authorizations, 0);
}

#[tokio::test]
async fn a_redirect_uri_must_be_the_registered_one() {
    let mock = vendor("acme_dcr").await;
    let client_id = register(&mock).await;
    for redirect_uri in [
        Some("https://connect.example/another/callback"),
        Some("https://attacker.example/callback"),
        None,
    ] {
        let mut params = vec![
            ("response_type", "code"),
            ("client_id", client_id.as_str()),
            ("state", "mock-state"),
        ];
        if let Some(redirect_uri) = redirect_uri {
            params.push(("redirect_uri", redirect_uri));
        }
        let url = authorization_url_with(&mock, &params);
        let response = http().get(&url).send().await.unwrap();
        assert_eq!(response.status(), 400, "{redirect_uri:?}");
        assert!(response.headers().get("location").is_none());
        assert!(mock.try_consent(&url, None).await.is_err());
    }
}

#[tokio::test]
async fn a_bad_request_redirects_back_with_the_error_and_state() {
    let mock = vendor("acme_dcr").await;
    let client_id = register(&mock).await;
    let challenge = challenge();
    let base = [
        ("client_id", client_id.as_str()),
        ("redirect_uri", REDIRECT_URI),
        ("state", "mock-state"),
    ];
    let cases: [(&str, &Fields, &str); 4] = [
        (
            "the implicit grant",
            &[
                ("response_type", "token"),
                ("code_challenge", &challenge),
                ("code_challenge_method", "S256"),
            ],
            "unsupported_response_type",
        ),
        ("no response_type", &[], "unsupported_response_type"),
        (
            "no PKCE challenge",
            &[("response_type", "code")],
            "invalid_request",
        ),
        (
            // RFC 7636: plain when no method is named, which this vendor
            // does not advertise.
            "a plain challenge",
            &[("response_type", "code"), ("code_challenge", &challenge)],
            "invalid_request",
        ),
    ];
    for (case, extra, error) in cases {
        let params: Vec<(&str, &str)> = base.iter().chain(extra).copied().collect();
        let url = authorization_url_with(&mock, &params);

        let response = http().get(&url).send().await.unwrap();
        assert_eq!(response.status(), 302, "{case}");
        let location = response.headers()["location"].to_str().unwrap().to_owned();
        assert!(location.starts_with(REDIRECT_URI), "{case}: {location}");
        assert_eq!(query(&location, "error").as_deref(), Some(error), "{case}");
        assert_eq!(query(&location, "state").as_deref(), Some("mock-state"));
        assert_eq!(query(&location, "code"), None);

        // The user never sees a consent screen; the redirect is the same.
        assert_eq!(mock.consent(&url, None).await, location, "{case}");
    }
    assert_eq!(mock.recorded().authorizations, 0);
}

#[tokio::test]
async fn consent_answers_only_this_vendors_authorization_endpoint() {
    let mock = vendor("acme_dcr").await;
    for url in [
        "https://auth.acme-dcr.example/authorize?client_id=x".to_owned(),
        format!("{}/oauth/token/?client_id=x", mock.uri()),
        "not a url".to_owned(),
    ] {
        assert!(mock.try_consent(&url, None).await.is_err(), "{url}");
    }
}

#[tokio::test]
async fn the_vendor_adds_its_own_scopes_to_what_was_asked() {
    let mock = vendor("acme_dcr").await;
    let client_id = register(&mock).await;
    // The user cannot narrow at this vendor: the argument changes nothing.
    let url = authorization_url(&mock, &client_id, "read write");
    let redirect = mock.consent(&url, Some(&["read"])).await;
    let response = exchange(&mock, &client_id, None, &query(&redirect, "code").unwrap()).await;
    let body: Value = response.json().await.unwrap();
    assert_eq!(body["scope"], "read write openid");
}

#[tokio::test]
async fn the_user_narrows_scopes_where_the_vendor_lets_them() {
    let mock = vendor_with_app("acme_static").await;
    let url = authorization_url(&mock, CLIENT_ID, "mail.read mail.send calendar");

    // `files` was never asked for, so granting it adds nothing.
    let redirect = mock.consent(&url, Some(&["mail.read", "files"])).await;
    let code = query(&redirect, "code").unwrap();
    let response = exchange(&mock, CLIENT_ID, Some(crate::support::CLIENT_SECRET), &code).await;
    let body: Value = response.json().await.unwrap();
    assert_eq!(body["scope"], "mail.read openid");

    let everything = mock.consent(&url, None).await;
    let code = query(&everything, "code").unwrap();
    let response = exchange(&mock, CLIENT_ID, Some(crate::support::CLIENT_SECRET), &code).await;
    let body: Value = response.json().await.unwrap();
    assert_eq!(body["scope"], "mail.read mail.send calendar openid");
}

#[tokio::test]
async fn granting_nothing_or_denying_redirects_with_access_denied() {
    let narrowing = vendor_with_app("acme_static").await;
    let url = authorization_url(&narrowing, CLIENT_ID, "mail.read");
    let redirect = narrowing.consent(&url, Some(&[])).await;
    assert_eq!(query(&redirect, "error").as_deref(), Some("access_denied"));
    assert_eq!(query(&redirect, "state").as_deref(), Some("mock-state"));
    assert_eq!(query(&redirect, "code"), None);

    let fixed = vendor("acme_dcr").await;
    let client_id = register(&fixed).await;
    let url = authorization_url(&fixed, &client_id, "read");
    let redirect = fixed.deny(&url).await;
    assert_eq!(query(&redirect, "error").as_deref(), Some("access_denied"));
    assert_eq!(query(&redirect, "state").as_deref(), Some("mock-state"));
    assert_eq!(fixed.recorded().authorizations, 1);
}

#[tokio::test]
async fn requested_scopes_are_recorded_last_first() {
    let mock = vendor("acme_dcr").await;
    let client_id = register(&mock).await;
    code(&mock, &client_id, "read").await;
    // Linear's and Slack's docs separate scopes with commas.
    code(&mock, &client_id, "read,write").await;
    code(&mock, &client_id, "").await;
    assert_eq!(mock.recorded().requested_scopes, ["", "read write", "read"]);
    assert_eq!(mock.recorded().authorizations, 3);
}

#[tokio::test]
async fn a_cimd_vendor_takes_a_metadata_document_url_as_the_client_id() {
    let mock = vendor("acme_cimd").await;

    let code = code(&mock, METADATA_DOCUMENT, "read").await;
    let response = exchange(&mock, METADATA_DOCUMENT, None, &code).await;
    assert_eq!(response.status(), 200);
    // Nothing was registered: the URL is the client.
    assert_eq!(mock.recorded().registrations, 0);

    for client_id in ["mock-opaque-id", "http://connect.example/client.json"] {
        let url = authorization_url(&mock, client_id, "read");
        let error = mock.try_consent(&url, None).await.unwrap_err();
        assert!(error.contains("invalid_client"), "{client_id}: {error}");
    }
    let bad_redirect = authorization_url_with(
        &mock,
        &[
            ("response_type", "code"),
            ("client_id", METADATA_DOCUMENT),
            ("redirect_uri", "http://connect.example/callback"),
        ],
    );
    assert!(mock.try_consent(&bad_redirect, None).await.is_err());
}

#[tokio::test]
async fn only_a_cimd_vendor_takes_a_url_client_id() {
    let mock = vendor("acme_dcr").await;
    let url = authorization_url(&mock, METADATA_DOCUMENT, "read");
    assert!(mock.try_consent(&url, None).await.is_err());
}

#[tokio::test]
async fn an_own_app_vendor_knows_only_the_configured_client() {
    let mock = vendor_with_app("acme_ok").await;
    let redirect = mock
        .consent(&authorization_url(&mock, CLIENT_ID, "chat:write"), None)
        .await;
    assert!(query(&redirect, "code").is_some());

    let unconfigured = vendor("acme_ok").await;
    let url = authorization_url(&unconfigured, CLIENT_ID, "chat:write");
    assert!(unconfigured.try_consent(&url, None).await.is_err());
}

#[tokio::test]
async fn an_api_connector_authorizes_without_pkce() {
    let mock = vendor_with_app("acme_drive").await;
    // Connect's API-connector flow: a confidential client, no challenge.
    let url = authorization_url_with(
        &mock,
        &[
            ("response_type", "code"),
            ("client_id", CLIENT_ID),
            ("redirect_uri", REDIRECT_URI),
            ("scope", "drive"),
            ("state", "mock-state"),
            ("access_type", "offline"),
            ("prompt", "consent"),
        ],
    );
    let redirect = mock.consent(&url, None).await;
    let code = query(&redirect, "code").unwrap();
    let response = crate::support::token(
        &mock,
        &[
            ("grant_type", "authorization_code"),
            ("code", &code),
            ("redirect_uri", REDIRECT_URI),
            ("client_id", CLIENT_ID),
            ("client_secret", crate::support::CLIENT_SECRET),
        ],
    )
    .await;
    assert_eq!(response.status(), 200);
}

#[tokio::test]
async fn dcr_answers_with_the_profiles_grant_types() {
    let mut profile = crate::support::profile("acme_dcr");
    profile.registration.registered_grant_types = Some(vec!["authorization_code".to_owned()]);
    let mock = connect_vendor_mock::MockVendor::start(profile).await;
    let (status, body) = post_registration(
        &mock,
        json!({
            "client_name": "Macro Connect",
            "redirect_uris": [REDIRECT_URI],
            "grant_types": ["authorization_code", "refresh_token"],
            "token_endpoint_auth_method": "none",
        }),
    )
    .await;
    assert_eq!(status, 201);
    assert_eq!(body["grant_types"], json!(["authorization_code"]));
}
