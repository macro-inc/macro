use std::sync::Arc;

use super::*;

type Requests = std::sync::Arc<std::sync::Mutex<Vec<(String, String)>>>;

/// Stands in for OpenSearch: records each request as `METHOD path` with its
/// body and accepts every update.
async fn fake_opensearch() -> (Arc<OpensearchClient>, Requests) {
    use axum::{
        Json,
        body::Bytes,
        http::{Method, Uri},
    };

    let requests = Requests::default();
    let recorded = requests.clone();
    let app = axum::Router::new().fallback(move |method: Method, uri: Uri, body: Bytes| {
        let recorded = recorded.clone();
        async move {
            recorded.lock().unwrap().push((
                format!("{method} {}", uri.path()),
                String::from_utf8_lossy(&body).into_owned(),
            ));
            Json(serde_json::json!({ "result": "updated" }))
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

/// The system Project property, seeded by the migrations.
const PROJECT_PROPERTY: uuid::Uuid = uuid::Uuid::from_u128(0x00000001_0000_0000_0000_000000000014);

#[sqlx::test(migrations = "../../crates/macro_db/macro_db_client/migrations")]
async fn a_calendar_events_property_change_reaches_its_search_document(pool: sqlx::PgPool) {
    let event_id = "01980000-0000-7000-8000-00000000ca1e";
    let project_id = "01980000-0000-7000-8000-000000000001";
    sqlx::query!(
        r#"
        INSERT INTO entity_properties (id, entity_id, entity_type, property_definition_id, values)
        VALUES (
            gen_random_uuid(),
            $1,
            'CALENDAR_EVENT',
            $2,
            jsonb_build_object(
                'type', 'EntityReference',
                'value', jsonb_build_array(jsonb_build_object(
                    'entity_id', $3::text,
                    'entity_type', 'INITIATIVE'
                ))
            )
        )
        "#,
        event_id,
        PROJECT_PROPERTY,
        project_id,
    )
    .execute(&pool)
    .await
    .unwrap();
    let (opensearch, requests) = fake_opensearch().await;
    let email_indexer = email_indexer(&pool, &opensearch);

    let update = process_entity_property_update(
        &opensearch,
        &email_indexer,
        &pool,
        event_id,
        EntityType::CalendarEvent,
        LeasePool::Live,
        &ThreadResume::default(),
    )
    .await
    .unwrap();

    assert_eq!(update, PropertyRefresh::Written);

    let requests = requests.lock().unwrap().clone();
    assert_eq!(
        requests
            .iter()
            .map(|(line, _)| line.as_str())
            .collect::<Vec<_>>(),
        [format!("POST /calendar_events/_update/{event_id}")],
    );
    let body: serde_json::Value = serde_json::from_str(&requests[0].1).unwrap();
    assert_eq!(
        body["doc"]["properties"],
        serde_json::json!([{
            "definition_id": PROJECT_PROPERTY.to_string(),
            "values": [project_id],
        }])
    );
}

/// A thread's property change rewrites the thread under its lease instead of
/// an update-by-query, which cannot carry the version email writes are fenced
/// by. A thread the source no longer holds has nothing to rewrite.
#[sqlx::test(migrations = "../../crates/macro_db/macro_db_client/migrations")]
async fn an_email_thread_property_change_never_updates_by_query(pool: sqlx::PgPool) {
    let (opensearch, requests) = fake_opensearch().await;
    let email_indexer = email_indexer(&pool, &opensearch);

    let update = process_entity_property_update(
        &opensearch,
        &email_indexer,
        &pool,
        "01980000-0000-7000-8000-00000000e1a1",
        EntityType::Thread,
        LeasePool::Live,
        &ThreadResume::default(),
    )
    .await
    .unwrap();

    assert_eq!(update, PropertyRefresh::NotIndexed);
    assert!(requests.lock().unwrap().is_empty());
}

#[sqlx::test(migrations = "../../crates/macro_db/macro_db_client/migrations")]
async fn custom_task_completion_is_indexed_on_property_update(pool: sqlx::PgPool) {
    let task_id = "01980000-0000-7000-8000-00000000ca2e";
    let status_id = uuid::Uuid::from_u128(0x99);
    let status_property = uuid::Uuid::from_u128(0x00000001_0000_0000_0000_000000000002);
    sqlx::query!(
        "INSERT INTO property_options (id, property_definition_id, string_value, status_category) VALUES ($1, $2, 'Done', 'completed')",
        status_id,
        status_property,
    )
    .execute(&pool).await.unwrap();
    sqlx::query!(
        "INSERT INTO entity_properties (id, entity_id, entity_type, property_definition_id, values) VALUES (gen_random_uuid(), $1, 'TASK', $2, jsonb_build_object('type', 'SelectOption', 'value', jsonb_build_array($3::text)))",
        task_id,
        status_property,
        status_id.to_string(),
    )
    .execute(&pool).await.unwrap();
    let (opensearch, requests) = fake_opensearch().await;
    let email_indexer = email_indexer(&pool, &opensearch);
    process_entity_property_update(
        &opensearch,
        &email_indexer,
        &pool,
        task_id,
        EntityType::Task,
        LeasePool::Live,
        &ThreadResume::default(),
    )
    .await
    .unwrap();
    let body: serde_json::Value = serde_json::from_str(&requests.lock().unwrap()[0].1).unwrap();
    assert_eq!(
        body["doc"]["properties"][0]["values"],
        serde_json::json!([status_id.to_string()])
    );
    assert_eq!(body["doc"]["properties"][0]["status_category"], "completed");
    let batch =
        properties_outbound::entity_properties_get_query::get_entity_properties_for_index_batch(
            &pool,
            &[task_id.to_string()],
            EntityType::Task,
        )
        .await
        .unwrap();
    assert_eq!(
        batch[task_id][0].status_category.as_deref(),
        Some("completed")
    );
    sqlx::query!(
        "UPDATE entity_properties SET values = jsonb_build_object('type', 'SelectOption', 'value', jsonb_build_array($1::text)) WHERE entity_id = $2",
        uuid::Uuid::nil().to_string(),
        task_id,
    )
    .execute(&pool).await.unwrap();
    let unknown =
        properties_outbound::entity_properties_get_query::get_entity_properties_for_index(
            &pool,
            task_id,
            EntityType::Task,
        )
        .await
        .unwrap();
    assert_eq!(unknown[0].status_category, None);
    assert_eq!(unknown[0].values, vec![uuid::Uuid::nil().to_string()]);
}
