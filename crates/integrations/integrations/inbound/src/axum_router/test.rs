use super::*;
use crate::ConnectorChange;
use crate::dto::{ImportSurface, key_string};
use crate::test_support::{INTERNAL_KEY, MANAGER_KEY, NameIsToken, authorization, services, user};
use axum::body::{Body, to_bytes};
use axum::http::Request;
use integration_catalog::fake::{FakeConnectFailure, FakeConnection, FakeConnectors};
use integrations_core::models::{ConnectorId, ServerUrl};
use serde_json::{Value, json};
use std::sync::Mutex;
use tower::ServiceExt as _;

/// The routes over `fake`, recording every hook call.
struct Harness {
    router: Router,
    connected: Arc<Mutex<Vec<ConnectorChange>>>,
    removed: Arc<Mutex<Vec<ConnectorChange>>>,
}

fn recorder(log: &Arc<Mutex<Vec<ConnectorChange>>>) -> ConnectorHook {
    let log = log.clone();
    Arc::new(move |change| {
        log.lock().unwrap().push(change);
        Box::pin(async {})
    })
}

fn harness(fake: &FakeConnectors) -> Harness {
    let (connectors, catalog) = services(fake);
    let connected = Arc::new(Mutex::new(Vec::new()));
    let removed = Arc::new(Mutex::new(Vec::new()));
    let state: ConnectorsRouterState<_, _, NameIsToken> =
        ConnectorsRouterState::new(connectors, catalog, authorization())
            .with_importable(
                Importable::new().with(ConnectorId::parse("linear").unwrap(), ImportSurface::Api),
            )
            .with_connected_hook(recorder(&connected))
            .with_removed_hook(recorder(&removed));

    Harness {
        router: connectors_router(state),
        connected,
        removed,
    }
}

impl Harness {
    async fn send(
        &self,
        method: &str,
        uri: &str,
        token: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let mut request = Request::builder()
            .method(method)
            .uri(uri)
            .header("authorization", format!("Bearer {token}"));
        let body = match body {
            Some(body) => {
                request = request.header("content-type", "application/json");
                Body::from(body.to_string())
            }
            None => Body::empty(),
        };
        let response = self
            .router
            .clone()
            .oneshot(request.body(body).unwrap())
            .await
            .unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let body = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        (status, body)
    }

    async fn list(&self, token: &str) -> Vec<Value> {
        let (status, body) = self.send("GET", "/connectors", token, None).await;
        assert_eq!(status, StatusCode::OK);
        body.as_array().unwrap().clone()
    }

    async fn find(&self, token: &str, key: &str) -> Option<Value> {
        self.list(token)
            .await
            .into_iter()
            .find(|connector| connector["key"] == key)
    }
}

fn server_key(url: &str) -> String {
    key_string(&ConnectorKey::Server(ServerUrl::parse(url).unwrap()))
}

/// Every field of a listed connector: who serves it, never which store holds it.
const CONNECTOR_FIELDS: [&str; 9] = [
    "api",
    "connectable",
    "importAvailable",
    "key",
    "mcp",
    "name",
    "source",
    "status",
    "target",
];

