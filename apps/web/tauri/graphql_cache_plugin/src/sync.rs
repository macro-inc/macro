//! Streamed cache sync on the native host. Contract:
//! `apps/web/src/lib/graphql-cache/sync-protocol.ts` and
//! `docs/architecture/streamed-cache-sync.md`.
//!
//! The plugin opens the HTTP stream itself, through the [`SyncStreamOpener`]
//! the app installs at setup (it carries the app's session), and writes each
//! decoded frame into the engine; no sync data crosses the webview. One run
//! at a time per database: a second start answers `busy`.
//!
//! A reader task keeps reading the response while the engine writes, up to
//! [`READ_AHEAD_BYTES`] of received but unapplied bytes, so the server
//! prepares later pages during writes instead of idling.

pub use crate::engine::SyncFailure;
use crate::engine::{
    HydratedPages, NativeSyncHooks, SyncApplyFailure, SyncPublication, WeakEngineHandle,
    native_sync_hooks,
};
use async_trait::async_trait;
use cache_core::sync::{SyncRun, SyncRunResult, SyncStartArgs, SyncStreamFailureClass};
use serde::ser::{Serialize, SerializeStruct, Serializer};
use soup_filter_cache_adapter::host_projections::SyncClock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};
use tokio::sync::{OwnedSemaphorePermit, Semaphore, mpsc, oneshot};
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;
use tracing::Instrument;

#[cfg(test)]
mod test;

/// Headers the run sets itself, overriding the app's, and the content
/// encoding, which the opener negotiates.
const CONTENT_TYPE: &str = "content-type";
const ACCEPT: &str = "accept";
const ACCEPT_ENCODING: &str = "accept-encoding";
const NDJSON: &str = "application/x-ndjson";

/// Response bytes read ahead of the cache: received from the network but not
/// yet applied. 16 MiB holds about 15 first-pass pages (≈1 MB each at most),
/// enough for the server to keep computing pages while one page is written.
/// It bounds received chunks to this cap plus the one read while waiting for
/// room; a run also holds the line its decoder has not completed (up to
/// `MAX_SYNC_LINE_BYTES`) and that line's parsed frame (see
/// `cache_core::sync::MAX_SYNC_LINE_BYTES`). Same value as
/// `SYNC_READ_AHEAD_BYTES` in the browser driver.
pub(crate) const READ_AHEAD_BYTES: usize = 16 * 1024 * 1024;

/// Hydrated pages publish at most this often: they only tell hydration
/// subscribers that a newer revision exists, so faster pages need not wake
/// them more often. Every other publication goes out at once, after the pages
/// written before it.
pub(crate) const PUBLISH_INTERVAL: Duration = Duration::from_millis(250);

/// How long a run waits for the response, or for the next bytes of its body,
/// before it gives the connection up as stalled: a connection that went
/// silent (a dropped network path) never fails by itself. A healthy stream is
/// silent for at most the server's page limit (45 s) plus one `waiting`
/// interval (10 s). Same value as `SYNC_STALL_MS` in the browser driver.
pub(crate) const STALL_TIMEOUT: Duration = Duration::from_secs(90);

/// The stream request: `POST url` with a JSON body.
#[derive(Clone, PartialEq, Eq)]
pub struct SyncHttpRequest {
    /// Absolute stream URL from the run's arguments.
    pub url: String,
    /// Plan headers (mail cache profile, bearer token) plus content negotiation.
    pub headers: Vec<(String, String)>,
    /// JSON request body.
    pub body: Vec<u8>,
}

/// Header names only: a value may be a bearer token.
impl std::fmt::Debug for SyncHttpRequest {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("SyncHttpRequest")
            .field("url", &self.url)
            .field(
                "headers",
                &self
                    .headers
                    .iter()
                    .map(|(name, _)| name)
                    .collect::<Vec<_>>(),
            )
            .field("body_bytes", &self.body.len())
            .finish()
    }
}

/// Why opening or reading the stream failed.
#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct SyncHttpError(
    /// Diagnostic, without header values.
    pub String,
);

/// A response whose status arrived and whose body is still streaming.
pub struct SyncHttpResponse {
    /// HTTP status code.
    pub status: u16,
    /// The `retry-after` response header, when it gives seconds.
    pub retry_after_seconds: Option<u64>,
    /// The body; dropping it closes the connection, which stops the server.
    pub body: Box<dyn SyncResponseBody>,
}

