//! Passing a provider's answer to the caller while it is metered, and
//! settling the screen notices it carried once the caller's connection took
//! all of it.

use std::sync::Arc;
use std::time::Duration;

use bytes::Bytes;
use futures::StreamExt;
use futures::stream::BoxStream;
use tracing::Instrument;

use super::metering::UsageMeter;
use super::ports::{ScreenNotices, WireError};
use super::rejection::Rejection;

#[cfg(test)]
mod test;

/// How long a stream is still read, for its usage, after the caller hangs up.
pub(crate) const DRAIN_TIMEOUT: Duration = Duration::from_secs(10 * 60);
/// How long a provider may go without sending before its answer counts as
/// broken.
pub const STREAM_IDLE_TIMEOUT: Duration = Duration::from_secs(5 * 60);
/// How long the caller may leave a chunk unread before it counts as hung up.
const CALLER_STALL_TIMEOUT: Duration = Duration::from_secs(5 * 60);
/// Chunks buffered between the provider and a slow caller.
const STREAM_BUFFER_CHUNKS: usize = 16;
/// Upper bound on a buffered (non-streaming) answer.
const MAX_RESPONSE_BYTES: usize = 32 * 1024 * 1024;

/// The answer's body as the caller reads it.
pub type CallerBody = BoxStream<'static, Result<Bytes, std::io::Error>>;

/// Screen notices a request carried, settled once its answer is done.
pub(crate) struct Carried<Notices: ScreenNotices> {
    pub(crate) notices: Arc<Notices>,
    pub(crate) claims: Vec<Notices::Claim>,
}

impl<Notices: ScreenNotices> Carried<Notices> {
    /// Delete the notices when the answer `finished`, or give them back.
    pub(crate) async fn settle(self, finished: bool) {
        let Self { notices, claims } = self;
        if finished {
            notices.delivered(claims).await;
        } else {
            notices.returned(claims).await;
        }
    }
}

/// Carried notices waiting for the caller's connection to take the whole
/// answer.
struct NoticeWatch<Notices: ScreenNotices> {
    carried: Carried<Notices>,
    /// Sent by the body's tail once the connection took everything before
    /// it, with a way to hold the body's end until the notices are settled;
    /// dropped unsent when the caller hung up first.
    read: tokio::sync::oneshot::Receiver<tokio::sync::oneshot::Sender<()>>,
}

impl<Notices: ScreenNotices> NoticeWatch<Notices> {
    /// The watch, and the tail to put last in the answer's body.
    fn new(carried: Carried<Notices>) -> (Self, CallerBody) {
        let (read_to_end, read) = tokio::sync::oneshot::channel();
        let tail = futures::stream::once(async move {
            let (settled, settling) = tokio::sync::oneshot::channel();
            if read_to_end.send(settled).is_ok() {
                // The body ends once the notices are settled.
                let _ = settling.await;
            }
        })
        .filter_map(|()| std::future::ready(None::<Result<Bytes, std::io::Error>>));
        (Self { carried, read }, Box::pin(tail))
    }

    /// Settle once the connection took the whole answer: delivered when the
    /// answer `finished`, given back when it didn't or the caller hung up.
    async fn settle(self, finished: bool) {
        let Self { carried, read } = self;
        match read.await {
            Ok(settled) => {
                carried.settle(finished).await;
                let _ = settled.send(());
            }
            Err(_) => carried.settle(false).await,
        }
    }
}

