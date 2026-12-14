use super::*;
use crate::test_support::{INTERNAL_KEY, NameIsToken, authorization};
use axum::body::{Body, to_bytes};
use axum::http::Request;
use integrations_core::catalog_admin::CatalogAdmin;
use integrations_core::models::{ConnectStep, ConnectorKey};
use integrations_core::ports::{CatalogChange, CatalogWriter};
use integrations_core::serving::SourceApp;
use integrations_core::source::{
    ApiTraits, ConnectRequest, ConnectionChange, Finish, Finished, Provider, Registered, Removal,
    RemoveMode, Source, SourceConnection, SourceInfo, SourceSet, UserId,
};
use rootcause::{Report, report};
use serde_json::{Value, json};
use std::sync::Mutex;
use tower::ServiceExt as _;

const HOSTED: SourceId = SourceId::new("hosted");
const BROKER: SourceId = SourceId::new("broker");
const DEPRECATED: SourceId = SourceId::new("old_broker");

/// Linear served by the hosted source, with a deprecated row on an old one.
fn table() -> CatalogTable {
    let row = |source| {
        IntegrationRow::healthy(
            ConnectorId::parse("linear").unwrap(),
            source,
            SourceAppId::parse("linear").unwrap(),
        )
    };
    CatalogTable::new(
        [HOSTED, BROKER, DEPRECATED]
            .into_iter()
            .map(SourceState::healthy),
        [
            row(HOSTED),
            row(DEPRECATED).with_status(ServingStatus::Deprecated),
        ],
    )
    .unwrap()
    .with_apps([
        IntegrationApp::named(ConnectorId::parse("linear").unwrap(), "Linear")
            .described("Issue tracking."),
    ])
}

/// A source listing Linear with fixed endpoints; nothing else is asked.
struct Listing(SourceId, &'static [&'static str]);

#[async_trait::async_trait]
impl Source<()> for Listing {
    fn info(&self) -> SourceInfo {
        SourceInfo {
            id: self.0,
            provider: Provider {
                key: "test",
                name: "Test",
                third_party: false,
            },
            api: ApiTraits::default(),
        }
    }

    async fn apps(&self) -> Result<Vec<SourceApp>, Report> {
        Ok(vec![SourceApp::new(
            SourceAppId::parse("linear").unwrap(),
            self.1.iter().map(|name| EndpointName::parse(name).unwrap()),
            integrations_core::serving::Icon::parse("https://icons.example.com/linear.png")
                .unwrap(),
        )])
    }

    async fn connections(&self, _user: &UserId) -> Result<Vec<SourceConnection<()>>, Report> {
        Err(report!("not used by the write path"))
    }

    async fn connect(&self, _request: ConnectRequest<'_>) -> Result<ConnectStep, Report> {
        Err(report!("not used by the write path"))
    }

    async fn finish(&self, _finish: Finish<'_>) -> Result<Option<Finished>, Report> {
        Err(report!("not used by the write path"))
    }

    async fn update(
        &self,
        _user: &UserId,
        _key: &ConnectorKey,
        _change: &ConnectionChange,
    ) -> Result<(), Report> {
        Err(report!("not used by the write path"))
    }

    async fn remove(
        &self,
        _user: &UserId,
        _key: &ConnectorKey,
        _mode: RemoveMode,
    ) -> Result<Removal, Report> {
        Err(report!("not used by the write path"))
    }
}

#[derive(Default)]
struct Recorder(Mutex<Vec<(CatalogChange, String, String)>>);

#[async_trait::async_trait]
impl CatalogWriter for Recorder {
    async fn write(
        &self,
        change: CatalogChange,
        _checked: Option<&CatalogTable>,
        set_by: &str,
        reason: &str,
    ) -> Result<(), rootcause::Report> {
        self.0
            .lock()
            .unwrap()
            .push((change, set_by.to_owned(), reason.to_owned()));
        Ok(())
    }
}

struct Harness {
    router: Router,
    written: Arc<Recorder>,
}

fn harness() -> Harness {
    let written = Arc::new(Recorder::default());
    let sources = SourceSet::new(vec![
        Registered::new(Arc::new(Listing(HOSTED, &["api", "mcp"])) as Arc<dyn Source<()>>),
        Registered::new(Arc::new(Listing(BROKER, &["api"]))),
        Registered::new(Arc::new(Listing(DEPRECATED, &["api", "mcp"]))),
    ])
    .unwrap();
    let admin = CatalogAdmin::new(
        Arc::new(sources),
        Arc::clone(&written) as Arc<dyn CatalogWriter>,
        Arc::new(table()),
    );
    let state: CatalogAdminRouterState<NameIsToken> =
        CatalogAdminRouterState::new(Arc::new(admin), authorization());
    Harness {
        router: catalog_admin_router(state),
        written,
    }
}

