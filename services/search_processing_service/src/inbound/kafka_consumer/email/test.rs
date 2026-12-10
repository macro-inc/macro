use std::sync::{Arc, Mutex};

use macro_user_id::user_id::MacroUserIdStr;
use opensearch_client::OpensearchClient;
use tokio_util::{sync::CancellationToken, task::TaskTracker};
use {
    ::email_core::events::ThreadReadMetadata, ::email_core::events::ThreadsReindexReason,
    ::email_core::events::ThreadsReindexRequestedMetadata,
};

use super::*;

const LINK: Uuid = Uuid::from_u128(0x6632_0001);
const THREAD: Uuid = Uuid::from_u128(0x6632_0002);
const OWNER: &str = "macro|owner@example.com";

/// The document ids of each `_bulk` request OpenSearch received, in order.
type Bulks = Arc<Mutex<Vec<Vec<String>>>>;

/// Stands in for OpenSearch: answers every `_bulk` with an item per action,
/// except the requests numbered in `refused` (from 1), which it answers 500.
async fn fake_opensearch(refused: &'static [usize]) -> (Arc<OpensearchClient>, Bulks) {
    use axum::{
        Json,
        body::Bytes,
        http::{StatusCode, Uri},
        response::IntoResponse,
    };

    let bulks = Bulks::default();
    let recorded = bulks.clone();
    let app = axum::Router::new().fallback(move |uri: Uri, body: Bytes| {
        let recorded = recorded.clone();
        async move {
            if !uri.path().ends_with("_bulk") {
                return Json(serde_json::json!({ "hits": { "hits": [] } })).into_response();
            }
            let mut ids = Vec::new();
            let mut items = Vec::new();
            let mut lines = String::from_utf8_lossy(&body).into_owned();
            lines.retain(|c| c != '\r');
            let mut lines = lines.lines();
            while let Some(line) = lines.next() {
                let action: serde_json::Value = serde_json::from_str(line).unwrap();
                let (kind, result, status) = if action.get("index").is_some() {
                    lines.next();
                    ("index", "created", 201)
                } else {
                    ("delete", "deleted", 200)
                };
                let id = action[kind]["_id"].as_str().unwrap().to_owned();
                items.push(
                    serde_json::json!({ kind: { "_id": id, "status": status, "result": result } }),
                );
                ids.push(id);
            }
            let number = {
                let mut bulks = recorded.lock().unwrap();
                bulks.push(ids);
                bulks.len()
            };
            if refused.contains(&number) {
                return (StatusCode::INTERNAL_SERVER_ERROR, "node failed").into_response();
            }
            Json(serde_json::json!({ "errors": false, "items": items })).into_response()
        }
    });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (
        Arc::new(OpensearchClient::new(endpoint, String::new(), String::new()).unwrap()),
        bulks,
    )
}

fn email_indexer(pool: &sqlx::PgPool, opensearch: &Arc<OpensearchClient>) -> EmailIndexer {
    EmailIndexer::new(
        crate::outbound::email_index_source::PgEmailIndexSource::new(pool.clone()),
        crate::outbound::email_thread_leases::PgEmailThreadLeases::new(
            (*pool.connect_options()).clone(),
            2,
        ),
        crate::outbound::email_search::OpenSearchEmailIndex::new(opensearch.clone()),
    )
}

/// A thread of `size` messages, each with a body, a minute apart in one inbox.
async fn seed_thread(pool: &sqlx::PgPool, size: i32) {
    sqlx::query!(
        r#"
        INSERT INTO email_links (id, macro_id, fusionauth_user_id, email_address, provider, is_sync_active)
        VALUES ($1, $2, $3, 'owner@example.com', 'GMAIL', true)
        "#,
        LINK,
        OWNER,
        LINK.to_string()
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        "INSERT INTO email_threads (id, link_id) VALUES ($1, $2)",
        THREAD,
        LINK
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"
        INSERT INTO email_messages (id, thread_id, link_id, internal_date_ts, body_text, is_draft, is_sent)
        SELECT md5('message-' || n)::uuid, $1::uuid, $2::uuid,
               timestamptz '2026-11-20' - n * interval '1 minute', 'message ' || n, false, false
        FROM generate_series(1, $3::int) AS n
        "#,
        THREAD,
        LINK,
        size
    )
    .execute(pool)
    .await
    .unwrap();
}

fn thread_read() -> EmailMacroEvent {
    EmailMacroEvent::thread_read(ThreadReadMetadata {
        link_id: LINK,
        owner: MacroUserIdStr::try_from(OWNER.to_string()).unwrap(),
        actor: None,
        thread_id: THREAD,
        is_read: true,
        origin: EmailEventOrigin::ProviderSync,
    })
}

fn one_thread_reindex_request() -> EmailMacroEvent {
    EmailMacroEvent::threads_reindex_requested(ThreadsReindexRequestedMetadata {
        link_id: LINK,
        owner: MacroUserIdStr::try_from(OWNER.to_string()).unwrap(),
        thread_ids: vec![THREAD],
        reason: ThreadsReindexReason::ContactsChanged,
    })
}

/// A thread reindex whose first attempt fails partway goes on in its next
/// attempt from the page that failed: the attempts of one event share where
/// it got to, and the pages already written are not sent again.
#[sqlx::test(migrations = "../../crates/macro_db/macro_db_client/migrations")]
async fn a_thread_reindex_retry_goes_on_from_the_page_that_failed(pool: sqlx::PgPool) {
    retry_goes_on_from_the_page_that_failed(&pool, thread_read()).await;
}

