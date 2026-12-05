//! Domain models for task duplicate detection.

use std::borrow::Cow;

use embedding::entity::Task;
use lexical_client::parse_markdown::EmbeddingMarkdown;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// A newly-created task to index and compare.
#[derive(Debug, Clone)]
pub struct NewTask {
    /// Document id of the created task.
    pub document_id: String,
    /// Owner user id.
    pub owner: String,
    /// Team id when the task is shared with a team.
    pub team_id: Option<Uuid>,
    /// Task title.
    pub title: String,
    /// Task body as [embedding-format markdown](EmbeddingMarkdown). The body is
    /// embedded as-is; the newtype guarantees it was rendered in the embedding
    /// target, so mention tags in other formats can't silently skew similarity.
    pub markdown: EmbeddingMarkdown,
}

impl NewTask {
    /// Borrows this task as an [`Embeddable`](embedding::Embeddable) entity so its
    /// title and body are embedded as separate fields.
    pub fn as_embeddable(&self) -> Task<'_> {
        Task {
            title: Cow::Borrowed(self.title.as_str()),
            body: Cow::Borrowed(self.markdown.as_ref()),
        }
    }
}

/// Filters applied to a task vector search.
///
/// This is the [`VectorDb::SearchParameters`](embedding::VectorDb::SearchParameters)
/// for the task duplicate store: it scopes a cosine search to the tasks a user is
/// allowed to see and optionally excludes the query task itself and any pairs the
/// user has already dismissed.
#[derive(Debug, Clone)]
pub struct TaskSearchParameters {
    /// Owner whose tasks are in scope.
    pub owner: String,
    /// Team whose shared tasks are also in scope, when set.
    pub team_id: Option<Uuid>,
    /// Maximum number of candidate tasks to return.
    pub limit: i64,
    /// Document id to exclude from results (the query task itself), when set.
    pub exclude_document_id: Option<String>,
    /// When true, drop candidates already dismissed against
    /// [`exclude_document_id`](Self::exclude_document_id).
    pub exclude_dismissed: bool,
}

/// A duplicate task candidate shown on the task surface.
#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct TaskDuplicate {
    /// Match row id.
    pub id: Uuid,
    /// The other task in the duplicate pair.
    pub task_id: String,
    /// The other task's display name.
    pub task_name: String,
    /// Cosine similarity from vector search.
    pub vector_score: f64,
    /// LLM judge explanation when available.
    pub judge_reason: Option<String>,
}

/// A similar existing task computed for an unsaved draft, returned to the task
/// composer without persisting any embedding or match state.
#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct TaskSimilarityResult {
    /// The matching existing task.
    pub task_id: String,
    /// The matching task's display name.
    pub task_name: String,
    /// Cosine similarity from vector search.
    pub vector_score: f64,
}

/// Output from a duplicate judge.
#[derive(Debug, Clone)]
pub struct JudgeResult {
    /// Whether the two task descriptions are duplicates.
    pub is_duplicate: bool,
    /// Judge model name, when a remote model was used.
    pub model: Option<String>,
    /// Optional judge explanation.
    pub reason: Option<String>,
    /// True when the judge could not decide (the model call or its parse
    /// failed) and this is the not-a-duplicate fallback. Fallback verdicts are
    /// never cached, so an outage doesn't suppress later judgements.
    pub fallback: bool,
}

/// What one duplicate detection run did, recorded on its span.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DetectionStats {
    /// Candidates considered after the similarity floor and rerank cut.
    pub candidates: usize,
    /// Judge model calls made.
    pub judge_calls: usize,
    /// Candidate contents whose verdict came from the verdict cache.
    pub judge_cache_hits: usize,
    /// Candidates whose normalized title and body equal the new task's, matched
    /// without a judge call.
    pub identical_matches: usize,
    /// Whether the new task's embedding came from the embedding cache.
    pub embedding_cached: bool,
    /// Whether judging stopped early because the owner's or the global judge
    /// budget ran out. The embedding is stored either way.
    pub judge_budget_exhausted: bool,
    /// Judge calls that outran the judge timeout and fell back to not
    /// duplicate.
    pub judge_timeouts: usize,
    /// Documents in the duplicate component the new matches were closed over.
    pub component_size: usize,
    /// Match rows written (one batched statement).
    pub pairs_upserted: usize,
}

/// The result of one duplicate detection run.
#[derive(Debug, Clone, Default)]
pub struct Detection {
    /// Documents that now have active duplicate matches (and were notified).
    pub active_document_ids: Vec<String>,
    /// What the run did.
    pub stats: DetectionStats,
}

/// One duplicate match row to upsert.
#[derive(Debug, Clone, PartialEq)]
pub struct MatchUpsert {
    /// Lower document id of the pair.
    pub task_id: String,
    /// Higher document id of the pair.
    pub duplicate_task_id: String,
    /// Cosine similarity from vector search.
    pub vector_score: f64,
    /// Judge model, when a model judged the pair.
    pub judge_model: Option<String>,
    /// Why the pair is a duplicate.
    pub judge_reason: Option<String>,
}

/// Errors produced by task duplicate detection.
#[derive(Debug, thiserror::Error)]
pub enum TaskDedupError {
    /// A referenced duplicate match was not found.
    #[error("duplicate match not found")]
    MatchNotFound,
    /// Persistence failed.
    #[error("storage error: {0}")]
    Storage(rootcause::Report),
    /// Pipeline dependency failed.
    #[error(transparent)]
    Dependency(#[from] anyhow::Error),
}
