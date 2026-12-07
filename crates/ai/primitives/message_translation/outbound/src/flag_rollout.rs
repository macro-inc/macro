//! The translation rollout read from per-user feature flags.
use feature_flags_core::FeatureFlags;
use macro_user_id::user_id::MacroUserIdStr;
use message_translation_core::{TRANSLATION_FLAG, TranslationRollout};
use tracing::Instrument;

/// [`TRANSLATION_FLAG`] for each caller. Fails closed: with no flag client,
/// or when the caller's flags can't be read, translation is off.
pub struct FlagTranslationRollout<F>(pub Option<F>);

#[async_trait::async_trait]
impl<F: FeatureFlags> TranslationRollout for FlagTranslationRollout<F> {
    async fn enabled(&self, user: &MacroUserIdStr<'static>) -> bool {
        let Some(flags) = &self.0 else {
            return false;
        };
        let span = tracing::info_span!("translation.rollout", enabled = tracing::field::Empty);
        let enabled = match flags.load(user).instrument(span.clone()).await {
            Ok(snapshot) => snapshot.is_enabled(TRANSLATION_FLAG),
            Err(error) => {
                tracing::warn!(parent: &span, ?error, "could not read the translation flag; translation is off");
                false
            }
        };
        span.record("enabled", enabled);
        enabled
    }
}

#[cfg(test)]
mod test;
