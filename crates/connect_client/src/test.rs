use super::*;
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{body_json, header, method, path, query_param},
};

#[tokio::test]
async fn calls_every_customer_route_with_the_shared_wire_contract() {
    let server = MockServer::start().await;
    let client =
        ConnectClient::new(&format!("{}/connect", server.uri()), "ck_test_secret").unwrap();
    Mock::given(method("GET"))
        .and(path("/connect/v1/catalog"))
        .and(header("authorization", "Bearer ck_test_secret"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!([{
                "id": "notion", "name": "Notion", "description": "Notes", "access": ["mcp"],
                "mcp_url": "https://mcp.notion.com/mcp", "icon_url": null,
                "status": "live", "client_registration": "cimd", "customer_app": false,
                "oauth_client": "dcr", "scopes": ["read"], "api_scopes": [],
                "probed": "2026-11-03", "pipedream_app_slugs": ["notion"]
            }])),
        )
        .mount(&server)
        .await;
    let catalog = client.catalog().await.unwrap();
    assert_eq!(catalog[0].id, "notion");
    assert_eq!(catalog[0].status, wire::CatalogStatus::Live);
    assert_eq!(
        catalog[0].client_registration,
        wire::ClientRegistration::Cimd
    );
    assert_eq!(catalog[0].oauth_client, Some(wire::OAuthClient::Dcr));
    assert_eq!(catalog[0].scopes, ["read"]);
    assert_eq!(catalog[0].probed.to_string(), "2026-11-03");
    assert_eq!(catalog[0].pipedream_app_slugs, ["notion"]);

    Mock::given(method("GET"))
        .and(path("/connect/v1/catalog"))
        .and(query_param("status", "all"))
        .and(query_param("access", "api"))
        .and(query_param("client_registration", "own_app"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!([{
                "id": "figma", "name": "Figma", "description": "Design", "access": ["mcp"],
                "mcp_url": "https://mcp.figma.com/mcp", "icon_url": null,
                "status": "pending", "client_registration": "own_app", "customer_app": false,
                "oauth_client": "managed_oauth_app", "scopes": [], "api_scopes": [],
                "probed": "2026-11-03", "pipedream_app_slugs": []
            }])),
        )
        .with_priority(1)
        .mount(&server)
        .await;
    let found = client
        .search_catalog(&CatalogQuery {
            status: wire::CatalogStatusFilter::All,
            access: Some("api".to_owned()),
            client_registration: Some(wire::ClientRegistration::OwnApp),
        })
        .await
        .unwrap();
    assert_eq!(found[0].status, wire::CatalogStatus::Pending);

    Mock::given(method("GET"))
        .and(path("/connect/v1/catalog/figma"))
        .respond_with(ResponseTemplate::new(200).set_body_json(&found[0]))
        .mount(&server)
        .await;
    assert_eq!(
        client.catalog_entry("figma").await.unwrap().unwrap().id,
        "figma"
    );
    Mock::given(method("GET"))
        .and(path("/connect/v1/catalog/nope"))
        .respond_with(ResponseTemplate::new(404).set_body_json(serde_json::json!({
            "error": "not_found"
        })))
        .mount(&server)
        .await;
    assert!(client.catalog_entry("nope").await.unwrap().is_none());

    Mock::given(method("GET"))
        .and(path("/connect/v1/catalog/notion/icon.svg"))
        .respond_with(ResponseTemplate::new(200).set_body_raw("<svg/>", "image/svg+xml"))
        .mount(&server)
        .await;
    assert_eq!(client.catalog_icon("notion").await.unwrap(), b"<svg/>");

    Mock::given(method("POST"))
        .and(path("/connect/v1/connect-sessions"))
        .and(body_json(serde_json::json!({
            "external_user_id": "user-1", "app_id": "notion", "redirect_url": "https://customer.test/done"
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "connect_url": "https://connect.test/v1/connect/session", "expires_at": "2026-10-30T10:00:00Z"
        })))
        .mount(&server).await;
    let session = client
        .create_connect_session("user-1", "notion", "https://customer.test/done")
        .await
        .unwrap();
    assert_eq!(
        session.connect_url,
        "https://connect.test/v1/connect/session"
    );

    Mock::given(method("GET"))
        .and(path("/connect/v1/users/user-1/connections"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!([{
                "appId": "notion", "status": "active", "scopes": ["read"],
                "createdAt": "2026-10-30T09:00:00Z"
            }])),
        )
        .mount(&server)
        .await;
    let connections = client.connections("user-1").await.unwrap();
    assert_eq!(connections[0].app_id, "notion");
    assert!(matches!(
        connections[0].status,
        wire::ConnectionStatus::Active
    ));

    Mock::given(method("DELETE"))
        .and(path("/connect/v1/users/user-1/connections/notion"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(serde_json::json!({"vendorGrantRevoked": false})),
        )
        .mount(&server)
        .await;
    assert!(
        !client
            .delete_connection("user-1", "notion")
            .await
            .unwrap()
            .vendor_grant_revoked
    );

    Mock::given(method("GET"))
        .and(path("/connect/v1/users/user-1/connections/notion/token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "accessToken": "vendor-secret", "expiresAt": null
        })))
        .mount(&server)
        .await;
    let token = client.access_token("user-1", "notion").await.unwrap();
    assert_eq!(token.access_token, "vendor-secret");
    assert!(!format!("{token:?}").contains("vendor-secret"));

    let upstream = client.mcp_upstream("user-1", "notion");
    assert_eq!(
        upstream.url.as_str(),
        format!("{}/connect/v1/users/user-1/mcp/notion", server.uri())
    );
    assert_eq!(upstream.bearer_token, "ck_test_secret");
    assert!(!format!("{client:?} {upstream:?}").contains("ck_test_secret"));
    assert_eq!(server.received_requests().await.unwrap().len(), 9);
}

