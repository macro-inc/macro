//! The operator's kill switch for the streamed sync: while the
//! `disable-soup-sync-stream` service flag is on, the stream route refuses
//! every stream with 403, which clients take as "unsupported" and sync by
//! paging instead. The client flag rolls the feature out; this switch reaches
//! every open client within [`FLAG_TTL`] of a flip, hidden tabs and dev
//! builds (where the client flag is forced on) included.

use {feature_flags_core::ServiceContext, feature_flags_core::ServiceFeatureFlags};
use macro_env::Environment;
use std::time::Duration;
use tokio::sync::Mutex;
use tokio::time::Instant;

#[cfg(test)]
mod test;

/// The PostHog flag that turns the streamed sync off.
pub(crate) const DISABLE_FLAG: &str = "disable-soup-sync-stream";

/// The stable distinct id the flag is evaluated for: one decision for every
/// task.
const FLAG_CONTEXT: ServiceContext = ServiceContext::new("document-storage-service");

/// How long one read of the flag is used: one PostHog request per task per
/// this long, none per stream.
const FLAG_TTL: Duration = Duration::from_secs(30);

/// Whether the streamed sync is switched off.
pub(crate) enum SyncStreamSwitch<F> {
    /// Never off: a local stack has no PostHog project.
    On,
    /// Read from the flag, cached for [`FLAG_TTL`]. A failed read leaves
    /// streams on.
    Flag {
        flags: F,
        /// The last read and when it was made.
        last: Mutex<Option<(Instant, bool)>>,
    },
}

impl<F: ServiceFeatureFlags> SyncStreamSwitch<F> {
    /// Never off in a local stack; elsewhere read from `flags`.
    pub(crate) fn new(environment: Environment, flags: F) -> Self {
        match environment {
            Environment::Local => Self::On,
            Environment::Develop | Environment::Production => Self::Flag {
                flags,
                last: Mutex::new(None),
            },
        }
    }

    /// Whether streams are refused now.
    pub(crate) async fn disabled(&self) -> bool {
        let (flags, last) = match self {
            Self::On => return false,
            Self::Flag { flags, last } => (flags, last),
        };
        // Held across the read, so concurrent stream starts wait for one read.
        let mut last = last.lock().await;
        if let Some((at, disabled)) = *last
            && at.elapsed() < FLAG_TTL
        {
            return disabled;
        }
        let disabled = read(flags).await;
        *last = Some((Instant::now(), disabled));
        disabled
    }
}

/// One read of the flag. A failed read is "on": PostHog being slow or down
/// must not move every client to paging.
#[tracing::instrument(
    name = "soup.sync_stream.switch_read",
    skip_all,
    fields(feature_flag.key = DISABLE_FLAG, feature_flag.enabled = tracing::field::Empty)
)]
async fn read<F: ServiceFeatureFlags>(flags: &F) -> bool {
    let disabled = match flags.load_service(FLAG_CONTEXT).await {
        Ok(snapshot) => snapshot.is_enabled(DISABLE_FLAG),
        Err(error) => {
            tracing::warn!(
                ?error,
                "could not read the soup sync stream kill switch; streams stay on"
            );
            false
        }
    };
    tracing::Span::current().record("feature_flag.enabled", disabled);
    disabled
}
