//! Bounded, fair runner for duplicate detection jobs.
//!
//! Creating a task enqueues one detection job and returns. A fixed pool of
//! workers runs the jobs, taking owners in turn so one creator's burst can't
//! starve everyone else. The queue is bounded overall and per owner; a job
//! over either bound is dropped with an explicit outcome rather than run late.

#[cfg(test)]
mod test;

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use embedding::{EmbeddingModel, RerankModel, VectorStore};
use tokio::sync::{Notify, watch};
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;
use tracing::field::Empty;
use tracing::{Instrument, Span};

use super::models::{Detection, NewTask, TaskDedupError, TaskSearchParameters};
use super::ports::TaskMarkdownSource;
use super::service::TaskDedupService;
use super::telemetry::DedupMetrics;

/// Limits for the detection job runner.
#[derive(Debug, Clone)]
pub struct TaskDedupRunnerConfig {
    /// Jobs running at once.
    pub max_concurrent_jobs: usize,
    /// Jobs waiting to run, across all owners. Owners with fewer than
    /// `owner_reserve` jobs waiting are admitted past it, so a few bursting
    /// owners filling the queue can't drop a person's single create, up to
    /// the hard bound of [`hard_pending_cap`](Self::hard_pending_cap).
    pub max_pending_jobs: usize,
    /// Jobs an owner may always have waiting, even with the queue full.
    pub owner_reserve: usize,
    /// Jobs waiting to run for one owner. A dropped job never stores the
    /// task's embedding, so similarity search can't find the task until
    /// `backfill_task_embeddings` runs: this cap is a memory backstop, not the
    /// fairness mechanism (round-robin dispatch is).
    pub max_pending_per_owner: usize,
    /// Time one job may take, from fetching the task body to the last write.
    pub job_timeout: Duration,
}

impl TaskDedupRunnerConfig {
    /// The most jobs the queue ever holds: `max_pending_jobs` plus one
    /// owner's worth of room for light owners admitted past it.
    pub fn hard_pending_cap(&self) -> usize {
        self.max_pending_jobs
            .saturating_add(self.max_pending_per_owner)
    }
}

impl Default for TaskDedupRunnerConfig {
    /// Sized from production task-create rates over 14 days: about 1.5 a
    /// minute on average, 59 in the p99 busy minute, and single-owner bursts of
    /// 200-250 a minute several times a week. A job whose judge budget is spent
    /// still embeds, searches and reranks (about 1 s), so four workers drain
    /// about 240 a minute and such a burst can leave a few hundred jobs of one
    /// owner waiting. The per-owner cap of 500 holds two minutes of the largest
    /// burst without dropping real tasks, and the global cap of 2000 holds four
    /// owners doing that at once; pending jobs are small, so both stay cheap.
    fn default() -> Self {
        Self {
            max_concurrent_jobs: 4,
            max_pending_jobs: 2000,
            owner_reserve: 2,
            max_pending_per_owner: 500,
            job_timeout: Duration::from_secs(120),
        }
    }
}

/// What happened to a detection job, as recorded on its span and the
/// `task_dedup.jobs` metric.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, strum::IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
pub enum JobOutcome {
    /// Queued; the job's final outcome is recorded when it ends.
    Queued,
    /// Ran to the end.
    Completed,
    /// Ran to the end, but the judge budget ran out, so some candidates went
    /// unjudged. The embedding was stored.
    JudgeBudgetExhausted,
    /// Not queued: the document already has a job queued or running.
    AlreadyQueued,
    /// Dropped: the owner already has the most pending jobs allowed.
    DroppedBacklog,
    /// Dropped: the queue is full.
    DroppedQueueFull,
    /// Dropped: the runner is shutting down.
    DroppedShutdown,
    /// Stopped at the job timeout.
    TimedOut,
    /// Failed with an error.
    Failed,
    /// Stopped by shutdown while running.
    Cancelled,
}

impl JobOutcome {
    fn as_str(self) -> &'static str {
        self.into()
    }
}

/// Running totals of job outcomes, for tests and diagnostics.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RunnerTally {
    /// Jobs finished, dropped or skipped, by outcome.
    pub outcomes: BTreeMap<JobOutcome, u64>,
}

