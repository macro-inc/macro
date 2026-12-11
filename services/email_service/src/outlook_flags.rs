//! PostHog flags that switch email-service behavior for the whole service,
//! each read about once a minute into a switch the domain reads.

use crate::config::Config;
use feature_flags_outbound::{FeatureFlagsClient, FlagSettings};
use std::time::Duration;
use tokio_util::sync::CancellationToken;
use {feature_flags_core::ServiceContext, feature_flags_core::ServiceFeatureFlags};

#[cfg(test)]
mod test;

/// Turns on newest-first Outlook imports and the live pass that stores a
/// folder's new mail during its import round (pubsub workers).
pub const LIVE_IMPORT_PASS_FLAG: feature_flags_core::Flag =
    feature_flags_core::flags::ENABLE_OUTLOOK_IMPORT_LIVE_PASS;

/// Turns on reading the message a Graph change notification names as soon as
/// the webhook accepts it (email-service API).
pub const NOTIFIED_MESSAGE_READS_FLAG: feature_flags_core::Flag =
    feature_flags_core::flags::ENABLE_OUTLOOK_NOTIFIED_MESSAGE_READS;

/// Turns on reading an Outlook mailbox's Recoverable Items folders at each
/// folder discovery and settling mail read in one as deleted for good
/// (pubsub workers).
pub const RECOVERABLE_ITEMS_FLAG: feature_flags_core::Flag =
    feature_flags_core::flags::ENABLE_OUTLOOK_RECOVERABLE_ITEMS;

/// Longest a flag read waits for PostHog.
const FLAG_TIMEOUT: Duration = Duration::from_secs(3);

/// The service identity every Outlook sync flag is evaluated for.
pub const OUTLOOK_SYNC_CONTEXT: ServiceContext = ServiceContext::new("outlook-mailbox-sync");

/// Enables bounded subscription cleanup and durable recovery of stalled inbox removals.
pub const REMOVAL_RECOVERY_FLAG: feature_flags_core::Flag =
    feature_flags_core::flags::ENABLE_EMAIL_LINK_REMOVAL_RECOVERY;

/// The service identity the inbox removal flag is evaluated for.
pub const INBOX_LIFECYCLE_CONTEXT: ServiceContext = ServiceContext::new("email-inbox-lifecycle");

/// Turns on reading a Gmail inbox's label list for a push whose history
/// records no message change, inside the catalog window too (pubsub workers).
pub const LABEL_CHANGE_READS_FLAG: feature_flags_core::Flag =
    feature_flags_core::flags::ENABLE_GMAIL_LABEL_CHANGE_READS;

/// The service identity the Gmail inbox sync's flags are evaluated for.
pub const GMAIL_INBOX_SYNC_CONTEXT: ServiceContext = ServiceContext::new("gmail-inbox-sync");

/// The flag reader this service's flags (the Outlook sync's, the Gmail inbox
/// sync's `enable-gmail-label-change-reads`, `contacts-list-writes`, the draft
/// reply rollout, IMAP enrollment, agent mailboxes' `enable-agent-teammates`
/// and Gmail label renames' `enable-email-label-management`) are read with,
/// from the settings the composition root built once.
pub fn flag_client(
    settings: &FlagSettings,
    posthog_api_key: &str,
) -> anyhow::Result<FeatureFlagsClient> {
    FeatureFlagsClient::new(settings, posthog_api_key, FLAG_TIMEOUT)
        .map_err(|error| anyhow::anyhow!("invalid feature flag configuration: {error:?}"))
}

/// This service's flag settings, built once by each composition root.
pub fn flag_settings(config: &Config) -> anyhow::Result<FlagSettings> {
    FlagSettings::new(
        config.feature_flags_source,
        config.feature_flags_refresh_secs,
        config.environment,
    )
    .map_err(|error| anyhow::anyhow!("invalid feature flag configuration: {error}"))
}

/// A default-off service flag and the domain switch it controls.
pub use feature_flags_core::polling::DefaultOffFlag as ServiceFlag;

/// Sets the switch from its flag every `refresh` (`FEATURE_FLAGS_REFRESH_SECS`,
/// else about once a minute). While a read fails the switch is off, as the
/// sync ran before the flag existed; a failing read warns once until one
/// succeeds.
pub async fn run<F, S>(
    flags: F,
    flag: ServiceFlag<S>,
    refresh: feature_flags_core::FlagRefresh,
    cancellation: CancellationToken,
) where
    F: ServiceFeatureFlags,
    S: Fn(bool) -> bool + Send + Sync,
{
    feature_flags_core::polling::run(flags, flag, refresh, cancellation.cancelled_owned()).await;
}
