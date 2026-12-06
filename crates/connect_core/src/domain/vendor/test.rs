use std::sync::atomic::{AtomicU32, Ordering};

use std::time::Duration;

use super::{MAX_VENDOR_WAIT, PATIENCE, Retry, VendorFailure, retry_as_asked, retry_transient};

#[test]
fn a_vendor_failing_is_transient_and_a_refusal_is_final() {
    for status in [408, 429, 500, 502, 503, 504] {
        assert_eq!(
            VendorFailure::of_status(status),
            Some(VendorFailure::Transient),
            "{status}"
        );
    }
    for status in [300, 302, 400, 401, 403, 404, 409, 422] {
        assert_eq!(
            VendorFailure::of_status(status),
            Some(VendorFailure::Final),
            "{status}"
        );
    }
    for status in [200, 201, 204] {
        assert_eq!(VendorFailure::of_status(status), None, "{status}");
    }
}

#[tokio::test]
async fn a_transient_failure_is_tried_three_times_in_all() {
    let calls = AtomicU32::new(0);
    let (result, attempts) = retry_transient(
        || async {
            calls.fetch_add(1, Ordering::SeqCst);
            Err::<(), _>(VendorFailure::Transient)
        },
        |error| error.is_transient(),
    )
    .await;
    assert_eq!(result, Err(VendorFailure::Transient));
    assert_eq!(attempts, 3);
    assert_eq!(calls.load(Ordering::SeqCst), 3);
}

#[tokio::test]
async fn a_final_failure_is_tried_once() {
    let (result, attempts) = retry_transient(
        || async { Err::<(), _>(VendorFailure::Final) },
        |error| error.is_transient(),
    )
    .await;
    assert_eq!(result, Err(VendorFailure::Final));
    assert_eq!(attempts, 1);
}

#[tokio::test]
async fn a_blip_then_an_answer_succeeds() {
    let calls = AtomicU32::new(0);
    let (result, attempts) = retry_transient(
        || async {
            if calls.fetch_add(1, Ordering::SeqCst) == 0 {
                Err(VendorFailure::Transient)
            } else {
                Ok(7)
            }
        },
        |error| error.is_transient(),
    )
    .await;
    assert_eq!(result, Ok(7));
    assert_eq!(attempts, 2);
}

// Exa, 2026-11-23: a 429 with Retry-After: 5, tried again at 250ms and
// 1s, three 429s and a failed export. The next try waits as asked (here
// 300ms, over the tests' 10ms backoff).
#[tokio::test]
async fn a_vendor_asking_to_wait_is_tried_again_only_after_its_wait() {
    let started = tokio::time::Instant::now();
    let tries = std::sync::Mutex::new(Vec::new());
    let (result, attempts) = retry_as_asked(
        &PATIENCE,
        || async {
            let elapsed = started.elapsed();
            tries.lock().unwrap().push(elapsed);
            if elapsed < Duration::from_millis(300) {
                Err(Duration::from_millis(300))
            } else {
                Ok(7)
            }
        },
        |wait: &Duration| Retry::After(*wait),
    )
    .await;
    assert_eq!(result, Ok(7));
    assert_eq!(attempts, 2);
    assert!(tries.lock().unwrap()[1] >= Duration::from_millis(300));
}

#[tokio::test]
async fn a_wait_past_the_longest_is_not_waited_on() {
    let started = tokio::time::Instant::now();
    let (result, attempts) = retry_as_asked(
        &PATIENCE,
        || async { Err::<(), _>(()) },
        |()| Retry::After(MAX_VENDOR_WAIT + Duration::from_secs(1)),
    )
    .await;
    assert_eq!(result, Err(()));
    assert_eq!(attempts, 1);
    assert!(started.elapsed() < Duration::from_secs(1));
}

#[tokio::test]
async fn a_short_wait_still_gets_the_backoff() {
    let started = tokio::time::Instant::now();
    let (_, attempts) = retry_as_asked(
        &PATIENCE,
        || async { Err::<(), _>(()) },
        |()| Retry::After(Duration::ZERO),
    )
    .await;
    assert_eq!(attempts, 3);
    assert!(started.elapsed() >= Duration::from_millis(50));
}