impl RunnerTally {
    /// Enqueue calls accounted for so far.
    pub fn total(&self) -> u64 {
        self.outcomes.values().sum()
    }

    /// Jobs with `outcome`.
    pub fn count(&self, outcome: JobOutcome) -> u64 {
        self.outcomes.get(&outcome).copied().unwrap_or(0)
    }
}

type JobFuture = Pin<Box<dyn Future<Output = Result<Detection, TaskDedupError>> + Send>>;
type JobFn = dyn Fn(NewTask) -> JobFuture + Send + Sync;

/// Runs duplicate detection jobs on a bounded, fair worker pool.
#[derive(Clone)]
pub struct TaskDedupRunner {
    inner: Arc<RunnerInner>,
}

impl TaskDedupRunner {
    /// Starts the production runner: each job renders the task body from
    /// `markdown` (falling back to the title alone) and runs
    /// [`TaskDedupService::detect`]. Workers stop when `cancel` fires and are
    /// tracked by `tracker`.
    pub fn start<const DIMS: usize, E, V, R>(
        service: Arc<TaskDedupService<DIMS, E, V, R>>,
        markdown: Arc<dyn TaskMarkdownSource>,
        cancel: CancellationToken,
        tracker: &TaskTracker,
    ) -> Self
    where
        E: EmbeddingModel<DIMS> + Send + Sync + 'static,
        V: VectorStore<DIMS, Metadata = String, SearchParameters = TaskSearchParameters>
            + Send
            + Sync
            + 'static,
        V::Error: Into<anyhow::Error>,
        R: RerankModel<DIMS> + Send + Sync + 'static,
    {
        Self::with_config(
            TaskDedupRunnerConfig::default(),
            detection_job(service, markdown),
            cancel,
            tracker,
        )
    }

    /// Starts a runner with explicit limits and job.
    ///
    /// Not part of the supported consumer API: production uses
    /// [`start`](Self::start), which pins the limits. This exists for the
    /// crate's tests.
    #[doc(hidden)]
    pub fn with_config<F>(
        config: TaskDedupRunnerConfig,
        job: F,
        cancel: CancellationToken,
        tracker: &TaskTracker,
    ) -> Self
    where
        F: Fn(NewTask) -> JobFuture + Send + Sync + 'static,
    {
        let workers = config.max_concurrent_jobs.max(1);
        let (tally, _) = watch::channel(RunnerTally::default());
        let inner = Arc::new(RunnerInner {
            config,
            queue: Mutex::new(JobQueue::default()),
            wake: Notify::new(),
            job: Box::new(job),
            cancel,
            tally,
            metrics: DedupMetrics::global(),
        });
        for _ in 0..workers {
            tracker.spawn(work(inner.clone()));
        }
        Self { inner }
    }

    /// Queues duplicate detection for a new task and returns at once with
    /// [`JobOutcome::Queued`], or the outcome that kept it from being queued.
    ///
    /// The job's `task_dedup.detect` span starts here, as a child of the
    /// caller's span, so the trace runs from the create request through the
    /// job that outlives it.
    pub fn enqueue(&self, task: NewTask) -> JobOutcome {
        let span = tracing::info_span!(
            "task_dedup.detect",
            document_id = %task.document_id,
            team_id = Empty,
            queued_ms = Empty,
            outcome = Empty,
            candidates = Empty,
            judge_calls = Empty,
            judge_cache_hits = Empty,
            judge_timeouts = Empty,
            identical_matches = Empty,
            embedding_cached = Empty,
            component_size = Empty,
            pairs_upserted = Empty,
            otel.status_code = Empty,
        );
        if let Some(team_id) = task.team_id {
            span.record("team_id", tracing::field::display(team_id));
        }
        let document_id = task.document_id.clone();
        let outcome = self.inner.push(task, span.clone());
        if outcome != JobOutcome::Queued {
            span.record("outcome", outcome.as_str());
            tracing::warn!(
                parent: &span,
                document_id,
                outcome = outcome.as_str(),
                "task duplicate detection not queued"
            );
            self.inner.tally(outcome);
        }
        outcome
    }

    /// Jobs waiting to run.
    pub fn pending(&self) -> usize {
        self.inner.queue().pending
    }

