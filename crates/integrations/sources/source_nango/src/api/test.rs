use super::*;
use integrations_outbound::guarded_http::AddressPolicy;
use serde_json::json;
use wiremock::matchers::{body_json, header, method, path, query_param};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

const KEY: &str = "nango-test-key";

fn client(server: &MockServer) -> NangoClient {
    NangoClient::new(
        NangoConfig {
            secret_key: KEY.to_owned(),
            api_url: Url::parse(&server.uri()).unwrap(),
        },
        Environment::Develop,
        VendorRedirects::new(AddressPolicy::AnyAddress).unwrap(),
    )
    .unwrap()
}

fn user() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str("macro|owner@example.com").unwrap()
}

fn app(slug: &str, key: &str, api_base: &str) -> NangoApp {
    NangoApp {
        app: ConnectorId::parse(slug).unwrap(),
        integration_key: IntegrationKey::parse(key).unwrap(),
        api_base: Url::parse(api_base).unwrap(),
        name: slug.to_owned(),
        icon: integrations_outbound::icons::monogram(slug),
    }
}

fn target(slug: &str, api_base: &str) -> ProxyTarget {
    ProxyTarget {
        app: ConnectorId::parse(slug).unwrap(),
        integration_key: IntegrationKey::parse(slug).unwrap(),
        connection_id: NangoConnectionId::parse("conn-1").unwrap(),
        api_base: Url::parse(api_base).unwrap(),
    }
}

fn get(url: &str) -> ApiRequest {
    ApiRequest {
        method: http::Method::GET,
        url: url.to_owned(),
        headers: HeaderMap::new(),
        body: None,
    }
}

fn refusal(error: &Report) -> Option<&SourceRefusal> {
    error.downcast_current_context::<SourceRefusal>()
}

#[tokio::test]
async fn a_connect_session_is_tagged_with_the_user_and_app_and_limited_to_its_integration() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/connect/sessions"))
        .and(header("authorization", format!("Bearer {KEY}").as_str()))
        .and(body_json(json!({
            "tags": {
                "end_user_id": "macro|owner@example.com",
                "macro_app": "microsoft_teams",
                "macro_env": "dev",
            },
            "allowed_integrations": ["microsoft-teams"],
        })))
        .respond_with(ResponseTemplate::new(201).set_body_json(json!({
            "data": {
                "token": "nc_1",
                "expires_at": "2026-12-08T12:30:00Z",
                "connect_link": "https://connect.nango.dev/?session_token=nc_1",
            }
        })))
        .expect(1)
        .mount(&server)
        .await;

    let session = client(&server)
        .create_connect_session(
            &user(),
            &app(
                "microsoft_teams",
                "microsoft-teams",
                "https://graph.microsoft.com",
            ),
        )
        .await
        .unwrap();

    assert_eq!(session.token, "nc_1");
    assert_eq!(session.expires_at, "2026-12-08T12:30:00Z");
    assert_eq!(
        session.connect_link.as_str(),
        "https://connect.nango.dev/?session_token=nc_1"
    );
}

#[tokio::test]
async fn connections_are_listed_by_tag_and_kept_to_the_apps_integration() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/connections"))
        .and(query_param("tags[end_user_id]", "macro|owner@example.com"))
        .and(query_param("tags[macro_app]", "hubspot"))
        .and(query_param("tags[macro_env]", "dev"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "connections": [
                { "id": 1, "connection_id": "c1", "provider": "hubspot", "provider_config_key": "hubspot",
                  "created": "2026-12-08T10:00:00.000Z", "metadata": null, "tags": {}, "errors": [] },
                { "id": 2, "connection_id": "c2", "provider": "hubspot", "provider_config_key": "other-hubspot",
                  "created": "2026-12-08T11:00:00.000Z", "metadata": null, "tags": {}, "errors": [] },
            ]
        })))
        .mount(&server)
        .await;

    let listed = client(&server)
        .list_connections(
            &user(),
            &app("hubspot", "hubspot", "https://api.hubapi.com"),
        )
        .await
        .unwrap();

    let ids: Vec<_> = listed
        .iter()
        .map(|listed| listed.connection_id.as_str())
        .collect();
    assert_eq!(ids, ["c1"]);
}

