use std::sync::Arc;

use lexical_client::{
    LexicalClient,
    text_mask::{MaskFormat as LexicalFormat, Unmasked as LexicalUnmasked},
};
use message_translation_core::{MaskFormat, TextMasking, TranslationError, Unmasked};

/// Masking and reply checks from the lexical service's `/text` endpoints.
/// When it is unavailable the translation fails, so nothing unmasked is sent.
pub struct LexicalTextMasking(pub Arc<LexicalClient>);

fn format(format: MaskFormat) -> LexicalFormat {
    match format {
        MaskFormat::Markdown => LexicalFormat::Markdown,
        MaskFormat::EmailMarkdown => LexicalFormat::EmailMarkdown,
        MaskFormat::EmailHtml => LexicalFormat::EmailHtml,
    }
}

#[async_trait::async_trait]
impl TextMasking for LexicalTextMasking {
    async fn mask(
        &self,
        mask_format: MaskFormat,
        content: &str,
        max_part_chars: usize,
    ) -> Result<Vec<String>, TranslationError> {
        self.0
            .text_mask(format(mask_format), content, max_part_chars)
            .await
            .map_err(|_| TranslationError::Preparation)
    }

    async fn unmask(
        &self,
        mask_format: MaskFormat,
        content: &str,
        replies: &[String],
        max_part_chars: usize,
    ) -> Result<Unmasked, TranslationError> {
        let unmasked = self
            .0
            .text_unmask(format(mask_format), content, replies, max_part_chars)
            .await
            .map_err(|_| TranslationError::Preparation)?;
        Ok(match unmasked {
            LexicalUnmasked::Content { content } => Unmasked::Content(content),
            LexicalUnmasked::FailedParts { failed_parts } => Unmasked::FailedParts(failed_parts),
        })
    }
}