#[tokio::test]
async fn lists_customer_pages_and_summary_with_filters() {
    let server = MockServer::start().await;
    Mock::given(method("GET")).and(path("/v1/connections"))
        .and(header("authorization", "Bearer ck_test_secret"))
        .and(query_param("limit", "1"))
        .and(query_param("app_id", "notion"))
        .and(query_param("status", "active"))
        .respond_with(|request: &wiremock::Request| {
            if request.url.query_pairs().any(|(key, value)| key == "cursor" && value == "next") {
                ResponseTemplate::new(200).set_body_json(serde_json::json!({"items": [{"externalUserId":"second","appId":"notion","status":"active","scopes":[],"createdAt":"2026-10-29T09:00:00Z","updatedAt":"2026-10-29T10:00:00Z","accessTokenExpiresAt":null}],"nextCursor":null}))
            } else {
                ResponseTemplate::new(200).set_body_json(serde_json::json!({"items": [{"externalUserId":"first","appId":"notion","status":"active","scopes":["read"],"createdAt":"2026-10-30T09:00:00Z","updatedAt":"2026-10-30T10:00:00Z","accessTokenExpiresAt":"2026-10-30T11:00:00Z"}],"nextCursor":"next"}))
            }
        }).mount(&server).await;
    Mock::given(method("GET")).and(path("/v1/connections/summary"))
        .and(header("authorization", "Bearer ck_test_secret"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"users":2,"connections":2,"needsReauth":0,"apps":[{"appId":"notion","active":2,"needsReauth":0}]})))
        .mount(&server).await;
    let client = ConnectClient::new(&server.uri(), "ck_test_secret").unwrap();
    let query = wire::ConnectionsQuery {
        limit: Some(1),
        cursor: None,
        app_id: Some("notion".into()),
        status: Some(wire::ConnectionStatus::Active),
    };
    let page = client.list_connections(query.clone()).await.unwrap();
    assert_eq!(page.items[0].external_user_id, "first");
    assert!(page.items[0].access_token_expires_at.is_some());
    assert_eq!(page.next_cursor.as_deref(), Some("next"));
    let all = client.all_connections(query).await.unwrap();
    assert_eq!(
        all.iter()
            .map(|item| item.external_user_id.as_str())
            .collect::<Vec<_>>(),
        ["first", "second"]
    );
    let summary = client.connections_summary().await.unwrap();
    assert_eq!(
        (summary.users, summary.connections, summary.apps[0].active),
        (2, 2, 2)
    );
}

