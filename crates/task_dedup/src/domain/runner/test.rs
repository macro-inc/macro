//! Runner tests: queue bounds, fairness, idempotency and timeouts against fake
//! jobs, and bursts of creates through the runner and the real service against
//! counting in-memory fakes.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use embedding::{
    Content, Embeddable, EmbeddingModel, KeyedEmbedding, LabeledEmbedding, Match, RerankModel,
    Reranked, SearchKey, SearchResults, VectorStore,
};
use tokio::sync::mpsc;
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;
use uuid::Uuid;

use super::{JobFuture, JobOutcome, RunnerTally, TaskDedupRunner, TaskDedupRunnerConfig};
use crate::EmbeddingMarkdown;
use crate::domain::models::{
    Detection, JudgeResult, MatchUpsert, NewTask, TaskDedupError, TaskDuplicate,
    TaskSearchParameters,
};
use crate::domain::ports::{
    TaskDedupNotifier, TaskDuplicateJudge, TaskMarkdownSource, TaskMatchRepo,
};
use crate::domain::service::{TaskDedupConfig, TaskDedupService};

fn task(document_id: &str, owner: &str) -> NewTask {
    NewTask {
        document_id: document_id.to_string(),
        owner: owner.to_string(),
        team_id: None,
        title: "burger".to_string(),
        markdown: EmbeddingMarkdown::empty(),
    }
}

/// A job that sleeps for `duration`, then reports its document id.
fn sleeping_job(
    duration: Duration,
) -> (
    impl Fn(NewTask) -> JobFuture + Send + Sync + 'static,
    mpsc::UnboundedReceiver<String>,
) {
    let (sender, receiver) = mpsc::unbounded_channel();
    let job = move |task: NewTask| -> JobFuture {
        let sender = sender.clone();
        Box::pin(async move {
            tokio::time::sleep(duration).await;
            let _ = sender.send(task.document_id);
            Ok(Detection::default())
        })
    };
    (job, receiver)
}

fn runner_with<F>(config: TaskDedupRunnerConfig, job: F) -> (TaskDedupRunner, CancellationToken)
where
    F: Fn(NewTask) -> JobFuture + Send + Sync + 'static,
{
    let cancel = CancellationToken::new();
    let runner = TaskDedupRunner::with_config(config, job, cancel.clone(), &TaskTracker::new());
    (runner, cancel)
}

async fn wait_for_total(runner: &TaskDedupRunner, total: u64) -> RunnerTally {
    runner
        .subscribe()
        .wait_for(|tally| tally.total() >= total)
        .await
        .expect("runner tally sender lives as long as the runner")
        .clone()
}

#[tokio::test(start_paused = true)]
async fn enqueueing_a_document_twice_runs_it_once() {
    let (job, mut done) = sleeping_job(Duration::from_secs(1));
    let (runner, _cancel) = runner_with(TaskDedupRunnerConfig::default(), job);

    assert_eq!(runner.enqueue(task("doc", "a")), JobOutcome::Queued);
    assert_eq!(runner.enqueue(task("doc", "a")), JobOutcome::AlreadyQueued);

    assert_eq!(done.recv().await.as_deref(), Some("doc"));
    let tally = wait_for_total(&runner, 2).await;
    assert_eq!(tally.count(JobOutcome::Completed), 1);
    assert_eq!(tally.count(JobOutcome::AlreadyQueued), 1);
    assert!(done.try_recv().is_err());

    // Once finished, the document can be queued again.
    assert_eq!(runner.enqueue(task("doc", "a")), JobOutcome::Queued);
}

#[tokio::test(start_paused = true)]
async fn a_job_past_the_timeout_ends_as_timed_out() {
    let (job, _done) = sleeping_job(Duration::from_secs(600));
    let (runner, _cancel) = runner_with(
        TaskDedupRunnerConfig {
            job_timeout: Duration::from_secs(120),
            ..TaskDedupRunnerConfig::default()
        },
        job,
    );
    let started = Instant::now();

    runner.enqueue(task("doc", "a"));
    let tally = wait_for_total(&runner, 1).await;

    assert_eq!(tally.count(JobOutcome::TimedOut), 1);
    assert_eq!(started.elapsed(), Duration::from_secs(120));
    assert_eq!(runner.enqueue(task("doc", "a")), JobOutcome::Queued);
}

