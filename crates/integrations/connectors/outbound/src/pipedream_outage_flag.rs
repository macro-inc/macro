//! The Pipedream outage switch, read through a per-user cache.
//!
//! While the `pipedream-outage-banner` flag is on for a user, Pipedream is
//! never called for them: the catalog lists the apps only Pipedream connects
//! as temporarily unavailable, from a stored snapshot, and the Pipedream
//! source refuses connecting, dialing, addressing and calling their apps at
//! once, with [`unavailable`]. The web shows its outage notice off the same
//! flag, so switching it off when Pipedream is back restores all of it.

use feature_flags_core::{FeatureFlags, FlagRefresh};
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::Report;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use upstream_error::{UpstreamError, UpstreamFailure};

#[cfg(test)]
mod test;

/// The PostHog flag that marks Pipedream as down. The web reads the same key
/// for its outage notice.
const PIPEDREAM_OUTAGE_FLAG_KEY: feature_flags_core::Flag =
    feature_flags_core::flags::PIPEDREAM_OUTAGE_BANNER;

/// How long one user's answer is reused, unless a [`FlagRefresh`] says
/// otherwise: every catalog request asks.
const CACHE_TTL: Duration = Duration::from_secs(60);

/// How Pipedream's outage is named to users, who never see Pipedream itself.
const UPSTREAM_SERVICE: &str = "The app connection service";

/// Whether Pipedream is down, as the catalog and the Pipedream source see it
/// for one user.
///
/// `#[async_trait]` so the catalog and the source share one
/// `Arc<dyn PipedreamOutage>`, and with it one cache.
#[async_trait::async_trait]
pub(crate) trait PipedreamOutage: Send + Sync + 'static {
    /// Whether the outage switch is on for `user`. A failed read is off:
    /// the catalog then asks Pipedream's directory, and lists the snapshot
    /// anyway if that fails.
    async fn in_outage(&self, user: &MacroUserIdStr<'static>) -> bool;
}

#[async_trait::async_trait]
impl<T: PipedreamOutage + ?Sized> PipedreamOutage for Arc<T> {
    async fn in_outage(&self, user: &MacroUserIdStr<'static>) -> bool {
        (**self).in_outage(user).await
    }
}

/// The refusal of a Pipedream call skipped because the switch is on: an
/// [`UpstreamError`], so the service answers it as an outage.
pub(crate) fn unavailable() -> Report {
    Report::new(UpstreamError {
        service: UPSTREAM_SERVICE,
        failure: UpstreamFailure::Unavailable,
    })
    .context("Pipedream is switched off by the outage flag")
    .into_dynamic()
}

/// The `pipedream-outage-banner` flag, read through a per-user cache.
pub(crate) struct CachedPipedreamOutageFlag<F> {
    /// `None` in a deployment without a flag provider: the switch is off.
    flags: Option<F>,
    /// Each user's last successful answer and when it was read.
    cache: Mutex<HashMap<MacroUserIdStr<'static>, (bool, Instant)>>,
    /// How long an answer is reused.
    ttl: Duration,
}

impl<F: FeatureFlags + 'static> CachedPipedreamOutageFlag<F> {
    /// Read the flag from `flags`, re-read as `refresh` says, or answer off
    /// for everyone without one.
    pub(crate) fn new(flags: Option<F>, refresh: FlagRefresh) -> Self {
        Self {
            flags,
            cache: Mutex::default(),
            ttl: refresh.or(CACHE_TTL),
        }
    }

    fn cached(&self, user: &MacroUserIdStr<'static>) -> Option<bool> {
        let cache = self.cache.lock().ok()?;
        let (on, read_at) = cache.get(user)?;

        (read_at.elapsed() < self.ttl).then_some(*on)
    }

    fn remember(&self, user: &MacroUserIdStr<'static>, on: bool) {
        let Ok(mut cache) = self.cache.lock() else {
            return;
        };

        cache.retain(|_, (_, read_at)| read_at.elapsed() < self.ttl);
        cache.insert(user.clone(), (on, Instant::now()));
    }
}

#[async_trait::async_trait]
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
