use super::*;
use serde_json::json;
use wiremock::matchers::{body_json, header, method, path, query_param};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

const KEY: &str = "composio-test-key";

fn client(server: &MockServer) -> ComposioClient {
    ComposioClient::new(
        ComposioConfig {
            api_key: KEY.to_owned(),
            api_url: Url::parse(&server.uri()).unwrap(),
        },
        Environment::Develop,
    )
    .unwrap()
}

fn user() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str("macro|owner@example.com").unwrap()
}

const COMPOSIO_USER: &str = "dev:macro|owner@example.com";

fn app() -> ComposioApp {
    ComposioApp {
        app: ConnectorId::parse("notion").unwrap(),
        auth_config_id: ComposioId::parse("ac_notion").unwrap(),
        toolkit: ComposioId::parse("notion").unwrap(),
        name: "Notion".to_owned(),
        icon: integrations_outbound::icons::monogram("Notion"),
    }
}

fn target() -> ProxyTarget {
    ProxyTarget {
        app: ConnectorId::parse("notion").unwrap(),
        account: ComposioId::parse("ca_1").unwrap(),
    }
}

fn request(method: http::Method, url: &str) -> ApiRequest {
    ApiRequest {
        method,
        url: url.to_owned(),
        headers: HeaderMap::new(),
        body: None,
    }
}

fn refusal(error: &Report) -> Option<&SourceRefusal> {
    error.downcast_current_context::<SourceRefusal>()
}

fn account(id: &str, auth_config: &str, status: &str, created_at: &str) -> serde_json::Value {
    json!({
        "id": id,
        "status": status,
        "status_reason": null,
        "toolkit": { "slug": "notion" },
        "auth_config": { "id": auth_config, "auth_scheme": "OAUTH2", "is_composio_managed": true, "is_disabled": false },
        "created_at": created_at,
        "updated_at": created_at,
        "state": {},
        "params": {},
        "is_disabled": false,
    })
}

#[tokio::test]
async fn a_connect_link_is_for_the_users_environment_id_and_the_apps_auth_config() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/v3.1/connected_accounts/link"))
        .and(header("x-api-key", KEY))
        .and(body_json(json!({
            "auth_config_id": "ac_notion",
            "user_id": COMPOSIO_USER,
        })))
        .respond_with(ResponseTemplate::new(201).set_body_json(json!({
            "link_token": "lk_1",
            "redirect_url": "https://connect.composio.dev/link/lk_1",
            "expires_at": "2026-12-09T12:30:00Z",
            "connected_account_id": "ca_new",
        })))
        .expect(1)
        .mount(&server)
        .await;

    let link = client(&server)
        .create_connect_link(&user(), &app())
        .await
        .unwrap();

    assert_eq!(
        link.redirect_url.as_str(),
        "https://connect.composio.dev/link/lk_1"
    );
    assert_eq!(link.expires_at, "2026-12-09T12:30:00Z");
    assert_eq!(
        link.connected_account_id.as_ref().map(ComposioId::as_str),
        Some("ca_new")
    );
}

#[tokio::test]
async fn accounts_are_listed_by_user_and_auth_config_and_kept_to_active_ones() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/v3.1/connected_accounts"))
        .and(header("x-api-key", KEY))
        .and(query_param("user_ids", COMPOSIO_USER))
        .and(query_param("auth_config_ids", "ac_notion"))
        .and(query_param("statuses", "ACTIVE"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "items": [
                account("ca_1", "ac_notion", "ACTIVE", "2026-12-09T10:00:00Z"),
                account("ca_2", "ac_other", "ACTIVE", "2026-12-09T11:00:00Z"),
                account("ca_3", "ac_notion", "INITIATED", "2026-12-09T11:00:00Z"),
            ],
            "next_cursor": null,
            "total_pages": 1,
            "current_page": 1,
            "total_items": 3,
        })))
        .mount(&server)
        .await;

    let listed = client(&server)
        .list_accounts(&user(), &app())
        .await
        .unwrap();

    assert_eq!(
        listed,
        [ListedAccount {
            id: "ca_1".to_owned(),
            auth_config_id: "ac_notion".to_owned(),
            status: AccountStatus::Active,
            created_at: "2026-12-09T10:00:00Z".parse().unwrap(),
        }]
    );
}

