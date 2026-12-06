//! The MCP endpoint behind a bearer token, and its rate limit.

use std::time::Duration;

use serde_json::{Value, json};

use crate::support::{
    CLIENT_ID, CLIENT_SECRET, connect, connect_registered, http, mcp, refresh, str_field, vendor,
    vendor_with_app,
};

async fn result(response: reqwest::Response) -> Value {
    assert_eq!(response.status(), 200);
    assert_eq!(response.headers()["content-type"], "application/json");
    let body: Value = response.json().await.unwrap();
    assert_eq!(body["jsonrpc"], "2.0");
    assert_eq!(body["id"], 1);
    assert!(body.get("error").is_none(), "{body}");
    body["result"].clone()
}

#[tokio::test]
async fn initialize_lists_and_calls_two_read_only_tools() {
    let mock = vendor_with_app("acme_form").await;
    let tokens = connect(&mock, "repo").await;
    let access_token = str_field(&tokens, "access_token");
    let token = Some(access_token);

    let initialized = result(
        mcp(
            &mock,
            token,
            "initialize",
            json!({
                "protocolVersion": "2025-03-26",
                "capabilities": {},
                "clientInfo": {"name": "connect", "version": "0"},
            }),
        )
        .await,
    )
    .await;
    assert_eq!(initialized["protocolVersion"], "2025-03-26");
    assert_eq!(initialized["serverInfo"]["name"], "mock-acme_form");
    assert!(initialized["capabilities"]["tools"].is_object());

    // A notification is accepted and never answered.
    let notified = http()
        .post(mock.mcp_url())
        .bearer_auth(access_token)
        .json(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}))
        .send()
        .await
        .unwrap();
    assert_eq!(notified.status(), 202);
    assert!(notified.bytes().await.unwrap().is_empty());

    let listed = result(mcp(&mock, token, "tools/list", json!({})).await).await;
    let tools = listed["tools"].as_array().unwrap();
    let names: Vec<&str> = tools.iter().map(|tool| str_field(tool, "name")).collect();
    assert_eq!(names, ["mock_search", "mock_get_record"]);
    for tool in tools {
        assert_eq!(tool["annotations"]["readOnlyHint"], true);
        assert_eq!(tool["inputSchema"]["type"], "object");
    }

    let called = result(
        mcp(
            &mock,
            token,
            "tools/call",
            json!({"name": "mock_search", "arguments": {"query": "launch plan"}}),
        )
        .await,
    )
    .await;
    assert_eq!(called["isError"], false);
    assert_eq!(called["content"][0]["type"], "text");
    let text = str_field(&called["content"][0], "text");
    assert!(
        text.contains("launch plan") && text.contains("acme_form"),
        "{text}"
    );

    let fetched = result(
        mcp(
            &mock,
            token,
            "tools/call",
            json!({"name": "mock_get_record", "arguments": {"id": "mock-record-1"}}),
        )
        .await,
    )
    .await;
    assert!(str_field(&fetched["content"][0], "text").contains("mock-record-1"));

    assert_eq!(mock.recorded().api_calls, 5);
}

#[tokio::test]
async fn an_unknown_protocol_version_gets_the_mocks_own() {
    let mock = vendor_with_app("acme_form").await;
    let tokens = connect(&mock, "repo").await;
    let initialized = result(
        mcp(
            &mock,
            Some(str_field(&tokens, "access_token")),
            "initialize",
            json!({"protocolVersion": "1999-01-01"}),
        )
        .await,
    )
    .await;
    assert_eq!(initialized["protocolVersion"], "2025-06-18");
}