#[tokio::test]
async fn lists_complete_user_pages_with_filters() {
    let server = MockServer::start().await;
    Mock::given(method("GET")).and(path("/v1/users"))
        .and(header("authorization", "Bearer ck_test_secret"))
        .and(query_param("limit", "1"))
        .and(query_param("app_id", "notion"))
        .and(query_param("status", "active"))
        .respond_with(|request: &wiremock::Request| {
            let (user, cursor) = if request.url.query_pairs().any(|(key, value)| key == "cursor" && value == "next") {
                ("second", serde_json::Value::Null)
            } else {
                ("first", serde_json::json!("next"))
            };
            ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "items":[{"externalUserId":user,"firstConnectedAt":"2026-10-30T09:00:00Z","connections":[
                    {"externalUserId":user,"appId":"linear","status":"needs_reauth","scopes":[],"createdAt":"2026-10-29T09:00:00Z","updatedAt":"2026-10-29T10:00:00Z","accessTokenExpiresAt":null},
                    {"externalUserId":user,"appId":"notion","status":"active","scopes":[],"createdAt":"2026-10-30T09:00:00Z","updatedAt":"2026-10-30T10:00:00Z","accessTokenExpiresAt":null}
                ]}],"nextCursor":cursor
            }))
        }).mount(&server).await;
    let client = ConnectClient::new(&server.uri(), "ck_test_secret").unwrap();
    let query = wire::UsersQuery {
        limit: Some(1),
        cursor: None,
        app_id: Some("notion".into()),
        status: Some(wire::ConnectionStatus::Active),
    };
    let first = client.list_users(query.clone()).await.unwrap();
    assert_eq!(first.items.len(), 1);
    assert_eq!(first.items[0].connections.len(), 2);
    assert_eq!(first.next_cursor.as_deref(), Some("next"));
    let all = client.all_users(query).await.unwrap();
    assert_eq!(
        all.iter()
            .map(|user| user.external_user_id.as_str())
            .collect::<Vec<_>>(),
        ["first", "second"]
    );
}

#[tokio::test]
async fn maps_status_and_error_codes_for_callers() {
    for (status, code, expected) in [
        (404, "not_found", "not_connected"),
        (409, "needs_reauth", "needs_reauth"),
        (401, "invalid_key", "unauthorized"),
        (401, "not_found", "unauthorized"),
        (500, "internal_error", "unavailable"),
        (500, "not_found", "unavailable"),
        (503, "internal_error", "unavailable"),
        (400, "invalid_redirect_url", "api"),
    ] {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/v1/users/user-1/connections"))
            .respond_with(
                ResponseTemplate::new(status).set_body_json(serde_json::json!({"error": code})),
            )
            .mount(&server)
            .await;
        let client = ConnectClient::new(&server.uri(), "ck_test_secret").unwrap();
        let error = client.connections("user-1").await.unwrap_err();
        match expected {
            "not_connected" => assert!(matches!(error, Error::NotConnected)),
            "needs_reauth" => assert!(matches!(error, Error::NeedsReauth)),
            "unauthorized" => assert!(matches!(error, Error::Unauthorized)),
            "unavailable" => assert!(matches!(error, Error::Unavailable)),
            "api" => assert!(
                matches!(error, Error::Api { status: StatusCode::BAD_REQUEST, message } if message == code)
            ),
            _ => unreachable!(),
        }
    }
}

#[tokio::test]
async fn mcp_gateway_path_escapes_customer_identifiers() {
    let client = ConnectClient::new("https://connect.test/connect/", "private-key").unwrap();
    let upstream = client.mcp_upstream("user/one", "notion");
    assert_eq!(
        upstream.url.as_str(),
        "https://connect.test/connect/v1/users/user%2Fone/mcp/notion"
    );
    assert!(!format!("{client:?} {upstream:?}").contains("private-key"));
}

