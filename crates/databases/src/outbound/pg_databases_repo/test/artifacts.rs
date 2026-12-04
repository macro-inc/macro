//! Listing says which databases an artifact keeps as its own data, so Drive
//! can list the artifact and leave its database out.

use std::sync::Arc;

use entity_access::domain::service::EntityAccessServiceImpl;
use entity_access::outbound::PgAccessRepository;
use macro_event_broker::NoopMacroEventBroker;

use super::*;
use crate::domain::models::CreateDatabase;
use crate::domain::ports::DatabasesService;
use crate::outbound::gateway_event_publisher::NoOpTableEventPublisher;
use crate::wiring::build_service;

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn listing_marks_the_database_an_artifact_keeps(pool: PgPool) {
    insert_user(&pool).await;
    let service = build_service(
        pool.clone(),
        Arc::new(EntityAccessServiceImpl::new(PgAccessRepository::new(
            pool.clone(),
        ))),
        NoOpTableEventPublisher,
        NoopMacroEventBroker,
    );
    let create = |name: &str| CreateDatabase {
        name: name.to_string(),
        owner_id: user(),
        acting_bot: None,
        first_table: None,
    };
    let kept = service.create_database(create("Board data")).await.unwrap();
    let plain = service.create_database(create("Roadmap")).await.unwrap();
    let document_id = Uuid::now_v7().to_string();
    sqlx::query!(
        r#"INSERT INTO "Document" (id, name, owner, "fileType") VALUES ($1, 'Board', $2, 'artifact')"#,
        document_id,
        USER,
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        "INSERT INTO artifacts (document_id, database_id) VALUES ($1, $2)",
        document_id,
        kept.id.into_uuid(),
    )
    .execute(&pool)
    .await
    .unwrap();

    let listed = service.list_databases(viewer()).await.unwrap();

    let mut flags = listed
        .iter()
        .map(|listed| (listed.database.id, listed.kept_by_artifact))
        .collect::<Vec<_>>();
    flags.sort_by_key(|(id, _)| id.into_uuid());
    let mut expected = vec![(kept.id, true), (plain.id, false)];
    expected.sort_by_key(|(id, _)| id.into_uuid());
    assert_eq!(flags, expected);
}
