//! Outbound adapter for recording the mentions embedded in document content.

use lexical_client::LexicalClient;
use macro_user_id::user_id::MacroUserIdStr;
use messages_core::entity_mentions::{EntityMentions, NewEntityMention};
use rootcause::compat::anyhow1::IntoAnyhow;
use std::sync::Arc;

use documents_core::ports::mentions::DocumentMentionTrackingPort;

/// Mention tracker backed by lexical-service and the entity mention store.
#[derive(Clone)]
pub struct LexicalCommsMentionTracker {
    mentions: Arc<dyn EntityMentions>,
    lexical: Arc<LexicalClient>,
}

impl LexicalCommsMentionTracker {
    /// Construct a tracker recording to `mentions` and parsing through `lexical`.
    pub fn new(mentions: Arc<dyn EntityMentions>, lexical: Arc<LexicalClient>) -> Self {
        Self { mentions, lexical }
    }
}

impl DocumentMentionTrackingPort for LexicalCommsMentionTracker {
    #[tracing::instrument(skip(self, markdown), fields(document.id = %document_id))]
    async fn track_document_mentions(
        &self,
        document_id: &str,
        user_id: Option<&MacroUserIdStr<'static>>,
        markdown: &str,
    ) -> anyhow::Result<()> {
        if markdown.trim().is_empty() {
            return Ok(());
        }

        let mentions = self.lexical.extract_mentions(markdown).await?;
        if mentions.is_empty() {
            return Ok(());
        }

        let mentions: Vec<_> = mentions
            .into_iter()
            .map(|mention| NewEntityMention {
                entity_type: mention.entity_type,
                entity_id: mention.entity_id,
            })
            .collect();

        let inserted = self
            .mentions
            .record_mentions(
                "document",
                document_id,
                user_id.map(|user| user.as_ref()),
                &mentions,
            )
            .await
            .map_err(IntoAnyhow::into_anyhow)?;
        tracing::debug!(mention_count = inserted, "recorded document mentions");

        Ok(())
    }
}
