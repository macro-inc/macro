use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use pretty_assertions::assert_eq;
use tonic::{Code, Response, Status};

use super::{Idempotency, Method, unary};
use crate::error::{ErrorCodes, RpcError};

#[derive(Debug)]
struct Plain;

impl ErrorCodes for Plain {
    type Code = PlainCode;

    const DOMAIN: &'static str = "plain.example";

    fn grpc_code(_code: PlainCode) -> Code {
        Code::Unavailable
    }

    fn reason(_code: PlainCode) -> &'static str {
        "WARMING_UP"
    }

    fn from_reason(reason: &str) -> Option<PlainCode> {
        (reason == "WARMING_UP").then_some(PlainCode::WarmingUp)
    }

    fn invalid_argument() -> PlainCode {
        PlainCode::WarmingUp
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::Display)]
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