/// Opens the stream with the app's session (cookies), negotiating and
/// decoding the body's content encoding itself. `#[async_trait]` because it
/// must be object-safe: the app installs it as `Arc<dyn SyncStreamOpener>` at
/// setup.
#[async_trait]
pub trait SyncStreamOpener: Send + Sync {
    /// Sends `request`; resolves once the response status arrives.
    async fn open(&self, request: SyncHttpRequest) -> Result<SyncHttpResponse, SyncHttpError>;
}

/// A streaming response body. `#[async_trait]` for object safety, like
/// [`SyncStreamOpener`].
#[async_trait]
pub trait SyncResponseBody: Send {
    /// The next chunk of body bytes, decoded from any content encoding the
    /// opener negotiated, or `None` at the end of the body.
    async fn next_chunk(&mut self) -> Result<Option<Vec<u8>>, SyncHttpError>;
}

/// How a run ended (`SyncRunOutcome` in `sync-protocol.ts`).
#[derive(Clone, Debug, PartialEq)]
pub enum SyncRunOutcome {
    /// The stream ended cleanly with `end: complete` or `end: maxPages`.
    Completed(SyncRunResult),
    /// The run stopped early; pages written before it stopped are kept.
    Failed {
        /// Why it stopped.
        failure: SyncFailure,
        /// Progress made, when the run started.
        partial: Option<SyncRunResult>,
    },
}

impl SyncRunOutcome {
    fn failed(failure: SyncFailure) -> Self {
        Self::Failed {
            failure,
            partial: None,
        }
    }
}

impl Serialize for SyncRunOutcome {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Completed(result) => {
                let mut outcome = serializer.serialize_struct("SyncRunOutcome", 2)?;
                outcome.serialize_field("ok", &true)?;
                outcome.serialize_field("result", result)?;
                outcome.end()
            }
            Self::Failed { failure, partial } => {
                let mut outcome = serializer.serialize_struct("SyncRunOutcome", 3)?;
                outcome.serialize_field("ok", &false)?;
                outcome.serialize_field("failure", failure)?;
                if let Some(partial) = partial {
                    outcome.serialize_field("partial", partial)?;
                } else {
                    outcome.skip_field("partial")?;
                }
                outcome.end()
            }
        }
    }
}

#[derive(Clone, Default)]
struct ActiveRun {
    cancel: CancellationToken,
    /// True when cancelled by a physical storage reset, so coalesced pending
    /// pages from the wiped epoch are discarded instead of flushed on drop.
    reset_cancelled: Arc<AtomicBool>,
    tracker: TaskTracker,
}

/// The run in progress, and how runs open their stream.
pub(crate) struct SyncRuns {
    opener: OnceLock<Arc<dyn SyncStreamOpener>>,
    active: Arc<Mutex<Option<ActiveRun>>>,
    limits: Limits,
}

impl Default for SyncRuns {
    fn default() -> Self {
        Self {
            opener: OnceLock::new(),
            active: Arc::default(),
            limits: Limits::default(),
        }
    }
}

impl SyncRuns {
    pub(crate) fn install_opener(&self, opener: Arc<dyn SyncStreamOpener>) {
        if self.opener.set(opener).is_err() {
            tracing::warn!("graphql cache sync opener installed twice; keeping the first");
        }
    }

