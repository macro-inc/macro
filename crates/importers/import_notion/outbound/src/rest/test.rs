use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use chrono::{TimeZone, Utc};
use serde_json::json;
use tokio::time::Instant;

use http::{Method, StatusCode};

use super::{
    NOTION_REQUEST_INTERVAL, NotionRead, NotionRestClient, NotionTransport, RequestPacer,
    TransportResponse,
};
use import_notion_core::model::{
    NotionDataSource, NotionId, NotionPage, NotionParent, NotionUser, NotionValue, PageMarkdown,
    Paged, SearchHit, SearchObject,
};
use import_notion_core::ports::{NotionApi, NotionError, TransportClass};

/// One scripted answer: Notion's response, or a request that did not
/// complete.
enum Step {
    Answer(TransportResponse),
    Fail(TransportClass),
}

/// Answers requests in order from a script and records what was sent.
struct ScriptedTransport {
    started: Instant,
    responses: Mutex<VecDeque<Step>>,
    requests: Mutex<Vec<SentRequest>>,
}

#[derive(Debug, Clone, PartialEq)]
struct SentRequest {
    method: Method,
    path: String,
    body: Option<serde_json::Value>,
    after: Duration,
}

impl ScriptedTransport {
    fn new(responses: Vec<TransportResponse>) -> Arc<Self> {
        Self::steps(responses.into_iter().map(Step::Answer).collect())
    }

    fn steps(steps: Vec<Step>) -> Arc<Self> {
        Arc::new(Self {
            started: Instant::now(),
            responses: Mutex::new(steps.into()),
            requests: Mutex::new(Vec::new()),
        })
    }

    fn requests(&self) -> Vec<SentRequest> {
        self.requests.lock().unwrap().clone()
    }
}

impl NotionTransport for Arc<ScriptedTransport> {
    async fn send(&self, read: &NotionRead) -> Result<TransportResponse, NotionError> {
        self.requests.lock().unwrap().push(SentRequest {
            method: read.method(),
            path: read.path_and_query(),
            body: read.body().cloned(),
            after: self.started.elapsed(),
        });
        let step = self.responses.lock().unwrap().pop_front();
        match step.expect("the script has a response for every request") {
            Step::Answer(response) => Ok(response),
            Step::Fail(class) => Err(NotionError::Transport {
                class,
                report: rootcause::report!(
                    "proxy request to https://api.notion.com/v1/pages/598337872cf94fdf8782e53db20768a5 failed"
                )
                .into_dynamic(),
            }),
        }
    }
}

fn ok(body: serde_json::Value) -> TransportResponse {
    TransportResponse {
        status: StatusCode::OK,
        retry_after: None,
        body: body.to_string(),
    }
}

#[tokio::test(start_paused = true)]
async fn search_decodes_pages_and_data_sources_and_skips_what_it_cannot_read() {
    let transport = ScriptedTransport::new(vec![ok(json!({
        "object": "list",
        "results": [
            {
                "object": "page",
                "id": "59833787-2cf9-4fdf-8782-e53db20768a5",
                "created_time": "2026-03-01T09:30:00.000Z",
                "last_edited_time": "2026-03-02T10:15:00.000Z",
                "parent": {"type": "workspace", "workspace": true},
                "in_trash": false,
                "url": "https://www.notion.so/Q3-plan-598337872cf94fdf8782e53db20768a5",
                "properties": {
                    "title": {"id": "title", "type": "title", "title": [{"plain_text": "Q3 plan"}]}
                }
            },
            {
                "object": "data_source",
                "id": "1a44be12-0953-4631-a1d6-7d4c2b1b4a2f",
                "title": [{"plain_text": "Roadmap"}],
                "parent": {"type": "database_id", "database_id": "d9824bdc-8445-4327-be8b-5b47500af6ce"},
                "database_parent": {"type": "workspace", "workspace": true},
                "in_trash": true,
                "properties": {
                    "Name": {"id": "title", "name": "Name", "type": "title", "title": {}}
                }
            },
            {"object": "page", "id": "not-a-notion-id"},
            {"object": "agent", "id": "c7f0aa50-1f0e-4a52-9a17-e2f6f3a3b0c1"}
        ],
        "next_cursor": "c7f0aa50-1f0e-4a52-9a17-e2f6f3a3b0c1",
        "has_more": true,
        "type": "page_or_data_source",
        "page_or_data_source": {}
    }))]);
    let client = NotionRestClient::new(
        transport.clone(),
        Arc::new(RequestPacer::new(NOTION_REQUEST_INTERVAL)),
    );

    let page = client
        .search(SearchObject::Page, Some("first-cursor".into()))
        .await
        .unwrap();

    assert_eq!(
        page,
        Paged {
            results: vec![
                SearchHit::Page(NotionPage {
                    id: NotionId::parse("598337872cf94fdf8782e53db20768a5").unwrap(),
                    title: "Q3 plan".into(),
                    url: "https://www.notion.so/Q3-plan-598337872cf94fdf8782e53db20768a5".into(),
                    parent: NotionParent::Workspace,
                    last_edited: Utc.with_ymd_and_hms(2026, 3, 2, 10, 15, 0).unwrap(),
                    created: Utc.with_ymd_and_hms(2026, 3, 1, 9, 30, 0).unwrap(),
                    in_trash: false,
                    properties: BTreeMap::new(),
                }),
                SearchHit::DataSource(NotionDataSource {
                    id: NotionId::parse("1a44be1209534631a1d67d4c2b1b4a2f").unwrap(),
                    database_id: NotionId::parse("d9824bdc84454327be8b5b47500af6ce").unwrap(),
                    title: "Roadmap".into(),
                    database_parent: NotionParent::Workspace,
                    in_trash: true,
                    properties: vec![import_notion_core::model::NotionPropertySchema {
                        id: "title".into(),
                        name: "Name".into(),
                        kind: import_notion_core::model::NotionPropertyKind::Title,
                    }],
                }),
            ],
            next_cursor: Some("c7f0aa50-1f0e-4a52-9a17-e2f6f3a3b0c1".into()),
        }
    );
    assert_eq!(
        transport.requests(),
        vec![SentRequest {
            method: Method::POST,
            path: "/v1/search".into(),
            body: Some(json!({
                "filter": {"property": "object", "value": "page"},
                "sort": {"timestamp": "last_edited_time", "direction": "descending"},
                "page_size": 100,
                "start_cursor": "first-cursor"
            })),
            after: Duration::ZERO,
        }]
    );
}

#[tokio::test(start_paused = true)]
async fn the_last_page_of_a_search_has_no_cursor() {
    let transport = ScriptedTransport::new(vec![ok(json!({
        "object": "list", "type": "page_or_data_source",
        "results": [],
        "next_cursor": null,
        "has_more": false
    }))]);
    let client = NotionRestClient::new(
        transport.clone(),
        Arc::new(RequestPacer::new(NOTION_REQUEST_INTERVAL)),
    );

    let page = client.search(SearchObject::DataSource, None).await.unwrap();

    assert_eq!(
        page,
        Paged {
            results: vec![],
            next_cursor: None,
        }
    );
    assert_eq!(
        transport.requests()[0].body,
        Some(json!({
            "filter": {"property": "object", "value": "data_source"},
            "sort": {"timestamp": "last_edited_time", "direction": "descending"},
            "page_size": 100
        }))
    );
}