#[tokio::test(start_paused = true)]
async fn a_failed_job_is_recorded() {
    let (runner, _cancel) = runner_with(TaskDedupRunnerConfig::default(), |_task| -> JobFuture {
        Box::pin(async { Err(TaskDedupError::MatchNotFound) })
    });

    runner.enqueue(task("doc", "a"));

    assert_eq!(
        wait_for_total(&runner, 1).await.count(JobOutcome::Failed),
        1
    );
}

#[tokio::test(start_paused = true)]
async fn over_limit_jobs_are_dropped_with_an_outcome() {
    let (job, _done) = sleeping_job(Duration::from_secs(1));
    let (runner, _cancel) = runner_with(
        TaskDedupRunnerConfig {
            max_pending_jobs: 4,
            max_pending_per_owner: 2,
            owner_reserve: 0,
            ..TaskDedupRunnerConfig::default()
        },
        job,
    );

    // Enqueued without yielding, so nothing has been taken off the queue yet.
    let outcomes = [
        runner.enqueue(task("a1", "a")),
        runner.enqueue(task("a2", "a")),
        runner.enqueue(task("a3", "a")),
        runner.enqueue(task("b1", "b")),
        runner.enqueue(task("c1", "c")),
        runner.enqueue(task("d1", "d")),
    ];

    assert_eq!(
        outcomes,
        [
            JobOutcome::Queued,
            JobOutcome::Queued,
            JobOutcome::DroppedBacklog,
            JobOutcome::Queued,
            JobOutcome::Queued,
            JobOutcome::DroppedQueueFull,
        ]
    );
    assert_eq!(runner.pending(), 4);
    let tally = wait_for_total(&runner, 6).await;
    assert_eq!(tally.count(JobOutcome::Completed), 4);
}

#[tokio::test(start_paused = true)]
async fn a_bursting_owner_does_not_starve_another() {
    let (job, mut done) = sleeping_job(Duration::from_secs(1));
    let config = TaskDedupRunnerConfig::default();
    let (runner, _cancel) = runner_with(config.clone(), job);
    let started = Instant::now();

    let a_outcomes = (0..2000)
        .map(|index| runner.enqueue(task(&format!("a{index}"), "a")))
        .collect::<Vec<_>>();
    assert_eq!(runner.enqueue(task("b", "b")), JobOutcome::Queued);

    let queued = a_outcomes
        .iter()
        .filter(|outcome| **outcome == JobOutcome::Queued)
        .count();
    assert_eq!(queued, config.max_pending_per_owner);

    // B's job is taken in the first round, behind at most one of A's.
    let mut finished_before_b = 0;
    loop {
        let document_id = done.recv().await.unwrap();
        if document_id == "b" {
            break;
        }
        finished_before_b += 1;
    }
    assert_eq!(started.elapsed(), Duration::from_secs(1));
    assert!(finished_before_b < config.max_concurrent_jobs);

    let tally = wait_for_total(&runner, 2001).await;
    assert_eq!(
        tally.count(JobOutcome::Completed),
        config.max_pending_per_owner as u64 + 1
    );
    assert_eq!(
        tally.count(JobOutcome::DroppedBacklog),
        2000 - config.max_pending_per_owner as u64
    );
}

#[tokio::test(start_paused = true)]
async fn shutdown_drops_new_jobs_and_records_every_waiting_one() {
    let (job, _done) = sleeping_job(Duration::from_secs(60));
    let (runner, cancel) = runner_with(
        TaskDedupRunnerConfig {
            max_concurrent_jobs: 1,
            ..TaskDedupRunnerConfig::default()
        },
        job,
    );

    runner.enqueue(task("running", "a"));
    runner.enqueue(task("waiting-1", "a"));
    runner.enqueue(task("waiting-2", "b"));
    tokio::time::sleep(Duration::from_secs(1)).await;
    cancel.cancel();

    let tally = wait_for_total(&runner, 3).await;
    assert_eq!(tally.count(JobOutcome::Cancelled), 1);
    assert_eq!(tally.count(JobOutcome::DroppedShutdown), 2);
    assert_eq!(runner.pending(), 0);
    assert_eq!(
        runner.enqueue(task("late", "a")),
        JobOutcome::DroppedShutdown
    );
}

