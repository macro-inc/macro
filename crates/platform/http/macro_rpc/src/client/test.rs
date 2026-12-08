use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use futures::FutureExt;
use pretty_assertions::assert_eq;
use tonic::{Code, Response, Status};

use super::{Idempotency, Method, bidirectional, unary};
use crate::error::{ErrorCodes, RpcError};

#[derive(Debug)]
struct Plain;

impl ErrorCodes for Plain {
    type Code = PlainCode;

    const DOMAIN: &'static str = "plain.example";

    fn grpc_code(_code: PlainCode) -> Code {
        Code::Unavailable
    }

    fn invalid_argument() -> PlainCode {
        PlainCode::WarmingUp
    }
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, strum::Display, strum::IntoStaticStr, strum::EnumString,
)]
#[strum(serialize_all = "SCREAMING_SNAKE_CASE")]
enum PlainCode {
    WarmingUp,
}

const METHOD: Method = Method {
    service: "plain.v1.Plain",
    method: "Get",
};

#[tokio::test(start_paused = true)]
async fn an_idempotent_call_is_sent_again_until_the_service_is_reached() {
    let attempts = AtomicU32::new(0);

    let answer = unary::<Plain, _, _, _, _>(
        METHOD,
        Idempotency::Idempotent,
        Duration::from_secs(5),
        (),
        |_request| {
            let attempt = attempts.fetch_add(1, Ordering::SeqCst) + 1;
            async move {
                if attempt < 3 {
                    Err(Status::unavailable("connection refused"))
                } else {
                    Ok(Response::new(attempt))
                }
            }
        },
    )
    .await
    .unwrap();

    assert_eq!(answer, 3);
}

#[tokio::test(start_paused = true)]
async fn a_call_sent_once_is_not_retried() {
    let attempts = AtomicU32::new(0);

    let error = unary::<Plain, _, u32, _, _>(
        METHOD,
        Idempotency::Once,
        Duration::from_secs(5),
        (),
        |_request| {
            attempts.fetch_add(1, Ordering::SeqCst);
            async { Err(Status::unavailable("connection refused")) }
        },
    )
    .await
    .unwrap_err();

    assert_eq!(attempts.load(Ordering::SeqCst), 1);
    assert!(matches!(error, RpcError::Unavailable(_)), "{error:?}");
}

#[tokio::test(start_paused = true)]
async fn a_domain_error_is_not_retried_even_when_it_is_unavailable() {
    let attempts = AtomicU32::new(0);

    let error = unary::<Plain, _, u32, _, _>(
        METHOD,
        Idempotency::Idempotent,
        Duration::from_secs(5),
        (),
        |_request| {
            attempts.fetch_add(1, Ordering::SeqCst);
            async {
                Err(crate::error::error_status::<Plain>(
                    PlainCode::WarmingUp,
                    "not yet",
                ))
            }
        },
    )
    .await
    .unwrap_err();

    assert_eq!(attempts.load(Ordering::SeqCst), 1);
    assert_eq!(error.code(), Some(PlainCode::WarmingUp));
}

#[tokio::test(start_paused = true)]
async fn the_deadline_covers_every_attempt_and_is_sent_to_the_server() {
    let sent = std::sync::Mutex::new(Vec::new());

    let error = unary::<Plain, _, u32, _, _>(
        METHOD,
        Idempotency::Idempotent,
        Duration::from_millis(300),
        (),
        |request| {
            sent.lock().unwrap().push(
                request
                    .metadata()
                    .get("grpc-timeout")
                    .unwrap()
                    .to_str()
                    .unwrap()
                    .to_owned(),
            );
            async { Err(Status::unavailable("connection refused")) }
        },
    )
    .await
    .unwrap_err();

    // The first attempt gets the whole 300 ms, the second what is left
    // after a 200 ms backoff; a third would start past the deadline.
    assert_eq!(*sent.lock().unwrap(), vec!["300000u", "100000u"]);
    assert!(matches!(error, RpcError::Unavailable(_)), "{error:?}");
}

#[tokio::test(start_paused = true)]
async fn a_call_that_outlives_its_deadline_fails_as_such() {
    let error = unary::<Plain, _, u32, _, _>(
        METHOD,
        Idempotency::Idempotent,
        Duration::from_millis(100),
        (),
        |_request| std::future::pending(),
    )
    .await
    .unwrap_err();

    assert!(matches!(error, RpcError::DeadlineExceeded), "{error:?}");
}

