use std::{
    collections::HashMap,
    sync::{Arc, OnceLock},
    time::Duration,
};

use anyhow::Context as _;
use aws_sdk_sqs::types::MessageAttributeValue;
use futures::StreamExt;
use tokio_util::{sync::CancellationToken, task::TaskTracker};
use tracing::Instrument as _;

use crate::process::{self, context::SearchProcessingContext};

/// How long a worker processes one message before giving up on it.
pub(crate) const MESSAGE_PROCESSING_TIMEOUT: Duration = Duration::from_secs(300);

/// How often a message being processed has its visibility extended, well
/// inside the queue's 120 s visibility timeout.
const VISIBILITY_HEARTBEAT: Duration = Duration::from_secs(30);
/// How far each heartbeat pushes a message's visibility out.
const VISIBILITY_EXTENSION_SECONDS: i32 = 120;
/// How long one visibility change may take; the queue client has no timeout
/// of its own, so a stalled heartbeat gives way to the next one.
const VISIBILITY_CALL_TIMEOUT: Duration = Duration::from_secs(3);

/// Container stop grace enforced by ECS (`stopTimeout` in the service stack).
const ECS_STOP_TIMEOUT_SECONDS: u64 = 10;
/// Shared window after a stop signal in which workers finish the messages they
/// hold, including batches whose in-flight receive answered right as the stop
/// arrived. Anything still running at the deadline is requeued cleanly.
const DRAIN_GRACE: Duration = Duration::from_secs(5);
/// Longest per-message delay SQS accepts (`DelaySeconds`).
const SQS_MAX_DELAY_SECONDS: i32 = 900;
/// Maximum custom message attributes SQS accepts on one message.
const SQS_MAX_MESSAGE_ATTRIBUTES: usize = 10;
/// Delay on a replacement message requeued at a stop: strictly past ECS's stop
/// timeout so neither sibling workers in this task nor other tasks stopping in
/// the same deploy receive it, while surviving tasks pick it up well before the
/// queue's 120 s visibility timeout.
const STOP_REQUEUE_DELAY_SECONDS: i32 = 15;
/// Maximum time allowed for sending the replacement copy of an interrupted
/// message at stop.
const STOP_REQUEUE_SEND_TIMEOUT: Duration = Duration::from_secs(2);
/// Minimum reserve for deleting the original delivery after a slow send; a
/// fast send yields its unused time to the delete call.
const STOP_REQUEUE_DELETE_RESERVE: Duration = Duration::from_secs(1);
/// Total bound on requeuing one interrupted message at stop.
const STOP_REQUEUE_TIMEOUT: Duration =
    STOP_REQUEUE_SEND_TIMEOUT.saturating_add(STOP_REQUEUE_DELETE_RESERVE);
/// SQS message attribute tracking how many times shutdown has requeued a
/// message, so a hanging message cannot bounce past stops forever.
const SHUTDOWN_REQUEUE_ATTRIBUTE: &str = "macro_shutdown_requeues";
/// Maximum stop-induced requeues before an interrupted message falls back to
/// its visibility timeout and the queue's normal redrive policy.
const MAX_SHUTDOWN_REQUEUES: u32 = 3;

/// How long a worker holding backfill units waits for its first message.
const ADMITTED_RECEIVE_WAIT_SECONDS: i32 = 2;
/// How long a worker holding backfill units waits for its receive to answer,
/// past the long-poll wait, before giving the units back. Messages a late
/// answer carried come back after the visibility timeout, one receive closer
/// to the dead-letter queue.
const ADMITTED_RECEIVE_DEADLINE: Duration =
    Duration::from_secs(ADMITTED_RECEIVE_WAIT_SECONDS as u64 + 10);
/// How long a receive still unanswered at a stop may run on. A healthy one
/// answers within its 2 s long-poll wait, leaving time before [`DRAIN_GRACE`]
/// to process fast messages and requeue any slow ones inside the stop timeout.
const STOPPED_RECEIVE_GRACE: Duration = Duration::from_secs(3);

/// Maximum messages processed concurrently in one worker round (matches SQS's
/// 10-message batch ceiling).
const MAX_BATCH_CONCURRENCY: usize = 10;

/// Delay before receiving again after a receive error.
const RECEIVE_ERROR_RETRY_DELAY: Duration = Duration::from_secs(1);