#[tokio::test(start_paused = true)]
async fn light_owners_past_the_global_cap_stop_at_the_hard_cap() {
    let (job, _done) = sleeping_job(Duration::from_secs(1));
    let config = TaskDedupRunnerConfig {
        max_pending_jobs: 2,
        max_pending_per_owner: 2,
        owner_reserve: 2,
        ..TaskDedupRunnerConfig::default()
    };
    let (runner, _cancel) = runner_with(config.clone(), job);

    let outcomes = [
        runner.enqueue(task("a1", "a")),
        runner.enqueue(task("a2", "a")),
        runner.enqueue(task("b1", "b")),
        runner.enqueue(task("c1", "c")),
        runner.enqueue(task("d1", "d")),
    ];

    assert_eq!(
        outcomes,
        [
            JobOutcome::Queued,
            JobOutcome::Queued,
            JobOutcome::Queued,
            JobOutcome::Queued,
            JobOutcome::DroppedQueueFull,
        ]
    );
    assert_eq!(runner.pending(), config.hard_pending_cap());
}

#[tokio::test(start_paused = true)]
async fn a_full_queue_still_admits_a_light_owners_create() {
    let (job, mut done) = sleeping_job(Duration::from_secs(1));
    let config = TaskDedupRunnerConfig::default();
    let (runner, _cancel) = runner_with(config.clone(), job);

    // Four bursting owners fill the queue to its global cap.
    for owner in ["a", "b", "c", "d"] {
        for index in 0..config.max_pending_per_owner {
            let outcome = runner.enqueue(task(&format!("{owner}{index}"), owner));
            assert_eq!(outcome, JobOutcome::Queued);
        }
    }
    assert_eq!(runner.pending(), config.max_pending_jobs);
    assert_eq!(
        runner.enqueue(task("a-extra", "a")),
        JobOutcome::DroppedBacklog
    );

    // A fifth owner's single create is admitted and runs in the next round.
    let started = Instant::now();
    assert_eq!(runner.enqueue(task("e", "e")), JobOutcome::Queued);
    // Its reserve is small: past it, the full queue drops.
    assert_eq!(runner.enqueue(task("f1", "f")), JobOutcome::Queued);
    assert_eq!(runner.enqueue(task("f2", "f")), JobOutcome::Queued);
    assert_eq!(
        runner.enqueue(task("f3", "f")),
        JobOutcome::DroppedQueueFull
    );

    loop {
        if done.recv().await.unwrap() == "e" {
            break;
        }
    }
    // The four workers take a, b, c and d first; e is next in the rotation.
    assert_eq!(started.elapsed(), Duration::from_secs(2));
}

// ---------------------------------------------------------------------------
// Bursts through the runner and the real service
// ---------------------------------------------------------------------------

const DIMS: usize = 4;

/// Simulated latencies, so jobs overlap the way they do against real
/// providers.
const EMBED_LATENCY: Duration = Duration::from_millis(50);
const RERANK_LATENCY: Duration = Duration::from_millis(50);

/// Provider latencies a [`World`]'s fakes simulate.
#[derive(Clone, Copy)]
struct Latency {
    embed: Duration,
    rerank: Duration,
}

impl Default for Latency {
    fn default() -> Self {
        Self {
            embed: EMBED_LATENCY,
            rerank: RERANK_LATENCY,
        }
    }
}
const JUDGE_LATENCY: Duration = Duration::from_millis(300);
const DB_LATENCY: Duration = Duration::from_millis(2);

/// Counts of everything the burst cost.
#[derive(Default)]
struct Counters {
    embed_calls: AtomicUsize,
    rerank_calls: AtomicUsize,
    judge_calls: AtomicUsize,
    db_round_trips: AtomicUsize,
    match_rows_written: AtomicUsize,
    max_rows_per_statement: AtomicUsize,
}

impl Counters {
    fn get(counter: &AtomicUsize) -> usize {
        counter.load(Ordering::SeqCst)
    }

    async fn round_trip(&self) {
        self.db_round_trips.fetch_add(1, Ordering::SeqCst);
        tokio::time::sleep(DB_LATENCY).await;
    }
}

struct StoredTask {
    document_id: String,
    owner: String,
    fields: Vec<(SearchKey, String, [f32; DIMS])>,
}

