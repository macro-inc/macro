//! Whether Soup listings read the `source_items` projection: the
//! `enable-soup-source-items` PostHog flag, read once when the service starts
//! and fixed for the task's lifetime. A flip reaches a task at its next start
//! (deploy or restart). A read that still fails after [`ATTEMPTS`] tries leaves
//! `source_items` off for that task: the listing then reads the item tables,
//! which return the same pages.

use std::time::Duration;
use {feature_flags_core::ServiceContext, feature_flags_core::ServiceFeatureFlags};

#[cfg(test)]
mod test;

/// The PostHog flag that turns `source_items` reads on.
pub(crate) const SOURCE_ITEMS_FLAG: feature_flags_core::Flag =
    feature_flags_core::flags::ENABLE_SOUP_SOURCE_ITEMS;

/// The stable distinct id the flag is evaluated for: one decision for every
/// task, the same identity as the sync stream kill switch.
const FLAG_CONTEXT: ServiceContext = ServiceContext::new("document-storage-service");

/// How many times startup tries to read the flag before falling back to off.
/// Each try is bounded by the adapter's timeout, so a PostHog outage delays
/// startup by about a second.
const ATTEMPTS: u32 = 3;

/// The pause between failed tries.
const RETRY_DELAY: Duration = Duration::from_millis(500);

/// Read the flag once, at startup. Off when the flag is missing, off, or
/// cannot be read.
#[tracing::instrument(
    name = "soup.source_items.flag_read",
    skip_all,
    fields(
        feature_flag.key = SOURCE_ITEMS_FLAG.key(),
        feature_flag.enabled = tracing::field::Empty,
        attempts = tracing::field::Empty,
    )
)]
pub(crate) async fn read_at_startup<F: ServiceFeatureFlags>(flags: &F) -> bool {
    let mut attempt = 0;
    let enabled = loop {
        attempt += 1;
        match flags.load_service(FLAG_CONTEXT).await {
            Ok(snapshot) => break snapshot.is_enabled(SOURCE_ITEMS_FLAG),
            Err(error) if attempt < ATTEMPTS => {
                tracing::warn!(
                    ?error,
                    attempt,
                    "could not read the soup source_items flag; retrying"
                );
                tokio::time::sleep(RETRY_DELAY).await;
            }
            Err(error) => {
                tracing::error!(
                    ?error,
                    attempt,
                    "could not read the soup source_items flag; source_items reads stay off until the next start"
                );
                break false;
            }
        }
    };
    let span = tracing::Span::current();
    span.record("feature_flag.enabled", enabled);
    span.record("attempts", attempt);
    tracing::info!(enabled, "soup source_items reads");
    enabled
}
