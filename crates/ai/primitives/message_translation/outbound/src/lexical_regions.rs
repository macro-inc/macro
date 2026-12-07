use std::sync::Arc;

use lexical_client::LexicalClient;
use message_translation_core::{ProtectedHtml, ProtectedRegions, TranslationError};

/// Protected email regions from the lexical service. When it is unavailable the
/// translation fails, so a signature or quoted history is never translated.
pub struct LexicalProtectedRegions(pub Arc<LexicalClient>);

#[async_trait::async_trait]
impl ProtectedRegions for LexicalProtectedRegions {
    async fn protect(&self, html: &str) -> Result<ProtectedHtml, TranslationError> {
        let protected = self
            .0
            .email_translation_regions(html)
            .await
            .map_err(|_| TranslationError::Preparation)?;
        Ok(ProtectedHtml {
            html: protected.html,
            regions: protected.regions,
        })
    }
}
