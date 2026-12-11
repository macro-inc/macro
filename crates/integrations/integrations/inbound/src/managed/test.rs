use super::*;
use crate::test_support::{NameIsToken, authorization, services, user};
use axum::body::{Body, to_bytes};
use axum::http::Request;
use integration_catalog::fake::{FakeConnection, FakeConnectors};
use serde_json::{Value, json};
use tower::ServiceExt as _;

/// `owner` manages `teammate`'s connections; nobody else manages anyone's.
struct OwnerManagesTeammate;

impl ManagedAccounts for OwnerManagesTeammate {
    fn manages<'a>(
        &'a self,
        manager: &'a MacroUserIdStr<'static>,
        account: &'a MacroUserIdStr<'static>,
    ) -> Pin<Box<dyn Future<Output = Result<bool, rootcause::Report>> + Send + 'a>> {
        Box::pin(async move { Ok(*manager == user("owner") && *account == user(AGENT)) })
    }

    fn managed_by<'a>(
        &'a self,
        manager: &'a MacroUserIdStr<'static>,
    ) -> Pin<
        Box<
            dyn Future<Output = Result<Vec<MacroUserIdStr<'static>>, rootcause::Report>>
                + Send
                + 'a,
        >,
    > {
        Box::pin(async move {
            Ok(if *manager == user("owner") {
                vec![user(AGENT)]
            } else {
                Vec::new()
            })
        })
    }

    fn is_managed<'a>(
        &'a self,
        account: &'a MacroUserIdStr<'static>,
    ) -> Pin<Box<dyn Future<Output = Result<bool, rootcause::Report>> + Send + 'a>> {
        Box::pin(async move { Ok(*account == user(AGENT)) })
    }
}

/// A directory of managed accounts that is down.
struct DirectoryDown;

impl ManagedAccounts for DirectoryDown {
    fn manages<'a>(
        &'a self,
        _: &'a MacroUserIdStr<'static>,
        _: &'a MacroUserIdStr<'static>,
    ) -> Pin<Box<dyn Future<Output = Result<bool, rootcause::Report>> + Send + 'a>> {
        Box::pin(async { Err(rootcause::report!("directory down")) })
    }

    fn managed_by<'a>(
        &'a self,
        _: &'a MacroUserIdStr<'static>,
    ) -> Pin<
        Box<
            dyn Future<Output = Result<Vec<MacroUserIdStr<'static>>, rootcause::Report>>
                + Send
                + 'a,
        >,
    > {
        Box::pin(async { Err(rootcause::report!("directory down")) })
    }

    fn is_managed<'a>(
        &'a self,
        _: &'a MacroUserIdStr<'static>,
    ) -> Pin<Box<dyn Future<Output = Result<bool, rootcause::Report>> + Send + 'a>> {
        Box::pin(async { Err(rootcause::report!("directory down")) })
    }
}

/// The managed routes and `/connectors`, as the harness mounts them.
fn router(fake: &FakeConnectors) -> Router {
    router_over(fake, std::sync::Arc::new(OwnerManagesTeammate))
}

fn router_over(fake: &FakeConnectors, managed: std::sync::Arc<dyn ManagedAccounts>) -> Router {
    let (connectors, catalog) = services(fake);
    let state: ConnectorsRouterState<_, _, NameIsToken> =
        ConnectorsRouterState::new(connectors, catalog, authorization())
            .with_managed_accounts(managed);
    managed_connectors_router(state.clone()).merge(crate::axum_router::connectors_router(state))
}

async fn send(
    router: &Router,
    method: &str,
    uri: &str,
    token: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
    send_with(router, method, uri, token, body, &[]).await
}

