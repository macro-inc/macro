//! The service and user fixtures shared by SQL-backed database regressions.

use crate::gateway_event_publisher::NoOpTableEventPublisher;
use crate::wiring::{PgDatabasesService, build_service};
use entity_access_core::service::EntityAccessServiceImpl;
use entity_access_outbound::PgAccessRepository;
use macro_event_broker_core::NoopMacroEventBroker;
use sqlx::PgPool;
use std::sync::Arc;

pub(crate) async fn insert_named_user(pool: &PgPool, user: &str) {
    let id = macro_uuid::generate_uuid_v7();
    sqlx::query!(r#"INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, $2, $2, $2)"#, id, user)
        .execute(pool).await.unwrap();
    sqlx::query!(
        r#"INSERT INTO "User" (id, email, macro_user_id) VALUES ($1, $1, $2)"#,
        user,
        id
    )
    .execute(pool)
    .await
    .unwrap();
}

/// The service as hosts build it, with no liveness or domain events.
pub(crate) fn service(
    pool: &PgPool,
) -> PgDatabasesService<
    NoOpTableEventPublisher,
    NoopMacroEventBroker,
    EntityAccessServiceImpl<PgAccessRepository>,
> {
    build_service(
        pool.clone(),
        Arc::new(EntityAccessServiceImpl::new(PgAccessRepository::new(
            pool.clone(),
        ))),
        NoOpTableEventPublisher,
        NoopMacroEventBroker,
    )
}
