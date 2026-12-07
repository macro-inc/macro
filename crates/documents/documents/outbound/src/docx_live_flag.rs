//! The live Word export rollout flag, read from the feature flag service.

use feature_flags_core::FeatureFlags;
use model_owner::Owner;

use documents_core::docx_export::DOCX_LIVE_EXPORT_FLAG;
use documents_core::ports::DocxLiveFlag;

/// [`DOCX_LIVE_EXPORT_FLAG`] for a document's owner. Only user owners are
/// evaluated; documents owned by a team or a bot keep reading the upload.
#[derive(Clone)]
pub struct FlaggedDocxLive<Flags>(pub Flags);

impl<Flags: FeatureFlags + 'static> DocxLiveFlag for FlaggedDocxLive<Flags> {
    fn enabled<'a>(
        &'a self,
        owner: &'a Owner,
    ) -> std::pin::Pin<Box<dyn Future<Output = bool> + Send + 'a>> {
        Box::pin(async move {
            let Owner::User(user) = owner else {
                return false;
            };
            match self.0.load(user).await {
                Ok(flags) => flags.is_enabled(DOCX_LIVE_EXPORT_FLAG),
                Err(report) => {
                    tracing::warn!(error = %report, "live Word flag unreadable; reading the upload");
                    false
                }
            }
        })
    }
}