    /// Watches the running outcome totals.
    pub fn subscribe(&self) -> watch::Receiver<RunnerTally> {
        self.inner.tally.subscribe()
    }
}

/// The production job: render the task body, then detect.
fn detection_job<const DIMS: usize, E, V, R>(
    service: Arc<TaskDedupService<DIMS, E, V, R>>,
    markdown: Arc<dyn TaskMarkdownSource>,
) -> impl Fn(NewTask) -> JobFuture + Send + Sync + 'static
where
    E: EmbeddingModel<DIMS> + Send + Sync + 'static,
    V: VectorStore<DIMS, Metadata = String, SearchParameters = TaskSearchParameters>
        + Send
        + Sync
        + 'static,
    V::Error: Into<anyhow::Error>,
    R: RerankModel<DIMS> + Send + Sync + 'static,
{
    move |mut task: NewTask| {
        let service = service.clone();
        let markdown = markdown.clone();
        Box::pin(async move {
            // The created document's body is rendered as embedding-format
            // markdown so the stored embedding matches the format the
            // composer's similarity search sends. `task` arrives with a
            // title-only body; when the render fails we keep that and embed
            // the title alone rather than embed wrong-format text.
            match markdown
                .embedding_markdown(&task.document_id)
                .instrument(tracing::info_span!("task_dedup.fetch_markdown"))
                .await
            {
                Ok(body) => task.markdown = body,
                Err(error) => tracing::warn!(
                    error = ?error,
                    document_id = %task.document_id,
                    "failed to fetch embedding markdown for task dedup; embedding title only"
                ),
            }
            service.detect(task).await
        })
    }
}

struct PendingJob {
    task: NewTask,
    queued_at: Instant,
    span: Span,
    /// `task_dedup.queued`, a child of `span` open while the job waits.
    queued_span: Span,
}

/// Pending jobs per owner, served round robin.
#[derive(Default)]
struct JobQueue {
    by_owner: HashMap<String, VecDeque<PendingJob>>,
    /// Owners with pending jobs, in serving order.
    rotation: VecDeque<String>,
    pending: usize,
    /// Documents with a job queued or running.
    in_flight: HashSet<String>,
}

struct RunnerInner {
    config: TaskDedupRunnerConfig,
    queue: Mutex<JobQueue>,
    wake: Notify,
    job: Box<JobFn>,
    cancel: CancellationToken,
    tally: watch::Sender<RunnerTally>,
    metrics: DedupMetrics,
}