/// Fallback identifier logged when an SQS message carries no `message_id`.
const UNKNOWN_MESSAGE_ID: &str = "unknown";

const _: () = {
    assert!(
        STOPPED_RECEIVE_GRACE.as_secs() < DRAIN_GRACE.as_secs(),
        "an in-flight receive answered at a stop must still leave drain time"
    );
    assert!(
        DRAIN_GRACE.as_secs()
            + STOP_REQUEUE_TIMEOUT.as_secs()
            + crate::RUNTIME_SHUTDOWN_TIMEOUT.as_secs()
            < ECS_STOP_TIMEOUT_SECONDS,
        "drain grace plus requeue and runtime teardown bounds must finish inside ECS stopTimeout"
    );
    assert!(
        STOP_REQUEUE_DELAY_SECONDS > 0 && STOP_REQUEUE_DELAY_SECONDS <= SQS_MAX_DELAY_SECONDS,
        "requeue delay must stay within SQS's allowed DelaySeconds range"
    );
    assert!(
        STOP_REQUEUE_DELAY_SECONDS as u64 > ECS_STOP_TIMEOUT_SECONDS,
        "requeued messages must become visible only after stopping tasks exit"
    );
};

/// Shared shutdown signal whose first observation pins when the stop began so
/// every worker — including one whose in-flight receive answered after the
/// signal — drains to one deadline inside ECS's stop timeout.
#[derive(Clone)]
struct StopDeadline {
    stop: CancellationToken,
    started: Arc<OnceLock<tokio::time::Instant>>,
}

impl StopDeadline {
    fn new(stop: CancellationToken) -> Self {
        let started = Arc::new(OnceLock::new());
        if stop.is_cancelled() {
            let _ = started.set(tokio::time::Instant::now());
        }
        Self { stop, started }
    }

    fn is_cancelled(&self) -> bool {
        if self.stop.is_cancelled() {
            self.pin_started();
            true
        } else {
            false
        }
    }

    fn pin_started(&self) -> tokio::time::Instant {
        *self.started.get_or_init(tokio::time::Instant::now)
    }

    async fn cancelled(&self) {
        self.stop.cancelled().await;
        self.pin_started();
    }

    /// Resolves once `grace` has elapsed since shutdown began.
    async fn elapsed_after(&self, grace: Duration) {
        self.cancelled().await;
        tokio::time::sleep_until(self.pin_started() + grace).await;
    }

    /// Whether shutdown has begun and at least `grace` has passed since.
    fn has_elapsed(&self, grace: Duration) -> bool {
        if !self.stop.is_cancelled() {
            return false;
        }
        tokio::time::Instant::now() >= self.pin_started() + grace
    }
}

/// How long a worker that found the queue empty waits, holding no units,
/// before it asks again: the rest of the queue's long-poll wait, so an idle
/// worker asks no more often than a long-polling one would.
fn idle_backoff(ctx: &SearchProcessingContext) -> Duration {
    let rest = ctx.worker.wait_time_seconds() - ADMITTED_RECEIVE_WAIT_SECONDS;
    Duration::from_secs(u64::try_from(rest).unwrap_or(0))
}

/// Spawns multiple search processing workers on `workers`. They take no new
/// messages after `stop`, finish the ones they hold within [`DRAIN_GRACE`], and
/// requeue any still unfinished with a delay so no receive count is spent.
pub fn run_search_processing_workers(
    ctx: SearchProcessingContext,
    worker_count: u8,
    stop: CancellationToken,
    workers: &TaskTracker,
) {
    let stop = StopDeadline::new(stop);

    // Pin the stop instant immediately upon cancellation even when every worker
    // is temporarily busy and not awaiting `stop.cancelled()`.
    let deadline_watcher = stop.clone();
    workers.spawn(async move {
        deadline_watcher.cancelled().await;
    });

    for worker_id in 0..worker_count {
        let ctx_clone = ctx.clone();
        let stop = stop.clone();
        workers.spawn(async move {
            tracing::info!(worker_id, "spawning worker");
            run_search_processing_worker_with_id(ctx_clone, worker_id, stop).await;
        });
    }
}

/// How one receive-and-process round of a worker ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Round {
    Processed,
    Empty,
    ReceiveFailed,
    Stopped,
}