    /// Runs one stream to its end, its failure, or a stop. The run is its own
    /// task, so it finishes (and keeps publishing) even when the webview that
    /// started it reloads. It takes the slot before it waits for anything, so
    /// a stop, suspension, clear or shutdown also reaches a run that is still
    /// reading its saved lane state.
    ///
    /// `upstream_trace_id` is the trace id of the webview span that started
    /// the run, recorded on the run's span: native spans stay on the device,
    /// and the webview's stream span gets the outcome.
    pub(crate) async fn start(
        &self,
        engine: WeakEngineHandle,
        args: SyncStartArgs,
        publish: impl Fn(SyncPublication) + Send + 'static,
        upstream_trace_id: Option<String>,
    ) -> SyncRunOutcome {
        let Some(opener) = self.opener.get().cloned() else {
            return SyncRunOutcome::failed(SyncFailure::Unsupported);
        };
        let active = ActiveRun::default();
        {
            // Guards never panic while held; a poisoned slot is still accurate.
            let mut slot = self.active.lock().unwrap_or_else(PoisonError::into_inner);
            if slot.is_some() {
                return SyncRunOutcome::failed(SyncFailure::Busy);
            }
            *slot = Some(active.clone());
        }
        let (outcome_tx, outcome_rx) = oneshot::channel();
        let slot = RunSlot {
            slot: Arc::clone(&self.active),
            outcome: Some(outcome_tx),
        };
        let cancel = active.cancel.clone();
        let reset_cancelled = Arc::clone(&active.reset_cancelled);
        let limits = self.limits;
        tauri::async_runtime::spawn(active.tracker.track_future(async move {
            let hooks = native_sync_hooks();
            // Reading the saved state is not interrupted: a stop that comes
            // meanwhile ends the run before it opens the stream. A failure
            // here still frees the slot below.
            let outcome = match engine.sync_begin(&args, hooks.0.monotonic_ms()).await {
                Ok(run) => {
                    let stream = Stream {
                        opener: opener.as_ref(),
                        cancel: &cancel,
                        reset_cancelled: reset_cancelled.as_ref(),
                        limits,
                    };
                    drive(&engine, stream, &args, run, &hooks, publish)
                        .instrument(run_span(&args, upstream_trace_id.as_deref()))
                        .await
                }
                Err(failure) => SyncRunOutcome::failed(failure),
            };
            slot.finish(outcome);
        }));
        active.tracker.close();
        outcome_rx
            .await
            .unwrap_or_else(|_| SyncRunOutcome::failed(SyncFailure::Aborted))
    }

    /// Stops the run in progress, if any, and waits until it has stopped.
    pub(crate) async fn stop(&self) {
        let active = self.active();
        if let Some(active) = active {
            active.cancel.cancel();
            active.tracker.wait().await;
        }
    }

    /// Stops the run in progress, if any, and blocks until it has stopped:
    /// at most the page being written. Only for threads that are not driving
    /// async tasks (app exit, the desktop installer's blocking thread).
    pub(crate) fn stop_blocking(&self) {
        if let Some(active) = self.active() {
            active.cancel.cancel();
            tauri::async_runtime::block_on(active.tracker.wait());
        }
    }

    /// Stops the run in progress, if any, without waiting (suspension).
    pub(crate) fn cancel(&self) {
        if let Some(active) = self.active() {
            active.cancel.cancel();
        }
    }