#[tokio::test]
async fn calls_the_account_routes_with_the_shared_wire_contract() {
    let server = MockServer::start().await;
    let client = ConnectClient::new(&server.uri(), "ck_test_secret").unwrap();
    let account = serde_json::json!({
        "id": "0192f0c0-0000-7000-8000-000000000001", "name": "Acme", "status": "active",
        "redirect_origins": ["https://acme.example"], "billing_email": null,
        "created_at": "2026-11-01T00:00:00Z"
    });
    let key = serde_json::json!({
        "id": "0192f0c0-0000-7000-8000-000000000002", "name": "agents", "prefix": "ck_0192f",
        "created_at": "2026-11-01T00:00:00Z", "last_used_at": null, "revoked_at": null,
        "current": true
    });
    Mock::given(method("GET"))
        .and(path("/v1/account"))
        .and(header("authorization", "Bearer ck_test_secret"))
        .respond_with(ResponseTemplate::new(200).set_body_json(&account))
        .mount(&server)
        .await;
    let read = client.account().await.unwrap();
    assert_eq!(read.status, wire::CustomerStatus::Active);
    assert_eq!(read.billing_email, None);

    // Null clears the address; a field left `None` is not sent at all.
    Mock::given(method("PATCH"))
        .and(path("/v1/account"))
        .and(body_json(
            serde_json::json!({"name": "Acme Two", "billing_email": null}),
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(&account))
        .expect(1)
        .mount(&server)
        .await;
    client
        .update_account(&wire::UpdateAccountRequest {
            name: Some("Acme Two".to_owned()),
            redirect_origins: None,
            billing_email: Some(None),
        })
        .await
        .unwrap();
    let sent: wire::UpdateAccountRequest =
        serde_json::from_value(serde_json::json!({"billing_email": null})).unwrap();
    assert_eq!(sent.billing_email, Some(None));
    let sent: wire::UpdateAccountRequest = serde_json::from_value(serde_json::json!({})).unwrap();
    assert_eq!(sent.billing_email, None);

    Mock::given(method("GET"))
        .and(path("/v1/account/keys"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!([key])))
        .mount(&server)
        .await;
    let keys = client.list_keys().await.unwrap();
    assert_eq!(keys[0].name.as_deref(), Some("agents"));
    assert!(keys[0].current);

    Mock::given(method("POST"))
        .and(path("/v1/account/keys"))
        .and(body_json(serde_json::json!({"name": "agents"})))
        .respond_with(
            ResponseTemplate::new(201)
                .set_body_json(serde_json::json!({"key": key, "secret": "ck_new_secret"})),
        )
        .mount(&server)
        .await;
    let created = client.create_key(Some("agents")).await.unwrap();
    assert_eq!(created.secret, "ck_new_secret");
    assert!(!format!("{created:?}").contains("ck_new_secret"));

    Mock::given(method("DELETE"))
        .and(path(
            "/v1/account/keys/0192f0c0-0000-7000-8000-000000000002",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(&key))
        .mount(&server)
        .await;
    Mock::given(method("DELETE"))
        .and(path("/v1/account/keys/last"))
        .respond_with(
            ResponseTemplate::new(409).set_body_json(serde_json::json!({"error": "last_key"})),
        )
        .mount(&server)
        .await;
    client
        .revoke_key("0192f0c0-0000-7000-8000-000000000002")
        .await
        .unwrap();
    assert!(matches!(
        client.revoke_key("last").await,
        Err(Error::Api { status: StatusCode::CONFLICT, message }) if message == "last_key"
    ));

    Mock::given(method("GET"))
        .and(path("/v1/account/usage"))
        .and(query_param("period", "2026-11"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "period": "2026-11", "period_start": "2026-11-01T00:00:00Z",
            "period_end": "2026-12-01T00:00:00Z", "active_users": 2,
            "totals": {"mcp_request": 5, "token_export": 1},
            "keys": [{
                "key_id": "0192f0c0-0000-7000-8000-000000000002", "prefix": "ck_0192f",
                "name": null, "totals": {"mcp_request": 5, "token_export": 1}
            }],
            "days": [{"day": "2026-11-11", "totals": {"mcp_request": 5, "token_export": 1}}]
        })))
        .mount(&server)
        .await;
    let usage = client.usage(Some("2026-11")).await.unwrap();
    assert_eq!(usage.active_users, 2);
    assert_eq!(usage.totals["mcp_request"], 5);
    assert_eq!(usage.keys[0].totals["token_export"], 1);
    assert_eq!(usage.days[0].day.to_string(), "2026-11-11");

    // The operator's views flatten the account into one object.
    let customer: wire::OperatorCustomerDetail = serde_json::from_value(serde_json::json!({
        "id": "0192f0c0-0000-7000-8000-000000000001", "name": "Acme", "status": "suspended",
        "redirect_origins": [], "billing_email": "ap@acme.example",
        "created_at": "2026-11-01T00:00:00Z", "active_keys": 1,
        "current_period": {"period": "2026-11", "active_users": 2, "requests": 9},
        "keys": [key]
    }))
    .unwrap();
    assert_eq!(
        customer.customer.account.status,
        wire::CustomerStatus::Suspended
    );
    assert_eq!(customer.customer.current_period.requests, 9);
    assert_eq!(serde_json::to_value(&customer).unwrap()["name"], "Acme");
}

#[test]
fn a_connection_serves_the_api_only_when_active_with_api_access() {
    let connection = |status: &str, access: Option<&[&str]>| {
        let mut body = serde_json::json!({
            "appId": "granola", "status": status, "scopes": [],
            "createdAt": "2026-11-22T00:00:00Z"
        });
        if let Some(access) = access {
            body["access"] = serde_json::json!(access);
        }
        serde_json::from_value::<wire::Connection>(body).unwrap()
    };
    assert!(connection("active", Some(&["mcp", "api"])).serves_api());
    // Granola connected without its key: MCP only.
    assert!(!connection("active", Some(&["mcp"])).serves_api());
    assert!(!connection("needs_reauth", Some(&["mcp", "api"])).serves_api());
    // A server from before `access` never claims the API.
    let old = connection("active", None);
    assert!(old.access.is_empty() && !old.serves_api());
}
