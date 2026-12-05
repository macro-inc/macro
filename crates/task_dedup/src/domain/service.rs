//! Domain service for task duplicate detection.

#[cfg(test)]
mod test;

use std::borrow::Cow;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use embedding::entity::Task;
use embedding::{
    Content, Embeddable, Embedding, EmbeddingModel, KeyedEmbedding, LabeledEmbedding, RerankModel,
    SearchKey, SearchResults, VectorStore,
};
use futures::StreamExt;
use lexical_client::parse_markdown::EmbeddingMarkdown;
use tracing::Instrument;
use tracing::field::Empty;
use uuid::Uuid;

use super::budget::JudgeBudget;
use super::cache::TtlCache;
use super::content::ContentKey;
use super::models::{
    Detection, DetectionStats, JudgeResult, MatchUpsert, NewTask, TaskDedupError, TaskDuplicate,
    TaskSearchParameters, TaskSimilarityResult,
};
use super::ports::{TaskDedupNotifier, TaskDuplicateJudge, TaskMatchRepo};
use super::telemetry::DedupMetrics;

/// Judge reason for a candidate whose normalized title and body equal the new
/// task's; such candidates are duplicates without a judge call.
const IDENTICAL_REASON: &str = "identical title and body";

/// Judge reason for a candidate whose judge call outran `judge_timeout`.
const JUDGE_TIMEOUT_REASON: &str = "judge timed out; treated as not duplicate";

/// What a detection rerank does when the reranker outruns `provider_timeout`.
#[derive(Debug, Clone, Copy)]
enum RerankTimeout {
    /// Fail the call (the draft similarity search has no other ordering).
    Fail,
    /// Keep the candidates in vector-similarity order.
    VectorOrder,
}

/// Search keys [`Task`] embeds its title and body under.
const TITLE_KEY: &str = "title";
const BODY_KEY: &str = "body";

/// Configuration for the task duplicate detection pipeline.
#[derive(Debug, Clone)]
pub struct TaskDedupConfig {
    /// Embedding model identifier persisted with embedding rows.
    pub embedding_model: String,
    /// Maximum vector candidates to retrieve.
    pub vector_candidate_limit: i64,
    /// Maximum active duplicate matches to keep per task.
    pub duplicate_limit: i64,
    /// Minimum vector similarity for a candidate to be considered.
    pub min_vector_similarity: f64,
    /// Minimum rerank score (a Cohere relevance score in production) for a
    /// result to be returned from the draft similarity search. That path has no
    /// LLM judge to weed out weak candidates, so the reranker's score is the
    /// only relevance gate; it is tuned low (from the
    /// `eval_similarity_rerank_floor` sweep, which scores with the production
    /// Cohere reranker) so recall on the labeled corpus stays at 100%.
    /// Detection is unaffected — its candidates are gated by the judge instead.
    pub min_rerank_score: f64,
    /// Maximum candidates sent to the LLM judge per new task, in vector-score
    /// order. Bounds judge calls now that the cheap lexical pre-filter is gone.
    pub max_judge_candidates: usize,
    /// Maximum judge calls in flight at once for a single new task. Judge calls
    /// are independent, so they run concurrently up to this limit; match
    /// persistence stays sequential regardless.
    pub judge_concurrency: usize,
    /// Embeddings kept in memory, keyed by normalized task content, so a burst
    /// of identical tasks makes one embedding call.
    pub embedding_cache_capacity: usize,
    /// Judge verdicts kept in memory, keyed by the normalized contents of the
    /// new task and the candidate.
    pub verdict_cache_capacity: usize,
    /// How long a cached embedding or verdict stays valid.
    pub cache_ttl: Duration,
    /// Judge calls one owner's new tasks may make per minute. Past it, a new
    /// task's embedding is still stored but the candidates it couldn't judge
    /// are skipped for good, not retried later.
    pub judge_budget_per_owner_per_minute: u32,
    /// Judge calls all new tasks together may make per minute, per process: a
    /// hard bound that includes the light-owner reserve below.
    pub judge_budget_global_per_minute: u32,
    /// Part of the global judge budget held back for light owners: an owner's
    /// first `max_judge_candidates` calls in the window may use it once the
    /// rest of the global budget is spent, so heavy owners can't starve a
    /// person's single create.
    pub judge_budget_light_reserve_per_minute: u32,
    /// Longest one judge call may take; past it the candidate gets a fallback
    /// not-duplicate verdict, which is never cached.
    pub judge_timeout: Duration,
    /// Longest one embedding or rerank call may take. A slow embedding fails
    /// the run; a slow rerank falls back to vector-similarity order.
    pub provider_timeout: Duration,
}

