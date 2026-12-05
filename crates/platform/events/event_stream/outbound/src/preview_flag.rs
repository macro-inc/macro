//! [`PreviewFlag`] over the backend feature flags (`public-event-stream`).

#[cfg(test)]
mod test;

use event_stream_core::ports::PreviewFlag;
use feature_flags_core::FeatureFlags;
use macro_user_id::user_id::MacroUserIdStr;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

/// The rollout flag for the catalog, family wildcards, preview events and
/// the flagged streams' limits; replay works on every stream without it.
pub const PUBLIC_EVENT_STREAM_FLAG: &str = "public-event-stream";

/// How long one user's evaluation is reused. Webhook ingestion evaluates per
/// matched webhook owner, so this bounds flag loads per event.
const CACHE_TTL: Duration = Duration::from_secs(60);

/// How long a failed evaluation is reused (as off), so a flag-service outage
/// costs one load per user per interval, not one per event.
const FAILURE_TTL: Duration = Duration::from_secs(10);

/// Cache size past which expired entries are swept on insert, at most once
/// per [`FAILURE_TTL`] (the shortest an entry lives): a sweep over live
/// entries frees nothing, so sweeping on every insert would walk the whole
/// map under the lock for each new user.
const SWEEP_THRESHOLD: usize = 10_000;

/// One user's evaluation: concurrent callers share one load.
#[derive(Default)]
struct Slot {
    /// The answer and when it expires, once loaded.
    cell: tokio::sync::OnceCell<(bool, Instant)>,
}

impl Slot {
    fn expired(&self, now: Instant) -> bool {
        self.cell.get().is_some_and(|(_, expires)| *expires <= now)
    }
}

/// The per-user slots and when they were last swept.
#[derive(Default)]
struct Cache {
    slots: HashMap<String, Arc<Slot>>,
    last_sweep: Option<Instant>,
}

/// Evaluates [`PUBLIC_EVENT_STREAM_FLAG`] per user, cached briefly and
/// single-flight. A failed evaluation reads `false` and is reused for
/// [`FAILURE_TTL`].
pub struct FeatureFlagPreview<F> {
    flags: F,
    cache: Arc<Mutex<Cache>>,
}

impl<F> FeatureFlagPreview<F> {
    /// Evaluate through `flags`.
    pub fn new(flags: F) -> Self {
        Self {
            flags,
            cache: Arc::new(Mutex::new(Cache::default())),
        }
    }

    /// The user's live slot, a fresh one when absent or expired.
    fn slot(&self, key: &str) -> Arc<Slot> {
        let now = Instant::now();
        let mut cache = self.cache.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(slot) = cache.slots.get(key)
            && !slot.expired(now)
        {
            return slot.clone();
        }
        let sweep_due = cache
            .last_sweep
            .is_none_or(|swept| now.duration_since(swept) >= FAILURE_TTL);
        if cache.slots.len() >= SWEEP_THRESHOLD && sweep_due {
            cache.slots.retain(|_, slot| !slot.expired(now));
            cache.last_sweep = Some(now);
        }
        let slot = Arc::new(Slot::default());
        cache.slots.insert(key.to_owned(), slot.clone());
        slot
    }
}

impl<F: FeatureFlags + 'static> PreviewFlag for FeatureFlagPreview<F> {
    async fn enabled_for(&self, user: &MacroUserIdStr<'static>) -> bool {
        let slot = self.slot(user.as_ref());
        let (enabled, _) = *slot
            .cell
            .get_or_init(|| async {
                match self.flags.load(user).await {
                    Ok(snapshot) => (
                        snapshot.is_enabled(PUBLIC_EVENT_STREAM_FLAG),
                        Instant::now() + CACHE_TTL,
                    ),
                    Err(error) => {
                        tracing::warn!(error = ?error, "failed to evaluate the public-event-stream flag; treating it as off");
                        (false, Instant::now() + FAILURE_TTL)
                    }
                }
            })
            .await;
        enabled
    }
}