#[tokio::test(start_paused = true)]
async fn page_markdown_decodes_the_body_and_its_unknown_blocks() {
    let transport = ScriptedTransport::new(vec![ok(json!({
        "object": "page_markdown",
        "id": "59833787-2cf9-4fdf-8782-e53db20768a5",
        "markdown": "# Q3 plan\n\n<unknown url=\"https://www.notion.so/598337872cf94fdf8782e53db20768a5#c7f0aa501f0e4a529a17e2f6f3a3b0c1\" alt=\"toggle\"/>",
        "truncated": true,
        "unknown_block_ids": ["c7f0aa50-1f0e-4a52-9a17-e2f6f3a3b0c1"]
    }))]);
    let client = NotionRestClient::new(
        transport.clone(),
        Arc::new(RequestPacer::new(NOTION_REQUEST_INTERVAL)),
    );

    let markdown = client
        .page_markdown(&NotionId::parse("598337872cf94fdf8782e53db20768a5").unwrap())
        .await
        .unwrap();

    assert_eq!(
        markdown,
        PageMarkdown {
            markdown: "# Q3 plan\n\n<unknown url=\"https://www.notion.so/598337872cf94fdf8782e53db20768a5#c7f0aa501f0e4a529a17e2f6f3a3b0c1\" alt=\"toggle\"/>".into(),
            unknown_block_ids: vec![NotionId::parse("c7f0aa501f0e4a529a17e2f6f3a3b0c1").unwrap()],
        }
    );
    assert_eq!(
        transport.requests()[0].path,
        "/v1/pages/598337872cf94fdf8782e53db20768a5/markdown"
    );
}

#[tokio::test(start_paused = true)]
async fn a_rate_limit_is_retried_after_the_delay_notion_asked_for() {
    let transport = ScriptedTransport::new(vec![
        TransportResponse {
            status: StatusCode::TOO_MANY_REQUESTS,
            retry_after: Some(Duration::from_secs(7)),
            body: r#"{"object":"error","status":429,"code":"rate_limited","message":"slow down"}"#
                .into(),
        },
        ok(
            json!({"object": "database", "data_sources": [{"id": "1a44be12-0953-4631-a1d6-7d4c2b1b4a2f", "name": "Roadmap"}]}),
        ),
    ]);
    let client = NotionRestClient::new(
        transport.clone(),
        Arc::new(RequestPacer::new(NOTION_REQUEST_INTERVAL)),
    );

    let sources = client
        .database_sources(&NotionId::parse("d9824bdc84454327be8b5b47500af6ce").unwrap())
        .await
        .unwrap();

    assert_eq!(
        sources,
        vec![NotionId::parse("1a44be1209534631a1d67d4c2b1b4a2f").unwrap()]
    );
    let requests = transport.requests();
    assert_eq!(requests.len(), 2);
    assert_eq!(
        requests[0].path,
        "/v1/databases/d9824bdc84454327be8b5b47500af6ce"
    );
    assert_eq!(requests[0].after, Duration::ZERO);
    assert_eq!(requests[1].after, Duration::from_secs(7));
}

#[tokio::test(start_paused = true)]
async fn a_rate_limit_that_persists_fails_after_five_attempts() {
    let rate_limited = TransportResponse {
        status: StatusCode::TOO_MANY_REQUESTS,
        retry_after: Some(Duration::from_secs(1)),
        body: r#"{"object":"error","code":"rate_limited"}"#.into(),
    };
    let transport = ScriptedTransport::new(vec![rate_limited; 5]);
    let client = NotionRestClient::new(
        transport.clone(),
        Arc::new(RequestPacer::new(NOTION_REQUEST_INTERVAL)),
    );

    let error = client
        .page(&NotionId::parse("598337872cf94fdf8782e53db20768a5").unwrap())
        .await
        .unwrap_err();

    assert!(
        matches!(error, NotionError::RateLimited { retry_after: Some(delay) } if delay == Duration::from_secs(1)),
        "{error:?}"
    );
    assert_eq!(transport.requests().len(), 5);
}

#[tokio::test(start_paused = true)]
async fn a_transient_server_error_is_retried_with_backoff() {
    let transport = ScriptedTransport::new(vec![
        TransportResponse {
            status: StatusCode::SERVICE_UNAVAILABLE,
            retry_after: None,
            body: "upstream unavailable".into(),
        },
        ok(json!({"object": "page_markdown", "markdown": "done", "unknown_block_ids": []})),
    ]);
    let client = NotionRestClient::new(
        transport.clone(),
        Arc::new(RequestPacer::new(NOTION_REQUEST_INTERVAL)),
    );

    let markdown = client
        .page_markdown(&NotionId::parse("598337872cf94fdf8782e53db20768a5").unwrap())
        .await
        .unwrap();

    assert_eq!(markdown.markdown, "done");
    let requests = transport.requests();
    assert_eq!(requests.len(), 2);
    // The first backoff is half a second plus at most a quarter second of
    // jitter.
    assert!(
        requests[1].after >= Duration::from_millis(500),
        "{requests:?}"
    );
    assert!(
        requests[1].after <= Duration::from_millis(750),
        "{requests:?}"
    );
}

