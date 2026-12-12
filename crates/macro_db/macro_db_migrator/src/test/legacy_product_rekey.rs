//! `rekey_legacy_product_integration_ids`: agents' pins, standing approvals
//! and routines naming a legacy product id (`google_drive`) name its
//! integration (`google`) once, every change recorded; the down migration
//! puts each row back.

use super::{EMPTY_PUBLIC_SCHEMA, MACRO_DB_MIGRATIONS};
use sqlx::{PgPool, migrate::Migrator};
use std::borrow::Cow;

const REKEY: i64 = 20261211234212;

fn migrator(keep: impl Fn(i64) -> bool) -> Migrator {
    Migrator {
        migrations: Cow::Owned(
            MACRO_DB_MIGRATIONS
                .iter()
                .filter(|migration| keep(migration.version))
                .cloned()
                .collect(),
        ),
        ..Migrator::DEFAULT
    }
}

#[sqlx::test(migrations = false)]
async fn legacy_product_ids_are_rekeyed_to_their_integration_and_back(pool: PgPool) {
    sqlx::raw_sql(EMPTY_PUBLIC_SCHEMA)
        .execute(&pool)
        .await
        .unwrap();
    migrator(|version| version < REKEY)
        .run(&pool)
        .await
        .unwrap();
    sqlx::raw_sql(include_str!("legacy_product_rekey_before.sql"))
        .execute(&pool)
        .await
        .unwrap();

    let through = migrator(|version| version <= REKEY);
    through.run(&pool).await.unwrap();
    sqlx::raw_sql(include_str!("legacy_product_rekey_after.sql"))
        .execute(&pool)
        .await
        .unwrap();

    through.undo(&pool, REKEY - 1).await.unwrap();
    sqlx::raw_sql(include_str!("legacy_product_rekey_reverted.sql"))
        .execute(&pool)
        .await
        .unwrap();
}
