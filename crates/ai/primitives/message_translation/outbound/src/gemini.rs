use std::{collections::HashMap, sync::Arc};

use ai_usage_core::{AiFeature, UsageContext, UsageRecorder};
use macro_user_id::user_id::MacroUserIdStr;
use message_translation_core::{TranslatedBlock, Translator, TranslatorIdentity};
use model_user::Language;
use serde::{Deserialize, Serialize};

const PROMPT: &str = include_str!("translation-prompt.txt");

#[derive(Serialize)]
struct Block<'a> {
    id: usize,
    text: &'a str,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Translated {
    id: usize,
    text: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AlreadyInTarget {
    already_in_target: bool,
}

/// Gemini either translates every block or reports the batch already in the target language.
#[derive(Deserialize)]
#[serde(untagged)]
enum Reply {
    Same(AlreadyInTarget),
    Translated(Vec<Translated>),
}

/// Metered Gemini completions with provider-default thinking and no content
/// telemetry: one prompt, a numbered JSON batch in, a JSON array or
/// `{"already_in_target": true}` out.
#[derive(Clone)]
pub struct GeminiTranslator(pub Arc<dyn UsageRecorder>);

impl Translator for GeminiTranslator {
    const IDENTITY: TranslatorIdentity = TranslatorIdentity {
        model: "google/gemini-4-hydrogen",
        // Bump when the prompt or the reply parsing changes.
        version: "8",
    };
    type Err = std::io::Error;

    async fn translate(
        &self,
        user: MacroUserIdStr<'static>,
        blocks: &[String],
        target: Language,
    ) -> Result<Option<Vec<TranslatedBlock>>, Self::Err> {
        let system = format!("{PROMPT}\nTarget language: {}", target.as_str());
        let input = blocks
            .iter()
            .enumerate()
            .map(|(id, text)| Block { id, text })
            .collect::<Vec<_>>();
        let input = serde_json::to_string(&input).map_err(std::io::Error::other)?;
        // Use the current model's defaults instead of carrying forward retired
        // model-specific thinking parameters. Agent meters every HTTP attempt.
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
        Ok(parse(&raw, blocks.len()))
    }
}

/// One result per block in input order, or `None` for an unusable reply.
fn parse(raw: &str, count: usize) -> Option<Vec<TranslatedBlock>> {
    match serde_json::from_str::<Reply>(raw).ok()? {
        Reply::Same(AlreadyInTarget {
            already_in_target: true,
        }) => Some(
            (0..count)
                .map(|_| TranslatedBlock::AlreadyInTarget {
                    detected_language: None,
                })
                .collect(),
        ),
        Reply::Same(_) => None,
        Reply::Translated(results) => {
            let mut by_id = HashMap::new();
            for result in results {
                if result.id >= count || by_id.insert(result.id, result.text).is_some() {
                    return None;
                }
            }
            (0..count)
                .map(|id| {
                    by_id.remove(&id).map(|html| TranslatedBlock::Translated {
                        html,
                        detected_language: None,
                    })
                })
                .collect()
        }
    }
}
