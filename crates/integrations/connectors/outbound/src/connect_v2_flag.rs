//! The one reader of the rollout flags: ConnectV2 (`connect-v2`), Nango
//! (`nango`) and Composio (`composio`).
//!
//! This is the only Rust file that names the flags. Every answer goes through
//! one per-user cache, held by the one [`CachedRolloutFlags`] each process
//! builds in `composition`; a failed read is an error, which the resolver
//! counts as both off.

use connectors_core::ports::{RolloutFlagReader, RolloutFlags};
use feature_flags_core::FeatureFlags;
use macro_user_id::user_id::MacroUserIdStr;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[cfg(test)]
mod test;

/// The PostHog flag that puts a user on the connector service (ConnectV2).
/// The web reads the same key.
const CONNECT_V2_FLAG_KEY: &str = "connect-v2";

/// The PostHog flag that lets Nango Cloud serve its apps to a user. It counts
/// only beside [`CONNECT_V2_FLAG_KEY`]. The web reads the same key.
const NANGO_FLAG_KEY: &str = "nango";

/// The PostHog flag that lets Composio serve its apps to a user. It counts
/// only beside [`CONNECT_V2_FLAG_KEY`].
const COMPOSIO_FLAG_KEY: &str = "composio";

/// How long one user's answer is reused: every resolution asks.
const CACHE_TTL: Duration = Duration::from_secs(60);

/// The rollout flags, read through a per-user cache.
pub struct CachedRolloutFlags<F> {
    /// `None` in a deployment without a flag provider, or without the
    /// connector's client config: nobody is flagged.
    flags: Option<F>,
    /// Each user's last successful answer and when it was read. Failed reads
    /// are not cached, so the next resolution tries again.
    cache: Mutex<HashMap<MacroUserIdStr<'static>, (RolloutFlags, Instant)>>,
    /// A local stack's switches: each flag set here is on for everyone,
    /// whatever the provider says.
    everyone_on: RolloutFlags,
}

impl<F: FeatureFlags + 'static> CachedRolloutFlags<F> {
    /// Read the flags from `flags`, or answer off for everyone without one.
    pub fn new(flags: Option<F>) -> Self {
        Self {
            flags,
            cache: Mutex::default(),
            everyone_on: RolloutFlags::default(),
        }
    }

    /// Put every user on `connect-v2` when `on` (local stacks), whatever the
    /// provider says.
    #[must_use]
    pub fn everyone_on_connect_v2(mut self, on: bool) -> Self {
        self.everyone_on.connect_v2 = on;
        self
    }

    /// Put every user on `nango` when `on` (local stacks), whatever the
    /// provider says. It still counts only beside `connect-v2`.
    #[must_use]
    pub fn everyone_on_nango(mut self, on: bool) -> Self {
        self.everyone_on.nango = on;
        self
    }

    /// Put every user on `composio` when `on` (local stacks), whatever the
    /// provider says. It still counts only beside `connect-v2`.
    #[must_use]
    pub fn everyone_on_composio(mut self, on: bool) -> Self {
        self.everyone_on.composio = on;
        self
    }

    fn cached(&self, user: &MacroUserIdStr<'static>) -> Option<RolloutFlags> {
        let cache = self.cache.lock().ok()?;
        let (flags, read_at) = cache.get(user)?;

        (read_at.elapsed() < CACHE_TTL).then_some(*flags)
    }

    fn remember(&self, user: &MacroUserIdStr<'static>, flags: RolloutFlags) {
        let Ok(mut cache) = self.cache.lock() else {
            return;
        };

        cache.retain(|_, (_, read_at)| read_at.elapsed() < CACHE_TTL);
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
        let local = self.everyone_on;
        if local.connect_v2 && local.nango && local.composio {
            return Ok(local);
        }
        let Some(flags) = &self.flags else {
            return Ok(local);
        };

        match self.provider(flags, user).await {
            Ok(read) => Ok(RolloutFlags {
                connect_v2: read.connect_v2 || local.connect_v2,
                nango: read.nango || local.nango,
                composio: read.composio || local.composio,
            }),
            // A local switch holds through a provider outage; the rest is off.
            Err(error) if local != RolloutFlags::default() => {
                tracing::warn!(error = ?error, "could not read the rollout flags; answering the local switches only");
                Ok(local)
            }
            Err(error) => Err(error),
        }
    }
}