impl TaskDedupConfig {
    /// Largest duplicate component a new task's matches are closed over:
    /// enough for the new task, its judged duplicates and their neighbors. A
    /// larger component only links the new task to its judged duplicates, so
    /// the pairs written per task stay bounded instead of growing with the
    /// square of the component.
    pub fn component_cap(&self) -> usize {
        usize::try_from(self.duplicate_limit.max(0))
            .unwrap_or(usize::MAX)
            .saturating_mul(2)
            .saturating_add(1)
    }
}

impl Default for TaskDedupConfig {
    fn default() -> Self {
        Self {
            embedding_model: "text-embedding-3-small".to_string(),
            vector_candidate_limit: 24,
            duplicate_limit: 10,
            min_vector_similarity: 0.35,
            min_rerank_score: 0.05,
            max_judge_candidates: 10,
            judge_concurrency: 4,
            embedding_cache_capacity: 1024,
            verdict_cache_capacity: 1024,
            cache_ttl: Duration::from_secs(10 * 60),
            judge_budget_per_owner_per_minute: 60,
            judge_budget_global_per_minute: 300,
            judge_budget_light_reserve_per_minute: 40,
            judge_timeout: Duration::from_secs(20),
            provider_timeout: Duration::from_secs(15),
        }
    }
}

/// A candidate task surfaced by vector retrieval, collapsed from the per-field
/// [`SearchResults`] into a single score and a reconstructed text used for
/// reranking and judging.
struct Candidate {
    document_id: String,
    /// The candidate's stored field contents joined back together.
    content: String,
    /// Best cosine similarity across the query × stored field cross-product.
    vector_score: f64,
    /// The candidate's normalized title and body.
    key: ContentKey,
}

/// Field embeddings cached for one normalized task content.
type CachedEmbedding<const DIMS: usize> = Arc<[(SearchKey, Embedding<DIMS>)]>;

/// Task duplicate detection service.
///
/// Embedding (`E`), vector storage (`V`), and reranking (`R`) are supplied by the
/// [`embedding`] crate's traits. They are generic rather than `dyn` because those
/// traits use return-position `impl Trait` / associated types and are not
/// object-safe. The judge, notifier, and match repo remain `dyn` ports.
#[derive(Clone)]
pub struct TaskDedupService<const DIMS: usize, E, V, R> {
    config: TaskDedupConfig,
    embedder: E,
    vector_db: V,
    reranker: R,
    judge: Arc<dyn TaskDuplicateJudge>,
    notifier: Arc<dyn TaskDedupNotifier>,
    matches: Arc<dyn TaskMatchRepo>,
    embedding_cache: Arc<TtlCache<ContentKey, CachedEmbedding<DIMS>>>,
    verdict_cache: Arc<TtlCache<(ContentKey, ContentKey), JudgeResult>>,
    judge_budget: Arc<JudgeBudget>,
    metrics: DedupMetrics,
}

