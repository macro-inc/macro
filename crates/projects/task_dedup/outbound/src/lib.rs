#![deny(missing_docs)]
//! Part of `task_dedup`: the outbound adapters behind the core's ports: storage, queues and external clients.
//!
//! Outbound adapters for task duplicate detection.

pub mod cohere;
pub mod connection_gateway;
pub mod judge;
pub mod postgres;

use embedding::embedding_provider::openai::{DIMS, TextEmbedding3Small};
use task_dedup_core::service::TaskDedupService;

/// The production task-dedup service: OpenAI `text-embedding-3-small` embeddings,
/// a Postgres/pgvector store, and the Cohere reranker. Consumers depend on this
/// concrete type so the generic [`TaskDedupService`] parameters do not leak into
/// axum state and handler signatures.
pub type PgTaskDedupService =
    TaskDedupService<DIMS, TextEmbedding3Small, postgres::PgTaskVectorDb, cohere::CohereReranker>;
