//! The one reader of the connector service's rollout flag.
//!
//! This is the only Rust file that names the flag. Every answer goes through
//! one per-user cache, held by the one [`CachedConnectorServiceFlag`] each process
//! builds in `composition`; a failed read is an error, which the resolver
//! counts as off (rule 9).
//!
//! A local stack has no PostHog project to read the flag from, so its
//! composition may turn the rollout on for everyone instead
//! ([`CachedConnectorServiceFlag::with_local_rollout`]); `composition`
//! refuses that outside `ENVIRONMENT=local`.

use connectors_core::ports::ConnectorServiceFlagReader;
use feature_flags_core::FeatureFlags;
use macro_user_id::user_id::MacroUserIdStr;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[cfg(test)]
mod test;

/// The PostHog flag that puts a user on the connector service. The web
/// reads the same key.
const CONNECTOR_SERVICE_FLAG_KEY: &str = "connector-service";

/// How long one user's answer is reused: every resolution asks.
const CACHE_TTL: Duration = Duration::from_secs(60);

/// The `connector-service` flag, read through a per-user cache.
pub struct CachedConnectorServiceFlag<F> {
    /// `None` in a deployment without a flag provider: nobody is flagged.
    flags: Option<F>,
    /// The rollout is on for everyone, whatever the provider says: a local
    /// stack's override, never set in a deployment.
    local_rollout: bool,
    /// Each user's last successful answer and when it was read. Failed reads
    /// are not cached, so the next resolution tries again.
    cache: Mutex<HashMap<MacroUserIdStr<'static>, (bool, Instant)>>,
}

impl<F: FeatureFlags + 'static> CachedConnectorServiceFlag<F> {
    /// Read the flag from `flags`, or answer off for everyone without one.
    pub fn new(flags: Option<F>) -> Self {
        Self {
            flags,
            local_rollout: false,
            cache: Mutex::default(),
        }
    }

    /// With `on`, answer on for everyone without reading the flag: a local
    /// stack's override, which `composition` refuses outside
    /// `ENVIRONMENT=local`.
    pub fn with_local_rollout(mut self, on: bool) -> Self {
        self.local_rollout = on;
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

impl<F: FeatureFlags + 'static> ConnectorServiceFlagReader for CachedConnectorServiceFlag<F> {
    async fn read(&self, user: &MacroUserIdStr<'static>) -> Result<bool, rootcause::Report> {
        if self.local_rollout {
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
            .is_enabled(CONNECTOR_SERVICE_FLAG_KEY);
        self.remember(user, on);

        Ok(on)
    }
}
