#![deny(missing_docs)]
//! Facade over the split `task_dedup` crates, kept so imports such as
//! `task_dedup::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `task_dedup_core`: the domain: models, ports and services. No I/O.
//! - `task_dedup_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`task_dedup_core`).
pub use task_dedup_core as domain;

pub use task_dedup_core::eval;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`task_dedup_outbound`).
pub use task_dedup_outbound as outbound;

use embedding::embedding_provider::openai::{DIMS, TextEmbedding3Small};

pub use domain::models::{
    JudgeResult, NewTask, TaskDedupError, TaskDuplicate, TaskSearchParameters, TaskSimilarityResult,
};

pub use domain::service::{TaskDedupConfig, TaskDedupService};

/// The embedding-format markdown newtype required by [`NewTask`] and
/// [`TaskDedupService::similarity_search`], re-exported so consumers get it from
/// this crate. Its only constructors are the lexical fetch and an explicit
/// client-trusted wrapper, so wrong-format bodies cannot reach the embedder.
pub use lexical_client::parse_markdown::EmbeddingMarkdown;

use outbound::cohere::CohereReranker;

use outbound::postgres::PgTaskVectorDb;

/// The production task-dedup service: OpenAI `text-embedding-3-small` embeddings,
/// a Postgres/pgvector store, and the Cohere reranker. Consumers depend on this
/// concrete type so the generic [`TaskDedupService`] parameters do not leak into
/// axum state and handler signatures.
pub type PgTaskDedupService =
    TaskDedupService<DIMS, TextEmbedding3Small, PgTaskVectorDb, CohereReranker>;
