//! The Pipedream outage switch, read through a per-user cache.
//!
//! While the `pipedream-outage-banner` flag is on for a user, the catalog
//! lists the apps only Pipedream connects as temporarily unavailable, from
//! a stored snapshot, and never asks Pipedream's directory. The web shows
//! its outage notice off the same flag, so switching it off when Pipedream
//! is back restores both at once.

use feature_flags_core::FeatureFlags;
use macro_user_id::user_id::MacroUserIdStr;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[cfg(test)]
mod test;

/// The PostHog flag that marks Pipedream as down. The web reads the same key
/// for its outage notice.
const PIPEDREAM_OUTAGE_FLAG_KEY: &str = "pipedream-outage-banner";

/// How long one user's answer is reused: every catalog request asks.
const CACHE_TTL: Duration = Duration::from_secs(60);

/// Whether Pipedream is down, as the catalog sees it for one user.
pub(crate) trait PipedreamOutage: Send + Sync + 'static {
    /// Whether the outage switch is on for `user`. A failed read is off:
    /// the catalog then asks Pipedream's directory, and lists the snapshot
    /// anyway if that fails.
    fn in_outage(&self, user: &MacroUserIdStr<'static>) -> impl Future<Output = bool> + Send;
}

/// The `pipedream-outage-banner` flag, read through a per-user cache.
pub(crate) struct CachedPipedreamOutageFlag<F> {
    /// `None` in a deployment without a flag provider: the switch is off.
    flags: Option<F>,
    /// Each user's last successful answer and when it was read.
    cache: Mutex<HashMap<MacroUserIdStr<'static>, (bool, Instant)>>,
}

impl<F: FeatureFlags + 'static> CachedPipedreamOutageFlag<F> {
    /// Read the flag from `flags`, or answer off for everyone without one.
    pub(crate) fn new(flags: Option<F>) -> Self {
        Self {
            flags,
            cache: Mutex::default(),
        }
    }

    fn cached(&self, user: &MacroUserIdStr<'static>) -> Option<bool> {
        let cache = self.cache.lock().ok()?;
        let (on, read_at) = cache.get(user)?;

        (read_at.elapsed() < CACHE_TTL).then_some(*on)
    }

    fn remember(&self, user: &MacroUserIdStr<'static>, on: bool) {
        let Ok(mut cache) = self.cache.lock() else {
            return;
        };

        cache.retain(|_, (_, read_at)| read_at.elapsed() < CACHE_TTL);
        cache.insert(user.clone(), (on, Instant::now()));
    }
}

impl<F: FeatureFlags + 'static> PipedreamOutage for CachedPipedreamOutageFlag<F> {
    async fn in_outage(&self, user: &MacroUserIdStr<'static>) -> bool {
        let Some(flags) = &self.flags else {
            return false;
        };
        if let Some(on) = self.cached(user) {
            return on;
        }

        match flags.load(user).await {
            Ok(snapshot) => {
                let on = snapshot.is_enabled(PIPEDREAM_OUTAGE_FLAG_KEY);
                self.remember(user, on);
                on
            }
            Err(error) => {
                tracing::warn!(error = ?error, "could not read the Pipedream outage flag; counting it as off");
                false
            }
        }
    }
}
