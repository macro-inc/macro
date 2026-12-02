//! Applying each committed change's inverse, newest first, walks the guest
//! list back through every state it was in.

use databases_core::journal::ChangeInverse;
use databases_core::models::OpBatch;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use sqlx::PgPool;

use super::{
    WOLF, edit_as, insert_guests, julia_deletes_omar, julia_says_maybe, person, service,
    table_state, wedding, wolf_deletes_plus_ones,
};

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
            .apply_batch_for_test(
                &edit_as(WOLF, wedding.database_id),
                &person(WOLF),
                &OpBatch::from(inverse.ops.clone()),
                &inverse.restoration(),
            )
            .await
            .unwrap();
        restored.push(table_state(&pool, wedding.table_id).await);
    }

    assert_eq!(restored, vec![without_omar, maybe, inserted, empty]);
}