#[derive(Clone, Copy)]
struct Edge {
    active: bool,
    score: f64,
    created: u64,
}

/// In-memory task corpus and match graph, standing in for Postgres with the
/// same semantics the SQL has: owner scoping, dismissed-pair exclusion, an
/// upsert that leaves dismissed pairs dismissed, a component walk that stops
/// at its limit, and a per-document trim.
#[derive(Default)]
struct World {
    latency: Latency,
    counters: Counters,
    owners: Mutex<HashMap<String, String>>,
    tasks: Mutex<Vec<StoredTask>>,
    edges: Mutex<BTreeMap<(String, String), Edge>>,
    adjacency: Mutex<HashMap<String, BTreeSet<String>>>,
    sequence: AtomicUsize,
    /// When each new task's candidate search ran.
    searched: Mutex<HashMap<String, Instant>>,
}

impl World {
    fn create_document(&self, document_id: &str, owner: &str) {
        self.owners
            .lock()
            .unwrap()
            .insert(document_id.to_string(), owner.to_string());
    }

    fn set_active(&self, left: &str, right: &str, active: bool) {
        let mut adjacency = self.adjacency.lock().unwrap();
        for (from, to) in [(left, right), (right, left)] {
            let neighbors = adjacency.entry(from.to_string()).or_default();
            if active {
                neighbors.insert(to.to_string());
            } else {
                neighbors.remove(to);
            }
        }
    }

    fn searched_at(&self, document_id: &str) -> Option<Instant> {
        self.searched.lock().unwrap().get(document_id).copied()
    }

    fn active_edges(&self) -> usize {
        self.edges
            .lock()
            .unwrap()
            .values()
            .filter(|edge| edge.active)
            .count()
    }

    fn max_active_per_document(&self) -> usize {
        self.adjacency
            .lock()
            .unwrap()
            .values()
            .map(BTreeSet::len)
            .max()
            .unwrap_or(0)
    }
}

/// A vector for `text` that equals another's exactly when the texts match up
/// to case and whitespace.
fn fake_vector(text: &str) -> [f32; DIMS] {
    let folded = text
        .split_whitespace()
        .map(str::to_lowercase)
        .collect::<Vec<_>>()
        .join(" ");
    let mut vector = [0.0; DIMS];
    for (index, byte) in folded.bytes().enumerate() {
        vector[index % DIMS] += f32::from(byte) * (index as f32 + 1.0);
    }
    vector
}

#[derive(Clone)]
struct WorldDb(Arc<World>);

impl VectorStore<DIMS> for WorldDb {
    type Error = anyhow::Error;
    type Metadata = String;
    type SearchParameters = TaskSearchParameters;

    async fn upsert_embeddings<'a>(
        &self,
        metadata: String,
        embeddings: Vec<LabeledEmbedding<'a, DIMS>>,
    ) -> anyhow::Result<()> {
        self.0.counters.round_trip().await;
        let owner = self
            .0
            .owners
            .lock()
            .unwrap()
            .get(&metadata)
            .cloned()
            .unwrap_or_default();
        self.0.tasks.lock().unwrap().push(StoredTask {
            document_id: metadata,
            owner,
            fields: embeddings
                .into_iter()
                .map(|field| {
                    (
                        field.search_key,
                        field.content.as_ref().to_string(),
                        field.embedding,
                    )
                })
                .collect(),
        });
        Ok(())
    }

    async fn cosine_search(
        &self,
        query: Vec<KeyedEmbedding<DIMS>>,
        params: TaskSearchParameters,
    ) -> anyhow::Result<Vec<SearchResults<String, DIMS>>> {
        self.0.counters.round_trip().await;
        if let Some(document_id) = &params.exclude_document_id {
            self.0
                .searched
                .lock()
                .unwrap()
                .insert(document_id.clone(), Instant::now());
        }
        let edges = self.0.edges.lock().unwrap();
        let tasks = self.0.tasks.lock().unwrap();
        let mut scored = tasks
            .iter()
            .rev()
            .filter(|stored| stored.owner == params.owner)
            .filter(|stored| params.exclude_document_id.as_deref() != Some(&stored.document_id))
            .filter(|stored| {
                let Some(exclude) = params.exclude_document_id.as_deref() else {
                    return true;
                };
                let (left, right) =
                    crate::domain::service::ordered_pair(exclude, &stored.document_id);
                !params.exclude_dismissed
                    || edges
                        .get(&(left.to_string(), right.to_string()))
                        .is_none_or(|edge| edge.active)
            })
            .map(|stored| {
                let matches = stored
                    .fields
                    .iter()
                    .map(|(search_key, content, embedding)| {
                        let same = query.iter().any(|q| q.embedding == *embedding);
                        Match {
                            score: if same { 1.0 } else { 0.6 },
                            embedding: LabeledEmbedding {
                                search_key,
                                content: Content::Owned(content.clone()),
                                embedding: *embedding,
                            },
                        }
                    })
                    .collect::<Vec<_>>();
                SearchResults {
                    metadata: stored.document_id.clone(),
                    matches,
                }
            })
            .collect::<Vec<_>>();
        let best = |result: &SearchResults<String, DIMS>| {
            result
                .matches
                .iter()
                .map(|matched| matched.score)
                .fold(f32::NEG_INFINITY, f32::max)
        };
        // Stable: equal scores keep newest first.
        scored.sort_by(|a, b| best(b).total_cmp(&best(a)));
        scored.truncate(usize::try_from(params.limit).unwrap());
        Ok(scored)
    }
}

