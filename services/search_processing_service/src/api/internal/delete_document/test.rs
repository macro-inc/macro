use super::delete_from_index;
use axum::{
    Json, Router,
    extract::{Path, State},
    http::StatusCode,
    response::IntoResponse,
    routing::post,
};
use opensearch_client::OpensearchClient;
use std::sync::{Arc, Mutex};

/// The index and body of each `_delete_by_query` call.
type Calls = Arc<Mutex<Vec<(String, String)>>>;

/// A stand-in OpenSearch that answers `_delete_by_query` with `status` and
/// records each call.
async fn opensearch(status: StatusCode) -> (OpensearchClient, Calls) {
    let calls = Calls::default();
    let app = Router::new()
        .route(
            "/{index}/_delete_by_query",
            post(
                |State((status, calls)): State<(StatusCode, Calls)>,
                 Path(index): Path<String>,
                 body: String| async move {
                    calls.lock().unwrap().push((index, body));
                    if status.is_success() {
                        Json(serde_json::json!({
                            "timed_out": false, "deleted": 2, "version_conflicts": 0, "failures": []
                        }))
                        .into_response()
                    } else {
                        (status, "node failed").into_response()
                    }
                },
            ),
        )
        .with_state((status, calls.clone()));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (
        OpensearchClient::new(endpoint, String::new(), String::new()).unwrap(),
        calls,
    )
}

#[tokio::test]
async fn a_deleted_document_answers_no_content() {
    let (client, calls) = opensearch(StatusCode::OK).await;

    let response = delete_from_index(&client, "doc-1").await;

    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    let calls = calls.lock().unwrap().clone();
    assert_eq!(calls.len(), 1);
    let (index, body) = &calls[0];
    assert_eq!(index, "documents");
    let body: serde_json::Value = serde_json::from_str(body).unwrap();
    assert_eq!(body["query"]["term"]["entity_id"], "doc-1");
}

#[tokio::test]
async fn a_refused_delete_answers_internal_error() {
    let (client, _calls) = opensearch(StatusCode::INTERNAL_SERVER_ERROR).await;

    let response = delete_from_index(&client, "doc-1").await;

    assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
}