#[tokio::test]
async fn statuses_are_every_account_of_the_user() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/v3.1/connected_accounts"))
        .and(query_param("user_ids", COMPOSIO_USER))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "items": [
                account("ca_1", "ac_notion", "ACTIVE", "2026-12-09T10:00:00Z"),
                account("ca_2", "ac_asana", "EXPIRED", "2026-12-09T11:00:00Z"),
            ],
            "next_cursor": null,
        })))
        .mount(&server)
        .await;

    let statuses = client(&server).account_statuses(&user()).await.unwrap();

    assert_eq!(statuses.get("ca_1"), Some(&AccountStatus::Active));
    assert_eq!(statuses.get("ca_2"), Some(&AccountStatus::Expired));
}

/// A user with more accounts than one page (abandoned connect links leave
/// some behind) still has the active one on a later page read.
#[tokio::test]
async fn statuses_are_read_across_every_page() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/v3.1/connected_accounts"))
        .and(query_param("cursor", "page-2"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "items": [account("ca_real", "ac_notion", "ACTIVE", "2026-12-01T10:00:00Z")],
            "next_cursor": null,
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/v3.1/connected_accounts"))
        .and(query_param("user_ids", COMPOSIO_USER))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "items": [account("ca_abandoned", "ac_notion", "EXPIRED", "2026-12-09T10:00:00Z")],
            "next_cursor": "page-2",
        })))
        .with_priority(10)
        .mount(&server)
        .await;

    let statuses = client(&server).account_statuses(&user()).await.unwrap();

    assert_eq!(statuses.get("ca_abandoned"), Some(&AccountStatus::Expired));
    assert_eq!(statuses.get("ca_real"), Some(&AccountStatus::Active));
}