async fn send_with(
    router: &Router,
    method: &str,
    uri: &str,
    token: &str,
    body: Option<Value>,
    headers: &[(&str, &str)],
) -> (StatusCode, Value) {
    let mut request = Request::builder()
        .method(method)
        .uri(uri)
        .header("authorization", format!("Bearer {token}"));
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    let body = match body {
        Some(body) => {
            request = request.header("content-type", "application/json");
            Body::from(body.to_string())
        }
        None => Body::empty(),
    };
    let response = router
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

/// The teammate's sign-in name: an agent teammate's account.
const AGENT: &str = "teammate@agents.macro.invalid";

/// The teammate's path segment: its user id, percent-encoded.
const TEAMMATE: &str = "/teammates/macro%7Cteammate%40agents.macro.invalid/connectors";

#[tokio::test]
async fn an_owner_sees_and_changes_their_teammates_connections_not_their_own() {
    let fake = FakeConnectors::new()
        .with_catalog_app("linear")
        .with_catalog_app("notion")
        .with_connection(&user(AGENT), FakeConnection::app("linear"))
        .with_connection(&user("owner"), FakeConnection::app("notion"));
    let router = router(&fake);

    let (status, listed) = send(&router, "GET", TEAMMATE, "owner", None).await;
    assert_eq!(status, StatusCode::OK);
    let keys: Vec<_> = listed
        .as_array()
        .unwrap()
        .iter()
        .map(|connector| connector["key"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(keys, vec!["app/linear".to_owned()]);

    let (status, _) = send(
        &router,
        "DELETE",
        &format!("{TEAMMATE}/app/linear"),
        "owner",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (_, listed) = send(&router, "GET", TEAMMATE, "owner", None).await;
    assert!(listed.as_array().unwrap().is_empty());
}

#[tokio::test]
async fn an_owner_connects_and_adds_a_server_for_their_teammate() {
    let fake = FakeConnectors::new().with_catalog_app("linear");
    let router = router(&fake);

    let (status, step) = send(
        &router,
        "POST",
        &format!("{TEAMMATE}/app/linear/connect"),
        "owner",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(step["type"], "openUrl");

    let (status, added) = send(
        &router,
        "POST",
        TEAMMATE,
        "owner",
        Some(json!({"url": "https://mcp.example.com/mcp", "name": "Example"})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(added["name"], "Example");
}

/// A provider outage answers 503 on a teammate's routes too, as on the
/// owner's own.
#[tokio::test]
async fn connecting_for_a_teammate_while_its_source_is_down_is_unavailable() {
    let fake = FakeConnectors::new()
        .with_catalog_app("linear")
        .with_source_down(integration_catalog::fake::HOSTED);
    let router = router(&fake);

    let (status, body) = send(
        &router,
        "POST",
        &format!("{TEAMMATE}/app/linear/connect"),
        "owner",
        None,
    )
    .await;

    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body["code"], "upstream_unavailable");
    assert_eq!(
        body["message"],
        "Linear can't be connected right now. Try again in a few minutes."
    );
}

#[tokio::test]
async fn an_owner_cannot_connect_github_through_the_account_link_for_their_teammate() {
    // The link page links whoever is signed in: the owner's own GitHub.
    let fake = FakeConnectors::new();
    let router = router(&fake);

    let (status, _) = send(
        &router,
        "POST",
        &format!("{TEAMMATE}/app/github/connect"),
        "owner",
        None,
    )
    .await;

    assert_eq!(status, StatusCode::CONFLICT);
}

#[tokio::test]
async fn anyone_else_finds_no_such_account() {
    let fake = FakeConnectors::new()
        .with_catalog_app("linear")
        .with_connection(&user(AGENT), FakeConnection::app("linear"));
    let router = router(&fake);

    for (method, uri) in [
        ("GET", TEAMMATE.to_owned()),
        ("DELETE", format!("{TEAMMATE}/app/linear")),
        ("POST", format!("{TEAMMATE}/app/linear/connect")),
    ] {
        let (status, _) = send(&router, method, &uri, "stranger", None).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{method} {uri}");
    }
    let (status, _) = send(
        &router,
        "GET",
        "/teammates/macro%7Cowner%40example.com/connectors",
        "owner",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (_, listed) = send(&router, "GET", TEAMMATE, "owner", None).await;
    assert_eq!(listed.as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn a_teammate_cannot_change_its_own_connections() {
    let fake = FakeConnectors::new()
        .with_catalog_app("linear")
        .with_connection(&user(AGENT), FakeConnection::app("linear"));
    let router = router(&fake);

    for (method, uri, body) in [
        (
            "POST",
            "/connectors",
            Some(json!({"url": "https://mcp.example.com/mcp", "name": "Example"})),
        ),
        ("POST", "/connectors/app/linear/connect", None),
        ("DELETE", "/connectors/app/linear", None),
        (
            "PATCH",
            "/connectors/app/linear",
            Some(json!({"enabled": false})),
        ),
    ] {
        let (status, _) = send(&router, method, uri, AGENT, body).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{method} {uri}");
    }
    // It can still see them, and a person still changes their own.
    let (status, listed) = send(&router, "GET", "/connectors", AGENT, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(listed.as_array().unwrap().len(), 1);
    let (status, _) = send(
        &router,
        "POST",
        "/connectors/app/linear/connect",
        "owner",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn a_program_cannot_manage_a_teammates_connections_for_its_owner() {
    let fake = FakeConnectors::new()
        .with_catalog_app("linear")
        .with_connection(&user(AGENT), FakeConnection::app("linear"));
    let router = router(&fake);

    let (status, _) = send_with(
        &router,
        "DELETE",
        &format!("{TEAMMATE}/app/linear"),
        "owner",
        None,
        &[(macro_authorization_inbound::CODE_EXECUTION_HEADER, "1")],
    )
    .await;

    assert_eq!(status, StatusCode::FORBIDDEN);
    let (_, listed) = send(&router, "GET", TEAMMATE, "owner", None).await;
    assert_eq!(listed.as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn an_owner_adds_only_an_https_server_for_their_teammate() {
    let fake = FakeConnectors::new();
    let router = router(&fake);

    let (status, refused) = send(
        &router,
        "POST",
        TEAMMATE,
        "owner",
        Some(json!({"url": "http://mcp.example.com/mcp", "name": "Example"})),
    )
    .await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(refused["message"].as_str().unwrap().contains("https"));
    let (_, listed) = send(&router, "GET", TEAMMATE, "owner", None).await;
    assert!(listed.as_array().unwrap().is_empty());
}

#[tokio::test]
async fn a_persons_change_never_waits_on_the_managed_directory() {
    let fake = FakeConnectors::new().with_catalog_app("linear");
    let router = router_over(&fake, std::sync::Arc::new(DirectoryDown));

    let (status, _) = send(
        &router,
        "POST",
        "/connectors/app/linear/connect",
        "owner",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = send(
        &router,
        "POST",
        "/connectors",
        "owner",
        Some(json!({"url": "http://mcp.example.com/mcp", "name": "Example"})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);

    // A teammate's change does wait on it, and fails while it is down.
    let (status, _) = send(
        &router,
        "POST",
        "/connectors/app/linear/connect",
        AGENT,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
}