impl Harness {
    async fn send(
        &self,
        method: &str,
        uri: &str,
        key: Option<&str>,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let mut request = Request::builder().method(method).uri(uri);
        if let Some(key) = key {
            request = request.header(macro_authorization_inbound::INTERNAL_API_KEY_HEADER, key);
        }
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

    fn changes(&self) -> Vec<(CatalogChange, String, String)> {
        self.written.0.lock().unwrap().clone()
    }
}

#[tokio::test]
async fn only_internal_callers_reach_the_catalog() {
    let harness = harness();

    for key in [None, Some("wrong")] {
        let (status, _) = harness
            .send("GET", "/internal/connectors/catalog", key, None)
            .await;
        assert!(status.is_client_error(), "{key:?}: {status}");
    }
    let (status, _) = harness
        .send(
            "PUT",
            "/internal/connectors/catalog/sources/broker",
            Some("wrong"),
            Some(json!({"status": "degraded", "setBy": "x", "reason": "y"})),
        )
        .await;
    assert!(status.is_client_error());
    assert!(harness.changes().is_empty());
}

#[tokio::test]
async fn outside_callers_are_refused_before_routing() {
    let harness = harness();
    // Each internal answer comes from routing, path parsing or the body: an
    // outside caller learns none of them.
    for (method, uri, internal_answer) in [
        (
            "DELETE",
            "/internal/connectors/catalog",
            StatusCode::METHOD_NOT_ALLOWED,
        ),
        (
            "PUT",
            "/internal/connectors/catalog/sources/broker",
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
        ),
        (
            "POST",
            "/internal/connectors/catalog/integrations/linear/move",
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
        ),
        (
            "PUT",
            "/internal/connectors/catalog/apps/linear",
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
        ),
    ] {
        for (key, expected) in [
            (None, StatusCode::UNAUTHORIZED),
            (Some("wrong"), StatusCode::UNAUTHORIZED),
            (Some(INTERNAL_KEY), internal_answer),
        ] {
            let (status, _) = harness.send(method, uri, key, None).await;
            assert_eq!(status, expected, "{method} {uri} {key:?}");
        }
        let response = harness
            .router
            .clone()
            .oneshot(
                Request::builder()
                    .method(method)
                    .uri(uri)
                    .header("authorization", "Bearer owner")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::FORBIDDEN, "{method} {uri}");
    }
    assert!(harness.changes().is_empty());
}

#[tokio::test]
async fn the_tables_are_read_whole() {
    let harness = harness();

    let (status, body) = harness
        .send(
            "GET",
            "/internal/connectors/catalog",
            Some(INTERNAL_KEY),
            None,
        )
        .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["sources"].as_array().unwrap().len(), 3);
    let rows = body["integrations"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["integration"], "linear");
    assert_eq!(rows[0]["source"], "hosted");
    assert_eq!(rows[0]["sourceApp"], "linear");
    assert_eq!(rows[0]["status"], "healthy");
    assert!(rows[0].get("partOf").is_none());
    assert_eq!(rows[1]["source"], "old_broker");
    assert_eq!(rows[1]["status"], "deprecated");
    let apps = body["apps"].as_array().unwrap();
    assert_eq!(apps.len(), 1);
    assert_eq!(apps[0]["integration"], "linear");
    assert_eq!(apps[0]["name"], "Linear");
    assert_eq!(apps[0]["description"], "Issue tracking.");
    assert_eq!(apps[0]["iconUrl"], Value::Null);
}

#[tokio::test]
async fn a_source_outage_is_written_with_who_and_why() {
    let harness = harness();

    let (status, _) = harness
        .send(
            "PUT",
            "/internal/connectors/catalog/sources/broker",
            Some(INTERNAL_KEY),
            Some(json!({
                "status": "degraded",
                "userCopy": "Some apps are having trouble.",
                "setBy": "oncall",
                "reason": "vendor incident",
            })),
        )
        .await;

    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(
        harness.changes(),
        vec![(
            CatalogChange::SourceStatus {
                source: BROKER,
                status: ServingStatus::Degraded,
                user_copy: Some("Some apps are having trouble.".to_owned()),
            },
            "oncall".to_owned(),
            "vendor incident".to_owned(),
        )]
    );
}

#[tokio::test]
async fn unknown_values_are_bad_requests() {
    let harness = harness();
    let note = |body: Value| {
        let mut body = body;
        body["setBy"] = json!("oncall");
        body["reason"] = json!("test");
        Some(body)
    };

    for (method, uri, body) in [
        (
            "PUT",
            "/internal/connectors/catalog/sources/broker",
            note(json!({"status": "down"})),
        ),
        (
            "PUT",
            "/internal/connectors/catalog/integrations",
            note(json!({"rows": [{
                "integration": "Linear", "source": "hosted", "sourceApp": "linear",
                "status": "healthy",
            }]})),
        ),
        (
            "POST",
            "/internal/connectors/catalog/integrations/linear/move",
            note(json!({"source": "broker", "sourceApp": " linear"})),
        ),
        (
            "POST",
            "/internal/connectors/catalog/integrations/linear/move",
            Some(json!({"source": "broker", "sourceApp": "linear", "setBy": "", "reason": "x"})),
        ),
    ] {
        let (status, _) = harness.send(method, uri, Some(INTERNAL_KEY), body).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{method} {uri}");
    }
    assert!(harness.changes().is_empty());
}

