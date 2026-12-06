use std::sync::Arc;

use ai_usage_core::{AiFeature, UsageContext, UsageRecorder};
use macro_user_id::user_id::MacroUserIdStr;

use message_translation_core::{MODEL, TranslationModel};

/// Metered native Gemini model with provider-default thinking and no content telemetry.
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
        // Use the current model's defaults instead of carrying forward retired
        // model-specific thinking parameters. Agent meters every HTTP attempt.
        agent_loop::complete_with_params(
            MODEL,
            system,
            input,
            None,
            true,
            self.0.as_ref(),
            UsageContext::new(AiFeature::MessageTranslation, user),
        )
        .await
        .map_err(|_| std::io::Error::other("translation model failed"))
    }
}