#[tokio::test]
async fn bad_messages_get_json_rpc_errors() {
    let mock = vendor_with_app("acme_form").await;
    let tokens = connect(&mock, "repo").await;
    let token = str_field(&tokens, "access_token");

    let unknown_method: Value = mcp(&mock, Some(token), "resources/list", json!({}))
        .await
        .json()
        .await
        .unwrap();
    assert_eq!(unknown_method["error"]["code"], -32601);
    assert_eq!(unknown_method["id"], 1);

    let unknown_tool: Value = mcp(
        &mock,
        Some(token),
        "tools/call",
        json!({"name": "mock_delete"}),
    )
    .await
    .json()
    .await
    .unwrap();
    assert_eq!(unknown_tool["error"]["code"], -32602);

    let not_json = http()
        .post(mock.mcp_url())
        .bearer_auth(token)
        .body("{not json")
        .send()
        .await
        .unwrap();
    assert_eq!(not_json.status(), 400);
    let body: Value = not_json.json().await.unwrap();
    assert_eq!(body["error"]["code"], -32700);

    let no_method = http()
        .post(mock.mcp_url())
        .bearer_auth(token)
        .json(&json!({"jsonrpc": "2.0", "id": 5}))
        .send()
        .await
        .unwrap();
    assert_eq!(no_method.status(), 400);
    let body: Value = no_method.json().await.unwrap();
    assert_eq!(body["error"]["code"], -32600);

    // No stream to open and no session to end.
    for request in [http().get(mock.mcp_url()), http().delete(mock.mcp_url())] {
        let response = request.bearer_auth(token).send().await.unwrap();
        assert_eq!(response.status(), 405);
        assert_eq!(response.headers()["allow"], "POST");
    }
}

#[tokio::test]
async fn a_token_that_does_not_work_gets_the_profiles_expired_token_response() {
    let mock = vendor("acme_dcr").await;
    let (_, tokens) = connect_registered(&mock, "read").await;
    let expected = format!(
        "Bearer error=\"invalid_token\", resource_metadata=\"{}/.well-known/oauth-protected-resource/v1/mcp\"",
        mock.uri()
    );

    mock.advance(Duration::from_secs(3600));
    for token in [str_field(&tokens, "access_token"), "mock-at-never-issued"] {
        let response = mcp(&mock, Some(token), "tools/list", json!({})).await;
        assert_eq!(response.status(), 401);
        // The profile's challenge, with the vendor's URL on the mock.
        assert_eq!(response.headers()["www-authenticate"], expected.as_str());
        let body: Value = response.json().await.unwrap();
        assert_eq!(body, json!({"error": "invalid_token"}));
    }
    // A refresh token is not an access token.
    let response = mcp(
        &mock,
        Some(str_field(&tokens, "refresh_token")),
        "ping",
        json!({}),
    )
    .await;
    assert_eq!(response.status(), 401);
    assert_eq!(mock.recorded().api_calls, 0);
}

#[tokio::test]
async fn an_expired_token_response_can_be_a_200() {
    // Slack's Web API style, as its fixture profile has it.
    let mock = vendor_with_app("acme_ok").await;
    let tokens = connect(&mock, "chat:write").await;
    mock.advance(Duration::from_secs(43200));
    let response = mcp(
        &mock,
        Some(str_field(&tokens, "access_token")),
        "ping",
        json!({}),
    )
    .await;
    assert_eq!(response.status(), 200);
    assert!(response.headers().get("www-authenticate").is_none());
    let body: Value = response.json().await.unwrap();
    assert_eq!(body, json!({"ok": false, "error": "token_expired"}));
}

#[tokio::test]
async fn a_vendor_that_challenges_on_tools_call_still_rejects_a_dead_token_everywhere() {
    let mock = vendor_with_app("acme_static").await;
    let tokens = connect(&mock, "mail").await;
    let token = str_field(&tokens, "access_token");
    assert_eq!(
        mcp(
            &mock,
            Some(token),
            "tools/call",
            json!({"name": "mock_search"})
        )
        .await
        .status(),
        200
    );

    mock.advance(Duration::from_secs(3599));
    for method in ["initialize", "tools/list", "tools/call"] {
        let response = mcp(&mock, Some(token), method, json!({})).await;
        assert_eq!(response.status(), 401, "{method}");
    }
    let refreshed: Value = refresh(
        &mock,
        CLIENT_ID,
        Some(CLIENT_SECRET),
        str_field(&tokens, "refresh_token"),
    )
    .await
    .json()
    .await
    .unwrap();
    let response = mcp(
        &mock,
        Some(str_field(&refreshed, "access_token")),
        "tools/call",
        json!({"name": "mock_search"}),
    )
    .await;
    assert_eq!(response.status(), 200);
}