#[tracing::instrument(skip(ctx, stop))]
async fn run_search_processing_worker_with_id(
    ctx: SearchProcessingContext,
    worker_id: u8,
    stop: StopDeadline,
) {
    loop {
        let worker_result = tokio::spawn({
            let ctx = ctx.clone();
            let stop = stop.clone();
            async move {
                tracing::info!("worker started");
                let mut last_heartbeat = std::time::Instant::now();
                loop {
                    if last_heartbeat.elapsed() > Duration::from_secs(60) {
                        tracing::info!("worker heartbeat - still running");
                        last_heartbeat = std::time::Instant::now();
                    }

                    // Each round is its own trace: the worker's span never
                    // closes, so a round under it would never finish one.
                    let round = tracing::info_span!(
                        parent: None,
                        "search.queue_worker.round",
                        worker_id,
                        messages = tracing::field::Empty,
                        requeued = tracing::field::Empty,
                        abandoned = tracing::field::Empty,
                        timed_out = tracing::field::Empty,
                    );
                    let outcome = receive_and_process(&ctx, &stop).instrument(round).await;
                    if stop.is_cancelled() {
                        break;
                    }
                    let pause = match outcome {
                        Round::Processed => None,
                        Round::Empty => Some(idle_backoff(&ctx)),
                        Round::ReceiveFailed => Some(RECEIVE_ERROR_RETRY_DELAY),
                        Round::Stopped => break,
                    };
                    if let Some(pause) = pause {
                        tokio::select! {
                            biased;
                            () = stop.cancelled() => break,
                            () = tokio::time::sleep(pause) => {}
                        }
                    }
                }
            }
        })
        .await;

        match worker_result {
            Ok(_) if stop.is_cancelled() => {
                tracing::info!("worker stopped");
                return;
            }
            Ok(_) => {
                // This should never be hit
                tracing::error!("worker exited successfully?");
            }
            Err(e) => {
                tracing::error!(error = ?e, "worker crashed with error");
            }
        }

        if stop.is_cancelled() {
            return;
        }

        // Add a delay before restarting to avoid rapid restart loops
        tracing::info!("WORKER RESTARTING...");
        tokio::select! {
            biased;
            () = stop.cancelled() => return,
            () = tokio::time::sleep(Duration::from_secs(5)) => {}
        }
    }
}

/// Take backfill units, receive at most that many messages, and process them.
async fn receive_and_process(ctx: &SearchProcessingContext, stop: &StopDeadline) -> Round {
    // Units are taken before the receive, so a paused or capped worker leaves
    // messages on the queue instead of holding them; the short wait keeps an
    // idle worker from holding units another backfill could use.
    let mut batch = tokio::select! {
        biased;
        () = stop.cancelled() => return Round::Stopped,
        batch = ctx.backfill_gate.admit_up_to(ctx.messages_per_receive) => batch,
    };
    let wanted = i32::try_from(batch.units()).unwrap_or(1);
    let receive = ctx
        .worker
        .receive_messages_up_to(wanted, ADMITTED_RECEIVE_WAIT_SECONDS);
    let messages = match await_receive(receive, stop).await {
        Receive::Answered(Ok(messages)) => messages,
        Receive::Answered(Err(e)) => {
            tracing::error!(error = ?e, "error receiving messages");
            return Round::ReceiveFailed;
        }
        Receive::TimedOut => {
            tracing::error!(
                deadline_seconds = ADMITTED_RECEIVE_DEADLINE.as_secs(),
                "receiving messages timed out"
            );
            return Round::ReceiveFailed;
        }
        Receive::Stopped => {
            tracing::warn!(
                "gave up on a receive still unanswered after the stop; messages it brings return after the visibility timeout"
            );
            return Round::Stopped;
        }
    };

    tracing::Span::current().record("messages", messages.len());
    if messages.is_empty() {
        return Round::Empty;
    }

    let admitted: Vec<_> = messages
        .into_iter()
        .map(|message| (message, batch.take_one()))
        .collect();
    drop(batch);

    let results = run_batch(admitted, |message| {
        let ctx = ctx.clone();
        async move {
            let message_id = message
                .message_id
                .clone()
                .unwrap_or_else(|| UNKNOWN_MESSAGE_ID.to_owned());
            let lease = ReceivedMessage {
                ctx: &ctx,
                message: &message,
            };
            let outcome = supervise(process::process_message(&ctx, &message), &lease, stop).await;
            (message_id, outcome)
        }
    })
    .await;

    let mut requeued = 0usize;
    let mut abandoned = 0usize;
    let mut timed_out = 0usize;

    for (message_id, outcome) in results {
        match outcome {
            Supervised::Finished(Ok(())) => {}
            Supervised::Finished(Err(error)) => {
                tracing::error!(message_id, error = ?error, "error processing message");
            }
            Supervised::TimedOut => {
                timed_out += 1;
                tracing::error!(message_id, "Message processing timed out after 5 minutes");
            }
            Supervised::Requeued => {
                requeued += 1;
                tracing::info!(
                    message_id,
                    delay_seconds = STOP_REQUEUE_DELAY_SECONDS,
                    "requeued an interrupted message for another task at the stop"
                );
            }
            Supervised::Abandoned => {
                abandoned += 1;
            }
        }
    }

    let span = tracing::Span::current();
    span.record("requeued", requeued);
    span.record("abandoned", abandoned);
    span.record("timed_out", timed_out);

    Round::Processed
}