#[tokio::test(start_paused = true)]
async fn not_found_and_forbidden_are_final() {
    let transport = ScriptedTransport::new(vec![
        TransportResponse {
            status: StatusCode::NOT_FOUND,
            retry_after: None,
            body: r#"{"object":"error","status":404,"code":"object_not_found","message":"Could not find page"}"#.into(),
        },
        TransportResponse {
            status: StatusCode::FORBIDDEN,
            retry_after: None,
            body: r#"{"object":"error","status":403,"code":"restricted_resource","message":"no access"}"#.into(),
        },
        TransportResponse {
            status: StatusCode::BAD_REQUEST,
            retry_after: None,
            body: format!(r#"{{"object":"error","code":"validation_error","message":"{}"}}"#, "x".repeat(600)),
        },
    ]);
    let client = NotionRestClient::new(
        transport.clone(),
        Arc::new(RequestPacer::new(NOTION_REQUEST_INTERVAL)),
    );
    let id = NotionId::parse("598337872cf94fdf8782e53db20768a5").unwrap();

    let not_found = client.page(&id).await.unwrap_err();
    let forbidden = client.data_source(&id).await.unwrap_err();
    let invalid = client.page_markdown(&id).await.unwrap_err();

    assert!(matches!(not_found, NotionError::NotFound), "{not_found:?}");
    assert!(matches!(forbidden, NotionError::Forbidden), "{forbidden:?}");
    match invalid {
        NotionError::Upstream { status, body } => {
            assert_eq!(status, 400);
            assert_eq!(body.chars().count(), 500);
        }
        other => panic!("expected an upstream error, got {other:?}"),
    }
    assert_eq!(transport.requests().len(), 3);
}

#[tokio::test(start_paused = true)]
async fn concurrent_requests_on_one_connection_are_spaced_out() {
    let empty_markdown =
        ok(json!({"object": "page_markdown", "markdown": "", "unknown_block_ids": []}));
    let transport = ScriptedTransport::new(vec![empty_markdown; 3]);
    let pacer = Arc::new(RequestPacer::new(NOTION_REQUEST_INTERVAL));
    let first = NotionRestClient::new(transport.clone(), pacer.clone());
    let second = NotionRestClient::new(transport.clone(), pacer);
    let id = NotionId::parse("598337872cf94fdf8782e53db20768a5").unwrap();

    let (a, b, c) = tokio::join!(
        first.page_markdown(&id),
        second.page_markdown(&id),
        first.page_markdown(&id)
    );

    a.unwrap();
    b.unwrap();
    c.unwrap();
    let times: Vec<Duration> = transport
        .requests()
        .into_iter()
        .map(|request| request.after)
        .collect();
    assert_eq!(
        times,
        vec![
            Duration::ZERO,
            NOTION_REQUEST_INTERVAL,
            NOTION_REQUEST_INTERVAL * 2
        ]
    );
}

#[tokio::test(start_paused = true)]
async fn users_skip_bots_and_a_forbidden_listing_stays_forbidden() {
    let transport = ScriptedTransport::new(vec![
        ok(json!({
            "object": "list", "type": "user",
            "results": [
                {"object": "user", "id": "ee5f0f84-409a-440f-983a-a5315961c6e4", "type": "person", "name": "Ada", "person": {"email": "ada@example.com"}},
                {"object": "user", "id": "c7f0aa50-1f0e-4a52-9a17-e2f6f3a3b0c1", "type": "person", "name": "Grace", "person": {}},
                {"object": "user", "id": "9a3b5ae0-c6e6-482d-b0e1-ed315ee6dc57", "type": "bot", "name": "Importer", "bot": {}}
            ],
            "next_cursor": "next-users",
            "has_more": true
        })),
        TransportResponse {
            status: StatusCode::FORBIDDEN,
            retry_after: None,
            body: r#"{"object":"error","status":403,"code":"restricted_resource"}"#.into(),
        },
    ]);
    let client = NotionRestClient::new(
        transport.clone(),
        Arc::new(RequestPacer::new(NOTION_REQUEST_INTERVAL)),
    );

    let first = client.users(None).await.unwrap();
    let second = client.users(first.next_cursor.clone()).await;

    assert_eq!(
        first,
        Paged {
            results: vec![
                NotionUser {
                    id: NotionId::parse("ee5f0f84409a440f983aa5315961c6e4").unwrap(),
                    name: Some("Ada".into()),
                    email: Some("ada@example.com".into()),
                },
                NotionUser {
                    id: NotionId::parse("c7f0aa501f0e4a529a17e2f6f3a3b0c1").unwrap(),
                    name: Some("Grace".into()),
                    email: None,
                },
            ],
            next_cursor: Some("next-users".into()),
        }
    );
    // An unreadable directory is not an empty one: callers keep what they
    // know rather than clear people.
    assert!(matches!(second, Err(NotionError::Forbidden)), "{second:?}");
    let paths: Vec<String> = transport
        .requests()
        .into_iter()
        .map(|request| request.path)
        .collect();
    assert_eq!(
        paths,
        vec![
            "/v1/users?page_size=100".to_owned(),
            "/v1/users?page_size=100&start_cursor=next-users".to_owned(),
        ]
    );
}

#[tokio::test(start_paused = true)]
async fn a_query_past_notions_result_cap_restarts_from_the_last_creation_time() {
    let row = |id: &str, created: &str| {
        json!({
            "object": "page",
            "id": id,
            "created_time": created,
            "last_edited_time": created,
            "parent": {"type": "data_source_id", "data_source_id": "1a44be12-0953-4631-a1d6-7d4c2b1b4a2f", "database_id": "d9824bdc-8445-4327-be8b-5b47500af6ce"},
            "url": "https://www.notion.so/row",
            "properties": {}
        })
    };
    let transport = ScriptedTransport::new(vec![
        ok(json!({
            "object": "list", "type": "page_or_data_source",
            "results": [row("598337872cf94fdf8782e53db20768a5", "2026-01-01T00:00:00.000Z")],
            "next_cursor": "notion-cursor",
            "has_more": true
        })),
        ok(json!({
            "object": "list", "type": "page_or_data_source",
            "results": [row("c7f0aa501f0e4a529a17e2f6f3a3b0c1", "2026-02-01T12:00:00.000Z")],
            "next_cursor": null,
            "has_more": false,
            "request_status": {"type": "incomplete", "incomplete_reason": "query_result_limit_reached"}
        })),
        ok(json!({
            "object": "list", "type": "page_or_data_source",
            "results": [
                row("c7f0aa501f0e4a529a17e2f6f3a3b0c1", "2026-02-01T12:00:00.000Z"),
                row("ee5f0f84409a440f983aa5315961c6e4", "2026-02-02T00:00:00.000Z")
            ],
            "next_cursor": null,
            "has_more": false
        })),
    ]);
    let client = NotionRestClient::new(
        transport.clone(),
        Arc::new(RequestPacer::new(NOTION_REQUEST_INTERVAL)),
    );
    let source = NotionId::parse("1a44be1209534631a1d67d4c2b1b4a2f").unwrap();

    let drained = import_notion_core::inventory::all_rows(&client, &source)
        .await
        .unwrap();

    let ids: Vec<&str> = drained.rows.iter().map(|row| row.id.as_str()).collect();
    assert_eq!(
        ids,
        vec![
            "598337872cf94fdf8782e53db20768a5",
            "c7f0aa501f0e4a529a17e2f6f3a3b0c1",
            "ee5f0f84409a440f983aa5315961c6e4",
        ]
    );
    assert!(drained.complete, "the restart listed every row");
    let bodies: Vec<Option<serde_json::Value>> = transport
        .requests()
        .into_iter()
        .map(|request| request.body)
        .collect();
    assert_eq!(
        bodies,
        vec![
            Some(json!({
                "page_size": 100,
                "sorts": [{"timestamp": "created_time", "direction": "ascending"}]
            })),
            Some(json!({
                "page_size": 100,
                "sorts": [{"timestamp": "created_time", "direction": "ascending"}],
                "start_cursor": "notion-cursor"
            })),
            Some(json!({
                "page_size": 100,
                "sorts": [{"timestamp": "created_time", "direction": "ascending"}],
                "filter": {"timestamp": "created_time", "created_time": {"on_or_after": "2026-02-01T12:00:00.000Z"}}
            })),
        ]
    );
}

#[tokio::test(start_paused = true)]
async fn a_cap_that_makes_no_progress_drains_the_rows_it_listed_as_incomplete() {
    let row = |id: &str| {
        json!({
            "object": "page",
            "id": id,
            "created_time": "2026-02-01T12:00:00.000Z",
            "last_edited_time": "2026-02-01T12:00:00.000Z",
            "parent": {"type": "data_source_id", "data_source_id": "1a44be12-0953-4631-a1d6-7d4c2b1b4a2f", "database_id": "d9824bdc-8445-4327-be8b-5b47500af6ce"},
            "url": "https://www.notion.so/row",
            "properties": {}
        })
    };
    let transport = ScriptedTransport::new(vec![
        ok(json!({
            "object": "list", "type": "page_or_data_source",
            "results": [row("598337872cf94fdf8782e53db20768a5")],
            "next_cursor": null,
            "has_more": false,
            "request_status": {"type": "incomplete", "incomplete_reason": "query_result_limit_reached"}
        })),
        ok(json!({
            "object": "list", "type": "page_or_data_source",
            "results": [
                row("598337872cf94fdf8782e53db20768a5"),
                row("c7f0aa501f0e4a529a17e2f6f3a3b0c1")
            ],
            "next_cursor": null,
            "has_more": false,
            "request_status": {"type": "incomplete", "incomplete_reason": "query_result_limit_reached"}
        })),
    ]);
    let client = NotionRestClient::new(
        transport.clone(),
        Arc::new(RequestPacer::new(NOTION_REQUEST_INTERVAL)),
    );
    let source = NotionId::parse("1a44be1209534631a1d67d4c2b1b4a2f").unwrap();

    let drained = import_notion_core::inventory::all_rows(&client, &source)
        .await
        .unwrap();

    let ids: Vec<&str> = drained.rows.iter().map(|row| row.id.as_str()).collect();
    assert_eq!(
        ids,
        vec![
            "598337872cf94fdf8782e53db20768a5",
            "c7f0aa501f0e4a529a17e2f6f3a3b0c1",
        ]
    );
    assert!(
        !drained.complete,
        "the restart returned rows from the same instant only, so the rest are missing"
    );
    assert_eq!(transport.requests().len(), 2);
}

#[tokio::test(start_paused = true)]
async fn a_truncated_relation_is_fetched_in_full() {
    let transport = ScriptedTransport::new(vec![
        ok(json!({
            "object": "page",
            "id": "59833787-2cf9-4fdf-8782-e53db20768a5",
            "created_time": "2026-03-01T09:30:00.000Z",
            "last_edited_time": "2026-03-01T09:30:00.000Z",
            "parent": {"type": "page_id", "page_id": "c7f0aa50-1f0e-4a52-9a17-e2f6f3a3b0c1"},
            "url": "https://www.notion.so/598337872cf94fdf8782e53db20768a5",
            "properties": {
                "Projects": {"id": "pJ%3B", "type": "relation", "relation": [{"id": "a1b2c3d4-0000-4000-8000-000000000001"}], "has_more": true}
            }
        })),
        ok(json!({
            "object": "list",
            "results": [
                {"object": "property_item", "id": "pJ%3B", "type": "relation", "relation": {"id": "a1b2c3d4-0000-4000-8000-000000000001"}}
            ],
            "next_cursor": "more",
            "has_more": true,
            "type": "property_item",
            "property_item": {"id": "pJ%3B", "type": "relation", "relation": {}}
        })),
        ok(json!({
            "object": "list", "type": "property_item",
            "results": [
                {"object": "property_item", "id": "pJ%3B", "type": "relation", "relation": {"id": "a1b2c3d4-0000-4000-8000-000000000002"}}
            ],
            "next_cursor": null,
            "has_more": false
        })),
    ]);
    let client = NotionRestClient::new(
        transport.clone(),
        Arc::new(RequestPacer::new(NOTION_REQUEST_INTERVAL)),
    );

    let page = client
        .page(&NotionId::parse("598337872cf94fdf8782e53db20768a5").unwrap())
        .await
        .unwrap();

    assert_eq!(
        page.properties.get("Projects"),
        Some(&NotionValue::Relation(vec![
            NotionId::parse("a1b2c3d4000040008000000000000001").unwrap(),
            NotionId::parse("a1b2c3d4000040008000000000000002").unwrap(),
        ]))
    );
    let paths: Vec<String> = transport
        .requests()
        .into_iter()
        .map(|request| request.path)
        .collect();
    assert_eq!(
        paths,
        vec![
            "/v1/pages/598337872cf94fdf8782e53db20768a5".to_owned(),
            "/v1/pages/598337872cf94fdf8782e53db20768a5/properties/pJ%3B?page_size=100".to_owned(),
            "/v1/pages/598337872cf94fdf8782e53db20768a5/properties/pJ%3B?page_size=100&start_cursor=more".to_owned(),
        ]
    );
}

fn query_row(id: &str) -> serde_json::Value {
    json!({
        "object": "page",
        "id": id,
        "created_time": "2026-02-01T12:00:00.000Z",
        "last_edited_time": "2026-02-01T12:00:00.000Z",
        "parent": {"type": "data_source_id", "data_source_id": "1a44be12-0953-4631-a1d6-7d4c2b1b4a2f", "database_id": "d9824bdc-8445-4327-be8b-5b47500af6ce"},
        "url": "https://www.notion.so/row",
        "properties": {}
    })
}

fn client_of(transport: &Arc<ScriptedTransport>) -> NotionRestClient<Arc<ScriptedTransport>> {
    NotionRestClient::new(
        transport.clone(),
        Arc::new(RequestPacer::new(NOTION_REQUEST_INTERVAL)),
    )
}

#[tokio::test(start_paused = true)]
async fn a_query_page_that_says_more_without_a_cursor_is_not_the_end() {
    let source = NotionId::parse("1a44be1209534631a1d67d4c2b1b4a2f").unwrap();
    let explicit_null = json!({
        "object": "list",
        "results": [query_row("598337872cf94fdf8782e53db20768a5")],
        "next_cursor": null,
        "has_more": true
    });
    let missing = json!({
        "object": "list",
        "results": [query_row("598337872cf94fdf8782e53db20768a5")],
        "has_more": true
    });
    for body in [explicit_null, missing] {
        let transport = ScriptedTransport::new(vec![ok(body)]);

        let drained =
            import_notion_core::inventory::all_rows(&client_of(&transport), &source).await;

        assert!(
            matches!(drained, Err(NotionError::Decode(_))),
            "{drained:?}"
        );
    }
}

#[tokio::test(start_paused = true)]
async fn a_query_page_missing_its_results_or_has_more_is_not_an_empty_end() {
    let source = NotionId::parse("1a44be1209534631a1d67d4c2b1b4a2f").unwrap();
    for body in [
        json!({"object": "list"}),
        json!({"object": "list", "results": [], "next_cursor": null}),
        json!({"object": "list", "has_more": false, "next_cursor": null}),
    ] {
        let transport = ScriptedTransport::new(vec![ok(body)]);

        let drained =
            import_notion_core::inventory::all_rows(&client_of(&transport), &source).await;

        assert!(
            matches!(drained, Err(NotionError::Decode(_))),
            "{drained:?}"
        );
    }
}

#[tokio::test(start_paused = true)]
async fn a_row_the_client_cannot_read_leaves_the_drain_incomplete() {
    let transport = ScriptedTransport::new(vec![ok(json!({
        "object": "list", "type": "page_or_data_source",
        "results": [
            query_row("598337872cf94fdf8782e53db20768a5"),
            // A partial page object, as Notion documents it.
            {"object": "page", "id": "c7f0aa50-1f0e-4a52-9a17-e2f6f3a3b0c1"}
        ],
        "next_cursor": null,
        "has_more": false
    }))]);
    let source = NotionId::parse("1a44be1209534631a1d67d4c2b1b4a2f").unwrap();

    let page = client_of(&transport)
        .query_data_source(&source, None)
        .await
        .unwrap();
    assert_eq!(page.rows.len(), 1);
    assert_eq!(page.unread, 1);

    let transport = ScriptedTransport::new(vec![ok(json!({
        "object": "list", "type": "page_or_data_source",
        "results": [
            query_row("598337872cf94fdf8782e53db20768a5"),
            {"object": "page", "id": "c7f0aa50-1f0e-4a52-9a17-e2f6f3a3b0c1"}
        ],
        "next_cursor": null,
        "has_more": false
    }))]);
    let drained = import_notion_core::inventory::all_rows(&client_of(&transport), &source)
        .await
        .unwrap();
    assert_eq!(drained.rows.len(), 1);
    assert!(!drained.complete, "a row was listed but not read");
}

#[tokio::test(start_paused = true)]
async fn a_cursor_notion_repeats_ends_a_drain_with_an_error() {
    let source = NotionId::parse("1a44be1209534631a1d67d4c2b1b4a2f").unwrap();
    let page = |id: &str| {
        ok(json!({
            "object": "list", "type": "page_or_data_source",
            "results": [query_row(id)],
            "next_cursor": "same",
            "has_more": true
        }))
    };
    let transport = ScriptedTransport::new(vec![
        page("598337872cf94fdf8782e53db20768a5"),
        page("c7f0aa501f0e4a529a17e2f6f3a3b0c1"),
    ]);
    let drained = import_notion_core::inventory::all_rows(&client_of(&transport), &source).await;
    assert!(
        matches!(drained, Err(NotionError::Decode(_))),
        "{drained:?}"
    );
    assert_eq!(transport.requests().len(), 2);

    let users = || {
        ok(json!({
            "object": "list", "type": "user",
            "results": [],
            "next_cursor": "same",
            "has_more": true
        }))
    };
    let transport = ScriptedTransport::new(vec![users(), users()]);
    let listed = import_notion_core::inventory::all_users(&client_of(&transport)).await;
    assert!(matches!(listed, Err(NotionError::Decode(_))), "{listed:?}");
    assert_eq!(transport.requests().len(), 2);
}

#[tokio::test(start_paused = true)]
async fn a_relation_listing_that_repeats_its_cursor_is_an_error() {
    let more = || {
        ok(json!({
            "object": "list", "type": "property_item",
            "results": [
                {"object": "property_item", "id": "pJ%3B", "type": "relation", "relation": {"id": "a1b2c3d4-0000-4000-8000-000000000001"}}
            ],
            "next_cursor": "again",
            "has_more": true
        }))
    };
    let transport = ScriptedTransport::new(vec![
        ok(json!({
            "object": "page",
            "id": "59833787-2cf9-4fdf-8782-e53db20768a5",
            "created_time": "2026-03-01T09:30:00.000Z",
            "last_edited_time": "2026-03-01T09:30:00.000Z",
            "parent": {"type": "page_id", "page_id": "c7f0aa50-1f0e-4a52-9a17-e2f6f3a3b0c1"},
            "url": "https://www.notion.so/598337872cf94fdf8782e53db20768a5",
            "properties": {
                "Projects": {"id": "pJ%3B", "type": "relation", "relation": [], "has_more": true}
            }
        })),
        more(),
        more(),
    ]);

    let page = client_of(&transport)
        .page(&NotionId::parse("598337872cf94fdf8782e53db20768a5").unwrap())
        .await;

    assert!(matches!(page, Err(NotionError::Decode(_))), "{page:?}");
    assert_eq!(transport.requests().len(), 3);
}

#[tokio::test(start_paused = true)]
async fn people_at_the_inline_limit_are_fetched_in_full_without_a_has_more_marker() {
    let inline: Vec<serde_json::Value> = (1..=25)
        .map(|n| json!({"object": "user", "id": format!("a1b2c3d4-0000-4000-8000-{n:012}")}))
        .collect();
    let listed: Vec<serde_json::Value> = (1..=26)
        .map(|n| {
            json!({"object": "property_item", "id": "ow", "type": "people", "people": {"object": "user", "id": format!("a1b2c3d4-0000-4000-8000-{n:012}")}})
        })
        .collect();
    let transport = ScriptedTransport::new(vec![
        ok(json!({
            "object": "page",
            "id": "59833787-2cf9-4fdf-8782-e53db20768a5",
            "created_time": "2026-03-01T09:30:00.000Z",
            "last_edited_time": "2026-03-01T09:30:00.000Z",
            "parent": {"type": "page_id", "page_id": "c7f0aa50-1f0e-4a52-9a17-e2f6f3a3b0c1"},
            "url": "https://www.notion.so/598337872cf94fdf8782e53db20768a5",
            "properties": {
                "Owners": {"id": "ow", "type": "people", "people": inline}
            }
        })),
        ok(json!({
            "object": "list", "type": "property_item",
            "results": listed,
            "next_cursor": null,
            "has_more": false
        })),
    ]);

    let page = client_of(&transport)
        .page(&NotionId::parse("598337872cf94fdf8782e53db20768a5").unwrap())
        .await
        .unwrap();

    let Some(NotionValue::People(people)) = page.properties.get("Owners") else {
        panic!("{:?}", page.properties);
    };
    assert_eq!(people.len(), 26);
    assert_eq!(transport.requests().len(), 2);
}

fn rate_limited(retry_after: Option<Duration>, additional: serde_json::Value) -> TransportResponse {
    TransportResponse {
        status: StatusCode::TOO_MANY_REQUESTS,
        retry_after,
        body: json!({"object": "error", "status": 429, "code": "rate_limited", "message": "slow down", "additional_data": additional}).to_string(),
    }
}

#[tokio::test(start_paused = true)]
async fn a_blocked_connection_is_not_retried() {
    let transport = ScriptedTransport::new(vec![rate_limited(
        None,
        json!({"rate_limit_reason": "public_api_request_blocked"}),
    )]);

    let error = client_of(&transport)
        .page(&NotionId::parse("598337872cf94fdf8782e53db20768a5").unwrap())
        .await
        .unwrap_err();

    assert!(
        matches!(error, NotionError::Upstream { status: 429, .. }),
        "{error:?}"
    );
    assert_eq!(transport.requests().len(), 1);
}

#[tokio::test(start_paused = true)]
async fn the_wait_notion_repeats_in_the_body_is_honoured() {
    let transport = ScriptedTransport::new(vec![
        rate_limited(None, json!({"retry_after": "7"})),
        ok(json!({"object": "database", "data_sources": []})),
    ]);

    client_of(&transport)
        .database_sources(&NotionId::parse("d9824bdc84454327be8b5b47500af6ce").unwrap())
        .await
        .unwrap();

    let requests = transport.requests();
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[1].after, Duration::from_secs(7));
}

