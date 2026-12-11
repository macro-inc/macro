//! The `enable-artifacts` flag, per person.

use feature_flags_core::FeatureFlags;
use macro_user_id::user_id::MacroUserIdStr;

use artifacts_core::ports::ArtifactsRollout;

/// The flag key, the same one the web app reads.
pub const ENABLE_ARTIFACTS: feature_flags_core::Flag = feature_flags_core::flags::ENABLE_ARTIFACTS;

/// Artifacts rolled out by the `enable-artifacts` flag. A failed load
/// counts as off.
pub struct FlaggedArtifacts<F>(pub F);

impl<F: FeatureFlags + Send + Sync + 'static> ArtifactsRollout for FlaggedArtifacts<F> {
    async fn enabled_for(&self, user_id: &MacroUserIdStr<'static>) -> bool {
        match self.0.load(user_id).await {
            Ok(flags) => flags.is_enabled(ENABLE_ARTIFACTS),
            Err(error) => {
                tracing::warn!(error = ?error, "failed to load the artifacts flag");
                false
            }
        }
    }
}