#[tokio::test]
async fn deleting_a_connection_names_its_integration_and_a_missing_one_is_deleted() {
    let server = MockServer::start().await;
    Mock::given(method("DELETE"))
        .and(path("/connections/c1"))
        .and(query_param("provider_config_key", "slack"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "success": true })))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("DELETE"))
        .and(path("/connections/gone"))
        .respond_with(ResponseTemplate::new(404))
        .mount(&server)
        .await;
    let nango = client(&server);
    let key = IntegrationKey::parse("slack").unwrap();

    nango
        .delete_connection(&key, &NangoConnectionId::parse("c1").unwrap())
        .await
        .unwrap();
    nango
        .delete_connection(&key, &NangoConnectionId::parse("gone").unwrap())
        .await
        .unwrap();
}

fn session_answer() -> ResponseTemplate {
    ResponseTemplate::new(201).set_body_json(json!({
        "data": {
            "session_id": "s1",
            "session_token": "nango_agent_session_1",
            "mcp_url": "https://api.nango.dev/session/s1/mcp",
            "expires_at": "2026-12-09T10:00:00.000Z",
            "toolset": {},
            "meta_tools": {},
        }
    }))
}

#[tokio::test]
async fn an_agent_session_pins_the_apps_tools_with_the_meta_tools_off() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/sessions"))
        .and(body_json(json!({
            "tenant": { "connections": { "pinned": [
                { "integration_id": "slack", "connection_id": "conn-1" },
            ] } },
            "toolset": { "slack": "*" },
            "pinned_tools": { "slack": ["post-message", "list-channels"] },
            "meta_tools": { "nango_tool_search": false, "nango_execute": false, "nango_proxy": false },
            "expires_in": "1d",
        })))
        .respond_with(session_answer())
        .expect(1)
        .mount(&server)
        .await;

    let session = client(&server)
        .create_agent_session(
            &IntegrationKey::parse("slack").unwrap(),
            &NangoConnectionId::parse("conn-1").unwrap(),
            &["post-message", "list-channels"],
        )
        .await
        .unwrap();

    assert_eq!(session.session_id, "s1");
    assert_eq!(session.session_token, "nango_agent_session_1");
    assert_eq!(
        session.mcp_url.as_str(),
        "https://api.nango.dev/session/s1/mcp"
    );
}

#[tokio::test]
async fn a_refused_pin_degrades_to_the_meta_tools() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/sessions"))
        .and(|request: &Request| {
            serde_json::from_slice::<serde_json::Value>(&request.body)
                .is_ok_and(|body| body.get("pinned_tools").is_some())
        })
        .respond_with(
            ResponseTemplate::new(400)
                .set_body_json(json!({ "error": { "code": "unknown_tool", "message": "x" } })),
        )
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/sessions"))
        .and(|request: &Request| {
            serde_json::from_slice::<serde_json::Value>(&request.body).is_ok_and(|body| {
                body.get("pinned_tools").is_none()
                    && body["meta_tools"]
                        == json!({ "nango_tool_search": true, "nango_execute": true, "nango_proxy": false })
            })
        })
        .respond_with(session_answer())
        .expect(1)
        .mount(&server)
        .await;

    let session = client(&server)
        .create_agent_session(
            &IntegrationKey::parse("slack").unwrap(),
            &NangoConnectionId::parse("conn-1").unwrap(),
            &["renamed-tool"],
        )
        .await
        .unwrap();

    assert_eq!(session.session_id, "s1");
}

