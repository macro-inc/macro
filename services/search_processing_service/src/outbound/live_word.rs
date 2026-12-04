//! A Word document's live paragraphs, read from document storage, which owns
//! room reads and the `docx-live-export` flag.

use anyhow::Context;
use documents::domain::word_blocks::LiveWordBlocks;
use reqwest::StatusCode;

/// The header internal callers present their key in.
const INTERNAL_API_KEY_HEADER: &str = "x-internal-auth-key";

/// Identifies the reads in DSS logs.
const USER_AGENT: &str = "search_processing_service";

/// Reads live Word paragraphs from DSS's internal route.
pub struct LiveWordReader {
    client: reqwest::Client,
    document_storage_service_url: String,
    internal_api_key: String,
}

impl LiveWordReader {
    /// Read through `document_storage_service_url` with the internal key.
    pub fn new(
        document_storage_service_url: String,
        internal_api_key: String,
    ) -> anyhow::Result<Self> {
        Ok(Self {
            client: reqwest::Client::builder()
                // Every Word indexing event waits on this read, flag off too:
                // a stalled DSS fails it promptly for a retry.
                .timeout(std::time::Duration::from_secs(10))
                .user_agent(USER_AGENT)
                .build()?,
            document_storage_service_url,
            internal_api_key,
        })
    }

    /// The document's live paragraphs, or `None` when its upload is the
    /// document (not a Word document with a seeded room, or the flag is off
    /// for its owner): then search indexes the upload's PDF.
    #[tracing::instrument(name = "search.live_word_blocks", skip(self), fields(blocks), err)]
    pub async fn blocks(&self, document_id: &str) -> anyhow::Result<Option<LiveWordBlocks>> {
        let mut headers = reqwest::header::HeaderMap::new();
        macro_tower_layers::inject_trace_headers(&mut headers);
        let response = self
            .client
            .get(format!(
                "{}/internal/documents/{document_id}/live-word-blocks",
                self.document_storage_service_url
            ))
            .headers(headers)
            .header(INTERNAL_API_KEY_HEADER, &self.internal_api_key)
            .send()
            .await
            .context("reading live Word paragraphs")?;
        if response.status() == StatusCode::NOT_FOUND {
            return Ok(None);
        }
        let blocks: LiveWordBlocks = response
            .error_for_status()
            .context("document storage refused the live Word read")?
            .json()
            .await
            .context("reading live Word paragraphs")?;
        tracing::Span::current().record("blocks", blocks.blocks.len());
        Ok(Some(blocks))
    }
}