/// Stream `upstream` to the caller on a task of `tasks`, metering each chunk.
/// When the caller hangs up, its notices go back at once and the rest is
/// still read (for at most [`DRAIN_TIMEOUT`]) so the final usage is
/// recorded: an abort must not skip output billing.
pub(crate) fn streamed<Notices: ScreenNotices>(
    mut upstream: BoxStream<'static, Result<Bytes, WireError>>,
    mut meter: UsageMeter,
    carried: Option<Carried<Notices>>,
    tasks: &tokio_util::task::TaskTracker,
    span: tracing::Span,
    success: bool,
) -> CallerBody {
    let (caller, chunks) = tokio::sync::mpsc::channel(STREAM_BUFFER_CHUNKS);
    let (watch, tail) = match carried.map(NoticeWatch::new) {
        Some((watch, tail)) => (Some(watch), Some(tail)),
        None => (None, None),
    };
    let pump_span = span.clone();
    tasks.spawn(
        async move {
            loop {
                // A caller that hangs up while the provider is quiet gives
                // its notices back now, not at the next chunk.
                let chunk = tokio::select! {
                    biased;
                    () = caller.closed() => None,
                    chunk = next(&mut upstream) => match chunk {
                        Some(chunk) => Some(observe(&mut meter, &pump_span, chunk, success)),
                        None => break,
                    },
                };
                // A caller that stops reading counts as hung up.
                let delivered = match chunk {
                    Some(chunk) => caller
                        .send_timeout(chunk, CALLER_STALL_TIMEOUT)
                        .await
                        .is_ok(),
                    None => false,
                };
                if !delivered {
                    if let Some(NoticeWatch { carried, .. }) = watch {
                        carried.settle(false).await;
                    }
                    let drain = async {
                        while let Some(chunk) = next(&mut upstream).await {
                            let _ = observe(&mut meter, &pump_span, chunk, success);
                        }
                    };
                    if tokio::time::timeout(DRAIN_TIMEOUT, drain).await.is_err() {
                        tracing::warn!(
                            "a brain stream outlived its drain after the caller hung up"
                        );
                    }
                    pump_span.record("brain.caller", "hung_up");
                    return;
                }
            }
            // The caller's stream ends here; its tail waits for the notices.
            drop(caller);
            if let Some(watch) = watch {
                watch.settle(meter.finished()).await;
            }
        }
        .instrument(span),
    );
    let body = tokio_stream::wrappers::ReceiverStream::new(chunks);
    match tail {
        Some(tail) => Box::pin(body.chain(tail)),
        None => Box::pin(body),
    }
}

/// The provider's next chunk, or a break when it has sent nothing for
/// [`STREAM_IDLE_TIMEOUT`]: a stalled stream must not hold its task, its
/// connection and its notices until shutdown.
async fn next(
    upstream: &mut BoxStream<'static, Result<Bytes, WireError>>,
) -> Option<Result<Bytes, WireError>> {
    match tokio::time::timeout(STREAM_IDLE_TIMEOUT, upstream.next()).await {
        Ok(chunk) => chunk,
        Err(_) => {
            // Stop reading: the stream is dropped with the pump.
            *upstream = Box::pin(futures::stream::empty());
            Some(Err(WireError(rootcause::report!(
                "the provider sent nothing for {STREAM_IDLE_TIMEOUT:?}"
            ))))
        }
    }
}

/// Meter one chunk and turn it into the caller's. A break after a
/// successful head marks the call an error; one after a failed head already
/// did.
fn observe(
    meter: &mut UsageMeter,
    span: &tracing::Span,
    chunk: Result<Bytes, WireError>,
    success: bool,
) -> Result<Bytes, std::io::Error> {
    match chunk {
        Ok(bytes) => {
            meter.usage().observe_chunk(&bytes);
            Ok(bytes)
        }
        Err(error) => {
            tracing::warn!(parent: span, error = ?error, "a brain stream broke");
            meter.usage().broke();
            span.record("brain.broke", true);
            if success {
                span.record("otel.status_code", "ERROR");
            }
            Err(std::io::Error::other(error))
        }
    }
}

/// Read a whole (non-streaming) answer, meter it, and hand it over with its
/// notices' tail. Settling waits on its own task of `tasks`.
pub(crate) async fn buffered<Notices: ScreenNotices>(
    mut upstream: BoxStream<'static, Result<Bytes, WireError>>,
    mut meter: UsageMeter,
    carried: Option<Carried<Notices>>,
    tasks: &tokio_util::task::TaskTracker,
    span: tracing::Span,
) -> Result<CallerBody, Rejection> {
    let mut body = Vec::new();
    while let Some(chunk) = next(&mut upstream).await {
        let chunk = match chunk {
            Ok(chunk) if body.len() + chunk.len() <= MAX_RESPONSE_BYTES => chunk,
            failed => {
                if let Err(error) = failed {
                    tracing::warn!(error = ?error, "a brain answer broke");
                }
                meter.usage().broke();
                if let Some(carried) = carried {
                    carried.settle(false).await;
                }
                return Err(Rejection::UPSTREAM_UNREACHABLE);
            }
        };
        body.extend_from_slice(&chunk);
    }
    let body = Bytes::from(body);
    meter.usage().observe_body(&body);
    let finished = meter.finished();
    drop(meter);
    let whole = futures::stream::once(std::future::ready(Ok(body)));
    Ok(match carried.map(NoticeWatch::new) {
        Some((watch, tail)) => {
            tasks.spawn(watch.settle(finished).instrument(span));
            Box::pin(whole.chain(tail))
        }
        None => Box::pin(whole),
    })
}
