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