#[tokio::test(start_paused = true)]
async fn a_rate_limit_that_outlasts_the_retries_still_holds_the_connection() {
    let mut steps = vec![rate_limited(Some(Duration::from_secs(20)), json!({})); 5];
    steps.push(ok(json!({"object": "database", "data_sources": []})));
    let transport = ScriptedTransport::new(steps);
    let client = client_of(&transport);
    let database = NotionId::parse("d9824bdc84454327be8b5b47500af6ce").unwrap();

    let error = client.database_sources(&database).await.unwrap_err();
    assert!(
        matches!(error, NotionError::RateLimited { .. }),
        "{error:?}"
    );
    client.database_sources(&database).await.unwrap();

    let requests = transport.requests();
    assert_eq!(requests.len(), 6);
    assert!(
        requests[5].after >= requests[4].after + Duration::from_secs(20),
        "{requests:?}"
    );
}

#[tokio::test(start_paused = true)]
async fn a_hold_also_stops_requests_already_waiting_for_their_turn() {
    let pacer = Arc::new(RequestPacer::new(Duration::from_secs(1)));
    let started = Instant::now();
    pacer.wait().await;
    // Two requests take their turns (at 1 s and 2 s) before Notion asks the
    // connection to hold.
    let mut second = Box::pin(pacer.wait());
    let mut third = Box::pin(pacer.wait());
    assert!(futures::poll!(&mut second).is_pending());
    assert!(futures::poll!(&mut third).is_pending());
    pacer.hold(Duration::from_secs(30));

    second.await;
    assert!(started.elapsed() >= Duration::from_secs(30));
    third.await;
    assert!(started.elapsed() >= Duration::from_secs(30));
}