#[tokio::test]
async fn deleting_an_account_composio_no_longer_knows_succeeds() {
    let server = MockServer::start().await;
    Mock::given(method("DELETE"))
        .and(path("/api/v3.1/connected_accounts/ca_gone"))
        .respond_with(ResponseTemplate::new(404))
        .mount(&server)
        .await;
    Mock::given(method("DELETE"))
        .and(path("/api/v3.1/connected_accounts/ca_1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "success": true })))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("DELETE"))
        .and(path("/api/v3.1/connected_accounts/ca_down"))
        .respond_with(ResponseTemplate::new(503))
        .mount(&server)
        .await;

    let client = client(&server);
    client
        .delete_account(&ComposioId::parse("ca_gone").unwrap())
        .await
        .unwrap();
    client
        .delete_account(&ComposioId::parse("ca_1").unwrap())
        .await
        .unwrap();
    assert!(
        client
            .delete_account(&ComposioId::parse("ca_down").unwrap())
            .await
            .is_err()
    );
}

#[tokio::test]
async fn a_tool_session_serves_one_toolkit_through_one_account_with_no_meta_tools() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/v3.1/tool_router/session"))
        .and(header("x-api-key", KEY))
        .and(body_json(json!({
            "user_id": COMPOSIO_USER,
            "toolkits": { "enable": ["notion"] },
            "connected_accounts": { "notion": ["ca_1"] },
            "manage_connections": { "enable": false },
            "workbench": { "enable": false },
            "search": { "enable": false },
            "execute": { "enable_multi_execute": false },
            "preload": { "tools": "all" },
        })))
        .respond_with(ResponseTemplate::new(201).set_body_json(json!({
            "session_id": "trs_1",
            "mcp": { "type": "http", "url": "https://backend.composio.dev/tool_router/trs_1/mcp" },
            "tool_router_tools": [],
            "config": {},
            "config_version": 1,
        })))
        .expect(1)
        .mount(&server)
        .await;

    let session = client(&server)
        .create_tool_session(
            &user(),
            &ComposioId::parse("notion").unwrap(),
            &ComposioId::parse("ca_1").unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(session.session_id, "trs_1");
    assert_eq!(
        session.mcp_url.as_str(),
        "https://backend.composio.dev/tool_router/trs_1/mcp"
    );
}

#[tokio::test]
async fn the_mcp_headers_carry_the_api_key_marked_sensitive() {
    let server = MockServer::start().await;
    let headers = client(&server)
        .mcp_headers(&Url::parse("https://backend.composio.dev/tool_router/trs_1/mcp").unwrap())
        .unwrap();

    let value = headers.get(API_KEY_HEADER).unwrap();
    assert_eq!(value, KEY);
    assert!(value.is_sensitive());
}

/// The API key goes only to an https server on Composio's host (or the
/// configured API host, a double): never to wherever an answer points.
#[tokio::test]
async fn the_api_key_goes_only_to_composios_own_mcp_host() {
    let server = MockServer::start().await;
    let client = client(&server);
    let trusted = |url: &str| client.mcp_headers(&Url::parse(url).unwrap()).is_ok();

    assert!(trusted(
        "https://backend.composio.dev/tool_router/trs_1/mcp"
    ));
    assert!(trusted("https://composio.dev/mcp"));
    assert!(trusted(&format!("{}/mcp", server.uri())));
    assert!(!trusted("http://backend.composio.dev/mcp"));
    assert!(!trusted("https://evil.example/mcp"));
    assert!(!trusted("https://notcomposio.dev/mcp"));
    assert!(!trusted("https://backend.composio.dev.evil.example/mcp"));

    // On Composio's real API host the fallback still takes only https.
    let hosted = ComposioClient::new(
        ComposioConfig {
            api_key: KEY.to_owned(),
            api_url: Url::parse("https://backend.composio.dev").unwrap(),
        },
        Environment::Develop,
    )
    .unwrap();
    let url = Url::parse("http://backend.composio.dev/mcp").unwrap();
    assert!(hosted.mcp_headers(&url).is_err());
}

#[tokio::test]
async fn a_proxied_call_sends_the_path_query_and_headers_and_answers_the_apps_reply() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/v3.1/tools/execute/proxy"))
        .and(header("x-api-key", KEY))
        .and(body_json(json!({
            "endpoint": "https://api.notion.com/v1/search",
            "method": "POST",
            "connected_account_id": "ca_1",
            "body": { "query": "plans" },
            "parameters": [
                { "name": "page_size", "value": "5", "type": "query" },
                { "name": "notion-version", "value": "2022-06-28", "type": "header" },
            ],
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "data": { "results": [] },
            "status": 200,
            "headers": { "content-type": "application/json" },
        })))
        .expect(1)
        .mount(&server)
        .await;

    let mut asked = request(
        http::Method::POST,
        "https://api.notion.com/v1/search?page_size=5",
    );
    asked.headers.insert(
        HeaderName::from_static("notion-version"),
        HeaderValue::from_static("2022-06-28"),
    );
    asked.body = Some(json!({ "query": "plans" }));

    let response = client(&server).proxy(&target(), asked).await.unwrap();

    assert_eq!(response.status, StatusCode::OK);
    assert_eq!(response.body, r#"{"results":[]}"#);
    assert_eq!(
        response.headers.get("content-type").unwrap(),
        "application/json"
    );
}

#[tokio::test]
async fn the_apps_own_error_is_a_response_and_text_bodies_stay_text() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/v3.1/tools/execute/proxy"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "data": "not found",
            "status": 404,
            "headers": {},
        })))
        .mount(&server)
        .await;

    let response = client(&server)
        .proxy(
            &target(),
            request(http::Method::GET, "https://api.notion.com/v1/pages/x"),
        )
        .await
        .unwrap();

    assert_eq!(response.status, StatusCode::NOT_FOUND);
    assert_eq!(response.body, "not found");
}