/// The app's URL under its API base becomes the proxy path, its query kept,
/// with the integration and connection named and the caller's headers
/// forwarded under Nango's prefix.
#[tokio::test]
async fn a_call_under_the_api_base_goes_through_the_proxy() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/proxy/chat.postMessage"))
        .and(query_param("x", "1"))
        .and(header("authorization", format!("Bearer {KEY}").as_str()))
        .and(header("provider-config-key", "slack"))
        .and(header("connection-id", "conn-1"))
        .and(header("nango-proxy-accept", "application/json"))
        .and(header("content-type", "application/json"))
        .and(body_json(json!({ "channel": "C1" })))
        .respond_with(ResponseTemplate::new(200).set_body_string(r#"{"ok":true}"#))
        .expect(1)
        .mount(&server)
        .await;
    let mut headers = HeaderMap::new();
    headers.insert(http::header::ACCEPT, "application/json".parse().unwrap());

    let answer = client(&server)
        .proxy(
            &target("slack", "https://slack.com/api"),
            ApiRequest {
                method: http::Method::POST,
                url: "https://slack.com/api/chat.postMessage?x=1".to_owned(),
                headers,
                body: Some(json!({ "channel": "C1" })),
            },
        )
        .await
        .unwrap();

    assert_eq!(answer.status, StatusCode::OK);
    assert_eq!(answer.body, r#"{"ok":true}"#);
}

#[test]
fn the_api_base_is_stripped_for_each_app() {
    let under =
        |base: &str, url: &str| path_under(&Url::parse(base).unwrap(), &Url::parse(url).unwrap());

    assert_eq!(
        under(
            "https://slack.com/api",
            "https://slack.com/api/chat.postMessage?x=1"
        ),
        Some(vec!["chat.postMessage".to_owned()])
    );
    assert_eq!(
        under(
            "https://api.hubapi.com",
            "https://api.hubapi.com/crm/v3/objects/contacts"
        ),
        Some(vec![
            "crm".to_owned(),
            "v3".to_owned(),
            "objects".to_owned(),
            "contacts".to_owned()
        ])
    );
    assert_eq!(
        under(
            "https://graph.microsoft.com",
            "https://graph.microsoft.com/v1.0/me/joinedTeams"
        ),
        Some(vec![
            "v1.0".to_owned(),
            "me".to_owned(),
            "joinedTeams".to_owned()
        ])
    );
    // Another path, host, scheme or port, or credentials in the URL.
    assert_eq!(
        under("https://slack.com/api", "https://slack.com/apix/a"),
        None
    );
    assert_eq!(
        under("https://slack.com/api", "https://evil.example/api/a"),
        None
    );
    assert_eq!(
        under("https://slack.com/api", "http://slack.com/api/a"),
        None
    );
    assert_eq!(
        under("https://slack.com/api", "https://slack.com:8443/api/a"),
        None
    );
    let mut with_credentials = Url::parse("https://slack.com/api/a").unwrap();
    with_credentials.set_username("someone").unwrap();
    assert_eq!(
        path_under(
            &Url::parse("https://slack.com/api").unwrap(),
            &with_credentials
        ),
        None
    );
}

#[tokio::test]
async fn a_call_outside_the_api_base_is_refused_and_never_sent() {
    let server = MockServer::start().await;
    Mock::given(wiremock::matchers::any())
        .respond_with(ResponseTemplate::new(200))
        .expect(0)
        .mount(&server)
        .await;

    let error = client(&server)
        .proxy(
            &target("slack", "https://slack.com/api"),
            get("https://evil.example/api/steal"),
        )
        .await
        .unwrap_err();

    assert!(matches!(
        refusal(&error),
        Some(SourceRefusal::Unsupported(_))
    ));
}

#[tokio::test]
async fn a_caller_setting_authorization_is_refused() {
    let server = MockServer::start().await;
    let mut request = get("https://slack.com/api/auth.test");
    request
        .headers
        .insert(http::header::AUTHORIZATION, "Bearer mine".parse().unwrap());

    let error = client(&server)
        .proxy(&target("slack", "https://slack.com/api"), request)
        .await;

    assert!(error.is_err());
}

#[tokio::test]
async fn a_failed_refresh_at_nango_needs_reauth_and_a_vendors_401_is_its_answer() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/proxy/backoff"))
        .respond_with(
            ResponseTemplate::new(424)
                .set_body_json(json!({ "error": { "code": "connection_refresh_backoff" } })),
        )
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/proxy/unknown"))
        .respond_with(
            ResponseTemplate::new(400)
                .set_body_json(json!({ "error": { "code": "unknown_connection" } })),
        )
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/proxy/deleted"))
        .respond_with(
            ResponseTemplate::new(404)
                .set_body_json(json!({ "error": { "code": "unknown_connection" } })),
        )
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/proxy/vendor"))
        .respond_with(ResponseTemplate::new(401).set_body_json(json!({ "ok": false })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/proxy/missing"))
        .respond_with(ResponseTemplate::new(404).set_body_json(json!({ "error": "not_found" })))
        .mount(&server)
        .await;
    let nango = client(&server);
    let slack = target("slack", "https://slack.com/api");

    for url in [
        "https://slack.com/api/backoff",
        "https://slack.com/api/unknown",
        "https://slack.com/api/deleted",
    ] {
        let error = nango.proxy(&slack, get(url)).await.unwrap_err();
        assert!(
            matches!(refusal(&error), Some(SourceRefusal::NeedsReauth(_))),
            "{url}"
        );
    }
    let vendor = nango
        .proxy(&slack, get("https://slack.com/api/vendor"))
        .await
        .unwrap();
    assert_eq!(vendor.status, StatusCode::UNAUTHORIZED);
    let missing = nango
        .proxy(&slack, get("https://slack.com/api/missing"))
        .await
        .unwrap();
    assert_eq!(missing.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_body_over_the_limit_is_dropped() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/proxy/files/1"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(vec![7u8; 64]))
        .mount(&server)
        .await;
    let nango = client(&server);
    let box_app = target("box", "https://api.box.com");

    let over = nango
        .proxy_bytes(&box_app, get("https://api.box.com/files/1"), 10)
        .await
        .unwrap();
    let under = nango
        .proxy_bytes(&box_app, get("https://api.box.com/files/1"), 64)
        .await
        .unwrap();

    assert!(over.over_limit && over.body.is_empty());
    assert!(!under.over_limit);
    assert_eq!(under.body, vec![7u8; 64]);
}

/// A vendor's redirect out of the proxy is followed without Nango's key.
#[tokio::test]
async fn a_redirect_is_followed_without_nangos_key() {
    let storage = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/file"))
        .and(|request: &Request| !request.headers.contains_key("authorization"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(b"file bytes".to_vec()))
        .expect(1)
        .mount(&storage)
        .await;
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/proxy/v1.0/me/drive/items/1/content"))
        .respond_with(ResponseTemplate::new(302).insert_header(
            "location",
            format!("http://localhost:{}/file", storage.address().port()).as_str(),
        ))
        .mount(&server)
        .await;

    let answer = client(&server)
        .proxy_bytes(
            &target("microsoft_teams", "https://graph.microsoft.com"),
            get("https://graph.microsoft.com/v1.0/me/drive/items/1/content"),
            1024,
        )
        .await
        .unwrap();

    assert_eq!(answer.status, StatusCode::OK);
    assert_eq!(answer.body, b"file bytes");
}

#[tokio::test]
async fn integrations_are_listed_with_their_providers() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/integrations"))
        .and(header("authorization", format!("Bearer {KEY}").as_str()))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "data": [
                { "unique_key": "slack", "display_name": "Slack", "provider": "slack", "auth_mode": "OAUTH2",
                  "created_at": "2026-12-08T10:00:00.000Z", "updated_at": "2026-12-08T10:00:00.000Z", "logo": "https://app.nango.dev/images/template-logos/slack.svg" },
                { "unique_key": "Bad Key", "display_name": "Bad", "provider": "hubspot", "auth_mode": "OAUTH2",
                  "created_at": "2026-12-08T10:00:00.000Z", "updated_at": "2026-12-08T10:00:00.000Z" },
                { "unique_key": "teams", "display_name": "Teams", "provider": "microsoft-teams", "logo": "not a url", "auth_mode": "OAUTH2",
                  "created_at": "2026-12-08T10:00:00.000Z", "updated_at": "2026-12-08T10:00:00.000Z" },
            ]
        })))
        .mount(&server)
        .await;

    let listed = client(&server).list_integrations().await.unwrap();

    let listed: Vec<_> = listed
        .iter()
        .map(|integration| {
            (
                integration.key.as_str(),
                integration.provider.as_str(),
                integration.logo.as_deref(),
            )
        })
        .collect();
    assert_eq!(
        listed,
        [
            (
                "slack",
                "slack",
                Some("https://app.nango.dev/images/template-logos/slack.svg")
            ),
            ("teams", "microsoft-teams", None)
        ]
    );
}