#[tokio::test(start_paused = true)]
async fn no_attempt_is_sent_once_the_deadline_has_passed() {
    let attempts = AtomicU32::new(0);

    let error = unary::<Plain, _, u32, _, _>(
        METHOD,
        Idempotency::Idempotent,
        Duration::ZERO,
        (),
        |_request| {
            attempts.fetch_add(1, Ordering::SeqCst);
            async { Ok(Response::new(1)) }
        },
    )
    .await
    .unwrap_err();

    assert_eq!(attempts.load(Ordering::SeqCst), 0);
    assert!(matches!(error, RpcError::DeadlineExceeded), "{error:?}");
}

#[tokio::test(start_paused = true)]
async fn no_attempt_is_sent_when_cloning_consumes_the_budget() {
    struct Message;

    impl Clone for Message {
        fn clone(&self) -> Self {
            let before = tokio::time::Instant::now();
            // The first poll of advance updates the paused clock before yielding.
            let _ = tokio::time::advance(Duration::from_secs(2)).now_or_never();
            assert_eq!(before.elapsed(), Duration::from_secs(2));
            Self
        }
    }

    let attempts = AtomicU32::new(0);
    let error = unary::<Plain, _, _, _, _>(
        METHOD,
        Idempotency::Once,
        Duration::from_secs(1),
        Message,
        |_request| {
            attempts.fetch_add(1, Ordering::SeqCst);
            async { Ok(Response::new(())) }
        },
    )
    .await
    .unwrap_err();

    assert_eq!(attempts.load(Ordering::SeqCst), 0);
    assert!(matches!(error, RpcError::DeadlineExceeded), "{error:?}");
}

#[tokio::test(start_paused = true)]
async fn no_stream_is_started_once_its_deadline_has_passed() {
    let calls = AtomicU32::new(0);

    let error = bidirectional::<Plain, _, u32, _, _>(
        METHOD,
        Duration::from_secs(1),
        Some(tokio::time::Instant::now()),
        futures::stream::empty::<u32>(),
        |_request| {
            calls.fetch_add(1, Ordering::SeqCst);
            async { Err(Status::unavailable("down")) }
        },
    )
    .await
    .err()
    .unwrap();

    assert_eq!(calls.load(Ordering::SeqCst), 0);
    assert!(matches!(error, RpcError::DeadlineExceeded), "{error:?}");
}

#[tokio::test]
async fn a_call_with_no_practical_timeout_is_sent_instead_of_panicking() {
    let answer = unary::<Plain, _, _, _, _>(
        METHOD,
        Idempotency::Idempotent,
        Duration::MAX,
        (),
        |request| {
            let timeout_sent = request.metadata().contains_key("grpc-timeout");
            async move { Ok(Response::new(timeout_sent)) }
        },
    )
    .await
    .unwrap();

    assert!(answer, "the call still carries a deadline");
}

#[tokio::test]
async fn a_stream_with_no_practical_start_timeout_starts_instead_of_panicking() {
    let started = bidirectional::<Plain, _, u32, _, _>(
        METHOD,
        Duration::MAX,
        None,
        futures::stream::empty::<u32>(),
        |_request| async { Err(Status::unavailable("down")) },
    )
    .await
    .err()
    .unwrap();

    assert!(matches!(started, RpcError::Unavailable(_)), "{started:?}");
}

#[tokio::test(start_paused = true)]
async fn a_stream_deadline_larger_than_grpc_can_encode_is_clamped_on_the_wire() {
    let deadline = tokio::time::Instant::now()
        + crate::deadline::MAX_GRPC_TIMEOUT
        + Duration::from_secs(3_600);

    let result = bidirectional::<Plain, _, u32, _, _>(
        METHOD,
        Duration::from_secs(1),
        Some(deadline),
        futures::stream::empty::<u32>(),
        |request| {
            assert_eq!(request.metadata().get("grpc-timeout").unwrap(), "99999999H");
            async { Err(Status::unavailable("down")) }
        },
    )
    .await;

    assert!(matches!(result, Err(RpcError::Unavailable(_))));
}
