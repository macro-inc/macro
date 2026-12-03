//! Each source's import rollout read from the user's feature flags: an
//! import still being rolled out ([`ImportSource::rollout_flag`]) waits on
//! its flag; every other import is on. Hosts without a flag client use
//! [`crate::domain::ports::ImportsOff`].

#[cfg(test)]
mod test;

use feature_flags::FeatureFlags;
use macro_user_id::user_id::MacroUserIdStr;
use tracing::Instrument;

use crate::domain::models::ImportSource;
use crate::domain::ports::{HUBSPOT_ACTIVITIES_FLAG, ImportRollout};

/// The rollout read from the user's feature flags. A failed load leaves every
/// flagged import off.
pub struct FlaggedImports<F>(pub F);

#[async_trait::async_trait]
impl<F: FeatureFlags + 'static> ImportRollout for FlaggedImports<F> {
    async fn enabled_for(&self, user: &MacroUserIdStr<'static>, source: ImportSource) -> bool {
        // Only a flagged source reads flags, so only it gets a span.
        let Some(flag) = source.rollout_flag() else {
            return true;
        };
        self.flag(user, source, flag).await
    }

    async fn hubspot_activities(&self, user: &MacroUserIdStr<'static>) -> bool {
        self.flag(user, ImportSource::Hubspot, HUBSPOT_ACTIVITIES_FLAG)
            .await
    }
}

impl<F: FeatureFlags + 'static> FlaggedImports<F> {
    /// Whether `flag` is on for `user`; off when the flags cannot be loaded.
    async fn flag(
        &self,
        user: &MacroUserIdStr<'static>,
        source: ImportSource,
        flag: &'static str,
    ) -> bool {
        async {
            match self.0.load(user).await {
                Ok(flags) => flags.is_enabled(flag),
                Err(error) => {
                    tracing::warn!(error = ?error, "could not load an import rollout flag; it stays off");
                    false
                }
            }
        }
        .instrument(tracing::info_span!(
            "import.rollout",
            source = source.as_ref(),
            flag
        ))
        .await
    }
}