impl<const DIMS: usize, E, V, R> TaskDedupService<DIMS, E, V, R>
where
    E: EmbeddingModel<DIMS> + Send + Sync,
    V: VectorStore<DIMS, Metadata = String, SearchParameters = TaskSearchParameters> + Send + Sync,
    V::Error: Into<anyhow::Error>,
    R: RerankModel<DIMS> + Send + Sync,
{
    /// Creates a service with the production configuration.
    ///
    /// The pipeline owns its tuning: consumers get the pinned
    /// [`TaskDedupConfig::default`] and cannot vary it. Tests that need to
    /// exercise non-default limits use [`with_config`](Self::with_config).
    pub fn new(
        embedder: E,
        vector_db: V,
        reranker: R,
        judge: Arc<dyn TaskDuplicateJudge>,
        notifier: Arc<dyn TaskDedupNotifier>,
        matches: Arc<dyn TaskMatchRepo>,
    ) -> Self {
        Self::with_config(
            TaskDedupConfig::default(),
            embedder,
            vector_db,
            reranker,
            judge,
            notifier,
            matches,
        )
    }

    /// Creates a service with an explicit config.
    ///
    /// Not part of the supported consumer API — production builds the service
    /// with [`new`](Self::new), which pins the config. This exists only for the
    /// crate's own unit tests and semantic evals, e.g. to widen the candidate
    /// limits when measuring retrieval recall beyond the production top-k.
    #[doc(hidden)]
    pub fn with_config(
        config: TaskDedupConfig,
        embedder: E,
        vector_db: V,
        reranker: R,
        judge: Arc<dyn TaskDuplicateJudge>,
        notifier: Arc<dyn TaskDedupNotifier>,
        matches: Arc<dyn TaskMatchRepo>,
    ) -> Self {
        Self {
            embedding_cache: Arc::new(TtlCache::new(
                config.embedding_cache_capacity,
                config.cache_ttl,
            )),
            verdict_cache: Arc::new(TtlCache::new(
                config.verdict_cache_capacity,
                config.cache_ttl,
            )),
            judge_budget: Arc::new(JudgeBudget::new(
                config.judge_budget_per_owner_per_minute,
                config.judge_budget_global_per_minute,
                config.judge_budget_light_reserve_per_minute,
                u32::try_from(config.max_judge_candidates).unwrap_or(u32::MAX),
            )),
            metrics: DedupMetrics::global(),
            config,
            embedder,
            vector_db,
            reranker,
            judge,
            notifier,
            matches,
        }
    }

    /// Lists active duplicate matches for a document.
    pub async fn active_duplicates(
        &self,
        document_id: &str,
    ) -> Result<Vec<TaskDuplicate>, TaskDedupError> {
        self.matches.active_duplicates(document_id).await
    }

    /// Dismisses visible matches.
    pub async fn dismiss_matches(
        &self,
        document_id: &str,
        match_ids: &[Uuid],
        dismissed_by: &str,
    ) -> Result<(), TaskDedupError> {
        let unique_match_ids = match_ids.iter().copied().collect::<HashSet<_>>();
        if unique_match_ids.is_empty() {
            return Ok(());
        }

        let mut affected_document_ids = HashSet::new();
        for match_id in &unique_match_ids {
            if !self.matches.match_contains(document_id, *match_id).await? {
                return Err(TaskDedupError::MatchNotFound);
            }
            affected_document_ids.extend(self.match_document_ids(*match_id).await?);
        }

        for match_id in unique_match_ids {
            let dismissed = self
                .matches
                .dismiss_match(document_id, match_id, dismissed_by)
                .await?;
            if !dismissed {
                return Err(TaskDedupError::MatchNotFound);
            }
        }

        self.notify_documents(affected_document_ids).await;
        Ok(())
    }

    /// Ensures a match contains the given document.
    pub async fn ensure_match_contains(
        &self,
        document_id: &str,
        match_id: Uuid,
    ) -> Result<(), TaskDedupError> {
        if self.matches.match_contains(document_id, match_id).await? {
            Ok(())
        } else {
            Err(TaskDedupError::MatchNotFound)
        }
    }

    /// Dismisses a match by id.
    pub async fn dismiss_match_by_id(&self, match_id: Uuid) -> Result<(), TaskDedupError> {
        let affected_document_ids = self.match_document_ids(match_id).await?;
        self.matches.dismiss_match_by_id(match_id).await?;
        self.notify_documents(affected_document_ids).await;
        Ok(())
    }

    /// Finds existing tasks similar to an unsaved draft as the user composes it.
    ///
    /// Runs vector retrieval + rerank only (no judge) and persists nothing: the
    /// embedding is computed in memory and discarded. Results are ordered by the
    /// reranker's relevance score. `markdown` is embedded as-is; the
    /// [`EmbeddingMarkdown`](crate::EmbeddingMarkdown) type guarantees it matches
    /// how stored tasks are embedded.
    pub async fn similarity_search(
        &self,
        owner: &str,
        team_id: Option<Uuid>,
        title: &str,
        markdown: &EmbeddingMarkdown,
    ) -> Result<Vec<TaskSimilarityResult>, TaskDedupError> {
        let markdown = markdown.as_ref();
        let embeddable = Task {
            title: Cow::Borrowed(title),
            body: Cow::Borrowed(markdown),
        };
        let labeled = self.embed_with_timeout(&embeddable).await?;
        if labeled.is_empty() {
            return Ok(Vec::new());
        }
        let query: Vec<KeyedEmbedding<DIMS>> = labeled
            .iter()
            .map(|field| KeyedEmbedding {
                search_key: field.search_key,
                embedding: field.embedding,
            })
            .collect();

        let params = TaskSearchParameters {
            owner: owner.to_string(),
            team_id,
            limit: self.config.vector_candidate_limit,
            exclude_document_id: None,
            exclude_dismissed: false,
        };
        let results = self
            .vector_db
            .cosine_search(query, params)
            .await
            .map_err(|error| TaskDedupError::Dependency(error.into()))?;

        // No judge runs on this path, so the rerank score is the only relevance
        // gate; results below the floor are noise the composer shouldn't show.
        // Reranked results are ordered by score, so the floor trims a suffix.
        let query_content = full_text(title, markdown);
        let ranked = self
            .rerank(&query_content, results, RerankTimeout::Fail)
            .await?
            .into_iter()
            .filter(|(_, rerank_score)| f64::from(*rerank_score) >= self.config.min_rerank_score)
            .map(|(candidate, _)| candidate)
            .take(self.config.duplicate_limit.max(0) as usize)
            .collect::<Vec<_>>();

        let document_ids = ranked
            .iter()
            .map(|candidate| candidate.document_id.clone())
            .collect::<Vec<_>>();
        let names = self.matches.task_names(&document_ids).await?;

        Ok(ranked
            .into_iter()
            .map(|candidate| TaskSimilarityResult {
                task_name: names
                    .get(&candidate.document_id)
                    .cloned()
                    .unwrap_or_default(),
                task_id: candidate.document_id,
                vector_score: candidate.vector_score,
            })
            .collect())
    }

    /// Detects duplicates for a newly-created task and sends live updates for
    /// documents that now have active matches. Returns those documents.
    pub async fn detect_new_task(&self, task: NewTask) -> Result<Vec<String>, TaskDedupError> {
        Ok(self.detect(task).await?.active_document_ids)
    }

    /// [`detect_new_task`](Self::detect_new_task), also returning what the run
    /// did.
    ///
    /// Model calls are short-circuited where the answer is already known: a
    /// candidate with the same normalized title and body is a duplicate without
    /// a judge call, each distinct candidate content is judged at most once,
    /// and embeddings and verdicts are cached by normalized content. Judge
    /// calls draw on per-owner and global budgets; when those run out the
    /// embedding is still stored, so similarity search keeps finding the task.
    pub async fn detect(&self, task: NewTask) -> Result<Detection, TaskDedupError> {
        let mut stats = DetectionStats::default();
        let query_key = ContentKey::of(&task.title, task.markdown.as_ref());

        let embed_span = tracing::info_span!("task_dedup.embed", cached = Empty);
        let (labeled, cached) = self
            .embed_task(&task, query_key)
            .instrument(embed_span.clone())
            .await?;
        embed_span.record("cached", cached);
        stats.embedding_cached = cached;
        if labeled.is_empty() {
            return Ok(Detection {
                active_document_ids: Vec::new(),
                stats,
            });
        }

        // Build the query before moving the labeled embeddings into the store;
        // the vectors are `Copy` so this borrows rather than clones the content.
        let query: Vec<KeyedEmbedding<DIMS>> = labeled
            .iter()
            .map(|field| KeyedEmbedding {
                search_key: field.search_key,
                embedding: field.embedding,
            })
            .collect();

        self.vector_db
            .upsert_embeddings(task.document_id.clone(), labeled)
            .instrument(tracing::info_span!("task_dedup.store_embedding"))
            .await
            .map_err(|error| TaskDedupError::Dependency(error.into()))?;

        let params = TaskSearchParameters {
            owner: task.owner.clone(),
            team_id: task.team_id,
            limit: self.config.vector_candidate_limit,
            exclude_document_id: Some(task.document_id.clone()),
            exclude_dismissed: true,
        };
        let search_span = tracing::info_span!("task_dedup.search", results = Empty);
        let results = self
            .vector_db
            .cosine_search(query, params)
            .instrument(search_span.clone())
            .await
            .map_err(|error| TaskDedupError::Dependency(error.into()))?;
        search_span.record("results", results.len());

        let query_content = full_text(&task.title, task.markdown.as_ref());
        let candidates = self
            .detection_candidates(&query_content, query_key, results)
            .await?;
        stats.candidates = candidates.len();

        let judge_span = tracing::info_span!(
            "task_dedup.judge",
            candidates = candidates.len(),
            judge_calls = Empty,
            judge_cache_hits = Empty,
            identical_matches = Empty,
            judge_budget_exhausted = Empty,
            judge_timeouts = Empty,
        );
        let duplicates = self
            .judge_candidates(
                &task.owner,
                query_key,
                &query_content,
                candidates,
                &mut stats,
            )
            .instrument(judge_span.clone())
            .await;
        judge_span.record("judge_calls", stats.judge_calls);
        judge_span.record("judge_cache_hits", stats.judge_cache_hits);
        judge_span.record("identical_matches", stats.identical_matches);
        judge_span.record("judge_budget_exhausted", stats.judge_budget_exhausted);
        judge_span.record("judge_timeouts", stats.judge_timeouts);

        if duplicates.is_empty() {
            return Ok(Detection {
                active_document_ids: Vec::new(),
                stats,
            });
        }

        let persist_span = tracing::info_span!(
            "task_dedup.persist",
            component_size = Empty,
            pairs_upserted = Empty,
            component_capped = Empty,
        );
        let active_document_ids = self
            .persist_duplicates(&task.document_id, &duplicates, &mut stats)
            .instrument(persist_span.clone())
            .await?;
        persist_span.record("component_size", stats.component_size);
        persist_span.record("pairs_upserted", stats.pairs_upserted);
        persist_span.record(
            "component_capped",
            stats.component_size > self.config.component_cap(),
        );

        self.notify_documents(active_document_ids.clone())
            .instrument(tracing::info_span!(
                "task_dedup.notify",
                documents = active_document_ids.len()
            ))
            .await;
        Ok(Detection {
            active_document_ids,
            stats,
        })
    }

    /// Embeds `content`, failing when the embedder outruns `provider_timeout`.
    async fn embed_with_timeout(
        &self,
        content: &(dyn Embeddable + Sync),
    ) -> Result<Vec<LabeledEmbedding<'static, DIMS>>, TaskDedupError> {
        match tokio::time::timeout(self.config.provider_timeout, self.embedder.embed(content)).await
        {
            Ok(labeled) => Ok(labeled?),
            Err(_elapsed) => Err(TaskDedupError::Dependency(anyhow::anyhow!(
                "embedding timed out after {:?}",
                self.config.provider_timeout
            ))),
        }
    }

    /// Embeds `task`, reusing a cached embedding of the same normalized
    /// content. A cached vector is relabeled with this task's own field text,
    /// so the stored content is always the task's; the vector itself may come
    /// from text that differed only in case or whitespace, which embeds
    /// near-identically. Returns whether the cache answered.
    async fn embed_task(
        &self,
        task: &NewTask,
        key: ContentKey,
    ) -> Result<(Vec<LabeledEmbedding<'static, DIMS>>, bool), TaskDedupError> {
        let embeddable = task.as_embeddable();
        if let Some(cached) = self.embedding_cache.get(&key) {
            let relabeled = embeddable
                .embedding_content()
                .into_iter()
                .map(|(search_key, text)| {
                    cached
                        .iter()
                        .find(|(cached_key, _)| *cached_key == search_key)
                        .map(|(_, embedding)| LabeledEmbedding {
                            search_key,
                            content: Content::Owned(text.into_owned()),
                            embedding: *embedding,
                        })
                })
                .collect::<Option<Vec<_>>>();
            if let Some(labeled) = relabeled {
                return Ok((labeled, true));
            }
        }

        let labeled = self.embed_with_timeout(&embeddable).await?;
        self.embedding_cache.insert(
            key,
            labeled
                .iter()
                .map(|field| (field.search_key, field.embedding))
                .collect(),
        );
        Ok((labeled, false))
    }

    /// Picks the candidates to judge: the top `max_judge_candidates` by rerank
    /// score. When at least that many candidates are identical to the new task
    /// they fill the list on their own, so the reranker isn't called.
    async fn detection_candidates(
        &self,
        query: &str,
        query_key: ContentKey,
        results: Vec<SearchResults<String, DIMS>>,
    ) -> Result<Vec<Candidate>, TaskDedupError> {
        let limit = self.config.max_judge_candidates;
        let rerank_span =
            tracing::info_span!("task_dedup.rerank", skipped = Empty, timed_out = Empty);
        let identical = results
            .iter()
            .filter_map(|result| self.collapse(result))
            .filter(|candidate| candidate.key == query_key)
            .collect::<Vec<_>>();
        if limit > 0 && identical.len() >= limit {
            rerank_span.record("skipped", true);
            let mut identical = identical;
            identical.sort_by(|a, b| b.vector_score.total_cmp(&a.vector_score));
            identical.truncate(limit);
            return Ok(identical);
        }
        rerank_span.record("skipped", false);

        // A slow reranker shouldn't cost the run: fall back to vector order.
        Ok(self
            .rerank(query, results, RerankTimeout::VectorOrder)
            .instrument(rerank_span)
            .await?
            .into_iter()
            .map(|(candidate, _)| candidate)
            .take(limit)
            .collect())
    }

    /// Judges `candidates` against the new task and returns the duplicates, in
    /// candidate order. Identical candidates skip the judge; every other
    /// distinct content is answered from the verdict cache or judged once,
    /// within the owner's and the global judge budget. Contents the budget
    /// can't cover are treated as not duplicates.
    async fn judge_candidates(
        &self,
        owner: &str,
        query_key: ContentKey,
        query_content: &str,
        candidates: Vec<Candidate>,
        stats: &mut DetectionStats,
    ) -> Vec<(Candidate, JudgeResult)> {
        let mut verdicts: HashMap<ContentKey, JudgeResult> = HashMap::new();
        let mut to_judge: Vec<(ContentKey, String)> = Vec::new();
        let mut seen: HashSet<ContentKey> = HashSet::new();
        for candidate in &candidates {
            if !seen.insert(candidate.key) {
                continue;
            }
            if candidate.key == query_key {
                verdicts.insert(candidate.key, identical_verdict());
            } else if let Some(verdict) = self.verdict_cache.get(&(query_key, candidate.key)) {
                stats.judge_cache_hits += 1;
                verdicts.insert(candidate.key, verdict);
            } else {
                to_judge.push((candidate.key, candidate.content.clone()));
            }
        }

        let granted = self.judge_budget.acquire(owner, to_judge.len());
        if granted < to_judge.len() {
            stats.judge_budget_exhausted = true;
            to_judge.truncate(granted);
        }
        stats.judge_calls = to_judge.len();
        self.metrics.judge_calls(to_judge.len());

        // Judge calls are independent network round-trips, so they fan out up
        // to `judge_concurrency` in flight.
        let judged: Vec<(ContentKey, JudgeResult)> = futures::stream::iter(to_judge)
            .map(|(key, content)| async move {
                let judge = self.judge.judge(query_content, &content);
                match tokio::time::timeout(self.config.judge_timeout, judge).await {
                    Ok(verdict) => (key, verdict),
                    Err(_elapsed) => (key, timed_out_verdict()),
                }
            })
            .buffered(self.config.judge_concurrency.max(1))
            .collect()
            .await;
        stats.judge_timeouts = judged
            .iter()
            .filter(|(_, verdict)| verdict.reason.as_deref() == Some(JUDGE_TIMEOUT_REASON))
            .count();
        for (key, verdict) in judged {
            if !verdict.fallback {
                self.verdict_cache.insert((query_key, key), verdict.clone());
            }
            verdicts.insert(key, verdict);
        }

        candidates
            .into_iter()
            .filter_map(|candidate| {
                let verdict = verdicts.get(&candidate.key)?;
                if candidate.key == query_key {
                    stats.identical_matches += 1;
                }
                verdict.is_duplicate.then(|| (candidate, verdict.clone()))
            })
            .collect()
    }

    /// Writes the matches for a new task's judged `duplicates` and returns the
    /// changed documents that now have active matches.
    ///
    /// The duplicate component around the new task and its duplicates is read
    /// once, capped at [`TaskDedupConfig::component_cap`]. Within the cap the
    /// component is closed into every pair, as transitively-implied
    /// duplicates; over it, only the new task's direct pairs (up to
    /// `duplicate_limit`) are written. Pairs go in one batched statement.
    async fn persist_duplicates(
        &self,
        new_document_id: &str,
        duplicates: &[(Candidate, JudgeResult)],
        stats: &mut DetectionStats,
    ) -> Result<Vec<String>, TaskDedupError> {
        let Some(primary_score) = duplicates
            .first()
            .map(|(candidate, _)| candidate.vector_score)
        else {
            return Ok(Vec::new());
        };
        let cap = self.config.component_cap();
        let seeds = std::iter::once(new_document_id.to_string()).chain(
            duplicates
                .iter()
                .map(|(candidate, _)| candidate.document_id.clone()),
        );
        let component = self
            .duplicate_component(seeds, cap.saturating_add(1))
            .await?;
        stats.component_size = component.len();

        let mut direct: HashMap<&str, (&Candidate, &JudgeResult)> = HashMap::new();
        for (candidate, verdict) in duplicates {
            direct
                .entry(candidate.document_id.as_str())
                .or_insert((candidate, verdict));
        }

        let mut upserts = Vec::new();
        if component.len() <= cap {
            for (left, right) in complete_graph_pairs(&component) {
                let other = if left == new_document_id {
                    Some(right)
                } else if right == new_document_id {
                    Some(left)
                } else {
                    None
                };
                // A pair the judge (or the identical check) decided keeps its
                // own verdict; a pair implied only by the closure gets the
                // neutral closure reason, never another pair's verdict.
                let upsert = match other.and_then(|other| direct.get(other).copied()) {
                    Some((candidate, verdict)) => {
                        match_upsert(left, right, candidate.vector_score, verdict)
                    }
                    None => match_upsert(left, right, primary_score, &closure_verdict()),
                };
                upserts.push(upsert);
            }
        } else {
            tracing::info!(
                document_id = new_document_id,
                component_cap = cap,
                "duplicate component over its cap; linking only judged duplicates"
            );
            let limit = usize::try_from(self.config.duplicate_limit.max(0)).unwrap_or(usize::MAX);
            for (candidate, verdict) in duplicates.iter().take(limit) {
                let (left, right) = ordered_pair(new_document_id, &candidate.document_id);
                upserts.push(match_upsert(left, right, candidate.vector_score, verdict));
            }
        }
        // One row per pair (ON CONFLICT can't touch a row twice in a statement),
        // in a fixed order so concurrent jobs lock shared rows in the same order.
        upserts.sort_by(|a, b| {
            (&a.task_id, &a.duplicate_task_id).cmp(&(&b.task_id, &b.duplicate_task_id))
        });
        upserts
            .dedup_by(|a, b| a.task_id == b.task_id && a.duplicate_task_id == b.duplicate_task_id);
        stats.pairs_upserted = upserts.len();
        self.matches.upsert_matches(&upserts).await?;

        let changed_document_ids = upserts
            .iter()
            .flat_map(|upsert| [upsert.task_id.clone(), upsert.duplicate_task_id.clone()])
            .collect::<BTreeSet<_>>();
        for changed_document_id in &changed_document_ids {
            self.matches
                .trim_matches(changed_document_id, self.config.duplicate_limit)
                .await?;
        }

        let mut active_document_ids = Vec::new();
        for changed_document_id in changed_document_ids {
            if !self
                .matches
                .active_duplicates(&changed_document_id)
                .await?
                .is_empty()
            {
                active_document_ids.push(changed_document_id);
            }
        }
        Ok(active_document_ids)
    }

    /// Collapses a single entity's per-field [`SearchResults`] into a
    /// [`Candidate`]: the vector score is the best similarity across the query ×
    /// stored-field cross-product, and the content is the entity's matched field
    /// texts joined back together for judging. Returns `None` when the entity
    /// falls below the configured similarity floor.
    fn collapse(&self, result: &SearchResults<String, DIMS>) -> Option<Candidate> {
        let vector_score = result
            .matches
            .iter()
            .map(|matched| matched.score as f64)
            .fold(f64::NEG_INFINITY, f64::max);
        if !vector_score.is_finite() || vector_score < self.config.min_vector_similarity {
            return None;
        }
        let content = result
            .matches
            .iter()
            .map(|matched| matched.embedding.content.as_ref())
            .collect::<Vec<_>>()
            .join("\n");
        let field = |key: &str| {
            result
                .matches
                .iter()
                .find(|matched| matched.embedding.search_key == key)
                .map_or("", |matched| matched.embedding.content.as_ref())
        };
        Some(Candidate {
            document_id: result.metadata.clone(),
            key: ContentKey::of(field(TITLE_KEY), field(BODY_KEY)),
            content,
            vector_score,
        })
    }

    /// Drops results below the similarity floor, reranks the survivors against
    /// `query`, and returns them as [`Candidate`]s (paired with their rerank
    /// score) ordered by descending relevance. The reranker only carries each
    /// result's `document_id` through, so the collapsed content and vector score
    /// are looked back up afterwards. An empty survivor set skips the reranker
    /// entirely.
    async fn rerank(
        &self,
        query: &str,
        results: Vec<SearchResults<String, DIMS>>,
        on_timeout: RerankTimeout,
    ) -> Result<Vec<(Candidate, f32)>, TaskDedupError> {
        let mut lookup: HashMap<String, Candidate> = HashMap::new();
        let mut survivors: Vec<SearchResults<String, DIMS>> = Vec::new();
        for result in results {
            let Some(candidate) = self.collapse(&result) else {
                continue;
            };
            lookup.insert(candidate.document_id.clone(), candidate);
            survivors.push(result);
        }

        if survivors.is_empty() {
            return Ok(Vec::new());
        }

        let rerank = self.reranker.rerank(Content::Borrowed(query), survivors);
        let reranked = match tokio::time::timeout(self.config.provider_timeout, rerank).await {
            Ok(reranked) => reranked.map_err(TaskDedupError::Dependency)?,
            Err(_elapsed) => match on_timeout {
                RerankTimeout::Fail => {
                    return Err(TaskDedupError::Dependency(anyhow::anyhow!(
                        "rerank timed out after {:?}",
                        self.config.provider_timeout
                    )));
                }
                RerankTimeout::VectorOrder => {
                    tracing::warn!(
                        timeout = ?self.config.provider_timeout,
                        "task dedup rerank timed out; using vector-similarity order"
                    );
                    tracing::Span::current().record("timed_out", true);
                    let mut candidates = lookup.into_values().collect::<Vec<_>>();
                    candidates.sort_by(|a, b| b.vector_score.total_cmp(&a.vector_score));
                    return Ok(candidates
                        .into_iter()
                        .map(|candidate| (candidate, 0.0))
                        .collect());
                }
            },
        };

        Ok(reranked
            .into_iter()
            .filter_map(|scored| {
                lookup
                    .remove(&scored.item)
                    .map(|candidate| (candidate, scored.score))
            })
            .collect())
    }

    async fn notify_documents<I>(&self, document_ids: I)
    where
        I: IntoIterator<Item = String>,
    {
        for document_id in document_ids {
            if let Err(error) = self.notifier.notify_matches_updated(&document_id).await {
                tracing::error!(
                    error=?error,
                    document_id,
                    "failed to send task duplicate live update"
                );
            }
        }
    }

    async fn match_document_ids(&self, match_id: Uuid) -> Result<Vec<String>, TaskDedupError> {
        let document_ids = self.matches.match_document_ids(match_id).await?;
        if document_ids.is_empty() {
            Err(TaskDedupError::MatchNotFound)
        } else {
            Ok(document_ids)
        }
    }

    /// The seeds plus the documents connected to them, at most `limit` (beyond
    /// the seeds themselves), sorted.
    async fn duplicate_component<I>(
        &self,
        document_ids: I,
        limit: usize,
    ) -> Result<Vec<String>, TaskDedupError>
    where
        I: IntoIterator<Item = String>,
    {
        let seeds = document_ids.into_iter().collect::<HashSet<_>>();
        let seed_list = seeds.iter().cloned().collect::<Vec<_>>();
        let limit = i64::try_from(limit.max(seed_list.len())).unwrap_or(i64::MAX);
        let mut component = self
            .matches
            .active_duplicate_component(&seed_list, limit)
            .await?
            .into_iter()
            .collect::<HashSet<_>>();
        component.extend(seeds);

        let mut component = component.into_iter().collect::<Vec<_>>();
        component.sort();
        Ok(component)
    }
}

