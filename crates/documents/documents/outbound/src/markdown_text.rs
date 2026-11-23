//! Live document Markdown, in the lossless format agents read and write back.
use documents_core::{models::DocumentError, text::LiveMarkdownReader};

#[cfg(test)]
mod test;

impl LiveMarkdownReader for crate::clients::LexicalDocuments {
    async fn markdown(&self, document_id: &str) -> Result<String, DocumentError> {
        self.get_agent_markdown(document_id)
            .await
            .map_err(DocumentError::Internal)
    }
}
