//! The one reader of the rollout flags: ConnectV2 (`connect-v2`), Nango
//! (`nango`) and Composio (`composio`).
//!
//! This is the only Rust file that names the flags. Every answer goes through
//! one per-user cache, held by the one [`CachedRolloutFlags`] each process
//! builds in `composition`; a failed read is an error, which the resolver
//! counts as both off.

use connectors_core::ports::{RolloutFlagReader, RolloutFlags};
use feature_flags_core::{FeatureFlags, FlagRefresh};
use macro_user_id::user_id::MacroUserIdStr;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[cfg(test)]
mod test;

/// The PostHog flag that puts a user on the connector service (ConnectV2).
/// The web reads the same key.
const CONNECT_V2_FLAG_KEY: feature_flags_core::Flag = feature_flags_core::flags::CONNECT_V2;

/// The PostHog flag that lets Nango Cloud serve its apps to a user. It counts
/// only beside [`CONNECT_V2_FLAG_KEY`]. The web reads the same key.
const NANGO_FLAG_KEY: feature_flags_core::Flag = feature_flags_core::flags::NANGO;

/// The PostHog flag that lets Composio serve its apps to a user. It counts
/// only beside [`CONNECT_V2_FLAG_KEY`].
const COMPOSIO_FLAG_KEY: feature_flags_core::Flag = feature_flags_core::flags::COMPOSIO;

/// How long one user's answer is reused, unless a [`FlagRefresh`] says
/// otherwise: every resolution asks.
const CACHE_TTL: Duration = Duration::from_secs(60);

/// The rollout flags, read through a per-user cache.
pub struct CachedRolloutFlags<F> {
    /// `None` in a deployment without a flag provider, or without the
    /// connector's client config: nobody is flagged.
    flags: Option<F>,
    /// Each user's last successful answer and when it was read. Failed reads
    /// are not cached, so the next resolution tries again.
    cache: Mutex<HashMap<MacroUserIdStr<'static>, (RolloutFlags, Instant)>>,
    /// How long an answer is reused.
    ttl: Duration,
}

impl<F: FeatureFlags + 'static> CachedRolloutFlags<F> {
    /// Read the flags from `flags`, re-read as `refresh` says, or answer off
    /// for everyone without one.
    pub fn new(flags: Option<F>, refresh: FlagRefresh) -> Self {
        Self {
            flags,
            cache: Mutex::default(),
            ttl: refresh.or(CACHE_TTL),
        }
    }

    fn cached(&self, user: &MacroUserIdStr<'static>) -> Option<RolloutFlags> {
        let cache = self.cache.lock().ok()?;
        let (flags, read_at) = cache.get(user)?;

        (read_at.elapsed() < self.ttl).then_some(*flags)
    }

    fn remember(&self, user: &MacroUserIdStr<'static>, flags: RolloutFlags) {
        let Ok(mut cache) = self.cache.lock() else {
            return;
        };

        cache.retain(|_, (_, read_at)| read_at.elapsed() < self.ttl);
        cache.insert(user.clone(), (flags, Instant::now()));
    }

    /// The provider's answer for `user`, cached.
    async fn provider(
        &self,
        flags: &F,
        user: &MacroUserIdStr<'static>,
    ) -> Result<RolloutFlags, rootcause::Report> {
        if let Some(cached) = self.cached(user) {
            return Ok(cached);
        }

        let snapshot = flags.load(user).await?;
        let read = RolloutFlags {
            connect_v2: snapshot.is_enabled(CONNECT_V2_FLAG_KEY),
            nango: snapshot.is_enabled(NANGO_FLAG_KEY),
            composio: snapshot.is_enabled(COMPOSIO_FLAG_KEY),
        };
        self.remember(user, read);

        Ok(read)
    }
}

impl<F: FeatureFlags + 'static> RolloutFlagReader for CachedRolloutFlags<F> {
    async fn read(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> Result<RolloutFlags, rootcause::Report> {
        let Some(flags) = &self.flags else {
            return Ok(RolloutFlags::default());
        };

        self.provider(flags, user).await
    }
}