/// Builds the full task text used as the rerank/judge query, joining the title
/// and body the same way they read to a user.
fn full_text(title: &str, markdown: &str) -> String {
    format!("{}\n{}", title.trim(), markdown.trim())
}

/// Returns a stable ordered pair.
pub fn ordered_pair<'a>(a: &'a str, b: &'a str) -> (&'a str, &'a str) {
    if a < b { (a, b) } else { (b, a) }
}

fn complete_graph_pairs(document_ids: &[String]) -> Vec<(&str, &str)> {
    let mut pairs = Vec::new();
    for (index, left) in document_ids.iter().enumerate() {
        for right in document_ids.iter().skip(index + 1) {
            pairs.push(ordered_pair(left.as_str(), right.as_str()));
        }
    }
    pairs
}

fn match_upsert(left: &str, right: &str, vector_score: f64, verdict: &JudgeResult) -> MatchUpsert {
    let (task_id, duplicate_task_id) = ordered_pair(left, right);
    MatchUpsert {
        task_id: task_id.to_string(),
        duplicate_task_id: duplicate_task_id.to_string(),
        vector_score,
        judge_model: verdict.model.clone(),
        judge_reason: Some(inferred_judge_reason(verdict.reason.as_deref())),
    }
}

/// The verdict a pair implied only by the duplicate-graph closure is stored
/// with: no model, and the bare closure reason.
fn closure_verdict() -> JudgeResult {
    JudgeResult {
        is_duplicate: true,
        model: None,
        reason: None,
        fallback: false,
    }
}

/// The fallback verdict for a judge call that outran `judge_timeout`.
fn timed_out_verdict() -> JudgeResult {
    JudgeResult {
        is_duplicate: false,
        model: None,
        reason: Some(JUDGE_TIMEOUT_REASON.to_string()),
        fallback: true,
    }
}

/// The verdict for a candidate identical to the new task: a duplicate, with no
/// judge model involved.
fn identical_verdict() -> JudgeResult {
    JudgeResult {
        is_duplicate: true,
        model: None,
        reason: Some(IDENTICAL_REASON.to_string()),
        fallback: false,
    }
}

fn inferred_judge_reason(reason: Option<&str>) -> String {
    match reason {
        Some(reason) if !reason.trim().is_empty() => {
            format!("duplicate graph closure: {}", reason.trim())
        }
        _ => "duplicate graph closure".to_string(),
    }
}
