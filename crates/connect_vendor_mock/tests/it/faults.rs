//! Faults a test switches on, each for a number of matching requests.

use connect_vendor_mock::Fault;
use serde_json::{Value, json};

use crate::support::{
    CLIENT_ID, CLIENT_SECRET, authorization_url, code, connect, connect_registered, exchange, http,
    mcp, refresh, register, str_field, vendor, vendor_with_app,
};

#[tokio::test]
async fn token_error_answers_the_recorded_error_for_that_many_requests() {
    let mock = vendor("acme_dcr").await;
    let (client_id, first) = connect_registered(&mock, "read").await;
    let refresh_token = str_field(&first, "refresh_token");

    mock.fault(Fault::TokenError("invalid_grant".to_owned()), 2);
    for _ in 0..2 {
        let response = refresh(&mock, &client_id, None, refresh_token).await;
        assert_eq!(response.status(), 400);
        let body: Value = response.json().await.unwrap();
        assert_eq!(
            body,
            json!({"error": "invalid_grant", "error_description": "Acme says the grant is invalid"})
        );
    }
    // The fault never reached the grant: the same token refreshes now.
    let response = refresh(&mock, &client_id, None, refresh_token).await;
    assert_eq!(response.status(), 200);
    let recorded = mock.recorded();
    assert_eq!(recorded.refreshes, 1);
    assert_eq!(
        recorded.token_requests.len(),
        4,
        "faulted requests are recorded"
    );
}

#[tokio::test]
async fn token_error_takes_the_vendors_error_style_for_an_unrecorded_code() {
    let rfc = vendor("acme_dcr").await;
    rfc.fault(Fault::TokenError("server_error".to_owned()), 1);
    let response = refresh(&rfc, "mock-client", None, "mock-rt").await;
    assert_eq!(response.status(), 500);
    let body: Value = response.json().await.unwrap();
    assert_eq!(body["error"], "server_error");

    // A vendor's own code, which only a fault can ask for.
    let ok_false = vendor("acme_ok").await;
    ok_false.fault(Fault::TokenError("bad_client_secret".to_owned()), 1);
    ok_false.fault(Fault::TokenError("temporarily_unavailable".to_owned()), 1);
    let response = refresh(&ok_false, CLIENT_ID, Some(CLIENT_SECRET), "mock-rt").await;
    assert_eq!(response.status(), 200);
    let body: Value = response.json().await.unwrap();
    assert_eq!(body, json!({"ok": false, "error": "bad_client_secret"}));
    // Faults are taken in the order they were switched on.
    let body: Value = refresh(&ok_false, CLIENT_ID, Some(CLIENT_SECRET), "mock-rt")
        .await
        .json()
        .await
        .unwrap();
    assert_eq!(
        body,
        json!({"ok": false, "error": "temporarily_unavailable"})
    );
}

#[tokio::test]
async fn token_unavailable_answers_5xx_then_recovers() {
    let mock = vendor("acme_dcr").await;
    let (client_id, first) = connect_registered(&mock, "read").await;

    mock.fault(Fault::TokenUnavailable(503), 1);
    let response = refresh(&mock, &client_id, None, str_field(&first, "refresh_token")).await;
    assert_eq!(response.status(), 503);
    assert!(
        response.json::<Value>().await.is_err(),
        "not an OAuth error body"
    );

    let response = refresh(&mock, &client_id, None, str_field(&first, "refresh_token")).await;
    assert_eq!(response.status(), 200);
}

#[tokio::test]
async fn raw_token_response_is_sent_as_given() {
    let mock = vendor("acme_dcr").await;
    let client_id = register(&mock).await;
    let code = code(&mock, &client_id, "read").await;

    mock.fault(
        Fault::RawTokenResponse {
            status: 200,
            content_type: "application/json".to_owned(),
            body: b"{\"access_token\": 7, \xff".to_vec(),
        },
        1,
    );
    let response = exchange(&mock, &client_id, None, &code).await;
    assert_eq!(response.status(), 200);
    assert_eq!(response.headers()["content-type"], "application/json");
    assert_eq!(
        response.bytes().await.unwrap().as_ref(),
        b"{\"access_token\": 7, \xff"
    );

    // The code was not spent on the fault.
    assert_eq!(exchange(&mock, &client_id, None, &code).await.status(), 200);
}