impl RunnerInner {
    fn queue(&self) -> MutexGuard<'_, JobQueue> {
        self.queue
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
    }

    /// Queues `task`, returning [`JobOutcome::Queued`] or why it wasn't.
    fn push(&self, task: NewTask, span: Span) -> JobOutcome {
        let depth = {
            let mut queue = self.queue();
            // Checked under the lock: each worker's shutdown drain takes it
            // after cancel is set, so no job is queued after the last drain.
            if self.cancel.is_cancelled() {
                return JobOutcome::DroppedShutdown;
            }
            if queue.in_flight.contains(&task.document_id) {
                return JobOutcome::AlreadyQueued;
            }
            let owner_pending = queue.by_owner.get(&task.owner).map_or(0, VecDeque::len);
            if owner_pending >= self.config.max_pending_per_owner {
                return JobOutcome::DroppedBacklog;
            }
            let reserve_room = owner_pending < self.config.owner_reserve
                && queue.pending < self.config.hard_pending_cap();
            if queue.pending >= self.config.max_pending_jobs && !reserve_room {
                return JobOutcome::DroppedQueueFull;
            }
            if owner_pending == 0 {
                queue.rotation.push_back(task.owner.clone());
            }
            queue.in_flight.insert(task.document_id.clone());
            queue
                .by_owner
                .entry(task.owner.clone())
                .or_default()
                .push_back(PendingJob {
                    task,
                    queued_at: Instant::now(),
                    queued_span: tracing::info_span!(parent: &span, "task_dedup.queued"),
                    span,
                });
            queue.pending += 1;
            queue.pending
        };
        self.metrics.queue_depth(depth);
        self.wake.notify_one();
        JobOutcome::Queued
    }

    /// Takes the next owner's oldest job.
    fn pop(&self) -> Option<PendingJob> {
        let (job, depth) = {
            let mut queue = self.queue();
            let owner = queue.rotation.pop_front()?;
            let jobs = queue.by_owner.get_mut(&owner)?;
            let job = jobs.pop_front()?;
            if jobs.is_empty() {
                queue.by_owner.remove(&owner);
            } else {
                queue.rotation.push_back(owner);
            }
            queue.pending -= 1;
            (job, queue.pending)
        };
        self.metrics.queue_depth(depth);
        if depth > 0 {
            // A wake permit doesn't accumulate, so pass it on while work is
            // left for an idle worker.
            self.wake.notify_one();
        }
        Some(job)
    }

    async fn next_job(&self) -> PendingJob {
        loop {
            if let Some(job) = self.pop() {
                return job;
            }
            self.wake.notified().await;
        }
    }

    /// Runs one job under the job timeout and records what it did.
    async fn run(&self, job: PendingJob) -> JobOutcome {
        let PendingJob {
            task,
            queued_at,
            span,
            queued_span,
        } = job;
        drop(queued_span);
        span.record(
            "queued_ms",
            u64::try_from(queued_at.elapsed().as_millis()).unwrap_or(u64::MAX),
        );
        let result = tokio::time::timeout(self.config.job_timeout, (self.job)(task))
            .instrument(span.clone())
            .await;
        match result {
            Err(_elapsed) => JobOutcome::TimedOut,
            Ok(Err(error)) => {
                tracing::error!(parent: &span, error = ?error, "task duplicate detection failed");
                JobOutcome::Failed
            }
            Ok(Ok(detection)) => {
                let stats = detection.stats;
                span.record("candidates", stats.candidates);
                span.record("judge_calls", stats.judge_calls);
                span.record("judge_cache_hits", stats.judge_cache_hits);
                span.record("judge_timeouts", stats.judge_timeouts);
                span.record("identical_matches", stats.identical_matches);
                span.record("embedding_cached", stats.embedding_cached);
                span.record("component_size", stats.component_size);
                span.record("pairs_upserted", stats.pairs_upserted);
                if stats.judge_budget_exhausted {
                    JobOutcome::JudgeBudgetExhausted
                } else {
                    JobOutcome::Completed
                }
            }
        }
    }

    fn finish(&self, document_id: &str, span: &Span, outcome: JobOutcome) {
        self.queue().in_flight.remove(document_id);
        span.record("outcome", outcome.as_str());
        if matches!(outcome, JobOutcome::TimedOut | JobOutcome::Failed) {
            span.record("otel.status_code", "ERROR");
        }
        self.tally(outcome);
    }

    /// Drops every waiting job, recording [`JobOutcome::DroppedShutdown`] on
    /// its span so none closes without an outcome.
    fn drain_on_shutdown(&self) {
        while let Some(job) = self.pop() {
            let PendingJob { task, span, .. } = job;
            self.finish(&task.document_id, &span, JobOutcome::DroppedShutdown);
        }
    }

    fn tally(&self, outcome: JobOutcome) {
        self.metrics.job(outcome.as_str());
        self.tally.send_modify(|tally| {
            *tally.outcomes.entry(outcome).or_default() += 1;
        });
    }
}

/// One worker: runs jobs until the runner is cancelled, then drops the jobs
/// still waiting with [`JobOutcome::DroppedShutdown`].
///
/// A job that panics takes its worker down with it and leaves its document
/// marked in flight: panics aren't recovered (no `JoinError` handling), so the
/// pool runs one worker short until the process restarts.
async fn work(inner: Arc<RunnerInner>) {
    loop {
        let job = tokio::select! {
            biased;
            () = inner.cancel.cancelled() => {
                inner.drain_on_shutdown();
                return;
            }
            job = inner.next_job() => job,
        };
        let document_id = job.task.document_id.clone();
        let span = job.span.clone();
        let outcome = tokio::select! {
            biased;
            () = inner.cancel.cancelled() => JobOutcome::Cancelled,
            outcome = inner.run(job) => outcome,
        };
        inner.finish(&document_id, &span, outcome);
    }
}
