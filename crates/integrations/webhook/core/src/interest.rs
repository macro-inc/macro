//! A per-process cache in front of [`WebhookInterest`].
//!
//! Ingestion asks "does any webhook name this event" for every consumed
//! event, across every public topic. The answer changes only when someone
//! creates, edits or deletes a webhook, so it is reused per event name for
//! [`INTEREST_TTL`]. Only answers are cached; a failed probe asks again.
//!
//! A webhook created (or a filter widened) is therefore matched from at most
//! [`INTEREST_TTL`] later. There is no in-process invalidation on webhook
//! writes: management runs in the storage service and ingestion in the event
//! stream service, so a write never reaches an ingesting process's cache, and
//! the bound holds either way.

#[cfg(test)]
mod test;

use crate::ports::WebhookInterest;
use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

/// How long one event name's answer is reused.
pub const INTEREST_TTL: Duration = Duration::from_secs(5);

/// [`WebhookInterest`] answers reused per event name for [`INTEREST_TTL`].
pub struct CachedInterest<I> {
    inner: I,
    answers: Mutex<HashMap<String, (bool, Instant)>>,
}

impl<I> CachedInterest<I> {
    /// Cache `inner`'s answers.
    pub fn new(inner: I) -> Self {
        Self {
            inner,
            answers: Mutex::new(HashMap::new()),
        }
    }

    fn cached(&self, event_name: &str) -> Option<bool> {
        let answers = self.answers.lock().unwrap_or_else(PoisonError::into_inner);
        answers
            .get(event_name)
            .filter(|(_, at)| at.elapsed() < INTEREST_TTL)
            .map(|(wanted, _)| *wanted)
    }
}

impl<I: WebhookInterest> WebhookInterest for CachedInterest<I> {
    type Err = I::Err;

    async fn any_webhook_names(&self, event_name: &str) -> Result<bool, Self::Err> {
        if let Some(wanted) = self.cached(event_name) {
            return Ok(wanted);
        }
        let wanted = self.inner.any_webhook_names(event_name).await?;
        // The key set is the public event names (about 130), so the map stays
        // small without sweeping.
        self.answers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(event_name.to_owned(), (wanted, Instant::now()));
        Ok(wanted)
    }
}
