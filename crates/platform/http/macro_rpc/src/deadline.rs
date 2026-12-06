//! A call's deadline, as gRPC carries it: the caller sends `grpc-timeout`
//! and both sides stop at it. The deadline covers the whole call: a unary
//! call until its answer, a stream until it ends. A server also caps how
//! long any call may take to answer ([`ServerDeadline`]), whatever its
//! caller asked.

use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll};
use std::time::Duration;

use futures::{Stream, StreamExt};
use nom::Parser;
use tokio::time::Instant;

#[cfg(test)]
mod test;

/// The request header that carries the caller's timeout.
pub const GRPC_TIMEOUT: &str = "grpc-timeout";

/// The duration a `grpc-timeout` value names: 1 to 8 digits and a unit
/// (`H`ours, `M`inutes, `S`econds, `m`illi-, `u`micro-, `n`anoseconds).
pub fn parse_grpc_timeout(value: &str) -> Option<Duration> {
    let digits = nom::combinator::verify(
        nom::character::complete::digit1::<&str, nom::error::Error<&str>>,
        |digits: &str| digits.len() <= 8,
    );
    let unit = nom::character::complete::one_of("HMSmun");
    let (_, (amount, unit)) = nom::combinator::all_consuming((digits, unit))
        .parse(value)
        .ok()?;
    let amount: u64 = amount.parse().ok()?;
    Some(match unit {
        'H' => Duration::from_secs(amount * 3600),
        'M' => Duration::from_secs(amount * 60),
        'S' => Duration::from_secs(amount),
        'm' => Duration::from_millis(amount),
        'u' => Duration::from_micros(amount),
        _ => Duration::from_nanos(amount),
    })
}

/// When the caller of `request` wants its call to end; `None` when it sent
/// no deadline (or one that does not parse, which gRPC treats the same).
pub fn caller_deadline<Message>(request: &tonic::Request<Message>) -> Option<Instant> {
    let timeout = request.metadata().get(GRPC_TIMEOUT)?.to_str().ok()?;
    parse_grpc_timeout(timeout).map(|timeout| Instant::now() + timeout)
}

/// `stream` until `deadline`; then one `expired()` error, and the stream
/// is dropped (for an exec, that kills the program). No deadline: `stream`
/// as it is.
pub fn bounded<Item, Error, Inner>(
    stream: Inner,
    deadline: Option<Instant>,
    expired: fn() -> Error,
) -> impl Stream<Item = Result<Item, Error>> + Send
where
    Inner: Stream<Item = Result<Item, Error>> + Send + Unpin,
{
    futures::stream::unfold(Some(stream), move |stream| async move {
        let mut stream = stream?;
        let Some(deadline) = deadline else {
            let item = stream.next().await?;
            return Some((item, Some(stream)));
        };
        // Past the deadline nothing more is read, even an item already
        // waiting (`timeout_at` would take one that is ready at once).
        if Instant::now() >= deadline {
            return Some((Err(expired()), None));
        }
        match tokio::time::timeout_at(deadline, stream.next()).await {
            Ok(item) => Some((item?, Some(stream))),
            Err(_) => Some((Err(expired()), None)),
        }
    })
}

/// A server layer enforcing every call's deadline until its answer starts:
/// the caller's `grpc-timeout`, capped at `cap`. Past it the call is
/// dropped and answered `DEADLINE_EXCEEDED` (tonic's own timeout answers
/// `CANCELLED`, which tells the caller nothing). A stream's body is the
/// service's to bound ([`caller_deadline`], [`bounded`]): only the caller
/// limits how long a stream runs.
#[derive(Debug, Clone, Copy)]
pub struct ServerDeadlineLayer {
    cap: Duration,
}

impl ServerDeadlineLayer {
    /// Calls answer within `cap` at the latest.
    pub fn new(cap: Duration) -> Self {
        Self { cap }
    }
}

impl<Inner> tower::Layer<Inner> for ServerDeadlineLayer {
    type Service = ServerDeadline<Inner>;

    fn layer(&self, inner: Inner) -> Self::Service {
        ServerDeadline {
            inner,
            cap: self.cap,
        }
    }
}

/// See [`ServerDeadlineLayer`].
#[derive(Debug, Clone)]
pub struct ServerDeadline<Inner> {
    inner: Inner,
    cap: Duration,
}

type BoxFuture<Output> = Pin<Box<dyn Future<Output = Output> + Send>>;

impl<Inner, RequestBody, ResponseBody> tower::Service<http::Request<RequestBody>>
    for ServerDeadline<Inner>
where
    Inner: tower::Service<http::Request<RequestBody>, Response = http::Response<ResponseBody>>,
    Inner::Future: Send + 'static,
    ResponseBody: Default + Send + 'static,
{
    type Response = http::Response<ResponseBody>;
    type Error = Inner::Error;
    type Future = BoxFuture<Result<Self::Response, Self::Error>>;

    fn poll_ready(&mut self, context: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        self.inner.poll_ready(context)
    }

    fn call(&mut self, request: http::Request<RequestBody>) -> Self::Future {
        let timeout = request
            .headers()
            .get(GRPC_TIMEOUT)
            .and_then(|value| value.to_str().ok())
            .and_then(parse_grpc_timeout)
            .map_or(self.cap, |timeout| timeout.min(self.cap));
        let answer = self.inner.call(request);
        Box::pin(async move {
            match tokio::time::timeout(timeout, answer).await {
                Ok(answer) => answer,
                Err(_) => Ok(tonic::Status::deadline_exceeded(format!(
                    "no answer within {}ms",
                    timeout.as_millis()
                ))
                .into_http()),
            }
        })
    }
}
