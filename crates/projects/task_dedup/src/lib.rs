#![deny(missing_docs)]
//! Facade over the split `task_dedup` crates, kept so imports such as
//! `task_dedup::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `task_dedup_core`: the domain: models, ports and services. No I/O.
//! - `task_dedup_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`task_dedup_core`).
pub use task_dedup_core as domain;

/// The labeled corpus schema the semantic evaluation runs against
/// (`task_dedup_core::eval`).
pub use task_dedup_core::eval;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`task_dedup_outbound`).
pub use task_dedup_outbound as outbound;

pub use domain::models::{
    JudgeResult, NewTask, TaskDedupError, TaskDuplicate, TaskSearchParameters, TaskSimilarityResult,
};

pub use domain::service::{TaskDedupConfig, TaskDedupService};

/// The embedding-format markdown newtype required by [`NewTask`] and
/// [`TaskDedupService::similarity_search`], re-exported so consumers get it from
/// this crate. Its only constructors are the lexical fetch and an explicit
/// client-trusted wrapper, so wrong-format bodies cannot reach the embedder.
pub use lexical_client::parse_markdown::EmbeddingMarkdown;

/// The production task-dedup service (`task_dedup_outbound::PgTaskDedupService`).
pub use outbound::PgTaskDedupService;
