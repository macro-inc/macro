//! A call's deadline, as gRPC carries it: the caller sends `grpc-timeout`
//! and both sides stop at it. The deadline covers the whole call: a unary
//! call until its answer, a stream until it ends. A server also caps how
//! long any call may take to answer ([`ServerDeadline`]), whatever its
//! caller asked.

use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::task::{Context, Poll};
use std::time::Duration;

use futures::Stream;
use nom::Parser;
use tokio::time::Instant;
use tokio_util::task::AbortOnDropHandle;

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

/// The largest timeout encodable in a gRPC timeout header.
pub(crate) const MAX_GRPC_TIMEOUT: Duration = Duration::from_secs(99_999_999 * 3_600);

/// The moment `timeout` from now, capped at the gRPC timeout limit.
pub(crate) fn instant_after(timeout: Duration) -> Instant {
    let now = Instant::now();
    now.checked_add(timeout.min(MAX_GRPC_TIMEOUT))
        .unwrap_or_else(|| now + Duration::from_secs(30 * 365 * 86_400))
}

/// The caller's deadline, as [`ServerDeadline`] read it when the call
/// arrived: on every request that sent one.
#[derive(Debug, Clone, Copy)]
struct CallerDeadline(Instant);

/// When the caller of `request` wants its call to end; `None` when it sent
/// no deadline (or one that does not parse, which gRPC treats the same).
/// Counted from the call's arrival, however late a service asks; outside a
/// server (an adapter called directly), from now.
pub fn caller_deadline<Message>(request: &tonic::Request<Message>) -> Option<Instant> {
    if let Some(CallerDeadline(deadline)) = request.extensions().get() {
        return Some(*deadline);
    }
    let timeout = request.metadata().get(GRPC_TIMEOUT)?.to_str().ok()?;
    parse_grpc_timeout(timeout).map(instant_after)
}

/// `stream` until `deadline`; then one `expired()` error. At the deadline
/// the stream is dropped (for an exec, that kills the program) even when
/// nothing is reading it: a caller that stopped reading does not keep it
/// running. No deadline: `stream` as it is. Call it within a Tokio
/// runtime: the drop at the deadline is a task.
pub fn bounded<Item, Error, Inner>(
    stream: Inner,
    deadline: Option<Instant>,
    expired: fn() -> Error,
) -> impl Stream<Item = Result<Item, Error>> + Send
where
    Inner: Stream<Item = Result<Item, Error>> + Send + Unpin + 'static,
{
    let inner = Arc::new(Mutex::new(Some(stream)));
    let reaper = deadline.map(|deadline| {
        let inner = Arc::downgrade(&inner);
        AbortOnDropHandle::new(tokio::spawn(async move {
            tokio::time::sleep_until(deadline).await;
            if let Some(inner) = inner.upgrade() {
                let stream = lock(&inner).take();
                drop(stream);
            }
        }))
    });
    Bounded {
        inner,
        deadline: deadline.map(|deadline| Box::pin(tokio::time::sleep_until(deadline))),
        expired,
        ended: false,
        _reaper: reaper,
    }
}

fn lock<Inner>(inner: &Mutex<Option<Inner>>) -> MutexGuard<'_, Option<Inner>> {
    inner.lock().unwrap_or_else(PoisonError::into_inner)
}

/// See [`bounded`].
struct Bounded<Inner, Error> {
    /// Shared with the reaper, which drops the stream at the deadline.
    inner: Arc<Mutex<Option<Inner>>>,
    deadline: Option<Pin<Box<tokio::time::Sleep>>>,
    expired: fn() -> Error,
    ended: bool,
    _reaper: Option<AbortOnDropHandle<()>>,
}

impl<Item, Error, Inner> Stream for Bounded<Inner, Error>
where
    Inner: Stream<Item = Result<Item, Error>> + Unpin,
{
    type Item = Result<Item, Error>;

    fn poll_next(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        let this = self.get_mut();
        if this.ended {
            return Poll::Ready(None);
        }
        // Past the deadline nothing more is read, even an item already
        // waiting.
        let mut inner = lock(&this.inner);
        let passed = this.deadline.as_mut().is_some_and(|deadline| {
            Instant::now() >= deadline.deadline() || deadline.as_mut().poll(context).is_ready()
        });
        let answer = match inner.as_mut() {
            Some(stream) if !passed => match Pin::new(stream).poll_next(context) {
                Poll::Ready(None) => None,
                answer => return answer,
            },
            _ => Some(Err((this.expired)())),
        };
        let stream = inner.take();
        drop(inner);
        drop(stream);
        this.ended = true;
        this._reaper = None;
        Poll::Ready(answer)
    }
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

    fn call(&mut self, mut request: http::Request<RequestBody>) -> Self::Future {
        let callers = request
            .headers()
            .get(GRPC_TIMEOUT)
            .and_then(|value| value.to_str().ok())
            .and_then(parse_grpc_timeout);
        let timeout = callers.map_or(self.cap, |timeout| timeout.min(self.cap));
        if timeout.is_zero() {
            return Box::pin(async {
                Ok(tonic::Status::deadline_exceeded("no answer within 0ms").into_http())
            });
        }
        if let Some(callers) = callers {
            request
                .extensions_mut()
                .insert(CallerDeadline(instant_after(callers)));
        }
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