#[tokio::test]
async fn a_move_that_drops_an_endpoint_conflicts() {
    let harness = harness();

    // The broker lists Linear's API only; the hosted source serves its MCP
    // too.
    let (status, body) = harness
        .send(
            "POST",
            "/internal/connectors/catalog/integrations/linear/move",
            Some(INTERNAL_KEY),
            Some(json!({
                "source": "broker", "sourceApp": "linear",
                "setBy": "oncall", "reason": "move",
            })),
        )
        .await;

    assert_eq!(status, StatusCode::CONFLICT);
    assert!(body["message"].as_str().unwrap().contains("mcp"));
    assert!(harness.changes().is_empty());
}

#[tokio::test]
async fn rows_a_source_does_not_list_and_unknown_sources_are_unprocessable() {
    let harness = harness();

    let (status, _) = harness
        .send(
            "PUT",
            "/internal/connectors/catalog/integrations",
            Some(INTERNAL_KEY),
            Some(json!({
                "rows": [{
                    "integration": "notion", "source": "hosted", "sourceApp": "notion",
                    "status": "healthy",
                }],
                "setBy": "oncall",
                "reason": "add",
            })),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    let (status, _) = harness
        .send(
            "PUT",
            "/internal/connectors/catalog/sources/merge",
            Some(INTERNAL_KEY),
            Some(json!({"status": "degraded", "setBy": "oncall", "reason": "test"})),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(harness.changes().is_empty());
}

#[tokio::test]
async fn an_integration_outage_is_written_as_its_row() {
    let harness = harness();

    let (status, _) = harness
        .send(
            "PUT",
            "/internal/connectors/catalog/integrations",
            Some(INTERNAL_KEY),
            Some(json!({
                "rows": [{
                    "integration": "linear", "source": "hosted", "sourceApp": "linear",
                    "status": "degraded",
                    "userCopy": "Linear is having trouble.",
                    "endpoints": {"tools": "mcp"},
                }],
                "setBy": "oncall",
                "reason": "vendor incident",
            })),
        )
        .await;

    assert_eq!(status, StatusCode::NO_CONTENT);
    let changes = harness.changes();
    let [(CatalogChange::Rows { rows, .. }, set_by, _)] = changes.as_slice() else {
        panic!("one change of rows: {changes:?}");
    };
    assert_eq!(set_by, "oncall");
    assert_eq!(rows[0].status, ServingStatus::Degraded);
    assert_eq!(
        rows[0].endpoints[&EndpointName::parse("tools").unwrap()],
        "mcp"
    );
}

#[tokio::test]
async fn an_app_is_named_with_who_and_why() {
    let harness = harness();

    let (status, _) = harness
        .send(
            "PUT",
            "/internal/connectors/catalog/apps/linear",
            Some(INTERNAL_KEY),
            Some(json!({
                "name": "Linear",
                "description": "Issues, projects and cycles.",
                "iconUrl": "https://linear.app/icon.png",
                "setBy": "operator",
                "reason": "describe it",
            })),
        )
        .await;

    assert_eq!(status, StatusCode::NO_CONTENT);
    let changes = harness.changes();
    let [(CatalogChange::App(app), set_by, reason)] = changes.as_slice() else {
        panic!("one app change: {changes:?}");
    };
    assert_eq!(app.id.as_str(), "linear");
    assert_eq!(
        app.description.as_deref(),
        Some("Issues, projects and cycles.")
    );
    assert_eq!(
        app.icon.as_ref().map(Icon::as_str),
        Some("https://linear.app/icon.png")
    );
    assert_eq!(
        (set_by.as_str(), reason.as_str()),
        ("operator", "describe it")
    );
}

#[tokio::test]
async fn an_app_with_a_bad_icon_or_no_name_is_a_bad_request() {
    let harness = harness();

    for body in [
        json!({"name": "Linear", "iconUrl": "http://linear.app/icon.png", "setBy": "o", "reason": "r"}),
        json!({"name": " ", "setBy": "o", "reason": "r"}),
        json!({"setBy": "o", "reason": "r"}),
    ] {
        let (status, _) = harness
            .send(
                "PUT",
                "/internal/connectors/catalog/apps/linear",
                Some(INTERNAL_KEY),
                Some(body.clone()),
            )
            .await;
        assert!(status.is_client_error(), "{body}: {status}");
    }
    assert!(harness.changes().is_empty());
}
