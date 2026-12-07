use super::*;
use crate::ConnectorChange;
use crate::dto::{ImportSurface, key_string};
use crate::test_support::{INTERNAL_KEY, NameIsToken, authorization, services, user};
use axum::body::{Body, to_bytes};
use axum::http::Request;
use connectors_core::models::{ConnectorId, Revocation, ServerUrl};
use connectors_outbound::fake::{FakeConnection, FakeConnectors};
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

/// Every field of a listed connector: no source, no provider.
const CONNECTOR_FIELDS: [&str; 10] = [
    "accountLabel",
    "api",
    "connectable",
    "importAvailable",
    "importConnectable",
    "key",
    "mcp",
    "name",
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
async fn the_list_shows_what_the_user_holds_and_never_a_source() {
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
        let mut fields: Vec<&str> = connector
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        fields.sort_unstable();
        assert_eq!(fields, CONNECTOR_FIELDS, "{connector}");
    }

    let linear = harness.find("owner", "app/linear").await.unwrap();
    assert_eq!(linear["status"], "connected");
    assert_eq!(linear["api"], true);
    assert_eq!(linear["importAvailable"], true);
    assert_eq!(linear["target"], json!({"type": "app", "slug": "linear"}));

    // An overlaid app reads as the app, not as the server behind it.
    let figma = harness.find("owner", "app/figma").await.unwrap();
    assert_eq!(figma["status"], "connected");
    assert_eq!(figma["api"], false);

    let github = harness.find("owner", "app/github").await.unwrap();
    assert_eq!(github["status"], "needsReauth");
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

/// An import's connect names the surface it is for, which reaches the
/// source; Settings' connect sends no body and names none.
#[tokio::test]
async fn connecting_for_a_surface_passes_it_to_the_source() {
    let fake = FakeConnectors::new().with_service_app("notion", true);
    let harness = harness(&fake);
    let url_of = |body: &Value| url::Url::parse(body["url"].as_str().unwrap()).unwrap();
    let surface_of = |url: &url::Url| {
        url.query_pairs()
            .find(|(name, _)| name == "surface")
            .map(|(_, value)| value.into_owned())
    };

    let (status, body) = harness
        .send(
            "POST",
            "/connectors/app/notion/connect",
            "owner",
            Some(json!({"surface": "api"})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(surface_of(&url_of(&body)).as_deref(), Some("api"));

    let (status, body) = harness
        .send("POST", "/connectors/app/notion/connect", "owner", None)
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(surface_of(&url_of(&body)), None);

    let (status, body) = harness
        .send(
            "POST",
            "/connectors/app/notion/connect",
            "owner",
            Some(json!({})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(surface_of(&url_of(&body)), None);

    let (status, _) = harness
        .send(
            "POST",
            "/connectors/app/notion/connect",
            "owner",
            Some(json!({"surface": "everything"})),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    // An import entry point asks for what the app's importer reads: Linear's
    // reads the API here; Notion has no importer here, so its default.
    let fake = FakeConnectors::new()
        .with_service_app("notion", true)
        .with_service_app("linear", true);
    let importing = self::harness(&fake);
    let (status, body) = importing
        .send(
            "POST",
            "/connectors/app/linear/connect",
            "owner",
            Some(json!({"surface": "import"})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(surface_of(&url_of(&body)).as_deref(), Some("api"));
    let (_, body) = importing
        .send(
            "POST",
            "/connectors/app/notion/connect",
            "owner",
            Some(json!({"surface": "import"})),
        )
        .await;
    assert_eq!(surface_of(&url_of(&body)), None);

    // The web's fetch marks every POST as JSON, a bodiless one too.
    let bodiless = harness
        .router
        .clone()
        .oneshot(
            Request::post("/connectors/app/notion/connect")
                .header("authorization", "Bearer owner")
                .header("content-type", "application/json")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(bodiless.status(), StatusCode::OK);
}

/// GitHub is no special case: the answer is a page to open, the app's own
/// link page for a user the account link counts for, and the connector
/// service's page for a user on the service.
#[tokio::test]
async fn connecting_github_answers_the_page_of_the_source_that_counts() {
    let flagged = user("flagged");
    let fake = FakeConnectors::new()
        .with_service_app("github", false)
        .with_connector_service_off(&user("owner"))
        .with_connector_service_on(&flagged);
    let harness = harness(&fake);

    let (status, linked) = harness
        .send("POST", "/connectors/app/github/connect", "owner", None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        linked,
        json!({"type": "openUrl", "url": connectors_outbound::fake::source::FAKE_GITHUB_LINK_PAGE})
    );

    let (status, on_connect) = harness
        .send("POST", "/connectors/app/github/connect", "flagged", None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(on_connect["type"], "openUrl");
    assert!(
        on_connect["url"]
            .as_str()
            .unwrap()
            .starts_with("https://connect.fake.test/")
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

/// The connector service's `Connected` event can store a connection before
/// the browser's completion does; the event told the hook, so completing
/// answers the connection without telling it again.
#[tokio::test]
async fn completing_a_connection_already_recorded_tells_no_hook() {
    let owner = user("owner");
    let fake = FakeConnectors::new()
        .with_catalog_app("linear")
        .with_connection(&owner, FakeConnection::app("linear"));
    let harness = harness(&fake);

    let (status, body) = harness
        .send("POST", "/connectors/app/linear/complete", "owner", None)
        .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["key"], "app/linear");
    assert!(harness.connected.lock().unwrap().is_empty());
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

    let (status, removed) = harness
        .send("DELETE", "/connectors/app/linear", "owner", None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(removed, json!({"revocation": "revoked"}));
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

/// Deleting an account removes (and revokes) everything it holds, a
/// person's included, and no one else's; internal callers only.
#[tokio::test]
async fn deleting_an_account_removes_its_connections() {
    let person = user("owner");
    let fake = FakeConnectors::new()
        .with_connection(&person, FakeConnection::app("linear"))
        .with_connection(&person, FakeConnection::app("notion"))
        .with_connection(&user("other"), FakeConnection::app("linear"));
    let harness = harness(&fake);
    let path = "/internal/connectors/deleted/user/macro%7Cowner%40example.com";
    let delete = |key: &'static str| {
        harness.router.clone().oneshot(
            Request::builder()
                .method("DELETE")
                .uri(path)
                .header(macro_authorization_inbound::INTERNAL_API_KEY_HEADER, key)
                .body(Body::empty())
                .unwrap(),
        )
    };

    assert!(delete("wrong").await.unwrap().status().is_client_error());
    let (as_owner, _) = harness.send("DELETE", path, "owner", None).await;
    assert!(as_owner.is_client_error());
    assert_eq!(harness.list("owner").await.len(), 2);

    assert_eq!(
        delete(INTERNAL_KEY).await.unwrap().status(),
        StatusCode::NO_CONTENT
    );
    assert!(harness.list("owner").await.is_empty());
    assert_eq!(harness.list("other").await.len(), 1);
    assert_eq!(harness.removed.lock().unwrap().len(), 2);
    // Again, holding nothing: done.
    assert_eq!(
        delete(INTERNAL_KEY).await.unwrap().status(),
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

#[tokio::test]
async fn the_catalog_lists_apps_by_key() {
    let harness = harness(&FakeConnectors::new());

    let (status, page) = harness
        .send(
            "GET",
            "/connectors/catalog?search=lin&limit=5",
            "owner",
            None,
        )
        .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(page["nextCursor"], "page-2");
    assert_eq!(
        page["apps"][0],
        json!({
            "key": "app/linear",
            "slug": "linear",
            "name": "Linear",
            "description": "Linear from the directory",
            "iconUrl": null,
            "categories": ["Productivity"],
        })
    );
}

/// Removing says what became of the grant at the app, so the user can be
/// told to revoke it there when Macro could not.
#[tokio::test]
async fn removing_says_whether_the_grant_was_revoked() {
    let owner = user("owner");
    let fake = FakeConnectors::new()
        .with_catalog_app("notion")
        .with_catalog_app("linear")
        .with_connection(
            &owner,
            FakeConnection::app("notion").revoking(Revocation::NotRevocable),
        )
        .with_connection(
            &owner,
            FakeConnection::app("linear").revoking(Revocation::Failed),
        );
    let harness = harness(&fake);

    for (key, revocation) in [("app/notion", "notRevocable"), ("app/linear", "failed")] {
        let (status, removed) = harness
            .send("DELETE", &format!("/connectors/{key}"), "owner", None)
            .await;
        assert_eq!(status, StatusCode::OK, "{key}");
        assert_eq!(removed, json!({"revocation": revocation}), "{key}");
    }
}