#[async_trait]
impl TaskMatchRepo for WorldDb {
    async fn upsert_matches(&self, matches: &[MatchUpsert]) -> Result<(), TaskDedupError> {
        self.0.counters.round_trip().await;
        let counters = &self.0.counters;
        counters
            .match_rows_written
            .fetch_add(matches.len(), Ordering::SeqCst);
        counters
            .max_rows_per_statement
            .fetch_max(matches.len(), Ordering::SeqCst);
        let mut edges = self.0.edges.lock().unwrap();
        for upsert in matches {
            let key = (upsert.task_id.clone(), upsert.duplicate_task_id.clone());
            let created = self.0.sequence.fetch_add(1, Ordering::SeqCst) as u64;
            let edge = edges.entry(key).or_insert(Edge {
                active: true,
                score: upsert.vector_score,
                created,
            });
            if edge.active {
                edge.score = upsert.vector_score;
                self.0
                    .set_active(&upsert.task_id, &upsert.duplicate_task_id, true);
            }
        }
        Ok(())
    }

    async fn active_duplicate_component(
        &self,
        document_ids: &[String],
        limit: i64,
    ) -> Result<Vec<String>, TaskDedupError> {
        self.0.counters.round_trip().await;
        let limit = usize::try_from(limit).unwrap();
        let adjacency = self.0.adjacency.lock().unwrap();
        let mut component: Vec<String> = Vec::new();
        let mut queue = std::collections::VecDeque::new();
        for seed in document_ids {
            if !component.contains(seed) {
                component.push(seed.clone());
                queue.push_back(seed.clone());
            }
        }
        while let Some(document_id) = queue.pop_front() {
            if component.len() >= limit {
                break;
            }
            for neighbor in adjacency.get(&document_id).into_iter().flatten() {
                if component.len() >= limit {
                    break;
                }
                if !component.contains(neighbor) {
                    component.push(neighbor.clone());
                    queue.push_back(neighbor.clone());
                }
            }
        }
        component.truncate(limit);
        Ok(component)
    }

    async fn trim_matches(&self, document_id: &str, limit: i64) -> Result<(), TaskDedupError> {
        self.0.counters.round_trip().await;
        let mut edges = self.0.edges.lock().unwrap();
        let mut active = edges
            .iter()
            .filter(|((left, right), edge)| {
                edge.active && (left == document_id || right == document_id)
            })
            .map(|(key, edge)| (key.clone(), *edge))
            .collect::<Vec<_>>();
        active
            .sort_by(|(_, a), (_, b)| b.score.total_cmp(&a.score).then(b.created.cmp(&a.created)));
        for ((left, right), _) in active.into_iter().skip(usize::try_from(limit).unwrap()) {
            if let Some(edge) = edges.get_mut(&(left.clone(), right.clone())) {
                edge.active = false;
            }
            self.0.set_active(&left, &right, false);
        }
        Ok(())
    }