/// Runs each admitted batch item concurrently up to [`MAX_BATCH_CONCURRENCY`],
/// releasing each item's permit as soon as its work ends.
async fn run_batch<M, P, R, F, Fut>(admitted: Vec<(M, P)>, run_item: F) -> Vec<R>
where
    F: Fn(M) -> Fut,
    Fut: Future<Output = R>,
{
    futures::stream::iter(admitted)
        .map(|(item, permit)| {
            let work = run_item(item);
            async move {
                let outcome = work.await;
                drop(permit);
                outcome
            }
        })
        .buffer_unordered(MAX_BATCH_CONCURRENCY)
        .collect()
        .await
}

/// How a receive ended.
#[derive(Debug, PartialEq, Eq)]
enum Receive<T> {
    Answered(T),
    /// Unanswered after [`ADMITTED_RECEIVE_DEADLINE`].
    TimedOut,
    /// Unanswered [`STOPPED_RECEIVE_GRACE`] after a stop.
    Stopped,
}

/// Wait for `receive`, up to its deadline, and past a stop only for
/// [`STOPPED_RECEIVE_GRACE`].
async fn await_receive<T>(receive: impl Future<Output = T>, stop: &StopDeadline) -> Receive<T> {
    tokio::select! {
        biased;
        answer = tokio::time::timeout(ADMITTED_RECEIVE_DEADLINE, receive) => match answer {
            Ok(answer) => Receive::Answered(answer),
            Err(_) => Receive::TimedOut,
        },
        () = stop.elapsed_after(STOPPED_RECEIVE_GRACE) => Receive::Stopped,
    }
}

/// Manages a received message's visibility while it runs and its hand-back on a
/// stop.
trait MessageLease {
    fn message_id(&self) -> &str;

    /// Keep the message hidden for `seconds` from now.
    fn hide_for(&self, seconds: i32) -> impl Future<Output = anyhow::Result<()>> + Send;

    /// How many times shutdown has already requeued this message.
    fn shutdown_requeues(&self) -> u32;

    /// Enqueue a fresh replacement copy delayed by `delay_seconds` carrying
    /// `next_requeue_count` so it reappears without spending a receive count.
    fn send_requeue(
        &self,
        delay_seconds: i32,
        next_requeue_count: u32,
    ) -> impl Future<Output = anyhow::Result<()>> + Send;

    /// Delete the interrupted delivery after [`Self::send_requeue`] succeeded.
    fn delete_original(&self) -> impl Future<Output = anyhow::Result<()>> + Send;
}

/// Hide `message` for `seconds`, within [`VISIBILITY_CALL_TIMEOUT`].
async fn hide(message: &impl MessageLease, seconds: i32) -> anyhow::Result<()> {
    tokio::time::timeout(VISIBILITY_CALL_TIMEOUT, message.hide_for(seconds))
        .await
        .map_err(|_| anyhow::anyhow!("changing the message's visibility timed out"))?
}