#[tokio::test]
async fn a_providers_base_is_its_proxy_base_when_usable() {
    let server = MockServer::start().await;
    for (provider, base) in [
        (
            "hubspot",
            json!({ "base_url": "https://api.hubapi.com", "decompress": true }),
        ),
        (
            "zendesk",
            json!({ "base_url": "https://${connectionConfig.subdomain}.zendesk.com" }),
        ),
        ("plain", json!({ "base_url": "http://api.plain.example" })),
    ] {
        Mock::given(method("GET"))
            .and(path(format!("/providers/{provider}")))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "data": { "name": provider, "auth_mode": "OAUTH2", "proxy": base }
            })))
            .mount(&server)
            .await;
    }
    Mock::given(method("GET"))
        .and(path("/providers/noproxy"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "data": { "name": "noproxy", "auth_mode": "API_KEY" }
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/providers/gone"))
        .respond_with(ResponseTemplate::new(404))
        .mount(&server)
        .await;
    let client = client(&server);

    assert_eq!(
        client
            .provider_base("hubspot")
            .await
            .unwrap()
            .map(String::from),
        Some("https://api.hubapi.com/".to_owned())
    );
    for unusable in ["zendesk", "plain", "noproxy", "gone"] {
        assert_eq!(
            client.provider_base(unusable).await.unwrap(),
            None,
            "{unusable}"
        );
    }
}

#[tokio::test]
async fn an_unreadable_integration_list_is_an_error() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/integrations"))
        .respond_with(ResponseTemplate::new(503))
        .mount(&server)
        .await;

    assert!(client(&server).list_integrations().await.is_err());
}
