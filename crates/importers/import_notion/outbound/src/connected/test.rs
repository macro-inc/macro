use std::sync::Arc;
use std::time::Duration;

use connectors_core::models::ApiResponse;
use http::{HeaderMap, Method, StatusCode};
use macro_user_id::user_id::MacroUserIdStr;
use tokio::time::Instant;
use {connectors_outbound::fake::FakeConnection, connectors_outbound::fake::FakeConnectors};

use super::ConnectedNotion;
use import_notion_core::model::NotionId;
use import_notion_core::ports::{NotionApi, NotionConnections, TransportClass};

const EMPTY_DATABASE: &str = r#"{"object":"database","data_sources":[]}"#;

fn user() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from_email("caller@example.com").unwrap()
}

fn connections(
    fake: &FakeConnectors,
) -> ConnectedNotion<connectors_outbound::composition::Connectors> {
    ConnectedNotion::new(Arc::new(fake.build()))
}

#[tokio::test(start_paused = true)]
async fn a_connected_user_reaches_notion_through_their_connection_with_one_pacer() {
    let fake = FakeConnectors::new().with_connection(
        &user(),
        FakeConnection::app("notion").answering(StatusCode::OK, EMPTY_DATABASE),
    );
    let connections = connections(&fake);
    let started = Instant::now();

    let first = connections.for_user(&user()).await.unwrap().unwrap();
    let second = connections.for_user(&user()).await.unwrap().unwrap();
    let database = NotionId::parse("d9824bdc84454327be8b5b47500af6ce").unwrap();
    let (a, b) = tokio::join!(
        first.database_sources(&database),
        second.database_sources(&database)
    );

    assert_eq!(a.unwrap(), vec![]);
    assert_eq!(b.unwrap(), vec![]);
    let calls = fake.api_calls();
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[0].method, Method::GET);
    assert_eq!(
        calls[0].url,
        "https://api.notion.com/v1/databases/d9824bdc84454327be8b5b47500af6ce"
    );
    assert_eq!(
        calls[0].headers,
        HeaderMap::from_iter([
            (
                http::HeaderName::from_static("notion-version"),
                http::HeaderValue::from_static("2026-03-11"),
            ),
            (
                http::header::CONTENT_TYPE,
                http::HeaderValue::from_static("application/json"),
            ),
        ])
    );
    // Two clients of the same user's connection share its pacer.
    assert_eq!(Instant::now() - started, Duration::from_millis(340));
}

#[tokio::test(start_paused = true)]
async fn a_rate_limit_is_retried_after_notion_says() {
    let mut limited = ApiResponse {
        status: StatusCode::TOO_MANY_REQUESTS,
        headers: HeaderMap::new(),
        body: "{}".into(),
    };
    limited
        .headers
        .insert(http::header::RETRY_AFTER, "5".parse().unwrap());
    let fake = FakeConnectors::new().with_connection(
        &user(),
        FakeConnection::app("notion")
            .answering(StatusCode::OK, EMPTY_DATABASE)
            .answering_in_turn([limited]),
    );
    let api = connections(&fake).for_user(&user()).await.unwrap().unwrap();
    let started = Instant::now();

    let database = NotionId::parse("d9824bdc84454327be8b5b47500af6ce").unwrap();
    assert_eq!(api.database_sources(&database).await.unwrap(), vec![]);
    assert_eq!(fake.api_calls().len(), 2);
    assert!(Instant::now() - started >= Duration::from_secs(5));
}

/// Notion is reached only through a connection the connectors services
/// count and that provides Notion's API; anything else is "no Notion".
#[tokio::test]
async fn without_a_usable_connection_with_api_access_there_is_no_notion() {
    let user = user();
    let unconnected = FakeConnectors::new().with_catalog_app("notion");
    let disabled =
        FakeConnectors::new().with_connection(&user, FakeConnection::app("notion").disabled());
    let needs_reauth =
        FakeConnectors::new().with_connection(&user, FakeConnection::app("notion").needs_reauth());
    // An old native Notion server is a server added by URL now: no API.
    let native_server = FakeConnectors::new()
        .with_catalog_app("notion")
        .with_connection(&user, FakeConnection::server("https://mcp.notion.com/mcp"));
    // A flagged user's tools-only Connect app has no API.
    let tools_only = FakeConnectors::new()
        .with_service_app("notion", false)
        .with_connector_service_on(&user)
        .with_connection(&user, FakeConnection::app("notion"));

    for fake in [
        unconnected,
        disabled,
        needs_reauth,
        native_server,
        tools_only,
    ] {
        assert!(connections(&fake).for_user(&user).await.unwrap().is_none());
    }

    // A flagged user's Connect app with API access reaches Notion.
    let connect = FakeConnectors::new()
        .with_service_app("notion", true)
        .with_connector_service_on(&user)
        .with_connection(&user, FakeConnection::app("notion"));
    assert!(
        connections(&connect)
            .for_user(&user)
            .await
            .unwrap()
            .is_some()
    );
}

/// A request through a source's client that reports through anyhow fails
/// as such a client reports it: a reqwest error under anyhow context, inside
/// a report.
fn through_the_proxy(error: reqwest::Error) -> connectors_core::models::ConnectorsError {
    use anyhow::Context as _;
    use rootcause::prelude::IntoRootcause as _;
    let failed: anyhow::Result<()> = Err(error).context("calling the connection's proxy");
    connectors_core::models::ConnectorsError::Internal(failed.into_rootcause().unwrap_err())
}

#[tokio::test]
async fn a_timeout_and_a_refused_connection_are_told_apart_from_other_failures() {
    // Accepts the connection and never answers.
    let silent = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let silent_address = silent.local_addr().unwrap();
    // Nothing listens here once the listener is dropped.
    let closed = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let closed_address = closed.local_addr().unwrap();
    drop(closed);
    let http = reqwest::Client::builder()
        .timeout(Duration::from_millis(100))
        .build()
        .unwrap();

    let timed_out = http
        .get(format!("http://{silent_address}/"))
        .send()
        .await
        .unwrap_err();
    let refused = http
        .get(format!("http://{closed_address}/"))
        .send()
        .await
        .unwrap_err();

    assert_eq!(
        super::transport_class(&through_the_proxy(timed_out)),
        TransportClass::Timeout
    );
    assert_eq!(
        super::transport_class(&through_the_proxy(refused)),
        TransportClass::Connect
    );
    assert_eq!(
        super::transport_class(&connectors_core::models::ConnectorsError::Internal(
            rootcause::report!("the proxy answered something else").into_dynamic()
        )),
        TransportClass::Other
    );
    assert_eq!(
        super::transport_class(&connectors_core::models::ConnectorsError::NeedsReauth(
            connectors_core::models::ConnectorKey::App(
                connectors_core::models::ConnectorId::parse("notion").unwrap()
            )
        )),
        TransportClass::NeedsReauth
    );
    let notion = || {
        connectors_core::models::ConnectorKey::App(
            connectors_core::models::ConnectorId::parse("notion").unwrap(),
        )
    };
    assert_eq!(
        super::transport_class(&connectors_core::models::ConnectorsError::MissingScope {
            key: notion(),
            needed: vec!["read_content".to_owned()],
        }),
        TransportClass::NeedsReauth,
        "a grant without a read scope is mended by authorizing again"
    );
    assert_eq!(
        super::transport_class(&connectors_core::models::ConnectorsError::Unavailable(
            notion()
        )),
        TransportClass::Other
    );
    drop(silent);
}