    /// Returns a canceller closure for physical-reset recovery that stops any
    /// active run and marks it reset-cancelled so coalesced pre-reset pages
    /// are discarded rather than flushed after the reset event.
    pub(crate) fn reset_canceller(&self) -> impl Fn() + Send + Sync + 'static {
        let active = Arc::clone(&self.active);
        move || {
            if let Some(active) = active
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone()
            {
                active.reset_cancelled.store(true, Ordering::Release);
                active.cancel.cancel();
            }
        }
    }

    fn active(&self) -> Option<ActiveRun> {
        self.active
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

/// The run task's hold on the run slot. Ending the task frees the slot and
/// reports the outcome; a task that never reports one (it panicked, or the
/// runtime dropped it) still frees the slot when this drops, so later starts
/// are not refused as `busy` until restart.
struct RunSlot {
    slot: Arc<Mutex<Option<ActiveRun>>>,
    outcome: Option<oneshot::Sender<SyncRunOutcome>>,
}

impl RunSlot {
    fn finish(mut self, outcome: SyncRunOutcome) {
        self.report(outcome);
    }

    /// Frees the slot before reporting, so whoever sees the outcome can start
    /// again.
    fn report(&mut self, outcome: SyncRunOutcome) {
        *self.slot.lock().unwrap_or_else(PoisonError::into_inner) = None;
        if let Some(sender) = self.outcome.take() {
            // The webview that started the run may be gone; nobody needs the
            // outcome then.
            let _ = sender.send(outcome);
        }
    }
}

impl Drop for RunSlot {
    /// Only a task that panicked, or one the runtime dropped at exit (when
    /// nobody waits for it), drops its slot unreported.
    fn drop(&mut self) {
        if self.outcome.is_some() {
            self.report(SyncRunOutcome::failed(SyncFailure::Write {
                message: "the sync run ended without an outcome".to_owned(),
            }));
        }
    }
}

/// The span of one run: `outcome` is `complete`, `maxPages` or `deadline`
/// for a stream that ended cleanly, `stopped` for a stop (`aborted`), or
/// `failed`, with the failure's `failure` kind, `failure_class` and
/// `http_status`; `pages`, `items`, `lanes` and `failed_lanes` count what it
/// wrote.
fn run_span(args: &SyncStartArgs, upstream_trace_id: Option<&str>) -> tracing::Span {
    tracing::info_span!(
        "graphql_cache.sync_run",
        pass = ?args.pass,
        upstream.trace_id = upstream_trace_id,
        outcome = tracing::field::Empty,
        failure = tracing::field::Empty,
        failure_class = tracing::field::Empty,
        http_status = tracing::field::Empty,
        bytes = tracing::field::Empty,
        pages = tracing::field::Empty,
        items = tracing::field::Empty,
        lanes = tracing::field::Empty,
        failed_lanes = tracing::field::Empty,
    )
}

/// One run: reads the stream, then checks that it ended cleanly.
async fn drive(
    engine: &WeakEngineHandle,
    stream: Stream<'_>,
    args: &SyncStartArgs,
    mut run: SyncRun,
    hooks: &NativeSyncHooks,
    publish: impl Fn(SyncPublication),
) -> SyncRunOutcome {
    let read = stream.read(engine, args, &mut run, hooks, publish).await;
    let now = hooks.0.monotonic_ms();
    let outcome = match read.and_then(|()| run.finish(now).map_err(SyncFailure::from)) {
        Ok(result) => SyncRunOutcome::Completed(result),
        Err(failure) => SyncRunOutcome::Failed {
            failure,
            partial: Some(run.partial(now)),
        },
    };
    record_outcome(&tracing::Span::current(), &outcome);
    outcome
}

fn record_outcome(span: &tracing::Span, outcome: &SyncRunOutcome) {
    let result = match outcome {
        SyncRunOutcome::Completed(result) => {
            let reason: &'static str = result.reason.into();
            span.record("outcome", reason);
            Some(result)
        }
        SyncRunOutcome::Failed { failure, partial } => {
            let stopped = *failure == SyncFailure::Aborted;
            span.record("outcome", if stopped { "stopped" } else { "failed" });
            span.record("failure", failure.kind());
            match failure {
                SyncFailure::Stream {
                    class: Some(class), ..
                } => {
                    let class: &'static str = (*class).into();
                    span.record("failure_class", class);
                }
                SyncFailure::Http { status, .. } => {
                    span.record("http_status", status);
                }
                _ => {}
            }
            if !stopped {
                tracing::warn!(failure = failure.kind(), "graphql cache sync run failed");
            }
            partial.as_ref()
        }
    };
    if let Some(result) = result {
        let pages = result.lanes.iter().map(|lane| lane.pages).sum::<u64>();
        let items = result.lanes.iter().map(|lane| lane.items).sum::<u64>();
        let failed = result
            .lanes
            .iter()
            .filter(|lane| lane.error.is_some())
            .count();
        span.record("bytes", result.bytes);
        span.record("pages", pages);
        span.record("items", items);
        span.record("lanes", result.lanes.len());
        span.record("failed_lanes", failed);
    }
}

/// Merges hydrated pages into one publication per interval. Dropping it
/// publishes what is pending, so every exit reports the pages it wrote.
struct Coalesced<P: Fn(SyncPublication)> {
    publish: P,
    interval: Duration,
    pending: Option<HydratedPages>,
    last: Option<Instant>,
}

impl<P: Fn(SyncPublication)> Coalesced<P> {
    fn push(&mut self, publication: SyncPublication) {
        match publication {
            SyncPublication::Hydrated(pages) if !pages.write.reset => {
                match &mut self.pending {
                    Some(pending) => pending.merge(pages),
                    None => self.pending = Some(pages),
                }
                if self.last.is_none_or(|last| last.elapsed() >= self.interval) {
                    self.flush();
                }
            }
            other => {
                self.flush();
                (self.publish)(other);
            }
        }
    }

    /// When the pending pages are due: one interval after the last
    /// publication. `None` with nothing pending, or never due.
    fn due(&self) -> Option<Instant> {
        self.pending.as_ref()?;
        self.last?.checked_add(self.interval)
    }

    fn flush(&mut self) {
        if let Some(pages) = self.pending.take() {
            (self.publish)(SyncPublication::Hydrated(pages));
            self.last = Some(Instant::now());
        }
    }

    fn discard(&mut self) {
        self.pending = None;
    }
}

impl<P: Fn(SyncPublication)> Drop for Coalesced<P> {
    fn drop(&mut self) {
        self.flush();
    }
}

/// Body bytes the reader task handed over, holding their share of the
/// read-ahead budget until every frame they complete is applied.
struct ReadChunk {
    bytes: Vec<u8>,
    _budget: OwnedSemaphorePermit,
}

/// How far a run reads ahead, how often it publishes and how long it waits
/// for the network; tests shorten them.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Limits {
    /// Received but unapplied bytes a run may hold ([`READ_AHEAD_BYTES`]).
    pub(crate) read_ahead_bytes: usize,
    /// How often hydrated pages publish ([`PUBLISH_INTERVAL`]).
    pub(crate) publish_interval: Duration,
    /// How long a run waits for the response or its next bytes
    /// ([`STALL_TIMEOUT`]).
    pub(crate) stall_timeout: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            read_ahead_bytes: READ_AHEAD_BYTES,
            publish_interval: PUBLISH_INTERVAL,
            stall_timeout: STALL_TIMEOUT,
        }
    }
}

