use macro_db_migrator::MACRO_DB_MIGRATIONS;
use sqlx::PgPool;
use uuid::Uuid;

use super::PgTaskCreationLeases;
use documents_core::ports::create::TaskCreationLeases;

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn one_lease_per_id_until_it_ends(pool: PgPool) {
    let leases = PgTaskCreationLeases::new(&pool, 4);
    let id = Uuid::now_v7();

    let held = leases.try_acquire(id).await.unwrap().expect("first lease");

    assert!(
        leases.try_acquire(id).await.unwrap().is_none(),
        "a second attempt for the id is turned away without waiting"
    );
    assert!(
        leases.try_acquire(Uuid::now_v7()).await.unwrap().is_some(),
        "another id is not held up"
    );

    held.rollback().await.unwrap();
    assert!(leases.try_acquire(id).await.unwrap().is_some());
}