/// Only an https URL with a host and no credentials goes to the proxy;
/// Composio keeps each call to its toolkit's own host.
#[tokio::test]
async fn nothing_but_plain_https_is_sent() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(500))
        .expect(0)
        .mount(&server)
        .await;
    let client = client(&server);
    // A URL carrying credentials, built so no address-like literal is in it.
    let with_credentials = format!("https://{}@api.notion.com/v1/search", "someone");

    for url in [
        "http://api.notion.com/v1/search",
        "file:///etc/passwd",
        with_credentials.as_str(),
    ] {
        let error = client
            .proxy(&target(), request(http::Method::GET, url))
            .await
            .unwrap_err();
        assert!(
            matches!(refusal(&error), Some(SourceRefusal::Unsupported(_))),
            "{url}"
        );
    }
}

#[tokio::test]
async fn callers_may_not_set_authorization() {
    let server = MockServer::start().await;
    let mut asked = request(http::Method::GET, "https://api.notion.com/v1/users");
    asked.headers.insert(
        header::AUTHORIZATION,
        HeaderValue::from_static("Bearer stolen"),
    );

    assert!(client(&server).proxy(&target(), asked).await.is_err());
}

/// Composio refusing the call is reauth when the account is no longer
/// active, and a plain error while it still is.
#[tokio::test]
async fn composios_refusal_needs_reauth_only_for_an_inactive_account() {
    for (status, reauth) in [("EXPIRED", true), ("ACTIVE", false)] {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/api/v3.1/tools/execute/proxy"))
            .respond_with(ResponseTemplate::new(422).set_body_json(json!({
                "error": { "message": "Invalid state of the connected account", "code": 1, "slug": "x", "status": 422 }
            })))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/api/v3.1/connected_accounts/ca_1"))
            .respond_with(ResponseTemplate::new(200).set_body_json(account(
                "ca_1",
                "ac_notion",
                status,
                "2026-12-09T10:00:00Z",
            )))
            .mount(&server)
            .await;

        let error = client(&server)
            .proxy(
                &target(),
                request(http::Method::GET, "https://api.notion.com/v1/users"),
            )
            .await
            .unwrap_err();

        assert_eq!(
            matches!(refusal(&error), Some(SourceRefusal::NeedsReauth(_))),
            reauth,
            "{status}"
        );
    }
}

#[tokio::test]
async fn a_deleted_account_needs_reauth() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/v3.1/tools/execute/proxy"))
        .respond_with(ResponseTemplate::new(404))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/v3.1/connected_accounts/ca_1"))
        .respond_with(ResponseTemplate::new(404))
        .mount(&server)
        .await;

    let error = client(&server)
        .proxy(
            &target(),
            request(http::Method::GET, "https://api.notion.com/v1/users"),
        )
        .await
        .unwrap_err();

    assert!(matches!(
        refusal(&error),
        Some(SourceRefusal::NeedsReauth(_))
    ));
}

/// An error names only Composio's status, never its body, which can quote
/// the request.
#[tokio::test]
async fn errors_never_quote_composios_body() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/v3.1/connected_accounts/link"))
        .respond_with(
            ResponseTemplate::new(400).set_body_string("user macro|owner@example.com is invalid"),
        )
        .mount(&server)
        .await;

    let error = client(&server)
        .create_connect_link(&user(), &app())
        .await
        .unwrap_err();

    assert!(!format!("{error:?}").contains("owner@example.com"));
}

