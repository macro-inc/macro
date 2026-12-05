//! Per-owner and global token buckets that bound judge model calls.

#[cfg(test)]
mod test;

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;

use tokio::time::Instant;

/// The window each bucket's capacity refills over.
const REFILL_WINDOW: Duration = Duration::from_secs(60);

/// Owner buckets tracked before full (idle) ones are pruned.
const MAX_TRACKED_OWNERS: usize = 4096;

/// A token bucket holding up to `capacity` tokens, refilled continuously at
/// `capacity` per [`REFILL_WINDOW`].
#[derive(Debug, Clone, Copy)]
struct Bucket {
    tokens: f64,
    updated: Instant,
}

impl Bucket {
    fn full(capacity: f64, now: Instant) -> Self {
        Self {
            tokens: capacity,
            updated: now,
        }
    }

    fn refill(&mut self, capacity: f64, now: Instant) {
        let elapsed = now.saturating_duration_since(self.updated).as_secs_f64();
        self.tokens =
            (self.tokens + elapsed * capacity / REFILL_WINDOW.as_secs_f64()).min(capacity);
        self.updated = now;
    }

    fn available(&self) -> usize {
        self.tokens.max(0.0).floor() as usize
    }
}

struct BudgetState {
    global: Bucket,
    owners: HashMap<String, Bucket>,
}

/// Judge-call budget: each owner gets `per_owner` calls a minute and everyone
/// together `global` calls a minute, both allowed to burst to a full minute.
pub(crate) struct JudgeBudget {
    per_owner: f64,
    global: f64,
    state: Mutex<BudgetState>,
}

impl JudgeBudget {
    pub(crate) fn new(per_owner_per_minute: u32, global_per_minute: u32) -> Self {
        let global = f64::from(global_per_minute);
        Self {
            per_owner: f64::from(per_owner_per_minute),
            global,
            state: Mutex::new(BudgetState {
                global: Bucket::full(global, Instant::now()),
                owners: HashMap::new(),
            }),
        }
    }

    /// Takes up to `wanted` judge calls for `owner` from both buckets and
    /// returns how many were granted.
    pub(crate) fn acquire(&self, owner: &str, wanted: usize) -> usize {
        if wanted == 0 {
            return 0;
        }
        let now = Instant::now();
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        if !state.owners.contains_key(owner) && state.owners.len() >= MAX_TRACKED_OWNERS {
            let per_owner = self.per_owner;
            state.owners.retain(|_, bucket| {
                bucket.refill(per_owner, now);
                bucket.tokens < per_owner
            });
        }
        state.global.refill(self.global, now);
        let global_available = state.global.available();
        let owner_bucket = state
            .owners
            .entry(owner.to_string())
            .or_insert_with(|| Bucket::full(self.per_owner, now));
        owner_bucket.refill(self.per_owner, now);
        let granted = wanted.min(owner_bucket.available()).min(global_available);
        owner_bucket.tokens -= granted as f64;
        state.global.tokens -= granted as f64;
        granted
    }
}