/// Requeue `message` without spending a receive count when shutdown interrupts
/// it, unless it has already hit [`MAX_SHUTDOWN_REQUEUES`] or sending fails.
///
/// Never sets visibility to 0: on a `maxReceiveCount = 2` queue, immediate
/// release lets sibling workers in the same stopping task (or another stopping
/// task during a deploy) consume the second receive and dead-letter the message
/// within milliseconds.
async fn hand_back_on_stop<T>(message: &impl MessageLease) -> Supervised<T> {
    let message_id = message.message_id();
    let current = message.shutdown_requeues();
    if current >= MAX_SHUTDOWN_REQUEUES {
        tracing::warn!(
            message_id,
            shutdown_requeues = current,
            max_shutdown_requeues = MAX_SHUTDOWN_REQUEUES,
            "interrupted message reached the shutdown requeue limit; leaving it for its visibility timeout"
        );
        return Supervised::Abandoned;
    }

    // One shared deadline budgets both calls: send gets up to
    // STOP_REQUEUE_SEND_TIMEOUT, and delete receives the entire remainder so a
    // fast send gives delete nearly the full STOP_REQUEUE_TIMEOUT without an
    // outer timeout racing a non-fatal delete timeout.
    let deadline = tokio::time::Instant::now() + STOP_REQUEUE_TIMEOUT;
    match tokio::time::timeout(
        STOP_REQUEUE_SEND_TIMEOUT,
        message.send_requeue(STOP_REQUEUE_DELAY_SECONDS, current + 1),
    )
    .await
    {
        Ok(Ok(())) => {}
        Ok(Err(error)) => {
            tracing::warn!(
                message_id,
                error = ?error,
                "failed to requeue an interrupted message at the stop; leaving it for its visibility timeout"
            );
            return Supervised::Abandoned;
        }
        Err(_) => {
            tracing::warn!(
                message_id,
                timeout_seconds = STOP_REQUEUE_SEND_TIMEOUT.as_secs(),
                "sending a requeued message at the stop timed out; leaving it for its visibility timeout"
            );
            return Supervised::Abandoned;
        }
    }

    // Only delete the original after the replacement is durably queued. If
    // delete fails, the replacement is still delivered; the undeleted original
    // may duplicate or dead-letter once its visibility timeout lapses.
    let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
    match tokio::time::timeout(remaining, message.delete_original()).await {
        Ok(Ok(())) => {}
        Ok(Err(error)) => {
            tracing::warn!(
                message_id,
                error = ?error,
                "requeued interrupted message on shutdown, but failed to delete the original delivery"
            );
        }
        Err(_) => {
            tracing::warn!(
                message_id,
                "requeued interrupted message on shutdown, but deleting the original delivery timed out"
            );
        }
    }

    Supervised::Requeued
}

/// Extend `message`'s visibility every [`VISIBILITY_HEARTBEAT`] until `stop`;
/// it never ends, and is dropped with the work it keeps hidden.
async fn keep_hidden(message: &impl MessageLease, stop: &StopDeadline) -> std::convert::Infallible {
    let mut heartbeat = tokio::time::interval_at(
        tokio::time::Instant::now() + VISIBILITY_HEARTBEAT,
        VISIBILITY_HEARTBEAT,
    );
    heartbeat.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            biased;
            () = stop.cancelled() => return std::future::pending().await,
            _ = heartbeat.tick() => {}
        }
        let _ = hide(message, VISIBILITY_EXTENSION_SECONDS)
            .await
            .inspect_err(|error| {
                tracing::warn!(
                    message_id = message.message_id(),
                    error = ?error,
                    "failed to extend a message's visibility"
                );
            });
    }
}

/// Reads how many times a stopping task has already requeued `message`.
fn shutdown_requeues(message: &aws_sdk_sqs::types::Message) -> u32 {
    message
        .message_attributes()
        .and_then(|attrs| attrs.get(SHUTDOWN_REQUEUE_ATTRIBUTE))
        .and_then(|attr| attr.string_value())
        .and_then(|value| value.parse::<u32>().ok())
        .unwrap_or(0)
}

/// Builds the SQS message attributes for a shutdown-requeued copy, capping the
/// map at SQS's 10-attribute limit so inserting [`SHUTDOWN_REQUEUE_ATTRIBUTE`]
/// never fails SQS validation.
fn requeue_message_attributes(
    existing: Option<&HashMap<String, MessageAttributeValue>>,
    next_requeue_count: u32,
) -> anyhow::Result<HashMap<String, MessageAttributeValue>> {
    let mut attributes = existing.cloned().unwrap_or_default();
    attributes.remove(SHUTDOWN_REQUEUE_ATTRIBUTE);

    if attributes.len() >= SQS_MAX_MESSAGE_ATTRIBUTES {
        let mut keys: Vec<String> = attributes.keys().cloned().collect();
        keys.sort();
        let excess = attributes.len() - (SQS_MAX_MESSAGE_ATTRIBUTES - 1);
        for key in keys.into_iter().take(excess) {
            attributes.remove(&key);
        }
    }

    let counter = MessageAttributeValue::builder()
        .data_type("Number")
        .string_value(next_requeue_count.to_string())
        .build()?;
    attributes.insert(SHUTDOWN_REQUEUE_ATTRIBUTE.to_owned(), counter);
    Ok(attributes)
}