#[tokio::test]
async fn ending_a_tool_session_deletes_it_with_the_key() {
    let server = MockServer::start().await;
    Mock::given(method("DELETE"))
        .respond_with(ResponseTemplate::new(200))
        .mount(&server)
        .await;

    client(&server).delete_tool_session("trs_1").await;

    let received: Vec<Request> = server.received_requests().await.unwrap();
    assert_eq!(received.len(), 1);
    assert_eq!(
        received[0].url.path(),
        "/api/v3.1/tool_router/session/trs_1"
    );
    assert_eq!(received[0].headers.get("x-api-key").unwrap(), KEY);
}

/// Composio being down or pacing Macro is an error, without a second call
/// asking about the account.
#[tokio::test]
async fn a_composio_outage_is_an_error_without_reading_the_account() {
    for status in [503, 429] {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/api/v3.1/tools/execute/proxy"))
            .respond_with(ResponseTemplate::new(status))
            .expect(1)
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(200))
            .expect(0)
            .mount(&server)
            .await;

        let error = client(&server)
            .proxy(
                &target(),
                request(http::Method::GET, "https://api.notion.com/v1/users"),
            )
            .await
            .unwrap_err();

        assert!(refusal(&error).is_none(), "{status}");
    }
}

#[tokio::test]
async fn auth_configs_are_the_enabled_ones_across_every_page() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/v3.1/auth_configs"))
        .and(header("x-api-key", KEY))
        .and(query_param("cursor", "page-2"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "items": [
                { "id": "ac_asana", "status": "ENABLED", "toolkit": { "slug": "asana", "logo": "https://logos.composio.dev/api/asana" }, "name": "asana" },
            ],
            "next_cursor": null,
            "total_pages": 2,
            "current_page": 2,
            "total_items": 3,
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/v3.1/auth_configs"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "items": [
                { "id": "ac_notion", "status": "ENABLED", "toolkit": { "slug": "notion", "logo": "http://insecure.example/notion.png" } },
                { "id": "ac_off", "status": "DISABLED", "toolkit": { "slug": "gmail" } },
                { "id": "ac/bad", "status": "ENABLED", "toolkit": { "slug": "slack" } },
            ],
            "next_cursor": "page-2",
        })))
        .with_priority(10)
        .mount(&server)
        .await;

    let configs = client(&server).list_auth_configs().await.unwrap();

    let listed: Vec<_> = configs
        .iter()
        .map(|config| {
            (
                config.id.as_str(),
                config.toolkit.as_str(),
                config.logo.as_deref(),
            )
        })
        .collect();
    assert_eq!(
        listed,
        [
            ("ac_notion", "notion", None),
            (
                "ac_asana",
                "asana",
                Some("https://logos.composio.dev/api/asana")
            )
        ]
    );
}

#[tokio::test]
async fn an_unreadable_auth_config_list_is_an_error() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/v3.1/auth_configs"))
        .respond_with(ResponseTemplate::new(503))
        .mount(&server)
        .await;

    assert!(client(&server).list_auth_configs().await.is_err());
}

fn proxied(server: &MockServer, data: String) -> impl std::future::Future<Output = ()> + '_ {
    Mock::given(method("POST"))
        .and(path("/api/v3.1/tools/execute/proxy"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "data": data,
            "status": 200,
            "headers": {},
        })))
        .mount(server)
}

/// An answer over the shared limit is an error, as Nango's is; one under
/// it still parses.
#[tokio::test]
async fn a_proxied_answer_over_the_limit_is_an_error() {
    let limit = usize::try_from(API_BODY_LIMIT).unwrap();
    let over = MockServer::start().await;
    proxied(&over, "x".repeat(limit)).await;
    let under = MockServer::start().await;
    proxied(&under, "x".repeat(limit - 64)).await;
    let asked = || request(http::Method::GET, "https://api.notion.com/v1/users");

    let error = client(&over).proxy(&target(), asked()).await.unwrap_err();
    assert!(
        error
            .to_string()
            .contains(&format!("over {API_BODY_LIMIT} bytes")),
        "{error}"
    );

    let response = client(&under).proxy(&target(), asked()).await.unwrap();
    assert_eq!(response.body.len(), limit - 64);
}