    async fn active_duplicates(
        &self,
        document_id: &str,
    ) -> Result<Vec<TaskDuplicate>, TaskDedupError> {
        self.0.counters.round_trip().await;
        let adjacency = self.0.adjacency.lock().unwrap();
        Ok(adjacency
            .get(document_id)
            .into_iter()
            .flatten()
            .take(10)
            .map(|other| TaskDuplicate {
                id: Uuid::nil(),
                task_id: other.clone(),
                task_name: other.clone(),
                vector_score: 1.0,
                judge_reason: None,
            })
            .collect())
    }

    async fn dismiss_match(
        &self,
        _document_id: &str,
        _match_id: Uuid,
        _dismissed_by: &str,
    ) -> Result<bool, TaskDedupError> {
        Ok(false)
    }

    async fn match_contains(
        &self,
        _document_id: &str,
        _match_id: Uuid,
    ) -> Result<bool, TaskDedupError> {
        Ok(false)
    }

    async fn match_document_ids(&self, _match_id: Uuid) -> Result<Vec<String>, TaskDedupError> {
        Ok(Vec::new())
    }

    async fn dismiss_match_by_id(&self, _match_id: Uuid) -> Result<(), TaskDedupError> {
        Ok(())
    }

    async fn task_names(
        &self,
        _document_ids: &[String],
    ) -> Result<HashMap<String, String>, TaskDedupError> {
        Ok(HashMap::new())
    }
}

struct CountingEmbedder(Arc<World>);

impl EmbeddingModel<DIMS> for CountingEmbedder {
    async fn embed(
        &self,
        content: &(dyn Embeddable + Sync),
    ) -> anyhow::Result<Vec<LabeledEmbedding<'static, DIMS>>> {
        self.0.counters.embed_calls.fetch_add(1, Ordering::SeqCst);
        tokio::time::sleep(self.0.latency.embed).await;
        Ok(content
            .embedding_content()
            .into_iter()
            .map(|(search_key, text)| LabeledEmbedding {
                search_key,
                embedding: fake_vector(text.as_ref()),
                content: Content::Owned(text.into_owned()),
            })
            .collect())
    }
}

/// Keeps vector order; counts calls.
struct CountingReranker(Arc<World>);

impl RerankModel<DIMS> for CountingReranker {
    async fn rerank<'a, T: Send>(
        &self,
        _query: Content<'a>,
        candidates: Vec<SearchResults<T, DIMS>>,
    ) -> anyhow::Result<Vec<Reranked<T>>> {
        self.0.counters.rerank_calls.fetch_add(1, Ordering::SeqCst);
        tokio::time::sleep(self.0.latency.rerank).await;
        Ok(candidates
            .into_iter()
            .map(|result| Reranked {
                item: result.metadata,
                score: 1.0,
            })
            .collect())
    }
}

/// Calls two tasks duplicates when both mention a burger.
struct CountingJudge(Arc<World>);

#[async_trait]
impl TaskDuplicateJudge for CountingJudge {
    async fn judge(&self, left: &str, right: &str) -> JudgeResult {
        self.0.counters.judge_calls.fetch_add(1, Ordering::SeqCst);
        tokio::time::sleep(JUDGE_LATENCY).await;
        let burger = |text: &str| text.to_lowercase().contains("burger");
        JudgeResult {
            is_duplicate: burger(left) && burger(right),
            model: Some("counting-judge".to_string()),
            reason: Some("both order a burger".to_string()),
            fallback: false,
        }
    }
}

struct NoopNotifier;

#[async_trait]
impl TaskDedupNotifier for NoopNotifier {
    async fn notify_matches_updated(&self, _document_id: &str) -> anyhow::Result<()> {
        Ok(())
    }
}

/// Task bodies are empty, like an agent creating title-only tasks.
struct EmptyMarkdown;

#[async_trait]
impl TaskMarkdownSource for EmptyMarkdown {
    async fn embedding_markdown(&self, _document_id: &str) -> anyhow::Result<EmbeddingMarkdown> {
        tokio::time::sleep(DB_LATENCY).await;
        Ok(EmbeddingMarkdown::empty())
    }
}

fn burst_runner(world: &Arc<World>) -> TaskDedupRunner {
    burst_runner_with(world, TaskDedupConfig::default())
}