/// Every request the client can build, named once per variant so a new one
/// fails to compile here until it is checked.
fn every_read() -> Vec<NotionRead> {
    let id = NotionId::parse("598337872cf94fdf8782e53db20768a5").unwrap();
    let reads = vec![
        NotionRead::Search(json!({})),
        NotionRead::Page(id.clone()),
        NotionRead::PageMarkdown(id.clone()),
        NotionRead::PageProperty {
            page: id.clone(),
            property: "title".into(),
            cursor: Some("next".into()),
        },
        NotionRead::DataSource(id.clone()),
        NotionRead::QueryDataSource {
            id: id.clone(),
            body: json!({}),
        },
        NotionRead::Database(id.clone()),
        NotionRead::ListViews {
            scope: import_notion_core::views::ViewScope::Database(id.clone()),
            cursor: None,
        },
        NotionRead::RetrieveView(id.clone()),
        NotionRead::Users { cursor: None },
    ];
    for read in &reads {
        match read {
            NotionRead::Search(_)
            | NotionRead::Page(_)
            | NotionRead::PageMarkdown(_)
            | NotionRead::PageProperty { .. }
            | NotionRead::DataSource(_)
            | NotionRead::QueryDataSource { .. }
            | NotionRead::Database(_)
            | NotionRead::ListViews { .. }
            | NotionRead::RetrieveView(_)
            | NotionRead::Users { .. } => {}
        }
    }
    reads
}

#[test]
fn every_request_the_client_can_send_only_reads_notion() {
    let sent: Vec<(Method, String)> = every_read()
        .iter()
        .map(|read| (read.method(), read.path_and_query()))
        .collect();

    assert_eq!(
        sent,
        vec![
            (Method::POST, "/v1/search".to_owned()),
            (
                Method::GET,
                "/v1/pages/598337872cf94fdf8782e53db20768a5".to_owned()
            ),
            (
                Method::GET,
                "/v1/pages/598337872cf94fdf8782e53db20768a5/markdown".to_owned()
            ),
            (
                Method::GET,
                "/v1/pages/598337872cf94fdf8782e53db20768a5/properties/title?page_size=100&start_cursor=next"
                    .to_owned()
            ),
            (
                Method::GET,
                "/v1/data_sources/598337872cf94fdf8782e53db20768a5".to_owned()
            ),
            (
                Method::POST,
                "/v1/data_sources/598337872cf94fdf8782e53db20768a5/query".to_owned()
            ),
            (
                Method::GET,
                "/v1/databases/598337872cf94fdf8782e53db20768a5".to_owned()
            ),
            (Method::GET, "/v1/views?database_id=598337872cf94fdf8782e53db20768a5&page_size=100".to_owned()),
            (Method::GET, "/v1/views/598337872cf94fdf8782e53db20768a5".to_owned()),
            (Method::GET, "/v1/users?page_size=100".to_owned()),
        ]
    );
}

