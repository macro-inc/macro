//! Where the whole-day dates rollout is decided.

#[cfg(test)]
mod test;

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use feature_flags_core::{FeatureFlags, FlagRefresh};
use macro_user_id::user_id::MacroUserIdStr;
use tracing::Instrument;

use properties_core::ports::{WholeDayDates, WholeDayDatesOff};

/// Per-user rollout key in PostHog. A missing flag is off.
pub const WHOLE_DAY_DATES_FLAG: feature_flags_core::Flag =
    feature_flags_core::flags::ENABLE_WHOLE_DAY_DATES;

/// How long a user's answer is reused, unless a [`FlagRefresh`] says
/// otherwise.
const FLAG_TTL: Duration = Duration::from_secs(60);
/// How long a failed read keeps the user off before asking again.
const FLAG_FAILURE_TTL: Duration = Duration::from_secs(10);
/// Users whose answers are kept at once; past it, expired ones are dropped,
/// then all of them.
const FLAG_USERS: usize = 10_000;

/// The rollout read from the user's feature flags; failing to load them is
/// off. Each user's answer is kept a while, so a sweep or an import with many
/// dates asks PostHog once.
pub struct FlaggedWholeDayDates<F> {
    flags: F,
    ttl: Duration,
    failure_ttl: Duration,
    answers: Mutex<HashMap<String, (Instant, bool)>>,
}

impl<F> FlaggedWholeDayDates<F> {
    pub fn new(flags: F, refresh: FlagRefresh) -> Self {
        Self::with_ttls(flags, refresh.or(FLAG_TTL), refresh.or(FLAG_FAILURE_TTL))
    }

    fn with_ttls(flags: F, ttl: Duration, failure_ttl: Duration) -> Self {
        Self {
            flags,
            ttl,
            failure_ttl,
            answers: Mutex::default(),
        }
    }

    fn cached(&self, user: &str, now: Instant) -> Option<bool> {
        let answers = self.answers.lock().ok()?;
        answers
            .get(user)
            .filter(|(until, _)| *until > now)
            .map(|(_, enabled)| *enabled)
    }

    fn remember(&self, user: String, until: Instant, enabled: bool, now: Instant) {
        let Ok(mut answers) = self.answers.lock() else {
            return;
        };
        if answers.len() >= FLAG_USERS {
            answers.retain(|_, (until, _)| *until > now);
            if answers.len() >= FLAG_USERS {
                answers.clear();
            }
        }
        answers.insert(user, (until, enabled));
    }
}

impl<F: FeatureFlags + 'static> WholeDayDates for FlaggedWholeDayDates<F> {
    fn enabled_for<'a>(
        &'a self,
        user: &'a MacroUserIdStr<'_>,
    ) -> Pin<Box<dyn Future<Output = bool> + Send + 'a>> {
        Box::pin(async move {
            let span = tracing::info_span!(
                "whole_day_dates.flag",
                cache = tracing::field::Empty,
                enabled = tracing::field::Empty,
            );
            let now = Instant::now();
            let key = user.as_ref().to_owned();
            if let Some(enabled) = self.cached(&key, now) {
                span.record("cache", "hit");
                span.record("enabled", enabled);
                return enabled;
            }
            span.record("cache", "miss");
            let (enabled, ttl) = match self.flags.load(user).instrument(span.clone()).await {
                Ok(flags) => (flags.is_enabled(WHOLE_DAY_DATES_FLAG), self.ttl),
                Err(error) => {
                    tracing::warn!(parent: &span, error = ?error, "failed to load the whole-day dates flag; it stays off");
                    (false, self.failure_ttl)
                }
            };
            span.record("enabled", enabled);
            self.remember(key, now + ttl, enabled, now);
            enabled
        })
    }
}

/// The rollout a host composes: each user's flag, and off on a host
/// without a flag client.
pub fn whole_day_dates<F: FeatureFlags + 'static>(
    flags: Option<F>,
    refresh: FlagRefresh,
) -> Arc<dyn WholeDayDates> {
    match flags {
        Some(flags) => Arc::new(FlaggedWholeDayDates::new(flags, refresh)),
        None => Arc::new(WholeDayDatesOff),
    }
}
