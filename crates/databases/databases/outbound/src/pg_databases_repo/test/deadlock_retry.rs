//! A table delete or a permanent database delete that Postgres picks as a
//! deadlock victim is retried, not surfaced: cascades of unrelated deletes
//! can cross, and only a retry resolves them.

use databases_types::{DatabaseOp, TableChange, TableId};

use super::apply_ops::{edit, guests, service, viewer};
use super::*;
use databases_core::models::OpBatch;
use databases_core::ports::{DatabasesRepo, DatabasesService};

/// Abort the first `DELETE` on `table` as a deadlock victim, and let every
/// later attempt through; how many attempts there were is the sequence's
/// value.
async fn deadlock_first_delete_of(pool: &PgPool, table: &str) {
    deadlock_first(pool, "DELETE", table).await;
}

/// Abort the first `event` (`DELETE`, `INSERT`) on `table` as a deadlock
/// victim, counting attempts in the `delete_attempts` sequence.
async fn deadlock_first(pool: &PgPool, event: &str, table: &str) {
    sqlx::raw_sql(&format!(
        r#"
        CREATE SEQUENCE delete_attempts;
        CREATE FUNCTION deadlock_once() RETURNS trigger LANGUAGE plpgsql AS $$
        BEGIN
            IF nextval('delete_attempts') = 1 THEN
                RAISE EXCEPTION 'chosen as a deadlock victim' USING ERRCODE = '40P01';
            END IF;
            RETURN COALESCE(NEW, OLD);
        END;
        $$;
        CREATE TRIGGER deadlock_once BEFORE {event} ON {table}
            FOR EACH ROW EXECUTE FUNCTION deadlock_once();
        "#
    ))
    .execute(pool)
    .await
    .unwrap();
}

/// How many deletes were attempted; the sequence is the test's own, so a
/// checked query cannot name it.
async fn attempts(pool: &PgPool) -> i64 {
    let row = sqlx::raw_sql("SELECT last_value FROM delete_attempts")
        .fetch_one(pool)
        .await
        .unwrap();
    sqlx::Row::get(&row, 0)
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_table_delete_chosen_as_a_deadlock_victim_is_retried(pool: PgPool) {
    let guests = guests(&pool).await;
    let service = service(&pool);
    let spare = TableId::from_uuid(Uuid::now_v7());
    service
        .apply_ops(
            edit(guests.database_id),
            viewer(),
            OpBatch::from(vec![DatabaseOp::Table {
                table: spare,
                change: TableChange::Create {
                    name: "Spare".to_string(),
                },
            }]),
        )
        .await
        .unwrap();
    deadlock_first_delete_of(&pool, "database_tables").await;

    service
        .apply_ops(
            edit(guests.database_id),
            viewer(),
            OpBatch::from(vec![DatabaseOp::Table {
                table: spare,
                change: TableChange::Delete,
            }]),
        )
        .await
        .unwrap();

    assert_eq!(attempts(&pool).await, 2);
    let left = sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "count!" FROM database_tables WHERE id = $1"#,
        spare.into_uuid(),
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(left, 0);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_database_delete_chosen_as_a_deadlock_victim_is_retried(pool: PgPool) {
    let (repo, table, _) = fixture(&pool).await;
    deadlock_first_delete_of(&pool, "database_entities").await;

    repo.delete_database(table.database_id).await.unwrap();

    assert_eq!(attempts(&pool).await, 2);
    assert!(
        repo.get_database(table.database_id)
            .await
            .unwrap()
            .is_none()
    );
    let storage = sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "count!" FROM databases WHERE id = $1"#,
        table.database_id.into_uuid(),
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(storage, 0);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_table_delete_whose_option_write_is_chosen_as_a_deadlock_victim_is_retried(pool: PgPool) {
    let guests = guests(&pool).await;
    let service = service(&pool);
    let spare = TableId::from_uuid(Uuid::now_v7());
    service
        .apply_ops(
            edit(guests.database_id),
            viewer(),
            OpBatch::from(vec![DatabaseOp::Table {
                table: spare,
                change: TableChange::Create {
                    name: "Spare".to_string(),
                },
            }]),
        )
        .await
        .unwrap();
    // The properties side's first option write is the victim: its error
    // reaches the store wrapped by the properties adapter.
    deadlock_first(&pool, "INSERT", "property_options").await;
    let maybe = databases_types::OptionId::from_uuid(uuid::Uuid::now_v7());

    service
        .apply_ops(
            edit(guests.database_id),
            viewer(),
            OpBatch::from(vec![
                DatabaseOp::Table {
                    table: spare,
                    change: TableChange::Delete,
                },
                DatabaseOp::Column {
                    table: guests.table_id,
                    column: guests.status,
                    change: databases_types::ColumnChange::AddOptions {
                        options: vec![databases_types::NewOption {
                            id: maybe,
                            label: "Maybe".into(),
                        }],
                    },
                },
            ]),
        )
        .await
        .unwrap();

    assert_eq!(attempts(&pool).await, 2);
    let committed = sqlx::query!(
        r#"SELECT (SELECT COUNT(*) FROM database_tables WHERE id = $1) AS "tables!",
            (SELECT COUNT(*) FROM property_options WHERE id = $2) AS "options!""#,
        spare.into_uuid(),
        maybe.into_uuid(),
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!((committed.tables, committed.options), (0, 1));
}
