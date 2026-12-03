use axum::body::to_bytes;
use serde_json::{Value, json};

use super::*;

async fn answer(error: DatabaseSyncError) -> (StatusCode, Value) {
    let response = DatabaseSyncApiError::from(error).into_response();
    let status = response.status();
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (status, serde_json::from_slice(&body).unwrap())
}

#[tokio::test]
async fn a_source_problem_answers_what_the_caller_can_do_about_it() {
    assert_eq!(
        answer(DatabaseSyncError::SourceDisconnected).await,
        (
            StatusCode::CONFLICT,
            json!({ "message": "connect the source first" })
        )
    );
    assert_eq!(
        answer(DatabaseSyncError::SourceNotFound).await,
        (
            StatusCode::NOT_FOUND,
            json!({ "message": "the source was not found, or the connection may not read it" })
        )
    );
    assert_eq!(
        answer(DatabaseSyncError::SourceUnavailable(rootcause::report!(
            "Notion answered 503"
        )))
        .await,
        (
            StatusCode::BAD_GATEWAY,
            json!({ "message": "the source could not be read; try again" })
        )
    );
    assert_eq!(
        answer(DatabaseSyncError::IdTaken).await,
        (
            StatusCode::CONFLICT,
            json!({ "message": "the id names another sync" })
        )
    );
}

#[tokio::test]
async fn a_busy_source_slot_answers_a_rate_limit_the_client_retries_after() {
    let response = DatabaseSyncApiError::from(DatabaseSyncError::SlotBusy).into_response();

    assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(
        response.headers().get(axum::http::header::RETRY_AFTER),
        Some(&axum::http::HeaderValue::from_static("1"))
    );
}

#[tokio::test]
async fn an_interrupted_create_answers_a_conflict_to_retry_not_a_busy_slot() {
    assert_eq!(
        answer(DatabaseSyncError::CreateInterrupted).await,
        (
            StatusCode::CONFLICT,
            json!({ "message": "the database changed while the synced table was made; try again" })
        )
    );
}

#[tokio::test]
async fn a_create_whose_claim_ended_answers_a_conflict() {
    assert_eq!(
        answer(DatabaseSyncError::ClaimEnded).await,
        (
            StatusCode::CONFLICT,
            json!({ "message": "the sync was stopped or removed while it was being made" })
        )
    );
}

#[test]
fn a_sync_serializes_its_source_and_status_tagged() {
    let sync = DatabaseSync {
        id: Uuid::from_u128(1),
        database_id: databases_types::DatabaseId::from_uuid(Uuid::from_u128(2)),
        table_id: databases_types::TableId::from_uuid(Uuid::from_u128(3)),
        created_by: macro_user_id::user_id::MacroUserIdStr::parse_from_str(
            "macro|alice@example.com",
        )
        .unwrap(),
        source: SyncSource::NotionDataSource {
            data_source_id: import_notion_core::model::NotionId::parse(
                "0123456789abcdef0123456789abcdef",
            )
            .unwrap(),
        },
        columns: vec![SyncedColumn {
            field: SyncField::Notion {
                property_id: "title".to_string(),
            },
            column: databases_types::ColumnId::from_uuid(Uuid::from_u128(4)),
        }],
        detached_columns: vec![DetachedColumn {
            field: SyncField::Granola {
                field: GranolaField::Summary,
            },
            column: databases_types::ColumnId::from_uuid(Uuid::from_u128(5)),
            reason: DetachReason::TypeChanged,
        }],
        status: SyncStatus::Failed {
            failure: SyncFailure::SourceNotFound,
        },
        last_synced_at: None,
        created_at: chrono::DateTime::parse_from_rfc3339("2026-11-06T09:00:00Z")
            .unwrap()
            .to_utc(),
    };

    assert_eq!(
        serde_json::to_value(&sync).unwrap(),
        json!({
            "id": "00000000-0000-0000-0000-000000000001",
            "databaseId": "00000000-0000-0000-0000-000000000002",
            "tableId": "00000000-0000-0000-0000-000000000003",
            "createdBy": "macro|alice@example.com",
            "source": {
                "kind": "notion_data_source",
                "dataSourceId": "0123456789abcdef0123456789abcdef",
            },
            "columns": [{
                "field": { "source": "notion", "propertyId": "title" },
                "column": "00000000-0000-0000-0000-000000000004",
            }],
            "detachedColumns": [{
                "field": { "source": "granola", "field": "summary" },
                "column": "00000000-0000-0000-0000-000000000005",
                "reason": "type_changed",
            }],
            "status": { "state": "failed", "failure": "source_not_found" },
            "lastSyncedAt": null,
            "createdAt": "2026-11-06T09:00:00Z",
        })
    );
}

#[tokio::test]
async fn a_databases_refusal_answers_by_class_without_quoting_the_source() {
    let refusal = DatabaseError::InvalidOp(databases_core::models::OpRefusal {
        op: 0,
        row: None,
        column: None,
        taken: None,
        reason: "a table named Sentinel-4b2c exists".to_string(),
    });
    let error = DatabaseSyncError::Database(refusal);
    assert!(!error.to_string().contains("Sentinel-4b2c"), "{error}");

    let (status, body) = answer(error).await;

    assert_eq!(status, StatusCode::CONFLICT);
    assert!(!body.to_string().contains("Sentinel-4b2c"), "{body}");
}

#[test]
fn the_create_route_documents_when_its_429_names_a_wait() {
    let spec = serde_json::to_value(DatabaseSyncsApi::openapi()).unwrap();
    let limited = &spec["paths"]["/databases/{id}/syncs"]["post"]["responses"]["429"];

    assert_eq!(
        limited["headers"]["Retry-After"]["schema"],
        json!({ "type": "integer", "format": "int64", "minimum": 0 })
    );
    assert_eq!(
        limited["headers"]["Retry-After"]["description"],
        "Seconds to wait before retrying: always sent while another create of the source is in progress; for a source's rate limit, only when the source gave a delay"
    );
}