#[tokio::test]
async fn requests_without_a_valid_user_are_refused() {
    let harness = harness(&FakeConnectors::new());

    let (status, _) = harness.send("GET", "/connectors", "invalid", None).await;
    let unauthenticated = harness
        .router
        .clone()
        .oneshot(Request::get("/connectors").body(Body::empty()).unwrap())
        .await
        .unwrap();

    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(unauthenticated.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn the_list_shows_what_the_user_holds_and_who_serves_it() {
    let owner = user("owner");
    let fake = FakeConnectors::new()
        .with_catalog_app("linear")
        .with_overlay("figma", "https://mcp.figma.com/mcp")
        .with_connection(&owner, FakeConnection::app("linear").named("Linear"))
        .with_connection(&owner, FakeConnection::app("figma").named("Figma"))
        .with_connection(&owner, FakeConnection::app("github").needs_reauth())
        .with_connection(
            &owner,
            FakeConnection::server("https://mcp.example.com/mcp").named("Example"),
        )
        .with_connection(&user("stranger"), FakeConnection::app("notion"));
    let harness = harness(&fake);

    let listed = harness.list("owner").await;

    let mut keys: Vec<&str> = listed
        .iter()
        .map(|connector| connector["key"].as_str().unwrap())
        .collect();
    keys.sort_unstable();
    let example = server_key("https://mcp.example.com/mcp");
    let mut expected = vec!["app/figma", "app/github", "app/linear", example.as_str()];
    expected.sort_unstable();
    assert_eq!(keys, expected);

    for connector in &listed {
        let is_server = connector["target"]["type"] == "server";
        assert_eq!(connector.get("auth").is_some(), is_server, "{connector}");
        let mut fields: Vec<&str> = connector
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            // Optional fields: `iconUrl` where a source has one, `auth` on custom servers.
            .filter(|field| *field != "iconUrl" && *field != "auth")
            .collect();
        fields.sort_unstable();
        assert_eq!(fields, CONNECTOR_FIELDS, "{connector}");
    }

    let linear = harness.find("owner", "app/linear").await.unwrap();
    assert_eq!(linear["status"], "connected");
    assert_eq!(linear["api"], true);
    assert_eq!(linear["importAvailable"], true);
    assert_eq!(linear["target"], json!({"type": "app", "slug": "linear"}));
    assert_eq!(linear["source"], "macro");

    // An overlaid app reads as the app, not as the server behind it, and as
    // Macro's built-in directory, not a server the user added.
    let figma = harness.find("owner", "app/figma").await.unwrap();
    assert_eq!(figma["status"], "connected");
    assert_eq!(figma["api"], false);
    assert_eq!(figma["source"], "macro");

    let github = harness.find("owner", "app/github").await.unwrap();
    assert_eq!(github["status"], "needsReauth");
    assert_eq!(github["source"], "macro");
}

#[tokio::test]
async fn another_users_connections_are_not_listed() {
    let fake = FakeConnectors::new()
        .with_catalog_app("notion")
        .with_connection(&user("stranger"), FakeConnection::app("notion"));
    let harness = harness(&fake);

    assert!(harness.list("owner").await.is_empty());
    assert_eq!(harness.list("stranger").await.len(), 1);
}

#[tokio::test]
async fn connecting_answers_the_step_to_take() {
    let fake = FakeConnectors::new().with_catalog_app("linear");
    let harness = harness(&fake);

    let (status, body) = harness
        .send("POST", "/connectors/app/linear/connect", "owner", None)
        .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["type"], "openUrl");
    assert!(body["url"].as_str().unwrap().starts_with("https://"));
}

/// GitHub is no special case: the answer is a page to open, the app's own
/// link page from the account link.
#[tokio::test]
async fn connecting_github_answers_the_account_links_page() {
    let fake = FakeConnectors::new();
    let harness = harness(&fake);

    let (status, linked) = harness
        .send("POST", "/connectors/app/github/connect", "owner", None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        linked,
        json!({"type": "openUrl", "url": integration_catalog::fake::source::FAKE_GITHUB_LINK_PAGE})
    );
}

/// A provider outage is no bug of ours: connecting answers 503 with a
/// message users can read (never naming the vendor) and a code clients branch
/// on, and the user's list still answers.
#[tokio::test]
async fn connecting_while_its_source_is_down_is_unavailable() {
    let fake = FakeConnectors::new()
        .with_catalog_app("linear")
        .with_source_down(integration_catalog::fake::HOSTED);
    let harness = harness(&fake);

    for route in ["connect", "complete"] {
        let (status, body) = harness
            .send(
                "POST",
                &format!("/connectors/app/linear/{route}"),
                "owner",
                None,
            )
            .await;

        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{route}");
        assert_eq!(
            body,
            json!({
                "message": "Linear can't be connected right now. Try again in a few minutes.",
                "code": "upstream_unavailable",
            }),
            "{route}"
        );
    }
    // The list reads Macro's own table, so it still answers.
    harness.list("owner").await;
}

/// An outage while updating or removing an app names the app too; one
/// about a server, or with no app at all, keeps the provider's message.
#[tokio::test]
async fn an_outage_names_the_app_it_hit() {
    let outage = || ConnectorsError::Upstream {
        error: upstream_error::UpstreamError {
            service: "The app connection service",
            failure: upstream_error::UpstreamFailure::Unavailable,
        },
        report: rootcause::report!("Pipedream API returned 503").into_dynamic(),
    };
    let answer = |error: ConnectorsHttpError| async move {
        let response = error.into_response();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (status, serde_json::from_slice::<Value>(&bytes).unwrap())
    };
    let sheets = ConnectorKey::App(ConnectorId::parse("google_sheets").unwrap());
    let server = ConnectorKey::Server(ServerUrl::parse("https://mcp.example.com").unwrap());

    for (operation, said) in [
        (
            AppOperation::Update,
            "Google Sheets can't be updated right now.",
        ),
        (
            AppOperation::Remove,
            "Google Sheets can't be removed right now.",
        ),
    ] {
        let (status, body) = answer(ConnectorsHttpError::about(&sheets, operation)(outage())).await;

        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(body["code"], "upstream_unavailable");
        assert!(
            body["message"].as_str().unwrap().starts_with(said),
            "{body}"
        );
    }
    for error in [
        ConnectorsHttpError::about(&server, AppOperation::Remove)(outage()),
        ConnectorsHttpError::Service(outage()),
    ] {
        let (status, body) = answer(error).await;

        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(
            body["message"],
            "The app connection service is temporarily unavailable. Try again in a few minutes."
        );
    }
    // Other errors about an app keep their own answer.
    let (status, _) = answer(ConnectorsHttpError::about(&sheets, AppOperation::Remove)(
        ConnectorsError::NotFound(sheets.clone()),
    ))
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

/// Connecting an app the connection service serves, for `owner`, while it
/// answers the connect with `failure`.
async fn connect_failing(failure: FakeConnectFailure) -> (StatusCode, Value) {
    let fake = FakeConnectors::new()
        .with_catalog_app("linear")
        .with_connect_failing("linear", failure);

    harness(&fake)
        .send("POST", "/connectors/app/linear/connect", "owner", None)
        .await
}

#[tokio::test]
async fn connecting_while_the_connection_service_is_down_is_unavailable() {
    for failure in [
        FakeConnectFailure::Unavailable,
        FakeConnectFailure::RateLimited,
    ] {
        let (status, body) = connect_failing(failure).await;

        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{failure:?}");
        let code = if failure == FakeConnectFailure::Unavailable {
            "upstream_unavailable"
        } else {
            "upstream_rate_limited"
        };
        assert_eq!(body["code"], code);
    }
}

#[tokio::test]
async fn a_connect_the_connection_service_refuses_is_ours_to_fix() {
    let (status, body) = connect_failing(FakeConnectFailure::Refused).await;

    assert_eq!(status, StatusCode::BAD_GATEWAY);
    assert_eq!(
        body,
        json!({"code": "connect_misconfigured", "message": "the app can't be connected right now"})
    );
}

#[tokio::test]
async fn a_declined_consent_asks_to_connect_again() {
    let (status, body) = connect_failing(FakeConnectFailure::Declined).await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(
        body,
        json!({"code": "reconnect_required", "message": "the app must be connected again"})
    );
}

#[tokio::test]
async fn connecting_an_app_nobody_serves_is_not_found() {
    let harness = harness(&FakeConnectors::new());

    let (status, _) = harness
        .send("POST", "/connectors/app/nowhere/connect", "owner", None)
        .await;

    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn completing_records_the_connection_and_tells_the_hook() {
    let fake = FakeConnectors::new().with_catalog_app("linear");
    let harness = harness(&fake);

    let (status, body) = harness
        .send("POST", "/connectors/app/linear/complete", "owner", None)
        .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["key"], "app/linear");
    assert_eq!(body["status"], "connected");
    assert_eq!(
        *harness.connected.lock().unwrap(),
        [ConnectorChange {
            user: user("owner"),
            key: ConnectorKey::App(ConnectorId::parse("linear").unwrap()),
        }]
    );
    assert!(harness.find("owner", "app/linear").await.is_some());
}

#[tokio::test]
async fn completing_an_app_nobody_serves_is_not_found_and_tells_no_hook() {
    let harness = harness(&FakeConnectors::new());

    let (status, _) = harness
        .send("POST", "/connectors/app/nowhere/complete", "owner", None)
        .await;

    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(harness.connected.lock().unwrap().is_empty());
}

#[tokio::test]
async fn disable_rename_and_remove_round_trip() {
    let owner = user("owner");
    let fake = FakeConnectors::new()
        .with_catalog_app("linear")
        .with_connection(&owner, FakeConnection::app("linear"));
    let harness = harness(&fake);

    let (status, _) = harness
        .send(
            "PATCH",
            "/connectors/app/linear",
            "owner",
            Some(json!({"enabled": false})),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let linear = harness.find("owner", "app/linear").await.unwrap();
    assert_eq!(linear["status"], "disabled");

    let (status, _) = harness
        .send(
            "PATCH",
            "/connectors/app/linear",
            "owner",
            Some(json!({"enabled": true, "name": "Work Linear"})),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let linear = harness.find("owner", "app/linear").await.unwrap();
    assert_eq!(linear["status"], "connected");
    assert_eq!(linear["name"], "Work Linear");

    let (status, _) = harness
        .send("DELETE", "/connectors/app/linear", "owner", None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(harness.find("owner", "app/linear").await.is_none());
    assert_eq!(harness.removed.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn a_server_round_trips_by_its_key() {
    let harness = harness(&FakeConnectors::new());

    let (status, added) = harness
        .send(
            "POST",
            "/connectors",
            "owner",
            Some(json!({"url": "https://mcp.example.com/mcp/", "name": "Example"})),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let key = server_key("https://mcp.example.com/mcp");
    assert_eq!(added["key"], key.as_str());
    assert_eq!(
        added["target"],
        json!({"type": "server", "url": "https://mcp.example.com/mcp"})
    );

    let (status, step) = harness
        .send("POST", &format!("/connectors/{key}/connect"), "owner", None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(step["type"], "openUrl");

    let (status, completed) = harness
        .send(
            "POST",
            &format!("/connectors/{key}/complete"),
            "owner",
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(completed["key"], key.as_str());

    let (status, _) = harness
        .send(
            "PATCH",
            &format!("/connectors/{key}"),
            "owner",
            Some(json!({"name": "Renamed"})),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(
        harness.find("owner", &key).await.unwrap()["name"],
        "Renamed"
    );

    let (status, _) = harness
        .send("DELETE", &format!("/connectors/{key}"), "owner", None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(harness.list("owner").await.is_empty());
}

#[tokio::test]
async fn adding_a_server_that_is_not_a_url_is_refused() {
    let harness = harness(&FakeConnectors::new());

    for body in [
        json!({"url": "not a url", "name": "Broken"}),
        json!({"url": "ftp://example.com", "name": "Broken"}),
        json!({"url": "https://mcp.example.com/mcp", "name": "  "}),
    ] {
        let (status, _) = harness
            .send("POST", "/connectors", "owner", Some(body.clone()))
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    }
    assert!(harness.list("owner").await.is_empty());
}

#[tokio::test]
async fn a_key_the_user_does_not_hold_is_not_found() {
    let fake = FakeConnectors::new()
        .with_catalog_app("linear")
        .with_connection(&user("stranger"), FakeConnection::app("linear"));
    let harness = harness(&fake);
    let unknown_server = server_key("https://mcp.unknown.com/mcp");

    for (method, uri, body) in [
        (
            "PATCH",
            "/connectors/app/linear".to_owned(),
            Some(json!({"enabled": false})),
        ),
        ("DELETE", "/connectors/app/linear".to_owned(), None),
        ("DELETE", format!("/connectors/{unknown_server}"), None),
        (
            "POST",
            format!("/connectors/{unknown_server}/complete"),
            None,
        ),
    ] {
        let (status, _) = harness.send(method, &uri, "owner", body).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{method} {uri}");
    }

    // The other user's connection is untouched.
    let stranger = harness.find("stranger", "app/linear").await.unwrap();
    assert_eq!(stranger["status"], "connected");
    assert!(harness.removed.lock().unwrap().is_empty());
}

#[tokio::test]
async fn malformed_keys_are_bad_requests() {
    let harness = harness(&FakeConnectors::new());

    for uri in [
        "/connectors/app/Not%20A%20Slug",
        "/connectors/server/not-a-url",
        "/connectors/source/linear",
    ] {
        let (status, _) = harness.send("DELETE", uri, "owner", None).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{uri}");
    }
}

#[tokio::test]
async fn an_update_must_change_something() {
    let owner = user("owner");
    let fake = FakeConnectors::new()
        .with_catalog_app("linear")
        .with_connection(&owner, FakeConnection::app("linear"));
    let harness = harness(&fake);

    let (status, _) = harness
        .send("PATCH", "/connectors/app/linear", "owner", Some(json!({})))
        .await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn removing_github_unlinks_the_account() {
    let owner = user("owner");
    let fake = FakeConnectors::new().with_connection(&owner, FakeConnection::app("github"));
    let harness = harness(&fake);

    let (status, _) = harness
        .send("DELETE", "/connectors/app/github", "owner", None)
        .await;

    assert_eq!(status, StatusCode::OK);
    assert!(harness.find("owner", "app/github").await.is_none());
    assert_eq!(
        *harness.removed.lock().unwrap(),
        [ConnectorChange {
            user: owner,
            key: ConnectorKey::App(ConnectorId::parse("github").unwrap()),
        }]
    );
}

#[tokio::test]
async fn an_internal_service_removes_every_connection_of_an_agent_account() {
    const AGENT: &str = "teammate@agents.macro.invalid";
    let agent = user(AGENT);
    let fake = FakeConnectors::new()
        .with_connection(&agent, FakeConnection::app("github"))
        .with_connection(&agent, FakeConnection::app("linear"))
        .with_connection(&user("owner"), FakeConnection::app("linear"));
    let harness = harness(&fake);
    let path = format!(
        "/internal/connectors/user/{}",
        agent.as_ref().replace('|', "%7C").replace('@', "%40")
    );
    let remove = |key: Option<&'static str>| {
        let mut request = Request::builder().method("DELETE").uri(&path);
        if let Some(key) = key {
            request = request.header(macro_authorization_inbound::INTERNAL_API_KEY_HEADER, key);
        }
        harness
            .router
            .clone()
            .oneshot(request.body(Body::empty()).unwrap())
    };

    assert!(remove(None).await.unwrap().status().is_client_error());
    assert!(
        remove(Some("wrong"))
            .await
            .unwrap()
            .status()
            .is_client_error()
    );
    // Not even the account itself: a person removes one at a time.
    let (as_agent, _) = harness.send("DELETE", &path, AGENT, None).await;
    assert!(as_agent.is_client_error());
    assert_eq!(harness.list(AGENT).await.len(), 2);

    assert_eq!(
        remove(Some(INTERNAL_KEY)).await.unwrap().status(),
        StatusCode::NO_CONTENT
    );
    assert!(harness.list(AGENT).await.is_empty());
    assert_eq!(harness.list("owner").await.len(), 1);
    assert_eq!(harness.removed.lock().unwrap().len(), 2);

    assert_eq!(
        remove(Some(INTERNAL_KEY)).await.unwrap().status(),
        StatusCode::NO_CONTENT
    );
}

#[tokio::test]
async fn a_persons_account_is_not_closed_at_once() {
    let person = user("owner");
    let fake = FakeConnectors::new().with_connection(&person, FakeConnection::app("linear"));
    let harness = harness(&fake);
    let request = Request::builder()
        .method("DELETE")
        .uri("/internal/connectors/user/macro%7Cowner%40example.com")
        .header(
            macro_authorization_inbound::INTERNAL_API_KEY_HEADER,
            INTERNAL_KEY,
        )
        .body(Body::empty())
        .unwrap();

    let response = harness.router.clone().oneshot(request).await.unwrap();

    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    assert_eq!(harness.list("owner").await.len(), 1);
    assert!(harness.removed.lock().unwrap().is_empty());
}

/// The guard answers before the account id is parsed or the method matched.
#[tokio::test]
async fn account_removal_refuses_outside_callers_before_routing() {
    let harness = harness(&FakeConnectors::new());
    for (method, uri, internal_answer) in [
        (
            "GET",
            "/internal/connectors/user/macro%7Cowner%40example.com",
            StatusCode::METHOD_NOT_ALLOWED,
        ),
        (
            "DELETE",
            "/internal/connectors/user/not-a-user",
            StatusCode::BAD_REQUEST,
        ),
    ] {
        for (key, expected) in [
            (None, StatusCode::UNAUTHORIZED),
            (Some("wrong"), StatusCode::UNAUTHORIZED),
            (Some(INTERNAL_KEY), internal_answer),
        ] {
            let mut request = Request::builder().method(method).uri(uri);
            if let Some(key) = key {
                request = request.header(macro_authorization_inbound::INTERNAL_API_KEY_HEADER, key);
            }
            let response = harness
                .router
                .clone()
                .oneshot(request.body(Body::empty()).unwrap())
                .await
                .unwrap();
            assert_eq!(response.status(), expected, "{method} {uri} {key:?}");
        }
        let (as_user, _) = harness.send(method, uri, "owner", None).await;
        assert_eq!(as_user, StatusCode::FORBIDDEN, "{method} {uri}");
    }
    assert!(harness.removed.lock().unwrap().is_empty());
}

#[tokio::test]
async fn the_catalog_lists_apps_by_key() {
    let harness = harness(&FakeConnectors::new().with_catalog_app("linear"));

    let (status, page) = harness
        .send(
            "GET",
            "/connectors/catalog?search=lin&limit=5",
            "owner",
            None,
        )
        .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(page["incomplete"], false);
    let linear = &page["apps"][0];
    assert_eq!(linear["key"], "app/linear");
    assert_eq!(linear["slug"], "linear");
    assert_eq!(linear["availability"], "available");
    // No notice: the field is left out, and nothing says
    // `temporarilyUnavailable` any more.
    assert!(linear.get("notices").is_none());
    assert!(linear.get("notice").is_none());
    assert!(linear["source"].is_string());
    assert_eq!(linear["products"], json!([]));
}

#[tokio::test]
async fn the_apps_to_reconnect_are_no_route_of_their_own() {
    let harness = harness(&FakeConnectors::new());

    let (status, _) = harness
        .send("GET", "/connectors/replaced", "owner", None)
        .await;

    // The list's `mustReconnect` notices say it instead.
    assert_eq!(status, StatusCode::NOT_FOUND);
}

impl Harness {
    /// `send` with a user API key instead of a bearer token.
    async fn send_with_key(
        &self,
        method: &str,
        uri: &str,
        api_key: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let mut request = Request::builder()
            .method(method)
            .uri(uri)
            .header("x-macro-user-api-key", api_key);
        let body = match body {
            Some(body) => {
                request = request.header("content-type", "application/json");
                Body::from(body.to_string())
            }
            None => Body::empty(),
        };
        let response = self
            .router
            .clone()
            .oneshot(request.body(body).unwrap())
            .await
            .unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }
}

/// A connection outlasts the manager's access: an account manager's key may
/// not add a server, connect, complete, finish a callback or change one, while
/// the owner's session and own API key still do. Connectors are outside every
/// grant's scopes, so listing and removing are refused to it too.
#[tokio::test]
async fn an_account_managers_key_cannot_add_or_change_connections() {
    let owner = user("owner");
    let fake = FakeConnectors::new()
        .with_catalog_app("linear")
        .with_connection(&owner, FakeConnection::app("linear"));
    let harness = harness(&fake);
    let server = json!({"url": "https://mcp.example.com/mcp", "name": "Example"});
    let refused = [
        ("POST", "/connectors".to_owned(), Some(server.clone())),
        ("POST", "/connectors/app/linear/connect".to_owned(), None),
        ("POST", "/connectors/app/linear/complete".to_owned(), None),
        (
            "POST",
            "/connectors/callback".to_owned(),
            Some(json!({"state": "state", "code": "code"})),
        ),
        (
            "PATCH",
            "/connectors/app/linear".to_owned(),
            Some(json!({"enabled": false})),
        ),
    ];
    for (method, uri, body) in refused {
        let (status, answer) = harness.send_with_key(method, &uri, MANAGER_KEY, body).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{method} {uri}");
        assert_eq!(
            answer["message"],
            macro_authorization_inbound::ACCOUNT_MANAGER_NEVER_REFUSAL,
            "{method} {uri}"
        );
    }
    assert_eq!(harness.list("owner").await.len(), 1);

    let (status, _) = harness
        .send_with_key("POST", "/connectors", "mak_owner", Some(server))
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let (status, _) = harness
        .send(
            "PATCH",
            "/connectors/app/linear",
            "owner",
            Some(json!({"enabled": false})),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = harness
        .send_with_key("DELETE", "/connectors/app/linear", MANAGER_KEY, None)
        .await;
    // Connectors are outside every scope a manager's grant can hold, so even
    // a removal is refused to its key.
    assert_eq!(status, StatusCode::FORBIDDEN);
}

/// Adding a custom MCP server with a static API key returns it connected with
/// non-secret auth metadata, never leaks the secret on GET/POST, validates
/// header injection, and supports key rotation via PATCH.
#[tokio::test]
async fn custom_server_with_static_api_key_lifecycle() {
    let fake = FakeConnectors::new().with_catalog_app("linear");
    let harness = harness(&fake);

    // Header injection is refused with 400.
    let (status, _) = harness
        .send(
            "POST",
            "/connectors",
            "owner",
            Some(json!({
                "url": "https://api-key.example.com/mcp",
                "name": "Keyed",
                "auth": { "type": "apiKey", "apiKey": "sk_123\r\nX-Evil: 1" }
            })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Forbidden header name is refused with 400.
    let (status, _) = harness
        .send(
            "POST",
            "/connectors",
            "owner",
            Some(json!({
                "url": "https://api-key.example.com/mcp",
                "name": "Keyed",
                "auth": { "type": "apiKey", "apiKey": "sk_123", "headerName": "Host" }
            })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Valid Bearer API key succeeds immediately as connected and never leaks secret.
    let (status, created) = harness
        .send(
            "POST",
            "/connectors",
            "owner",
            Some(json!({
                "url": "https://api-key.example.com/mcp",
                "name": "Keyed",
                "auth": { "type": "apiKey", "apiKey": "Bearer sk_never_leak_1" }
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(created["status"], "connected");
    assert_eq!(created["auth"], json!({ "type": "apiKey" }));
    assert!(!created.to_string().contains("sk_never_leak_1"));

    let key = created["key"].as_str().unwrap().to_owned();
    let listed = harness.list("owner").await;
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0]["auth"], json!({ "type": "apiKey" }));
    assert!(
        !serde_json::to_string(&listed)
            .unwrap()
            .contains("sk_never_leak_1")
    );

    // Rotate to custom header via PATCH.
    let (status, _) = harness
        .send(
            "PATCH",
            &format!("/connectors/{key}"),
            "owner",
            Some(json!({
                "auth": {
                    "type": "apiKey",
                    "apiKey": "sk_never_leak_2",
                    "headerName": "X-API-Key"
                }
            })),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    let listed = harness.list("owner").await;
    assert_eq!(
        listed[0]["auth"],
        json!({ "type": "apiKey", "headerName": "x-api-key" })
    );
    assert!(
        !serde_json::to_string(&listed)
            .unwrap()
            .contains("sk_never_leak_2")
    );

    // PATCH with valid auth AND blank name fails atomically without mutating auth.
    let (status, _) = harness
        .send(
            "PATCH",
            &format!("/connectors/{key}"),
            "owner",
            Some(json!({
                "auth": { "type": "apiKey", "apiKey": "sk_should_not_commit" },
                "name": "   "
            })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let listed = harness.list("owner").await;
    assert_eq!(
        listed[0]["auth"],
        json!({ "type": "apiKey", "headerName": "x-api-key" }),
        "blank name must reject before committing auth update"
    );

    // Cannot set API key on a catalog app.
    let (status, _) = harness
        .send(
            "PATCH",
            "/connectors/app/linear",
            "owner",
            Some(json!({
                "auth": { "type": "apiKey", "apiKey": "sk_app_nope" }
            })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[test]
fn oauth_not_supported_maps_to_400_with_actionable_code() {
    let response = ConnectorsHttpError::Service(ConnectorsError::OAuthNotSupported).into_response();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
}

/// Apps held through a retired source are listed only as previous apps,
/// and forgetting them deletes those connections.
#[tokio::test]
async fn previous_apps_are_listed_apart_and_can_be_forgotten() {
    let owner = user("owner");
    let fake = FakeConnectors::new()
        .with_connection(&owner, FakeConnection::app("linear").named("Linear"))
        .with_source_status(
            integration_catalog::fake::HOSTED,
            integrations_core::serving::ServingStatus::Deprecated,
            None,
        );
    let harness = harness(&fake);

    assert!(harness.list("owner").await.is_empty());
    let (status, body) = harness
        .send("GET", "/connectors/previous", "owner", None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body,
        json!([{
            "slug": "linear",
            "name": "Linear",
            "iconUrl": body[0]["iconUrl"].clone(),
            "connectable": false,
        }])
    );

    let (status, _) = harness
        .send("DELETE", "/connectors/previous", "owner", None)
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, body) = harness
        .send("GET", "/connectors/previous", "owner", None)
        .await;
    assert_eq!(body, json!([]));
}
