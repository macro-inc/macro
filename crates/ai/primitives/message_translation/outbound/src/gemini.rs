use std::sync::Arc;

use ai_usage_core::{AiFeature, UsageContext, UsageRecorder};
use macro_user_id::user_id::MacroUserIdStr;
use message_translation_core::{ContentFormat, TranslatedPart, Translator, TranslatorIdentity};
use model_user::Language;
use serde::{Deserialize, Serialize};

const PROMPT: &str = include_str!("translation-prompt.txt");

#[derive(Serialize)]
struct Input<'a> {
    format: ContentFormat,
    text: &'a str,
}

/// Gemini either translates the part or reports it already in the target language.
#[derive(Deserialize)]
#[serde(untagged)]
enum Reply {
    Translated { text: String },
    Same { already_in_target: bool },
}

/// Usage-recorded Gemini completions with provider-default thinking and no content
/// telemetry: one prompt, a JSON part in, `{"text"}` or
/// `{"already_in_target": true}` out. Takes Markdown or HTML directly.
#[derive(Clone)]
pub struct GeminiTranslator(pub Arc<dyn UsageRecorder>);

impl Translator for GeminiTranslator {
    const IDENTITY: TranslatorIdentity = TranslatorIdentity {
        model: "google/gemini-4-hydrogen",
        // Bump when the prompt or the reply parsing changes.
        version: "10",
    };
    type Err = std::io::Error;

    async fn translate(
        &self,
        user: MacroUserIdStr<'static>,
        part: &str,
        format: ContentFormat,
        target: Language,
    ) -> Result<Option<TranslatedPart>, Self::Err> {
        let system = format!("{PROMPT}\nTarget language: {}", target.as_str());
        let input =
            serde_json::to_string(&Input { format, text: part }).map_err(std::io::Error::other)?;
        // Use the current model's defaults instead of carrying forward retired
        // model-specific thinking parameters. Agent records usage for every HTTP attempt.
        let raw = agent_loop::complete_with_params(
            Self::IDENTITY.model,
            &system,
            &input,
            None,
            true,
            self.0.as_ref(),
            UsageContext::new(AiFeature::MessageTranslation, user),
        )
        .await
        .map_err(|_| std::io::Error::other("translation model failed"))?;
        Ok(match serde_json::from_str::<Reply>(raw.trim()) {
            Ok(Reply::Translated { text }) => Some(TranslatedPart::Translated(text)),
            Ok(Reply::Same {
                already_in_target: true,
            }) => Some(TranslatedPart::AlreadyInTarget),
            _ => None,
        })
    }
}