fn burst_runner_with(world: &Arc<World>, config: TaskDedupConfig) -> TaskDedupRunner {
    let service = Arc::new(TaskDedupService::with_config(
        config,
        CountingEmbedder(world.clone()),
        WorldDb(world.clone()),
        CountingReranker(world.clone()),
        Arc::new(CountingJudge(world.clone())),
        Arc::new(NoopNotifier),
        Arc::new(WorldDb(world.clone())),
    ));
    TaskDedupRunner::start(
        service,
        Arc::new(EmptyMarkdown),
        CancellationToken::new(),
        &TaskTracker::new(),
    )
}

/// Creates `count` tasks for `owner`, one every `interval`, titled in turn
/// from `titles`, and waits for every job to finish.
async fn burst(
    world: &Arc<World>,
    runner: &TaskDedupRunner,
    owner: &str,
    count: usize,
    interval: Duration,
    titles: &[&str],
) -> RunnerTally {
    for index in 0..count {
        let document_id = format!("{owner}-{index:05}");
        world.create_document(&document_id, owner);
        let outcome = runner.enqueue(NewTask {
            title: titles[index % titles.len()].to_string(),
            ..task(&document_id, owner)
        });
        assert_eq!(outcome, JobOutcome::Queued, "{document_id}");
        tokio::time::sleep(interval).await;
    }
    wait_for_total(runner, count as u64).await
}

fn report(label: &str, count: usize, world: &World) {
    let counters = &world.counters;
    println!(
        "{label}: creates={count} embed_calls={} rerank_calls={} judge_calls={} \
         match_rows_written={} max_rows_per_statement={} db_round_trips={} \
         active_matches={} max_active_per_task={}",
        Counters::get(&counters.embed_calls),
        Counters::get(&counters.rerank_calls),
        Counters::get(&counters.judge_calls),
        Counters::get(&counters.match_rows_written),
        Counters::get(&counters.max_rows_per_statement),
        Counters::get(&counters.db_round_trips),
        world.active_edges(),
        world.max_active_per_document(),
    );
}

#[tokio::test(start_paused = true)]
async fn an_identical_burst_makes_one_embedding_call_and_no_judge_calls() {
    const CREATES: usize = 2000;
    let world = Arc::new(World::default());
    let runner = burst_runner(&world);
    let config = TaskDedupConfig::default();

    // 600 creates a minute, four times the burst that swamped dev.
    let tally = burst(
        &world,
        &runner,
        "agent",
        CREATES,
        Duration::from_millis(100),
        &["burger"],
    )
    .await;
    report("identical burst", CREATES, &world);

    assert_eq!(tally.count(JobOutcome::Completed), CREATES as u64);
    let counters = &world.counters;
    assert_eq!(Counters::get(&counters.embed_calls), 1);
    assert_eq!(Counters::get(&counters.judge_calls), 0);
    // Only the first creates, before ten identical tasks exist, rerank.
    assert!(Counters::get(&counters.rerank_calls) < config.max_judge_candidates);

    // Writes grow linearly: one statement per create, never more rows than
    // the closure of a capped component.
    let cap = config.component_cap();
    let closure_rows = cap * (cap - 1) / 2;
    let duplicate_limit = usize::try_from(config.duplicate_limit).unwrap();
    assert!(Counters::get(&counters.max_rows_per_statement) <= closure_rows);
    assert!(Counters::get(&counters.match_rows_written) <= CREATES * closure_rows);
    // Store, search, component, upsert, and a trim and a read per changed
    // document.
    assert!(Counters::get(&counters.db_round_trips) <= CREATES * (4 + 2 * cap));
    // Trims keep each task at its limit once the burst has drained.
    assert!(world.max_active_per_document() <= duplicate_limit);
}

#[tokio::test(start_paused = true)]
async fn a_near_identical_burst_judges_each_pair_of_variants_once() {
    const CREATES: usize = 300;
    let world = Arc::new(World::default());
    let runner = burst_runner(&world);

    let tally = burst(
        &world,
        &runner,
        "agent",
        CREATES,
        Duration::from_secs(1),
        &["burger", "Burger please", "order a burger"],
    )
    .await;
    report("near-identical burst", CREATES, &world);

    assert_eq!(tally.count(JobOutcome::Completed), CREATES as u64);
    let counters = &world.counters;
    // One embedding per variant, one verdict per ordered pair of variants.
    assert_eq!(Counters::get(&counters.embed_calls), 3);
    assert_eq!(Counters::get(&counters.judge_calls), 6);
}

