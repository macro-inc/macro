//! The one reader of the Macro Connect rollout flag.
//!
//! This is the only Rust file that names the flag. Every answer goes through
//! one per-user cache, held by the one [`CachedMacroConnectEnabledFlag`] each process
//! builds in `composition`; a failed read is an error, which the resolver
//! counts as off (rule 9).

use connectors_core::ports::MacroConnectEnabledFlagReader;
use feature_flags_core::FeatureFlags;
use macro_user_id::user_id::MacroUserIdStr;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[cfg(test)]
mod test;

/// The PostHog flag that puts a user on Macro Connect. The web reads the
/// same key.
const MACRO_CONNECT_ENABLED_FLAG_KEY: &str = "macro-connect";

/// How long one user's answer is reused: every resolution asks.
const CACHE_TTL: Duration = Duration::from_secs(60);

/// The `macro-connect` flag, read through a per-user cache.
pub struct CachedMacroConnectEnabledFlag<F> {
    /// `None` in a deployment without a flag provider: nobody is flagged.
    flags: Option<F>,
    /// Each user's last successful answer and when it was read. Failed reads
    /// are not cached, so the next resolution tries again.
    cache: Mutex<HashMap<MacroUserIdStr<'static>, (bool, Instant)>>,
    /// A local stack's switch: everyone is on, the provider unread.
    everyone_on: bool,
}

impl<F: FeatureFlags + 'static> CachedMacroConnectEnabledFlag<F> {
    /// Read the flag from `flags`, or answer off for everyone without one.
    pub fn new(flags: Option<F>) -> Self {
        Self {
            flags,
            cache: Mutex::default(),
            everyone_on: false,
        }
    }

    /// Put every user on when `on` (local stacks), whatever the provider
    /// says.
    #[must_use]
    pub fn everyone_on(mut self, on: bool) -> Self {
        self.everyone_on = on;
        self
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

impl<F: FeatureFlags + 'static> MacroConnectEnabledFlagReader for CachedMacroConnectEnabledFlag<F> {
    async fn read(&self, user: &MacroUserIdStr<'static>) -> Result<bool, rootcause::Report> {
        if self.everyone_on {
            return Ok(true);
        }
        let Some(flags) = &self.flags else {
            return Ok(false);
        };
        if let Some(on) = self.cached(user) {
            return Ok(on);
        }

        let on = flags
            .load(user)
            .await?
            .is_enabled(MACRO_CONNECT_ENABLED_FLAG_KEY);
        self.remember(user, on);

        Ok(on)
    }
}
