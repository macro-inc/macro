use std::convert::Infallible;
use std::time::Duration;

use futures::StreamExt;
use pretty_assertions::assert_eq;
use tokio::time::Instant;

use tower::ServiceExt;

use super::{ServerDeadlineLayer, bounded, caller_deadline, parse_grpc_timeout};

#[test]
fn grpc_timeouts_parse_in_every_unit() {
    assert_eq!(parse_grpc_timeout("2H"), Some(Duration::from_secs(7200)));
    assert_eq!(parse_grpc_timeout("3M"), Some(Duration::from_secs(180)));
    assert_eq!(parse_grpc_timeout("10S"), Some(Duration::from_secs(10)));
    assert_eq!(parse_grpc_timeout("250m"), Some(Duration::from_millis(250)));
    assert_eq!(parse_grpc_timeout("7u"), Some(Duration::from_micros(7)));
    assert_eq!(
        parse_grpc_timeout("99999999n"),
        Some(Duration::from_nanos(99_999_999))
    );
}

#[test]
fn malformed_grpc_timeouts_are_refused() {
    assert_eq!(parse_grpc_timeout("123456789S"), None);
    assert_eq!(parse_grpc_timeout("10"), None);
    assert_eq!(parse_grpc_timeout("S"), None);
    assert_eq!(parse_grpc_timeout("10s"), None);
    assert_eq!(parse_grpc_timeout("10SS"), None);
    assert_eq!(parse_grpc_timeout("-1S"), None);
}

#[tokio::test(start_paused = true)]
async fn a_bounded_stream_ends_with_one_error_at_its_deadline() {
    let (sender, receiver) = tokio::sync::mpsc::unbounded_channel::<Result<u8, &str>>();
    sender.send(Ok(1)).unwrap();
    let stream = tokio_stream_from(receiver);
    let deadline = Instant::now() + Duration::from_secs(5);

    let items: Vec<Result<u8, &str>> = bounded(stream, Some(deadline), || "expired")
        .collect()
        .await;

    assert_eq!(items, vec![Ok(1), Err("expired")]);
    assert_eq!(Instant::now(), deadline);
    assert!(
        sender.is_closed(),
        "the stream past its deadline is dropped"
    );
}

#[tokio::test]
async fn an_unbounded_stream_runs_to_its_end() {
    let stream = futures::stream::iter([Ok::<u8, &str>(1), Ok(2)]);

    let items: Vec<Result<u8, &str>> = bounded(stream, None, || "expired").collect().await;

    assert_eq!(items, vec![Ok(1), Ok(2)]);
}

fn tokio_stream_from<Item: Send + 'static>(
    mut receiver: tokio::sync::mpsc::UnboundedReceiver<Item>,
) -> impl futures::Stream<Item = Item> + Send + Unpin {
    Box::pin(futures::stream::poll_fn(move |context| {
        receiver.poll_recv(context)
    }))
}

#[tokio::test(start_paused = true)]
async fn a_bounded_stream_read_after_its_deadline_yields_nothing_more() {
    let stream = futures::stream::iter([Ok::<u8, &str>(1), Ok(2)]);
    let deadline = Instant::now() + Duration::from_secs(1);
    let mut bounded = Box::pin(bounded(stream, Some(deadline), || "expired"));

    let first = bounded.next().await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    let rest: Vec<Result<u8, &str>> = bounded.collect().await;

    assert_eq!(first, Some(Ok(1)));
    assert_eq!(rest, vec![Err("expired")]);
}

#[tokio::test(start_paused = true)]
async fn an_unread_bounded_stream_is_dropped_at_its_deadline() {
    let (sender, receiver) = tokio::sync::mpsc::unbounded_channel::<Result<u8, &str>>();
    let deadline = Instant::now() + Duration::from_secs(5);
    let bounded = bounded(tokio_stream_from(receiver), Some(deadline), || "expired");

    tokio::time::timeout_at(deadline + Duration::from_secs(1), sender.closed())
        .await
        .unwrap();
    let items: Vec<Result<u8, &str>> = bounded.collect().await;

    assert_eq!(items, vec![Err("expired")]);
}

#[tokio::test(start_paused = true)]
async fn the_callers_deadline_counts_from_the_calls_arrival() {
    let arrived = Instant::now();
    let service = tower::service_fn(|request: http::Request<()>| async move {
        tokio::time::advance(Duration::from_secs(3)).await;
        let deadline = caller_deadline(&tonic::Request::from_http(request));
        Ok::<_, Infallible>(http::Response::new(deadline))
    });
    let service = tower::Layer::layer(&ServerDeadlineLayer::new(Duration::from_secs(600)), service);
    let request = http::Request::builder()
        .header("grpc-timeout", "10S")
        .body(())
        .unwrap();

    let answer = service.oneshot(request).await.unwrap();

    assert_eq!(answer.into_body(), Some(arrived + Duration::from_secs(10)));
}

#[tokio::test]
async fn zero_timeouts_are_rejected_before_dispatch() {
    for (cap, header) in [
        (Duration::from_secs(600), Some("0n")),
        (Duration::ZERO, Some("10S")),
        (Duration::ZERO, None),
    ] {
        let dispatched = std::cell::Cell::new(false);
        let service = tower::service_fn(|_: http::Request<()>| {
            dispatched.set(true);
            std::future::ready(Ok::<_, Infallible>(http::Response::new(())))
        });
        let service = tower::Layer::layer(&ServerDeadlineLayer::new(cap), service);
        let mut request = http::Request::builder();
        if let Some(header) = header {
            request = request.header("grpc-timeout", header);
        }

        let answer = service.oneshot(request.body(()).unwrap()).await.unwrap();

        assert!(!dispatched.get());
        assert_eq!(answer.headers()["grpc-status"], "4");
    }
}