#[tokio::test]
async fn forget_clients_makes_token_and_authorize_answer_invalid_client() {
    let mock = vendor("acme_dcr").await;
    let (client_id, first) = connect_registered(&mock, "read").await;
    let url = authorization_url(&mock, &client_id, "read");

    mock.fault(Fault::ForgetClients, 1);
    let response = refresh(&mock, &client_id, None, str_field(&first, "refresh_token")).await;
    assert_eq!(response.status(), 401);
    let body: Value = response.json().await.unwrap();
    assert_eq!(body["error"], "invalid_client");

    // Connect's check of a client it holds: an error page that says so.
    let page = http().get(&url).send().await.unwrap();
    assert_eq!(page.status(), 400);
    assert!(page.text().await.unwrap().contains("invalid_client"));
    assert!(mock.try_consent(&url, None).await.is_err());

    // Registering again works, and the fault is spent.
    let (again, _) = connect_registered(&mock, "read").await;
    assert_ne!(again, client_id);
    assert_eq!(mock.recorded().registrations, 2);
}

#[tokio::test]
async fn forget_clients_is_taken_by_an_authorization_request_too() {
    let mock = vendor("acme_dcr").await;
    let client_id = register(&mock).await;
    mock.fault(Fault::ForgetClients, 1);
    let url = authorization_url(&mock, &client_id, "read");
    let error = mock.try_consent(&url, None).await.unwrap_err();
    assert!(error.contains("invalid_client"), "{error}");
}

#[tokio::test]
async fn forget_clients_leaves_the_vendor_side_app() {
    let mock = vendor_with_app("acme_static").await;
    let first = connect(&mock, "mail").await;
    mock.fault(Fault::ForgetClients, 1);
    let response = refresh(
        &mock,
        CLIENT_ID,
        Some(CLIENT_SECRET),
        str_field(&first, "refresh_token"),
    )
    .await;
    assert_eq!(response.status(), 200);
}

#[tokio::test]
async fn revoke_all_ends_every_grant() {
    let mock = vendor("acme_dcr").await;
    let (client_id, first) = connect_registered(&mock, "read").await;
    let (other_client, other) = connect_registered(&mock, "write").await;

    mock.fault(Fault::RevokeAll, 1);
    let call = mcp(
        &mock,
        Some(str_field(&first, "access_token")),
        "tools/list",
        json!({}),
    )
    .await;
    assert_eq!(call.status(), 401);
    for (client, tokens) in [(&client_id, &first), (&other_client, &other)] {
        let response = refresh(&mock, client, None, str_field(tokens, "refresh_token")).await;
        assert_eq!(response.status(), 400);
        let body: Value = response.json().await.unwrap();
        assert_eq!(body["error"], "invalid_grant");
    }

    // The user can connect again.
    let code = code(&mock, &client_id, "read").await;
    assert_eq!(exchange(&mock, &client_id, None, &code).await.status(), 200);
}

#[tokio::test]
async fn revoke_all_is_taken_by_a_token_request_too() {
    let mock = vendor("acme_dcr").await;
    let (client_id, first) = connect_registered(&mock, "read").await;
    mock.fault(Fault::RevokeAll, 1);
    let response = refresh(&mock, &client_id, None, str_field(&first, "refresh_token")).await;
    assert_eq!(response.status(), 400);
}

#[tokio::test]
async fn rate_limit_now_answers_the_vendors_limit_response() {
    let mock = vendor("acme_dcr").await;
    let (_, first) = connect_registered(&mock, "read").await;
    let access_token = str_field(&first, "access_token");

    mock.fault(Fault::RateLimitNow, 2);
    for _ in 0..2 {
        let response = mcp(&mock, Some(access_token), "tools/list", json!({})).await;
        assert_eq!(response.status(), 429);
        assert_eq!(response.headers()["retry-after"], "60");
        let body: Value = response.json().await.unwrap();
        assert_eq!(body, json!({"errors": [{"code": "RATELIMITED"}]}));
    }
    let response = mcp(&mock, Some(access_token), "tools/list", json!({})).await;
    assert_eq!(response.status(), 200);
    let recorded = mock.recorded();
    assert_eq!(recorded.rate_limited, 2);
    assert_eq!(recorded.api_calls, 1);
}

#[tokio::test]
async fn rate_limit_now_is_a_bare_429_for_a_vendor_without_a_recorded_limit() {
    let mock = vendor_with_app("acme_form").await;
    let first = connect(&mock, "repo").await;
    mock.fault(Fault::RateLimitNow, 1);
    let response = mcp(
        &mock,
        Some(str_field(&first, "access_token")),
        "ping",
        json!({}),
    )
    .await;
    assert_eq!(response.status(), 429);
    assert_eq!(mock.recorded().rate_limited, 1);
}

#[tokio::test]
async fn a_fault_for_no_requests_does_nothing() {
    let mock = vendor("acme_dcr").await;
    let (client_id, first) = connect_registered(&mock, "read").await;
    mock.fault(Fault::TokenUnavailable(503), 0);
    let response = refresh(&mock, &client_id, None, str_field(&first, "refresh_token")).await;
    assert_eq!(response.status(), 200);
}
