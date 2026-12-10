use std::sync::{Arc, Mutex};

use axum::{
    Json,
    body::Bytes,
    http::{Method, Uri},
    response::IntoResponse,
};
use opensearch_client::OpensearchClient;
use sqlx::PgPool;
use uuid::Uuid;

use super::*;

type RecordedRequests = Arc<Mutex<Vec<(String, String)>>>;

async fn fake_task_opensearch() -> (Arc<OpensearchClient>, RecordedRequests) {
    let requests = RecordedRequests::default();
    let recorded = requests.clone();
    let app = axum::Router::new().fallback(move |method: Method, uri: Uri, body: Bytes| {
        let recorded = recorded.clone();
        async move {
            let path = uri.path();
            recorded.lock().unwrap().push((
                format!("{method} {path}"),
                String::from_utf8_lossy(&body).into_owned(),
            ));
            if path == "/_tasks" {
                Json(serde_json::json!({ "tasks": [] })).into_response()
            } else if path.starts_with("/_tasks/") {
                Json(serde_json::json!({
                    "completed": true,
                    "response": { "deleted": 2, "total": 2, "failures": [] }
                }))
                .into_response()
            } else if path.ends_with("/_delete_by_query") {
                Json(serde_json::json!({ "task": "node1:77" })).into_response()
            } else {
                Json(serde_json::json!({ "_shards": { "failed": 0 } })).into_response()
            }
        }
    });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (
        Arc::new(OpensearchClient::new(endpoint, String::new(), String::new()).unwrap()),
        requests,
    )
}

#[sqlx::test(migrations = "../../crates/macro_db/macro_db_client/migrations")]
async fn disconnected_link_with_no_live_rows_deletes_all_indexed_events_for_link(pool: PgPool) {
    let link_id = Uuid::now_v7();
    let (opensearch, requests) = fake_task_opensearch().await;
    let tasks = CalendarLinkDeleteTasks::new(opensearch, pool);

    let started = tasks.start(link_id).await.unwrap();
    assert_eq!(
        started,
        TaskStart::started(EmailDeleteTaskId::try_from("node1:77".to_owned()).unwrap())
    );

    let recorded = requests.lock().unwrap().clone();
    assert_eq!(recorded.len(), 4);
    assert_eq!(recorded[0].0, "GET /_tasks");
    assert_eq!(recorded[1].0, "GET /calendar_events/_refresh");
    assert_eq!(recorded[2].0, "GET /_tasks");
    assert_eq!(recorded[3].0, "POST /calendar_events/_delete_by_query");
    let query: serde_json::Value = serde_json::from_str(&recorded[3].1).unwrap();
    assert_eq!(
        query,
        serde_json::json!({
            "query": {
                "term": {
                    "source_link_id": link_id.to_string()
                }
            }
        })
    );
}

#[sqlx::test(migrations = "../../crates/macro_db/macro_db_client/migrations")]
async fn reconnected_link_excludes_newly_synced_live_events_from_delete_by_query(pool: PgPool) {
    let link_id = Uuid::now_v7();
    let live_event_id = Uuid::now_v7();
    let owner_id = "macro|owner@example.com";

    sqlx::query!(
        r#"
        INSERT INTO email_links (id, macro_id, fusionauth_user_id, email_address, provider, is_sync_active)
        VALUES ($1, $2, $3, 'owner@example.com', 'GMAIL', true)
        "#,
        link_id,
        owner_id,
        link_id.to_string(),
    )
    .execute(&pool)
    .await
    .unwrap();

    sqlx::query!(
        r#"
        INSERT INTO calendar_events (
            id, owner_id, source_link_id, ical_uid, title, canonical_source_kind, starts_at, ends_at
        )
        VALUES (
            $1, $2, $3, 'live@example.com', 'Reconnected Live Event', 'google',
            timestamptz '2026-12-10 10:00:00Z', timestamptz '2026-12-10 11:00:00Z'
        )
        "#,
        live_event_id,
        owner_id,
        link_id,
    )
    .execute(&pool)
    .await
    .unwrap();

    let (opensearch, requests) = fake_task_opensearch().await;
    let tasks = CalendarLinkDeleteTasks::new(opensearch, pool);

    let started = tasks.start(link_id).await.unwrap();
    assert_eq!(
        started,
        TaskStart::started(EmailDeleteTaskId::try_from("node1:77".to_owned()).unwrap())
    );

    let recorded = requests.lock().unwrap().clone();
    assert_eq!(recorded[0].0, "GET /_tasks");
    assert_eq!(recorded[1].0, "GET /calendar_events/_refresh");
    assert_eq!(recorded[3].0, "POST /calendar_events/_delete_by_query");
    let query: serde_json::Value = serde_json::from_str(&recorded[3].1).unwrap();
    assert_eq!(
        query,
        serde_json::json!({
            "query": {
                "bool": {
                    "filter": [{ "term": { "source_link_id": link_id.to_string() } }],
                    "must_not": [{ "ids": { "values": [live_event_id.to_string()] } }]
                }
            }
        })
    );
}

#[sqlx::test(migrations = "../../crates/macro_db/macro_db_client/migrations")]
async fn adopting_preexisting_running_task_skips_refresh_and_marks_adopted(pool: PgPool) {
    let link_id = Uuid::now_v7();
    let requests = RecordedRequests::default();
    let recorded = requests.clone();
    let opaque_id = format!("calendar-link-delete:{link_id}");
    let app = axum::Router::new().fallback(move |method: Method, uri: Uri, body: Bytes| {
        let recorded = recorded.clone();
        let opaque_id = opaque_id.clone();
        async move {
            recorded.lock().unwrap().push((
                format!("{method} {}", uri.path()),
                String::from_utf8_lossy(&body).into_owned(),
            ));
            Json(serde_json::json!({
                "tasks": [
                    { "node": "node2", "id": 88, "headers": { "X-Opaque-Id": opaque_id } }
                ]
            }))
            .into_response()
        }
    });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let opensearch =
        Arc::new(OpensearchClient::new(endpoint, String::new(), String::new()).unwrap());
    let tasks = CalendarLinkDeleteTasks::new(opensearch, pool);

    let started = tasks.start(link_id).await.unwrap();
    assert_eq!(
        started,
        TaskStart::adopted_preexisting(EmailDeleteTaskId::try_from("node2:88".to_owned()).unwrap())
    );
    let recorded = requests.lock().unwrap().clone();
    assert_eq!(recorded.len(), 1);
    assert_eq!(recorded[0].0, "GET /_tasks");
}