/// How a run reaches the network.
#[derive(Clone, Copy)]
struct Stream<'a> {
    opener: &'a dyn SyncStreamOpener,
    cancel: &'a CancellationToken,
    reset_cancelled: &'a AtomicBool,
    limits: Limits,
}

impl Stream<'_> {
    /// Sends the request, then applies every frame while a reader task keeps
    /// reading the body into a byte-bounded buffer. Each frame is one engine
    /// write taken under the engine lock, so webview commands still go
    /// between pages. On every exit the reader stops and the body is dropped,
    /// which closes the connection; saved lane state only ever reflects
    /// applied pages.
    async fn read(
        self,
        engine: &WeakEngineHandle,
        args: &SyncStartArgs,
        run: &mut SyncRun,
        hooks: &NativeSyncHooks,
        publish: impl Fn(SyncPublication),
    ) -> Result<(), SyncFailure> {
        // A stop that came while the run started never opens the stream.
        if self.cancel.is_cancelled() {
            return Err(SyncFailure::Aborted);
        }
        let response = self.open(args, run).await?;
        let reader_cancel = self.cancel.child_token();
        let (chunks_tx, chunks) = mpsc::unbounded_channel();
        let reader = tauri::async_runtime::spawn(read_ahead(
            response.body,
            self.limits,
            reader_cancel.clone(),
            chunks_tx,
        ));
        let applied = self.apply(engine, run, hooks, publish, chunks).await;
        // Close the connection before reporting, so the server stops running pages.
        reader_cancel.cancel();
        let _ = reader.await;
        applied
    }

    /// Sends the request; a response with a success status, or why not.
    async fn open(
        &self,
        args: &SyncStartArgs,
        run: &SyncRun,
    ) -> Result<SyncHttpResponse, SyncFailure> {
        let mut headers = args
            .headers
            .iter()
            .filter(|(name, _)| {
                ![CONTENT_TYPE, ACCEPT, ACCEPT_ENCODING]
                    .iter()
                    .any(|own| name.eq_ignore_ascii_case(own))
            })
            .map(|(name, value)| (name.clone(), value.clone()))
            .collect::<Vec<_>>();
        headers.push((CONTENT_TYPE.to_owned(), "application/json".to_owned()));
        headers.push((ACCEPT.to_owned(), NDJSON.to_owned()));
        let request = SyncHttpRequest {
            url: args.url.clone(),
            headers,
            body: run.request_body().to_string().into_bytes(),
        };
        let opened = tokio::time::timeout(self.limits.stall_timeout, self.opener.open(request));
        let response = self
            .cancel
            .run_until_cancelled(opened)
            .await
            .ok_or(SyncFailure::Aborted)?
            .map_err(|_| SyncFailure::Stalled)?
            .map_err(stream_failure)?;
        if !(200..300).contains(&response.status) {
            return Err(SyncFailure::Http {
                status: response.status,
                retry_after_ms: response
                    .retry_after_seconds
                    .map(|seconds| seconds.saturating_mul(1_000)),
            });
        }
        Ok(response)
    }

    /// Applies the reader's chunks until the body ends, publishing hydrated
    /// pages at most once per interval: the end of an interval publishes
    /// pages held back even when no further bytes arrive. A stop wins over
    /// everything else, so the reader's channel closing on a stop never
    /// reads as the end of the body.
    async fn apply(
        &self,
        engine: &WeakEngineHandle,
        run: &mut SyncRun,
        hooks: &NativeSyncHooks,
        publish: impl Fn(SyncPublication),
        mut chunks: mpsc::UnboundedReceiver<Result<ReadChunk, SyncFailure>>,
    ) -> Result<(), SyncFailure> {
        let mut publish = Coalesced {
            publish,
            interval: self.limits.publish_interval,
            pending: None,
            last: None,
        };
        loop {
            let due = publish.due();
            let held_back = async {
                match due {
                    Some(due) => tokio::time::sleep_until(due.into()).await,
                    None => std::future::pending().await,
                }
            };
            let chunk = tokio::select! {
                biased;
                () = self.cancel.cancelled() => {
                    if self.reset_cancelled.load(Ordering::Acquire) {
                        publish.discard();
                    }
                    return Err(SyncFailure::Aborted);
                }
                received = chunks.recv() => match received {
                    // The reader is done: the body ended.
                    None => return Ok(()),
                    Some(chunk) => chunk?,
                },
                () = held_back => {
                    publish.flush();
                    continue;
                }
            };
            run.push_bytes(&chunk.bytes).map_err(SyncFailure::from)?;
            while run.pending_frames() > 0 {
                // A write is never interrupted; a stop takes effect between frames.
                if self.cancel.is_cancelled() {
                    if self.reset_cancelled.load(Ordering::Acquire) {
                        publish.discard();
                    }
                    return Err(SyncFailure::Aborted);
                }
                match engine.sync_apply_next(run, hooks).await {
                    Ok(Some(publication)) => publish.push(publication),
                    Ok(None) => {}
                    Err(SyncApplyFailure {
                        failure,
                        publication,
                        discard_pending,
                    }) => {
                        if discard_pending {
                            publish.discard();
                        } else if let Some(publication) = publication {
                            publish.push(publication);
                        }
                        return Err(failure);
                    }
                }
            }
            // Dropping the chunk returns its budget: the reader may read on.
        }
    }
}

