//! A small bounded cache whose entries expire.

#[cfg(test)]
mod test;

use std::hash::Hash;
use std::num::NonZeroUsize;
use std::sync::Mutex;
use std::time::Duration;

use lru::LruCache;
use tokio::time::Instant;

/// Least-recently-used cache of at most `capacity` entries, each readable for
/// `ttl` after it was written.
pub(crate) struct TtlCache<K: Hash + Eq, V> {
    ttl: Duration,
    entries: Mutex<LruCache<K, (Instant, V)>>,
}

impl<K: Hash + Eq, V: Clone> TtlCache<K, V> {
    /// An empty cache. A zero `capacity` is treated as one.
    pub(crate) fn new(capacity: usize, ttl: Duration) -> Self {
        let capacity = NonZeroUsize::new(capacity).unwrap_or(NonZeroUsize::MIN);
        Self {
            ttl,
            entries: Mutex::new(LruCache::new(capacity)),
        }
    }

    /// The live value for `key`, dropping it when it has expired.
    pub(crate) fn get(&self, key: &K) -> Option<V> {
        let mut entries = self
            .entries
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let expired = match entries.get(key) {
            Some((written, value)) if written.elapsed() < self.ttl => return Some(value.clone()),
            Some(_) => true,
            None => false,
        };
        if expired {
            entries.pop(key);
        }
        None
    }

    /// Stores `value` under `key`, evicting the least recently used entry when
    /// full.
    pub(crate) fn insert(&self, key: K, value: V) {
        self.entries
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .put(key, (Instant::now(), value));
    }
}
