//! The scans themselves: a canary planted in a stored row, as text or in a
//! sealed column's bytes, is found. Without these, a scan that read nothing
//! would pass every other test.

use std::panic::AssertUnwindSafe;

use connector_e2e::{Stack, rows};
use connector_testkit::modes;
use connector_testkit::world::PROD_ORIGIN;
use futures::FutureExt;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};

use super::{SEED, ada};

/// Whether the stack's scan panics.
async fn scan_fails(stack: &Stack) -> bool {
    AssertUnwindSafe(stack.assert_no_canary_leaked())
        .catch_unwind()
        .await
        .is_err()
}

#[sqlx::test(migrator = "connector_outbound::postgres::MIGRATOR")]
async fn the_scan_finds_a_canary_planted_in_a_row_or_a_sealed_column(
    pool_opts: PgPoolOptions,
    connect: PgConnectOptions,
) {
    let stack = Stack::new(
        pool_opts,
        connect,
        SEED,
        PROD_ORIGIN,
        vec![modes::oauth_code()],
    )
    .await;
    let mode = stack.mode("oauth_code").clone();
    let conn = stack.connect_ok(&ada(), &mode, "alice").await;
    assert!(!scan_fails(&stack).await, "clean before planting");
    let sealed = rows::connection(&stack.pool, &conn.id)
        .await
        .expect("row")
        .sealed;
    assert!(!sealed.is_empty(), "the credential is stored sealed");
    assert!(
        !stack.kms.calls().is_empty(),
        "the vault sealed through KMS"
    );

    let canary = stack.canaries.mint("planted");
    rows::plant_in_config(&stack.pool, &conn.id, &canary).await;
    assert!(
        scan_fails(&stack).await,
        "a canary in a row's text is found"
    );

    rows::plant_in_config(&stack.pool, &conn.id, "clean").await;
    assert!(!scan_fails(&stack).await, "clean again");
    let mut bytes = sealed.clone();
    bytes.extend_from_slice(canary.as_bytes());
    rows::plant_in_sealed(&stack.pool, &conn.id, &bytes).await;
    assert!(
        scan_fails(&stack).await,
        "a canary in sealed bytes is found"
    );

    rows::plant_in_sealed(&stack.pool, &conn.id, &sealed).await;
    stack.finish().await;
}