// Synthetic Views API fixtures, Notion-Version 2026-03-11:
// https://developers.notion.com/reference/list-views
// https://developers.notion.com/reference/retrieve-a-view
#[tokio::test(start_paused = true)]
async fn views_list_references_by_container_or_source_and_retrieve_full_configuration() {
    use import_notion_core::views::ViewScope;
    let transport = ScriptedTransport::new(vec![
        ok(
            json!({"object":"list", "type":"view", "view":{}, "has_more":true,
            "next_cursor":"00000000-0000-4000-8000-000000000004",
            "results":[{"object":"view", "id":"00000000-0000-4000-8000-000000000001"}]}),
        ),
        ok(
            json!({"object":"list", "type":"view", "view":{}, "has_more":false, "next_cursor":null, "results":[]}),
        ),
        ok(
            json!({"object":"view", "id":"00000000-0000-4000-8000-000000000001",
            "name":"Open", "parent":{"type":"database_id", "database_id":"00000000-0000-4000-8000-000000000002"},
            "data_source_id":"00000000-0000-4000-8000-000000000003", "type":"table",
            "filter":{"property":"done", "checkbox":{"equals":false}}, "sorts":null, "configuration":null}),
        ),
    ]);
    let client = NotionRestClient::new(
        transport.clone(),
        Arc::new(RequestPacer::new(Duration::ZERO)),
    );
    let database = NotionId::parse("00000000-0000-4000-8000-000000000002").unwrap();
    let source = NotionId::parse("00000000-0000-4000-8000-000000000003").unwrap();
    let list = client
        .list_views(&ViewScope::Database(database), None)
        .await
        .unwrap();
    assert_eq!(
        list.results,
        vec![NotionId::parse("00000000-0000-4000-8000-000000000001").unwrap()]
    );
    assert!(
        client
            .list_views(&ViewScope::DataSource(source), list.next_cursor)
            .await
            .unwrap()
            .results
            .is_empty()
    );
    let view = client.retrieve_view(&list.results[0]).await.unwrap();
    assert_eq!(
        view.filter,
        Some(json!({"property":"done", "checkbox":{"equals":false}}))
    );
    assert_eq!(
        transport
            .requests()
            .iter()
            .map(|r| r.path.as_str())
            .collect::<Vec<_>>(),
        vec![
            "/v1/views?database_id=00000000000040008000000000000002&page_size=100",
            "/v1/views?data_source_id=00000000000040008000000000000003&page_size=100&start_cursor=00000000-0000-4000-8000-000000000004",
            "/v1/views/00000000000040008000000000000001"
        ]
    );
    assert!(
        transport
            .requests()
            .iter()
            .all(|r| r.method == Method::GET && r.body.is_none())
    );
}

#[tokio::test(start_paused = true)]
async fn incomplete_view_lists_are_errors_and_view_reads_retry_and_preserve_access_errors() {
    use import_notion_core::views::ViewScope;
    let id = NotionId::parse("00000000-0000-4000-8000-000000000001").unwrap();
    let transport = ScriptedTransport::new(vec![
        ok(
            json!({"object":"list", "type": "page_or_data_source", "results":[], "has_more":false, "next_cursor":null, "request_status":{"type":"incomplete"}}),
        ),
        ok(json!({"object":"list", "type": "page_or_data_source", "results":[], "has_more":true, "next_cursor":null})),
        TransportResponse {
            status: StatusCode::TOO_MANY_REQUESTS,
            retry_after: Some(Duration::from_secs(2)),
            body: String::new(),
        },
        TransportResponse {
            status: StatusCode::FORBIDDEN,
            retry_after: None,
            body: String::new(),
        },
        TransportResponse {
            status: StatusCode::NOT_FOUND,
            retry_after: None,
            // Notion's own 404 (an empty body reads as the connection
            // being unusable, not a missing object).
            body: r#"{"object":"error","status":404,"code":"object_not_found","message":"Could not find view"}"#.into(),
        },
    ]);
    let client = NotionRestClient::new(
        transport.clone(),
        Arc::new(RequestPacer::new(Duration::ZERO)),
    );
    assert!(matches!(
        client
            .list_views(&ViewScope::Database(id.clone()), None)
            .await,
        Err(NotionError::IncompleteViewList)
    ));
    assert!(matches!(
        client
            .list_views(&ViewScope::DataSource(id.clone()), None)
            .await,
        Err(NotionError::IncompleteViewList)
    ));
    assert!(matches!(
        client.retrieve_view(&id).await,
        Err(NotionError::Forbidden)
    ));
    assert!(transport.requests()[3].after >= Duration::from_secs(2));
    assert!(matches!(
        client.retrieve_view(&id).await,
        Err(NotionError::NotFound)
    ));
}

#[tokio::test(start_paused = true)]
async fn malformed_view_lists_cannot_be_mistaken_for_no_saved_views() {
    use import_notion_core::views::ViewScope;
    let id = NotionId::parse("00000000-0000-4000-8000-000000000001").unwrap();
    let transport = ScriptedTransport::new(vec![ok(json!({}))]);
    let client = NotionRestClient::new(transport, Arc::new(RequestPacer::new(Duration::ZERO)));
    assert!(matches!(
        client.list_views(&ViewScope::Database(id), None).await,
        Err(NotionError::Decode(_))
    ));
}

#[tokio::test(start_paused = true)]
async fn database_body_references_resolve_against_documented_rest_shapes() {
    use import_notion_core::databases::{SourceOwnership, read_page_databases};

    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("../../fixtures/database_occurrences.json")).unwrap();
    let transport = ScriptedTransport::new(vec![
        ok(fixture["page_markdown"].clone()),
        ok(fixture["database"].clone()),
        ok(fixture["owned_source"].clone()),
        ok(fixture["linked_source"].clone()),
    ]);
    let client = NotionRestClient::new(
        transport.clone(),
        Arc::new(RequestPacer::new(NOTION_REQUEST_INTERVAL)),
    );
    let page = NotionId::parse("598337872cf94fdf8782e53db20768a5").unwrap();
    let body = read_page_databases(&client, &page).await.unwrap();

    assert_eq!(
        body.markdown,
        fixture["page_markdown"]["markdown"].as_str().unwrap()
    );
    assert_eq!(body.occurrences.len(), 1);
    assert_eq!(
        body.occurrences[0].sources[0].ownership,
        Some(SourceOwnership::Owned)
    );
    assert_eq!(
        body.occurrences[0].sources[1].ownership,
        Some(SourceOwnership::Linked)
    );
    assert_eq!(
        body.occurrences[0].view_id,
        NotionId::parse("c7f0aa501f0e4a529a17e2f6f3a3b0c1")
    );
    assert!(body.occurrences[0].losses.is_empty());
    assert_eq!(
        transport
            .requests()
            .iter()
            .map(|request| request.path.as_str())
            .collect::<Vec<_>>(),
        vec![
            "/v1/pages/598337872cf94fdf8782e53db20768a5/markdown",
            "/v1/databases/d9824bdc84454327be8b5b47500af6ce",
            "/v1/data_sources/1a44be1209534631a1d67d4c2b1b4a2f",
            "/v1/data_sources/ee5f0f84409a440f983aa5315961c6e4",
        ]
    );
}

