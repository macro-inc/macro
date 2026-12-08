//! PostHog flags that switch email-service behavior for the whole service,
//! each read about once a minute into a switch the domain reads.

use crate::config::{Config, Environment};
use feature_flags_outbound::posthog::PostHogFeatureFlags;
use std::time::Duration;
use tokio_util::sync::CancellationToken;
use {feature_flags_core::ServiceContext, feature_flags_core::ServiceFeatureFlags};

#[cfg(test)]
mod test;

/// Turns on newest-first Outlook imports and the live pass that stores a
/// folder's new mail during its import round (pubsub workers).
pub const LIVE_IMPORT_PASS_FLAG: &str = "enable-outlook-import-live-pass";

/// Turns on reading the message a Graph change notification names as soon as
/// the webhook accepts it (email-service API).
pub const NOTIFIED_MESSAGE_READS_FLAG: &str = "enable-outlook-notified-message-reads";

/// The service identity every Outlook sync flag is evaluated for.
pub const OUTLOOK_SYNC_CONTEXT: ServiceContext = ServiceContext::new("outlook-mailbox-sync");

/// Enables bounded subscription cleanup and durable recovery of stalled inbox removals.
pub const REMOVAL_RECOVERY_FLAG: &str = "enable-email-link-removal-recovery";

/// The service identity the inbox removal flag is evaluated for.
pub const INBOX_LIFECYCLE_CONTEXT: ServiceContext = ServiceContext::new("email-inbox-lifecycle");

/// PostHog's US ingestion origin, used when `POSTHOG_HOST` is unset.
const DEFAULT_POSTHOG_HOST: &str = "https://us.i.posthog.com";

/// The PostHog client this service's flags (the Outlook sync's,
/// `contacts-list-writes`, and agent mailboxes' `enable-agent-teammates`) are
/// read with, or `None` without a project key,
/// which leaves every flag off.
pub fn posthog(config: &Config) -> anyhow::Result<Option<PostHogFeatureFlags>> {
    posthog_client(
        config.environment,
        config.posthog_api_key(),
        config.posthog_host.value(),
    )
}

/// The PostHog client for `key`, or `None` without one. A blank key counts as
/// none.
pub fn posthog_client(
    environment: Environment,
    key: Option<&str>,
    host: Option<&str>,
) -> anyhow::Result<Option<PostHogFeatureFlags>> {
    key.filter(|key| !key.trim().is_empty())
        .map(|key| {
            PostHogFeatureFlags::new(
                host.unwrap_or(DEFAULT_POSTHOG_HOST),
                key.to_owned(),
                Duration::from_secs(3),
                environment,
            )
        })
        .transpose()
        .map_err(|error| anyhow::anyhow!("invalid feature flag configuration: {error}"))
}

/// A default-off service flag and the domain switch it controls.
pub use feature_flags_core::polling::DefaultOffFlag as ServiceFlag;

/// Sets the switch from its flag about once a minute. Without flags, or while
/// a read fails, the switch is off, as the sync ran before the flag existed;
/// a failing read warns once until one succeeds.
pub async fn run<F, S>(flags: Option<F>, flag: ServiceFlag<S>, cancellation: CancellationToken)
where
    F: ServiceFeatureFlags,
    S: Fn(bool) -> bool + Send + Sync,
{
    feature_flags_core::polling::run(flags, flag, cancellation.cancelled_owned()).await;
}