/// A message this task received from the search event queue.
struct ReceivedMessage<'a> {
    ctx: &'a SearchProcessingContext,
    message: &'a aws_sdk_sqs::types::Message,
}

impl MessageLease for ReceivedMessage<'_> {
    fn message_id(&self) -> &str {
        self.message
            .message_id
            .as_deref()
            .unwrap_or(UNKNOWN_MESSAGE_ID)
    }

    fn hide_for(&self, seconds: i32) -> impl Future<Output = anyhow::Result<()>> + Send {
        self.ctx.worker.extend_visibility(self.message, seconds)
    }

    fn shutdown_requeues(&self) -> u32 {
        shutdown_requeues(self.message)
    }

    #[tracing::instrument(
        skip(self),
        fields(message_id = self.message_id()),
        err(level = tracing::Level::WARN)
    )]
    async fn send_requeue(
        &self,
        delay_seconds: i32,
        next_requeue_count: u32,
    ) -> anyhow::Result<()> {
        let body = self
            .message
            .body()
            .ok_or_else(|| anyhow::anyhow!("cannot requeue message without a body"))?;
        let attributes =
            requeue_message_attributes(self.message.message_attributes(), next_requeue_count)?;

        self.ctx
            .sqs_client
            .send_message()
            .queue_url(&self.ctx.search_event_queue_url)
            .message_body(body)
            .delay_seconds(delay_seconds)
            .set_message_attributes(Some(attributes))
            .send()
            .await
            .context("failed to send replacement queue message on shutdown")?;

        Ok(())
    }

    async fn delete_original(&self) -> anyhow::Result<()> {
        let receipt_handle = self.message.receipt_handle().ok_or_else(|| {
            anyhow::anyhow!("cannot delete original message without receipt handle")
        })?;
        self.ctx.worker.delete_message(receipt_handle).await
    }
}

/// How the work on one message ended.
#[derive(Debug, PartialEq, Eq)]
enum Supervised<T> {
    Finished(T),
    /// Still running after [`MESSAGE_PROCESSING_TIMEOUT`]; abandoned, and the
    /// message returns once its visibility lapses.
    TimedOut,
    /// Still running at [`DRAIN_GRACE`] after a stop (or arrived after the
    /// drain grace already elapsed); confirms the delayed replacement copy was
    /// enqueued with a fresh receive count. Deleting the interrupted original
    /// is best-effort within the remaining requeue budget — if the delete fails
    /// or times out, the undeleted original may later redeliver or dead-letter
    /// once its visibility timeout lapses.
    Requeued,
    /// Still running at [`DRAIN_GRACE`] after a stop, but could not be requeued
    /// (requeue cap reached or SQS send failed); left untouched for its
    /// visibility timeout without setting visibility to 0.
    Abandoned,
}

/// Run `work` for one received message: keep the message hidden while it
/// runs, give up after the processing timeout, and after a stop give it until
/// the shared [`DRAIN_GRACE`] deadline before requeuing it with a delay.
async fn supervise<T>(
    work: impl Future<Output = T>,
    message: &impl MessageLease,
    stop: &StopDeadline,
) -> Supervised<T> {
    if stop.has_elapsed(DRAIN_GRACE) {
        return hand_back_on_stop(message).await;
    }

    // The heartbeat runs beside the work, so a visibility change that stalls
    // holds up neither the work's end nor the drain timer.
    tokio::select! {
        biased;
        output = work => Supervised::Finished(output),
        () = stop.elapsed_after(DRAIN_GRACE) => hand_back_on_stop(message).await,
        () = tokio::time::sleep(MESSAGE_PROCESSING_TIMEOUT) => Supervised::TimedOut,
        never = keep_hidden(message, stop) => match never {},
    }
}

#[cfg(test)]
mod test;
