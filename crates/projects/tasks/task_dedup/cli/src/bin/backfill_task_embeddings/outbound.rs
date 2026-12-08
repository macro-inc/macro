use std::borrow::Cow;

use anyhow::Result;
use embedding::embedding_provider::openai::TextEmbedding3Small;
use embedding::entity::Task;
use embedding::{EmbeddingModel, VectorStore};
use lexical_client::LexicalClient;
use macro_env::Environment;
use macro_env_var::env_var;
use sqlx::PgPool;
use task_dedup_outbound::postgres::PgTaskVectorDb;

use crate::core::{ClearVectors, EmbeddingFailure, ListTasks, Selection, WriteEmbeddings};
use crate::deployment::Target;

env_var! { struct OpenaiApiKey; }

pub(super) async fn embedding_key(environment: Environment, target: &Target) -> Result<String> {
    match environment {
        Environment::Local => Ok(OpenaiApiKey::new()?.to_string()),
        Environment::Develop | Environment::Production => target.secret("openai-key").await,
    }
}

impl ListTasks for PgPool {
    async fn list_tasks(&self, selection: Selection) -> Result<Vec<String>> {
        sqlx::query_scalar!(
            r#"
        SELECT dst.document_id
        FROM document_sub_type dst
        JOIN "Document" d ON d.id = dst.document_id
        WHERE dst.sub_type = 'task'
          AND d."deletedAt" IS NULL
          AND (
              $1
              OR NOT EXISTS (
                  SELECT 1
                  FROM task_duplicate_embedding tde
                  WHERE tde.document_id = dst.document_id
              )
          )
        LIMIT $2
        "#,
            selection.force,
            selection.limit.unwrap_or(i64::MAX)
        )
        .fetch_all(self)
        .await
        .map_err(anyhow::Error::from)
    }
}

impl ClearVectors for PgPool {
    async fn clear_vectors(&self) -> Result<()> {
        sqlx::query!("TRUNCATE TABLE task_duplicate_embedding")
            .execute(self)
            .await?;
        Ok(())
    }
}

pub(super) struct Embedder {
    pub(super) pg: PgPool,
    pub(super) lexical: LexicalClient,
    pub(super) embedder: TextEmbedding3Small,
    pub(super) vector_db: PgTaskVectorDb,
}

impl WriteEmbeddings for Embedder {
    async fn embed_and_store(&self, document_id: &str) -> Result<(), EmbeddingFailure> {
        let title =
            sqlx::query_scalar!(r#"SELECT name FROM "Document" WHERE id = $1"#, document_id)
                .fetch_one(&self.pg)
                .await
                .map_err(|_| EmbeddingFailure::LoadTitle)?;

        let body = self
            .lexical
            .get_embedding_markdown(document_id)
            .await
            .map_err(|_| EmbeddingFailure::LoadBody)?;
        let task = Task {
            title: Cow::Owned(title),
            body: Cow::Owned(body.into_string()),
        };

        let embeddings = self
            .embedder
            .embed(&task)
            .await
            .map_err(|_| EmbeddingFailure::Generate)?;
        if !embeddings.is_empty() {
            self.vector_db
                .upsert_embeddings(document_id.to_owned(), embeddings)
                .await
                .map_err(|_| EmbeddingFailure::Store)?;
        }
        Ok(())
    }
}
