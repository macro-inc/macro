use crm_core::contact_phones::{
    CONTACT_PHONES_FLAG, CONTACT_PHONES_FLAGS_CONTEXT, ContactPhonesGate,
};
use feature_flags_core::{ServiceContext, ServiceFeatureFlags};

/// One global rollout identity across HTTP and agent CSV writes.
pub struct FlaggedContactPhones<F>(pub F);

impl<F> std::fmt::Debug for FlaggedContactPhones<F> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("FlaggedContactPhones")
            .finish_non_exhaustive()
    }
}

#[async_trait::async_trait]
impl<F: ServiceFeatureFlags + Send + Sync> ContactPhonesGate for FlaggedContactPhones<F> {
    #[tracing::instrument(name = "crm.contact_phones.availability", skip_all)]
    async fn enabled(&self) -> bool {
        match self
            .0
            .load_service(ServiceContext::new(CONTACT_PHONES_FLAGS_CONTEXT))
            .await
        {
            Ok(flags) => flags.is_enabled(CONTACT_PHONES_FLAG),
            Err(error) => {
                tracing::warn!(error = ?error, "failed to load CRM phone rollout flag");
                false
            }
        }
    }
}