/// A reindex request naming one thread resumes the same way.
#[sqlx::test(migrations = "../../crates/macro_db/macro_db_client/migrations")]
async fn a_one_thread_reindex_request_retry_goes_on_from_the_page_that_failed(pool: sqlx::PgPool) {
    retry_goes_on_from_the_page_that_failed(&pool, one_thread_reindex_request()).await;
}

async fn retry_goes_on_from_the_page_that_failed(pool: &sqlx::PgPool, event: EmailMacroEvent) {
    seed_thread(pool, 250).await;
    let (opensearch, bulks) = fake_opensearch(&[2]).await;
    let indexer = email_indexer(pool, &opensearch);
    let deletes = MailboxDeletes::new(
        opensearch.clone(),
        TaskTracker::new(),
        CancellationToken::new(),
    );

    let attempted = process_email_event(
        &indexer,
        &deletes,
        None,
        &event,
        0,
        0,
        &Attempts::Retry {
            stopping: CancellationToken::new(),
        },
    )
    .await
    .unwrap();

    assert_eq!(attempted, (Handled::Indexed, 2));
    let bulks = bulks.lock().unwrap().clone();
    let sizes: Vec<usize> = bulks.iter().map(Vec::len).collect();
    assert_eq!(sizes, [100, 100, 100, 50]);
    assert_eq!(
        bulks[2], bulks[1],
        "the retry did not resend the page that failed"
    );
    assert_ne!(bulks[2], bulks[0], "the retry started over");
}

/// Another event for the same thread is a reindex of its own and reads the
/// thread from its newest message.
#[sqlx::test(migrations = "../../crates/macro_db/macro_db_client/migrations")]
async fn each_thread_reindex_event_reads_the_whole_thread(pool: sqlx::PgPool) {
    seed_thread(&pool, 150).await;
    let (opensearch, bulks) = fake_opensearch(&[]).await;
    let indexer = email_indexer(&pool, &opensearch);
    let deletes = MailboxDeletes::new(
        opensearch.clone(),
        TaskTracker::new(),
        CancellationToken::new(),
    );
    let attempts = Attempts::Retry {
        stopping: CancellationToken::new(),
    };

    for _ in 0..2 {
        process_email_event(&indexer, &deletes, None, &thread_read(), 0, 0, &attempts)
            .await
            .unwrap();
    }

    let sizes: Vec<usize> = bulks.lock().unwrap().iter().map(Vec::len).collect();
    assert_eq!(sizes, [100, 50, 100, 50]);
}

#[sqlx::test(migrations = "../../crates/macro_db/macro_db_client/migrations")]
async fn email_link_disconnected_also_starts_calendar_link_delete_when_enabled(pool: sqlx::PgPool) {
    use crate::process::calendar_event::link_delete::CalendarLinkDeleteTasks;
    use ::email_core::events::{LinkDisconnectReason, LinkDisconnectedMetadata};
    use axum::{
        Json,
        http::{Method, Uri},
        response::IntoResponse,
    };

    let recorded = Arc::new(Mutex::new(Vec::<String>::new()));
    let seen = recorded.clone();
    let app = axum::Router::new().fallback(move |method: Method, uri: Uri| {
        let seen = seen.clone();
        async move {
            let path = uri.path();
            seen.lock().unwrap().push(format!("{method} {path}"));
            if path == "/_tasks" {
                Json(serde_json::json!({ "tasks": [] })).into_response()
            } else if path.starts_with("/_tasks/") {
                Json(serde_json::json!({
                    "completed": true,
                    "response": { "deleted": 1, "total": 1, "failures": [] }
                }))
                .into_response()
            } else if path.ends_with("/_delete_by_query") {
                Json(serde_json::json!({ "task": "node1:55" })).into_response()
            } else {
                Json(serde_json::json!({ "_shards": { "failed": 0 } })).into_response()
            }
        }
    });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let opensearch =
        Arc::new(OpensearchClient::new(endpoint, String::new(), String::new()).unwrap());

    let indexer = email_indexer(&pool, &opensearch);
    let tracker = TaskTracker::new();
    let shutdown = CancellationToken::new();
    let mailbox_deletes =
        MailboxDeletes::new(opensearch.clone(), tracker.clone(), shutdown.clone());
    let calendar_deletes = MailboxDeletes::new(
        Arc::new(CalendarLinkDeleteTasks::new(opensearch, pool)),
        tracker,
        shutdown.clone(),
    );
    let event = EmailMacroEvent::link_disconnected(LinkDisconnectedMetadata {
        link_id: LINK,
        owner: MacroUserIdStr::try_from(OWNER.to_string()).unwrap(),
        email_address: "owner@example.com".to_owned(),
        reason: LinkDisconnectReason::ManuallyDisabled,
    });
    let attempts = Attempts::Retry {
        stopping: CancellationToken::new(),
    };

    let attempted = process_email_event(
        &indexer,
        &mailbox_deletes,
        Some(&calendar_deletes),
        &event,
        0,
        0,
        &attempts,
    )
    .await
    .unwrap();
    shutdown.cancel();

    assert_eq!(attempted, (Handled::Indexed, 1));
    let paths = recorded.lock().unwrap().clone();
    assert!(
        paths.contains(&"POST /emails/_delete_by_query".to_owned()),
        "email index delete started: {paths:?}"
    );
    assert!(
        paths.contains(&"POST /calendar_events/_delete_by_query".to_owned()),
        "calendar_events index delete started alongside inbox disconnect: {paths:?}"
    );
}
