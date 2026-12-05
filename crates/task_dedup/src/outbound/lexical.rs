//! lexical-service adapter that renders a task body for embedding.

use async_trait::async_trait;
use lexical_client::LexicalClient;
use lexical_client::parse_markdown::EmbeddingMarkdown;

use crate::domain::ports::TaskMarkdownSource;

#[async_trait]
impl TaskMarkdownSource for LexicalClient {
    async fn embedding_markdown(&self, document_id: &str) -> anyhow::Result<EmbeddingMarkdown> {
        self.get_embedding_markdown(document_id).await
    }
}
