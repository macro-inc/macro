use crm_core::email_privacy::{ENABLE_CRM_MULTI_INBOX, MultiInboxEmailGate};
use feature_flags_core::FeatureFlags;
use macro_user_id::user_id::MacroUserIdStr;

/// Caller-scoped remote rollout for secondary and promoted shared-inbox opt-in.
/// Missing or failed flag loads keep opt-in off.
pub struct FlaggedMultiInboxEmail<F>(pub F);

impl<F> std::fmt::Debug for FlaggedMultiInboxEmail<F> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("FlaggedMultiInboxEmail")
            .finish_non_exhaustive()
    }
}

#[async_trait::async_trait]
impl<F: FeatureFlags + Send + Sync> MultiInboxEmailGate for FlaggedMultiInboxEmail<F> {
    #[tracing::instrument(name = "crm.multi_inbox.availability", skip_all)]
    async fn enabled_for(&self, caller: MacroUserIdStr<'_>) -> bool {
        match self.0.load(&caller).await {
            Ok(flags) => flags.is_enabled(ENABLE_CRM_MULTI_INBOX),
            Err(error) => {
                tracing::warn!(error = ?error, "failed to load CRM multi-inbox flag");
                false
            }
        }
    }
}

#[cfg(test)]
mod test;
