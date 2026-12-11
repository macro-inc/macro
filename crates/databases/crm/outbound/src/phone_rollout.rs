use crm_core::contact_phones::{
    CONTACT_PHONES_FLAG, CONTACT_PHONES_FLAGS_CONTEXT, ContactPhonesGate,
};
use crm_core::model::CrmError;
use feature_flags_core::{ServiceContext, ServiceFeatureFlags};

/// How many times one write reads the flag before its answer is unknown. Each
/// read is bounded by the adapter's timeout.
const ATTEMPTS: u32 = 2;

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
    #[tracing::instrument(
        name = "crm.contact_phones.availability",
        skip_all,
        fields(
            feature_flag.key = CONTACT_PHONES_FLAG.key(),
            outcome = tracing::field::Empty,
            attempts = tracing::field::Empty,
        )
    )]
    async fn enabled(&self) -> Result<bool, CrmError> {
        let mut attempt = 0;
        let enabled = loop {
            attempt += 1;
            match self
                .0
                .load_service(ServiceContext::new(CONTACT_PHONES_FLAGS_CONTEXT))
                .await
            {
                Ok(flags) => break Ok(flags.is_enabled(CONTACT_PHONES_FLAG)),
                Err(error) if attempt < ATTEMPTS => {
                    tracing::warn!(error = ?error, attempt, "failed to load CRM phone rollout flag; retrying");
                }
                // An unread flag is not an off one: the caller tries again.
                Err(error) => {
                    tracing::warn!(error = ?error, attempt, "failed to load CRM phone rollout flag");
                    break Err(CrmError::ContactPhonesAvailabilityUnknown);
                }
            }
        };

        let outcome = match enabled {
            Ok(true) => "on",
            Ok(false) => "off",
            Err(_) => "unknown",
        };
        let span = tracing::Span::current();
        span.record("outcome", outcome);
        span.record("attempts", attempt);
        enabled
    }
}