#[tokio::test]
async fn the_rate_limit_is_a_window_per_token() {
    let mock = vendor("acme_dcr").await;
    let (client_id, tokens) = connect_registered(&mock, "read").await;
    let token = Some(str_field(&tokens, "access_token"));

    for _ in 0..3 {
        assert_eq!(mcp(&mock, token, "ping", json!({})).await.status(), 200);
    }
    let limited = mcp(&mock, token, "ping", json!({})).await;
    assert_eq!(limited.status(), 429);
    assert_eq!(limited.headers()["retry-after"], "60");
    assert_eq!(limited.headers()["x-ratelimit-limit"], "3");
    let body: Value = limited.json().await.unwrap();
    assert_eq!(body, json!({"errors": [{"code": "RATELIMITED"}]}));

    // `{seconds}` is what is left of the window, rounded up.
    mock.advance(Duration::from_millis(20_500));
    let limited = mcp(&mock, token, "ping", json!({})).await;
    assert_eq!(limited.headers()["retry-after"], "40");

    // Another token of the same grant has a window of its own.
    let refreshed: Value = refresh(&mock, &client_id, None, str_field(&tokens, "refresh_token"))
        .await
        .json()
        .await
        .unwrap();
    let other = Some(str_field(&refreshed, "access_token"));
    assert_eq!(mcp(&mock, other, "ping", json!({})).await.status(), 200);

    // Waiting as long as the header said lets the first token back in.
    mock.advance(Duration::from_millis(39_500));
    for _ in 0..3 {
        assert_eq!(mcp(&mock, token, "ping", json!({})).await.status(), 200);
    }
    assert_eq!(mcp(&mock, token, "ping", json!({})).await.status(), 429);

    let recorded = mock.recorded();
    assert_eq!(recorded.api_calls, 7);
    assert_eq!(recorded.rate_limited, 3);
}

#[tokio::test]
async fn a_vendor_without_a_recorded_limit_is_never_limited() {
    let mock = vendor_with_app("acme_form").await;
    let tokens = connect(&mock, "repo").await;
    for _ in 0..25 {
        let response = mcp(
            &mock,
            Some(str_field(&tokens, "access_token")),
            "ping",
            json!({}),
        )
        .await;
        assert_eq!(response.status(), 200);
    }
    assert_eq!(mock.recorded().rate_limited, 0);
    assert_eq!(mock.recorded().api_calls, 25);
}

#[tokio::test]
async fn a_recorded_body_that_is_a_bare_string_is_sent_as_text() {
    let mock = vendor("acme_cimd").await;
    let response = mcp(&mock, Some("mock-at-never-issued"), "ping", json!({})).await;
    assert_eq!(response.status(), 401);
    assert_eq!(
        response.headers()["content-type"],
        "text/plain; charset=utf-8"
    );
    assert_eq!(response.text().await.unwrap(), "invalid token");
}

#[tokio::test]
async fn a_test_that_is_not_about_the_limit_can_lift_it() {
    let mock = vendor("acme_dcr").await.without_rate_limit();
    let (_, tokens) = connect_registered(&mock, "read").await;
    let token = Some(str_field(&tokens, "access_token"));
    for _ in 0..10 {
        assert_eq!(mcp(&mock, token, "ping", json!({})).await.status(), 200);
    }
    // The fault still shows the vendor's limit response.
    mock.fault(connect_vendor_mock::Fault::RateLimitNow, 1);
    let limited = mcp(&mock, token, "ping", json!({})).await;
    assert_eq!(limited.status(), 429);
    assert_eq!(limited.headers()["retry-after"], "60");
}