#[tokio::test(start_paused = true)]
async fn another_owners_create_gets_its_duplicates_during_a_burst() {
    let world = Arc::new(World::default());
    let runner = burst_runner(&world);

    // An existing task of B's that B's new task duplicates.
    world.create_document("b-existing", "b");
    runner.enqueue(NewTask {
        title: "order a burger".to_string(),
        ..task("b-existing", "b")
    });
    wait_for_total(&runner, 1).await;

    // A floods the queue, then B creates one task.
    for index in 0..2000 {
        let document_id = format!("a-{index:05}");
        world.create_document(&document_id, "a");
        runner.enqueue(task(&document_id, "a"));
    }
    world.create_document("b-new", "b");
    let started = Instant::now();
    assert_eq!(runner.enqueue(task("b-new", "b")), JobOutcome::Queued);

    let mut tally = runner.subscribe();
    tally
        .wait_for(|_| world.adjacency.lock().unwrap().contains_key("b-new"))
        .await
        .unwrap();
    // Taken in the first round despite A's backlog: one job's worth of time.
    assert!(started.elapsed() < Duration::from_secs(2));
    let neighbors = world.adjacency.lock().unwrap()["b-new"].clone();
    assert_eq!(neighbors, BTreeSet::from(["b-existing".to_string()]));
}

#[tokio::test(start_paused = true)]
async fn a_prod_sized_burst_with_a_spent_judge_budget_drops_nothing() {
    // The largest single-owner bursts production sees: 250 distinct tasks in a
    // minute. With the judge budget spent each job still embeds, searches and
    // reranks: about 1 s, taken as 1.5 s here for slow provider calls, so four
    // workers drain 160 a minute and fall behind the burst.
    const CREATES: usize = 250;
    let world = Arc::new(World {
        latency: Latency {
            embed: Duration::from_millis(700),
            rerank: Duration::from_millis(800),
        },
        ..World::default()
    });
    let runner = burst_runner_with(
        &world,
        TaskDedupConfig {
            judge_budget_per_owner_per_minute: 0,
            ..TaskDedupConfig::default()
        },
    );
    let interval = Duration::from_secs(60) / CREATES as u32;

    let mut peak_pending = 0;
    let mut other_owner_started = None;
    for index in 0..CREATES {
        let document_id = format!("a-{index:05}");
        world.create_document(&document_id, "a");
        let outcome = runner.enqueue(NewTask {
            title: format!("follow up on order {index}"),
            ..task(&document_id, "a")
        });
        assert_eq!(outcome, JobOutcome::Queued, "{document_id}");
        if index == CREATES / 2 {
            // Another owner creates one task mid-burst.
            world.create_document("b-new", "b");
            assert_eq!(runner.enqueue(task("b-new", "b")), JobOutcome::Queued);
            other_owner_started = Some(Instant::now());
        }
        peak_pending = peak_pending.max(runner.pending());
        tokio::time::sleep(interval).await;
    }
    let tally = wait_for_total(&runner, CREATES as u64 + 1).await;
    report("prod-sized burst, judge budget spent", CREATES, &world);

    assert_eq!(tally.count(JobOutcome::DroppedBacklog), 0);
    assert_eq!(tally.count(JobOutcome::DroppedQueueFull), 0);
    // Every job past the first had candidates it couldn't judge.
    assert_eq!(
        tally.count(JobOutcome::JudgeBudgetExhausted),
        CREATES as u64 - 1
    );
    assert_eq!(Counters::get(&world.counters.judge_calls), 0);
    // Every task stored its embedding.
    assert_eq!(world.tasks.lock().unwrap().len(), CREATES + 1);
    // The backlog outgrew the old per-owner cap of 50 jobs.
    assert!(peak_pending > 50, "peak pending {peak_pending}");
    // B's task (no candidates, so it completes) ran within a couple of jobs
    // of being created, not behind A's backlog.
    let b_completed_at = world.searched_at("b-new").expect("b's job ran");
    let waited = b_completed_at - other_owner_started.unwrap();
    println!("peak_pending={peak_pending} other_owner_waited={waited:?}");
    assert!(waited < Duration::from_secs(3), "b waited {waited:?}");
}
