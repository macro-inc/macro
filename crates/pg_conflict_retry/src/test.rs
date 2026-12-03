use std::sync::atomic::{AtomicU32, Ordering};

use super::*;

#[tokio::test]
async fn a_conflict_is_tried_again_until_it_goes_through() {
    let tries = AtomicU32::new(0);

    let result = retry_conflicts(
        |error: &&str| *error == "conflict",
        || {
            let attempt = tries.fetch_add(1, Ordering::Relaxed);
            async move {
                if attempt < 2 {
                    Err("conflict")
                } else {
                    Ok(attempt)
                }
            }
        },
    )
    .await;

    assert_eq!(result, Ok(2));
}

#[tokio::test]
async fn a_conflict_that_persists_stops_after_the_last_attempt() {
    let tries = AtomicU32::new(0);

    let result: Result<(), &str> = retry_conflicts(
        |error: &&str| *error == "conflict",
        || {
            tries.fetch_add(1, Ordering::Relaxed);
            async { Err("conflict") }
        },
    )
    .await;

    assert_eq!(result, Err("conflict"));
    assert_eq!(tries.load(Ordering::Relaxed) as usize, ATTEMPTS);
}

#[tokio::test]
async fn any_other_failure_is_not_tried_again() {
    let tries = AtomicU32::new(0);

    let result: Result<(), &str> = retry_conflicts(
        |error: &&str| *error == "conflict",
        || {
            tries.fetch_add(1, Ordering::Relaxed);
            async { Err("refused") }
        },
    )
    .await;

    assert_eq!(result, Err("refused"));
    assert_eq!(tries.load(Ordering::Relaxed), 1);
}

#[derive(Debug, thiserror::Error)]
#[error("adapter")]
struct Adapter(#[source] Box<dyn std::error::Error + Send + Sync>);

#[test]
fn an_error_with_no_postgres_cause_is_not_a_conflict() {
    let wrapped = Adapter(Box::new(std::io::Error::other("disk full")));

    assert!(!caused_by_conflict(&wrapped));
    assert!(!caused_by_conflict(&sqlx::Error::RowNotFound));
}

#[derive(Debug, thiserror::Error)]
enum TransparentQuery {
    #[error(transparent)]
    Sqlx(#[from] sqlx::Error),
}

#[sqlx::test(migrations = false)]
async fn a_deadlock_behind_a_boxed_transparent_adapter_is_a_conflict(pool: sqlx::PgPool) {
    let deadlock =
        sqlx::raw_sql("DO $$ BEGIN RAISE EXCEPTION 'victim' USING ERRCODE = '40P01'; END $$")
            .execute(&pool)
            .await
            .unwrap_err();
    let wrapped = Adapter(Box::new(TransparentQuery::from(deadlock)));

    assert!(caused_by_conflict(&wrapped));
}
