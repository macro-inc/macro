//! Whether a model is told about generative UI's widgets: per person, from
//! [`dynamic_ui::GENERATIVE_UI_FLAG`]. Decoding never asks; only what the
//! model reads (`DisplayResults`, ExecuteCode's view schema, the code-mode
//! prompt) follows the answer.

use dynamic_ui::{GENERATIVE_UI_FLAG, Offer};
use feature_flags::FeatureFlags;
use macro_user_id::user_id::MacroUserIdStr;
use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use tokio::time::{Duration, Instant};
use tracing::Instrument;

#[cfg(test)]
mod test;

/// Which widgets a model working for a person is told about.
pub trait GenerativeUiPolicy: Send + Sync {
    /// The offer for `user`, the person the model works for (a chat's or a
    /// session's owner); an unreadable flag offers today's widgets.
    fn offer<'a>(
        &'a self,
        user: &'a MacroUserIdStr<'_>,
    ) -> Pin<Box<dyn Future<Output = Offer> + Send + 'a>>;
}

/// Today's widgets for everyone: a deployment with no flag provider.
pub struct NoGenerativeUi;

impl GenerativeUiPolicy for NoGenerativeUi {
    fn offer<'a>(
        &'a self,
        _: &'a MacroUserIdStr<'_>,
    ) -> Pin<Box<dyn Future<Output = Offer> + Send + 'a>> {
        Box::pin(async { Offer::Views })
    }
}

/// How long a person's answer is reused, so a turn rarely waits on the flag
/// provider; a failed read is retried sooner.
const ANSWER_TTL: Duration = Duration::from_secs(60);
const FAILURE_TTL: Duration = Duration::from_secs(10);
/// People whose answers are kept at once; past it, expired ones are dropped,
/// then all of them.
const CACHED_PEOPLE: usize = 10_000;

/// Generative UI for people with [`GENERATIVE_UI_FLAG`].
pub struct FlaggedGenerativeUi<F> {
    flags: F,
    cached: Arc<Mutex<HashMap<String, (Instant, Offer)>>>,
}

impl<F: FeatureFlags> FlaggedGenerativeUi<F> {
    /// Read the flag from `flags`, whose load has a bounded deadline.
    pub fn new(flags: F) -> Self {
        Self {
            flags,
            cached: Arc::default(),
        }
    }

    async fn read(&self, user: &MacroUserIdStr<'_>) -> Offer {
        let span = tracing::info_span!(
            "generative_ui.flag",
            cache = tracing::field::Empty,
            offer = tracing::field::Empty,
        );
        let now = Instant::now();
        let key = user.as_ref().to_owned();
        let hit = self
            .cached
            .lock()
            .ok()
            .and_then(|cached| cached.get(&key).copied())
            .filter(|(until, _)| *until > now)
            .map(|(_, offer)| offer);
        if let Some(offer) = hit {
            span.record("cache", "hit");
            span.record("offer", tracing::field::debug(offer));
            return offer;
        }
        span.record("cache", "miss");
        let (offer, ttl) = match self.flags.load(user).instrument(span.clone()).await {
            Ok(snapshot) if snapshot.is_enabled(GENERATIVE_UI_FLAG) => {
                (Offer::GenerativeUi, ANSWER_TTL)
            }
            Ok(_) => (Offer::Views, ANSWER_TTL),
            Err(error) => {
                tracing::warn!(parent: &span, ?error, "feature flags unavailable; offering today's widgets");
                (Offer::Views, FAILURE_TTL)
            }
        };
        span.record("offer", tracing::field::debug(offer));
        if let Ok(mut cached) = self.cached.lock() {
            if cached.len() >= CACHED_PEOPLE {
                cached.retain(|_, (until, _)| *until > now);
                if cached.len() >= CACHED_PEOPLE {
                    cached.clear();
                }
            }
            cached.insert(key, (now + ttl, offer));
        }
        offer
    }
}

impl<F: FeatureFlags> GenerativeUiPolicy for FlaggedGenerativeUi<F> {
    fn offer<'a>(
        &'a self,
        user: &'a MacroUserIdStr<'_>,
    ) -> Pin<Box<dyn Future<Output = Offer> + Send + 'a>> {
        Box::pin(self.read(user))
    }
}