#[tokio::test(start_paused = true)]
async fn database_placements_keep_access_failures_distinct_from_needing_views() {
    use import_notion_core::databases::{DatabaseLoss, ReadFailure, read_page_databases};

    let markdown = include_str!("../../fixtures/database_unresolved.md");
    let transport = ScriptedTransport::new(vec![
        ok(json!({"object": "page_markdown", "markdown": markdown, "unknown_block_ids": []})),
        ok(json!({"object": "database", "data_sources": []})),
        TransportResponse {
            status: StatusCode::FORBIDDEN, retry_after: None,
            body: r#"{"object":"error","status":403,"code":"restricted_resource","message":"Access denied"}"#.into(),
        },
        TransportResponse {
            status: StatusCode::NOT_FOUND, retry_after: None,
            body: r#"{"object":"error","status":404,"code":"object_not_found","message":"Object not found"}"#.into(),
        },
        TransportResponse {
            status: StatusCode::BAD_REQUEST, retry_after: None,
            body: r#"{"object":"error","status":400,"code":"validation_error","message":"Not a database"}"#.into(),
        },
    ]);
    let client = NotionRestClient::new(
        transport.clone(),
        Arc::new(RequestPacer::new(NOTION_REQUEST_INTERVAL)),
    );
    let page = NotionId::parse("598337872cf94fdf8782e53db20768a5").unwrap();
    let body = read_page_databases(&client, &page).await.unwrap();
    assert_eq!(body.markdown, markdown);
    assert_eq!(body.occurrences.len(), 5);
    assert_eq!(body.occurrences[0].losses, vec![DatabaseLoss::NeedsViews]);
    assert_eq!(
        body.occurrences[1].losses,
        vec![DatabaseLoss::ContainerUnavailable {
            reason: ReadFailure::Forbidden
        }]
    );
    assert_eq!(
        body.occurrences[2].losses,
        vec![DatabaseLoss::ContainerUnavailable {
            reason: ReadFailure::NotFound
        }]
    );
    assert_eq!(
        body.occurrences[3].losses,
        vec![DatabaseLoss::ContainerUnavailable {
            reason: ReadFailure::InvalidObject
        }]
    );
    assert_eq!(
        body.occurrences[4].losses,
        vec![DatabaseLoss::MissingContainerId]
    );
    assert_eq!(body.occurrences[4].fallback_url(&page), page.url());
    assert_eq!(body.occurrences[4].title, "Notion database");
    assert_eq!(transport.requests().len(), 5);
}

#[tokio::test(start_paused = true)]
async fn one_malformed_source_does_not_lose_other_sources_in_the_placement() {
    use import_notion_core::databases::{
        DatabaseLoss, ReadFailure, SourceOwnership, read_page_databases,
    };
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("../../fixtures/database_occurrences.json")).unwrap();
    let mut unreadable = fixture["owned_source"].clone();
    unreadable["parent"] = json!({"type":"workspace"});
    let transport = ScriptedTransport::new(vec![
        ok(fixture["page_markdown"].clone()),
        ok(fixture["database"].clone()),
        ok(unreadable),
        ok(fixture["linked_source"].clone()),
    ]);
    let client = NotionRestClient::new(
        transport,
        Arc::new(RequestPacer::new(NOTION_REQUEST_INTERVAL)),
    );
    let body = read_page_databases(
        &client,
        &NotionId::parse("598337872cf94fdf8782e53db20768a5").unwrap(),
    )
    .await
    .unwrap();
    assert_eq!(body.occurrences[0].sources.len(), 2);
    assert_eq!(body.occurrences[0].sources[0].ownership, None);
    assert_eq!(
        body.occurrences[0].sources[1].ownership,
        Some(SourceOwnership::Linked)
    );
    assert!(matches!(
        &body.occurrences[0].losses[0],
        DatabaseLoss::SourceUnavailable {
            reason: ReadFailure::InvalidObject,
            ..
        }
    ));
}

#[tokio::test]
async fn a_lost_connection_is_told_apart_from_an_object_that_is_not_shared() {
    let transport = ScriptedTransport::new(vec![
        // Notion: the token is not valid (revoked or expired).
        TransportResponse {
            status: StatusCode::UNAUTHORIZED,
            retry_after: None,
            body: r#"{"object":"error","status":401,"code":"unauthorized","message":"API token is invalid."}"#.into(),
        },
        // Notion: this object is missing or not shared.
        TransportResponse {
            status: StatusCode::NOT_FOUND,
            retry_after: None,
            body: r#"{"object":"error","status":404,"code":"object_not_found","message":"Could not find page"}"#.into(),
        },
        // Not Notion's error shape: the proxy itself could not use the account.
        TransportResponse {
            status: StatusCode::NOT_FOUND,
            retry_after: None,
            body: r#"{"error":"account apn_1 not found"}"#.into(),
        },
        // Notion: the connection may not read this object.
        TransportResponse {
            status: StatusCode::FORBIDDEN,
            retry_after: None,
            body: r#"{"object":"error","status":403,"code":"restricted_resource","message":"no access"}"#.into(),
        },
    ]);
    let client = NotionRestClient::new(
        transport.clone(),
        Arc::new(RequestPacer::new(NOTION_REQUEST_INTERVAL)),
    );
    let id = NotionId::parse("598337872cf94fdf8782e53db20768a5").unwrap();

    let revoked = client.page(&id).await.unwrap_err();
    let not_shared = client.page(&id).await.unwrap_err();
    let unavailable = client.page(&id).await.unwrap_err();
    let forbidden = client.page(&id).await.unwrap_err();

    assert!(matches!(revoked, NotionError::AccessLost), "{revoked:?}");
    assert!(
        matches!(not_shared, NotionError::NotFound),
        "{not_shared:?}"
    );
    assert!(
        matches!(unavailable, NotionError::ConnectionUnavailable),
        "{unavailable:?}"
    );
    assert!(matches!(forbidden, NotionError::Forbidden), "{forbidden:?}");
    assert_eq!(
        revoked.to_string(),
        "Notion no longer accepts Macro's connection (it was revoked or expired); reconnect Notion"
    );
    assert_eq!(
        unavailable.to_string(),
        "Macro couldn't use your Notion connection; reconnect Notion"
    );
}

mod telemetry;

#[tokio::test(start_paused = true)]
async fn a_list_without_its_list_discriminator_is_not_an_empty_end() {
    let source = NotionId::parse("1a44be1209534631a1d67d4c2b1b4a2f").unwrap();
    for body in [
        json!({"results": [], "next_cursor": null, "has_more": false}),
        json!({"object": "page", "results": [], "next_cursor": null, "has_more": false}),
        json!({"object": "error", "results": [], "next_cursor": null, "has_more": false}),
    ] {
        let transport = ScriptedTransport::new(vec![ok(body)]);

        let drained =
            import_notion_core::inventory::all_rows(&client_of(&transport), &source).await;

        assert!(
            matches!(drained, Err(NotionError::Decode(_))),
            "{drained:?}"
        );
    }
}

#[tokio::test(start_paused = true)]
async fn a_last_page_that_still_names_a_cursor_is_not_the_end() {
    let source = NotionId::parse("1a44be1209534631a1d67d4c2b1b4a2f").unwrap();
    let transport = ScriptedTransport::new(vec![ok(json!({
        "object": "list", "type": "page_or_data_source",
        "results": [query_row("598337872cf94fdf8782e53db20768a5")],
        "next_cursor": "c7f0aa50-1f0e-4a52-9a17-e2f6f3a3b0c1",
        "has_more": false
    }))]);

    let drained = import_notion_core::inventory::all_rows(&client_of(&transport), &source).await;

    assert!(
        matches!(drained, Err(NotionError::Decode(_))),
        "{drained:?}"
    );
}

#[tokio::test(start_paused = true)]
async fn a_row_without_its_properties_is_unread_not_empty() {
    let mut bare = query_row("c7f0aa501f0e4a529a17e2f6f3a3b0c1");
    bare.as_object_mut().unwrap().remove("properties");
    let transport = ScriptedTransport::new(vec![ok(json!({
        "object": "list", "type": "page_or_data_source",
        "results": [query_row("598337872cf94fdf8782e53db20768a5"), bare],
        "next_cursor": null,
        "has_more": false
    }))]);
    let source = NotionId::parse("1a44be1209534631a1d67d4c2b1b4a2f").unwrap();

    let page = client_of(&transport)
        .query_data_source(&source, None)
        .await
        .unwrap();

    assert_eq!(
        page.rows
            .iter()
            .map(|row| row.id.as_str())
            .collect::<Vec<_>>(),
        vec!["598337872cf94fdf8782e53db20768a5"]
    );
    assert_eq!(page.unread, 1);
}