/// Reads the body on its own task until it ends, fails, or the run stops;
/// a failure goes to the run as the last chunk.
async fn read_ahead(
    body: Box<dyn SyncResponseBody>,
    limits: Limits,
    cancel: CancellationToken,
    chunks: mpsc::UnboundedSender<Result<ReadChunk, SyncFailure>>,
) {
    if let Err(failure) = read_body(body, limits, &cancel, &chunks).await {
        let _ = chunks.send(Err(failure));
    }
}

/// Reads the body until it ends, sends nothing for the stall timeout while
/// it is being read, the run stops, or nobody takes chunks any more,
/// acquiring each chunk's size from the read-ahead budget (at most the whole
/// budget, so one chunk larger than the cap still passes). The budget
/// therefore bounds unapplied chunks to the cap plus the one chunk read while
/// waiting for room.
async fn read_body(
    mut body: Box<dyn SyncResponseBody>,
    limits: Limits,
    cancel: &CancellationToken,
    chunks: &mpsc::UnboundedSender<Result<ReadChunk, SyncFailure>>,
) -> Result<(), SyncFailure> {
    let capacity = limits.read_ahead_bytes.max(1);
    let budget = Arc::new(Semaphore::new(capacity));
    loop {
        // Only a read counts as silence: waiting for room below is the
        // cache's wait.
        let read = tokio::time::timeout(limits.stall_timeout, body.next_chunk());
        let Some(read) = cancel.run_until_cancelled(read).await else {
            return Ok(());
        };
        let read = read.map_err(|_| SyncFailure::Stalled)?;
        let Some(bytes) = read.map_err(stream_failure)? else {
            return Ok(());
        };
        if bytes.is_empty() {
            continue;
        }
        let size = u32::try_from(bytes.len().clamp(1, capacity)).unwrap_or(u32::MAX);
        let acquired = Arc::clone(&budget).acquire_many_owned(size);
        let Some(Ok(permit)) = cancel.run_until_cancelled(acquired).await else {
            return Ok(());
        };
        let chunk = ReadChunk {
            bytes,
            _budget: permit,
        };
        if chunks.send(Ok(chunk)).is_err() {
            return Ok(());
        }
    }
}

/// The opener's transport failed: a `network` stream failure.
fn stream_failure(error: SyncHttpError) -> SyncFailure {
    SyncFailure::Stream {
        message: error.0,
        class: Some(SyncStreamFailureClass::Network),
    }
}
