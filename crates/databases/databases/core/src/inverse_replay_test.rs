//! Real Postgres providers for the core-owned inverse replay regression.

#[path = "../../outbound/src/entity_access_directory_body.rs"]
pub(super) mod entity_access_directory;
pub(super) mod gateway_event_publisher {
    use databases_core::models::{Awareness, DatabaseId, TableId, TableVersion};
    use databases_core::ports::TableEventPublisher;
    use macro_user_id::user_id::MacroUserIdStr;

    include!("../../outbound/src/no_op_table_event_publisher.rs");
}
pub(super) mod pg_cell_store;
pub(super) mod pg_databases_repo;
#[path = "../../outbound/src/pg_definition_store_body.rs"]
pub(super) mod pg_definition_store;
#[path = "../../outbound/src/wiring.rs"]
pub(super) mod wiring;

#[path = "../../outbound/src/pg_databases_repo/test/apply_ops/fixture.rs"]
mod apply_ops_fixture;
use apply_ops_fixture::{insert_named_user, service};
#[path = "../../outbound/src/pg_databases_repo/test/journal/fixture.rs"]
mod journal_fixture;
use databases_core::journal::ChangeInverse;
use databases_core::models::OpBatch;
use journal_fixture::*;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use sqlx::PgPool;

async fn wedding(pool: &PgPool) -> journal_fixture::Wedding {
    journal_fixture::seed_wedding(pool).await.0
}

async fn inverse_of(pool: &PgPool, change: i64) -> ChangeInverse {
    let inverse = sqlx::query_scalar!("SELECT inverse FROM database_changes WHERE id = $1", change)
        .fetch_one(pool)
        .await
        .unwrap();
    serde_json::from_value(inverse).unwrap()
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn applying_each_inverse_newest_first_puts_the_table_back_as_it_was(pool: PgPool) {
    let wedding = wedding(&pool).await;
    let empty = table_state(&pool, wedding.table_id).await;
    let (maria, omar) = insert_guests(&pool, &wedding).await;
    let inserted = table_state(&pool, wedding.table_id).await;
    julia_says_maybe(&pool, &wedding, maria).await;
    let maybe = table_state(&pool, wedding.table_id).await;
    julia_deletes_omar(&pool, &wedding, omar).await;
    let without_omar = table_state(&pool, wedding.table_id).await;
    wolf_deletes_plus_ones(&pool, &wedding).await;
    let service = service(&pool);

    let mut restored = Vec::new();
    for change in [5, 4, 3, 2] {
        let inverse = inverse_of(&pool, change).await;
        service
            .apply_batch(
                &edit_as(WOLF, wedding.database_id),
                &person(WOLF),
                &OpBatch::from(inverse.ops.clone()),
                &inverse.restoration(),
                None,
            )
            .await
            .unwrap();
        restored.push(table_state(&pool, wedding.table_id).await);
    }

    assert_eq!(restored, vec![without_omar, maybe, inserted, empty]);
}