/// A row whose relation Notion cut off at the inline limit.
fn row_with_more_relations(id: &str) -> serde_json::Value {
    let mut row = query_row(id);
    row["properties"] = json!({
        "Projects": {"id": "pJ%3B", "type": "relation", "relation": [], "has_more": true}
    });
    row
}

#[tokio::test(start_paused = true)]
async fn a_row_whose_property_cannot_be_read_is_unread_and_the_rows_beside_it_are_kept() {
    let source = NotionId::parse("1a44be1209534631a1d67d4c2b1b4a2f").unwrap();
    let not_found = TransportResponse {
        status: StatusCode::NOT_FOUND,
        retry_after: None,
        body:
            json!({"object": "error", "status": 404, "code": "object_not_found", "message": "gone"})
                .to_string(),
    };
    let unreadable = ok(json!({"object": "property_item", "id": "pJ%3B", "type": "relation"}));
    for answer in [not_found, unreadable] {
        let transport = ScriptedTransport::new(vec![
            ok(json!({
                "object": "list", "type": "page_or_data_source",
                "results": [
                    row_with_more_relations("c7f0aa501f0e4a529a17e2f6f3a3b0c1"),
                    query_row("598337872cf94fdf8782e53db20768a5")
                ],
                "next_cursor": null,
                "has_more": false
            })),
            answer,
        ]);

        let page = client_of(&transport)
            .query_data_source(&source, None)
            .await
            .unwrap();

        assert_eq!(
            page.rows
                .iter()
                .map(|row| row.id.as_str())
                .collect::<Vec<_>>(),
            vec!["598337872cf94fdf8782e53db20768a5"]
        );
        assert_eq!(page.unread, 1);
    }
}

#[tokio::test(start_paused = true)]
async fn a_row_query_leaves_cut_off_references_to_the_caller_one_page_at_a_time() {
    let source = NotionId::parse("1a44be1209534631a1d67d4c2b1b4a2f").unwrap();
    let row = NotionId::parse("c7f0aa501f0e4a529a17e2f6f3a3b0c1").unwrap();
    let transport = ScriptedTransport::new(vec![
        ok(json!({
            "object": "list", "type": "page_or_data_source",
            "results": [row_with_more_relations("c7f0aa501f0e4a529a17e2f6f3a3b0c1")],
            "next_cursor": null,
            "has_more": false
        })),
        ok(json!({
            "object": "list", "type": "property_item",
            "results": [
                {"object": "property_item", "id": "pJ%3B", "type": "relation", "relation": {"id": "a1b2c3d4-0000-4000-8000-000000000001"}}
            ],
            "next_cursor": "more",
            "has_more": true
        })),
    ]);
    let client = client_of(&transport);

    let page = client.query_rows(&source, None).await.unwrap();
    assert_eq!(page.rows.len(), 1);
    assert_eq!(
        page.cut,
        vec![import_notion_core::model::CutReferences {
            page: row.clone(),
            property_id: "pJ%3B".to_owned(),
            property: "Projects".to_owned(),
            kind: import_notion_core::model::ReferenceKind::Relation,
        }]
    );
    assert_eq!(transport.requests().len(), 1);

    let references = client
        .page_references(
            &row,
            "pJ%3B",
            import_notion_core::model::ReferenceKind::Relation,
            None,
        )
        .await
        .unwrap();
    assert_eq!(
        references,
        Paged {
            results: vec![NotionId::parse("a1b2c3d4-0000-4000-8000-000000000001").unwrap()],
            next_cursor: Some("more".to_owned()),
        }
    );
    assert_eq!(transport.requests().len(), 2);
}

fn overloaded(status: u16, retry_after: &str) -> TransportResponse {
    TransportResponse {
        status: StatusCode::from_u16(status).unwrap(),
        retry_after: None,
        body: json!({"object": "error", "status": status, "code": "service_unavailable", "message": "busy", "additional_data": {"retry_after": retry_after}}).to_string(),
    }
}

#[tokio::test(start_paused = true)]
async fn the_wait_notion_puts_in_an_overload_body_is_honoured() {
    for status in [529, 503, 500] {
        let transport = ScriptedTransport::new(vec![
            overloaded(status, "9"),
            ok(json!({"object": "database", "data_sources": []})),
        ]);

        client_of(&transport)
            .database_sources(&NotionId::parse("d9824bdc84454327be8b5b47500af6ce").unwrap())
            .await
            .unwrap();

        let requests = transport.requests();
        assert_eq!(requests.len(), 2, "{status}");
        assert!(
            requests[1].after >= Duration::from_secs(9),
            "{status}: {requests:?}"
        );
    }
}

#[tokio::test(start_paused = true)]
async fn an_overload_that_outlasts_the_retries_is_a_rate_limit() {
    let transport = ScriptedTransport::new(vec![overloaded(529, "2"); 5]);

    let error = client_of(&transport)
        .database_sources(&NotionId::parse("d9824bdc84454327be8b5b47500af6ce").unwrap())
        .await
        .unwrap_err();

    assert!(
        matches!(error, NotionError::RateLimited { retry_after: Some(wait) } if wait == Duration::from_secs(2)),
        "{error:?}"
    );
}

#[tokio::test(start_paused = true)]
async fn requests_woken_late_still_go_one_interval_apart() {
    let pacer = Arc::new(RequestPacer::new(Duration::from_secs(1)));
    pacer.wait().await;
    // Two requests take their turns (at 1 s and 2 s), then the executor
    // first polls them long after both turns passed.
    let mut second = Box::pin(pacer.wait());
    let mut third = Box::pin(pacer.wait());
    assert!(futures::poll!(&mut second).is_pending());
    assert!(futures::poll!(&mut third).is_pending());
    tokio::time::advance(Duration::from_secs(10)).await;

    assert!(futures::poll!(&mut second).is_ready());
    assert!(
        futures::poll!(&mut third).is_pending(),
        "two requests went out together"
    );
    tokio::time::advance(Duration::from_secs(1)).await;
    assert!(futures::poll!(&mut third).is_ready());
}

#[test]
fn an_unreadable_object_is_logged_by_its_parsed_id_and_a_known_kind_only() {
    assert_eq!(
        super::skipped(&json!({"object": "page", "id": "59833787-2cf9-4fdf-8782-e53db20768a5"})),
        (
            Some(NotionId::parse("598337872cf94fdf8782e53db20768a5").unwrap()),
            super::SkippedKind::Page
        )
    );
    assert_eq!(
        super::skipped(&json!({"object": "Quarterly numbers: 4.2M", "id": "Quarterly numbers"})),
        (None, super::SkippedKind::Other)
    );
    assert_eq!(
        super::skipped(&json!([])),
        (None, super::SkippedKind::Missing)
    );
}

#[tokio::test(start_paused = true)]
async fn a_list_must_name_its_cursor_and_its_type_to_end() {
    let source = NotionId::parse("1a44be1209534631a1d67d4c2b1b4a2f").unwrap();
    for body in [
        // The cursor's key is missing, not null.
        json!({"object": "list", "type": "page_or_data_source", "page_or_data_source": {}, "results": [], "has_more": false}),
        // No list type.
        json!({"object": "list", "results": [], "next_cursor": null, "has_more": false}),
        // Another endpoint's list.
        json!({"object": "list", "type": "user", "user": {}, "results": [], "next_cursor": null, "has_more": false}),
        // A blank cursor to follow.
        json!({"object": "list", "type": "page_or_data_source", "page_or_data_source": {}, "results": [], "next_cursor": " ", "has_more": true}),
    ] {
        let transport = ScriptedTransport::new(vec![ok(body.clone())]);

        let drained =
            import_notion_core::inventory::all_rows(&client_of(&transport), &source).await;

        assert!(
            matches!(drained, Err(NotionError::Decode(_))),
            "{body}: {drained:?}"
        );
    }
}
