//! The `enable-artifacts` flag, per person.

use feature_flags::FeatureFlags;
use macro_user_id::user_id::MacroUserIdStr;

use crate::domain::ports::ArtifactsRollout;

#[cfg(test)]
mod test;

/// The flag key, the same one the web app reads.
pub const ENABLE_ARTIFACTS: &str = "enable-artifacts";

/// Artifacts rolled out by the `enable-artifacts` flag. A failed load
/// counts as off.
pub struct FlaggedArtifacts<F> {
    flags: F,
    on_for_everyone: bool,
}

impl<F> FlaggedArtifacts<F> {
    /// Ask the flag for each person.
    pub fn new(flags: F) -> Self {
        Self {
            flags,
            on_for_everyone: false,
        }
    }

    /// On for everyone without asking the flag: local stacks, whose seeded
    /// people the remote flag never targets. The web app turns the flag on
    /// in local builds the same way.
    pub fn on_for_everyone(flags: F) -> Self {
        Self {
            flags,
            on_for_everyone: true,
        }
    }
}

impl<F: FeatureFlags + Send + Sync + 'static> ArtifactsRollout for FlaggedArtifacts<F> {
    async fn enabled_for(&self, user_id: &MacroUserIdStr<'static>) -> bool {
        if self.on_for_everyone {
            return true;
        }
        match self.flags.load(user_id).await {
            Ok(flags) => flags.is_enabled(ENABLE_ARTIFACTS),
            Err(error) => {
                tracing::warn!(error = ?error, "failed to load the artifacts flag");
                false
            }
        }
    }
}
