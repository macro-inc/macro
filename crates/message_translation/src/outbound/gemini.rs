use std::sync::Arc;

use ai_usage::{AiFeature, UsageContext, UsageRecorder};
use macro_user_id::user_id::MacroUserIdStr;

use crate::domain::{MODEL, TranslationModel};

/// Metered native Gemini model, with thinking disabled and no content telemetry.
#[derive(Clone)]
pub struct GeminiTranslationModel(pub Arc<dyn UsageRecorder>);

impl TranslationModel for GeminiTranslationModel {
    type Err = std::io::Error;

    async fn complete(
        &self,
        user: MacroUserIdStr<'static>,
        system: &str,
        input: &str,
    ) -> Result<String, Self::Err> {
        // Flash accepts a zero thinking budget but rejects thinkingLevel. Agent
        // handles prospective admission and financial metering on every HTTP attempt.
        agent::complete_with_params(
            MODEL,
            system,
            input,
            Some(
                serde_json::json!({"generationConfig": {"thinkingConfig": {"thinkingBudget": 0}}}),
            ),
            true,
            self.0.as_ref(),
            UsageContext::new(AiFeature::MessageTranslation, user),
        )
        .await
        .map_err(|_| std::io::Error::other("translation model failed"))
    }
}
