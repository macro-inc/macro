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
    shared: Bucket,
    reserve: Bucket,
    owners: HashMap<String, Bucket>,
}

/// Judge-call budget, each bucket refilling over a minute and allowed to
/// burst to a full minute:
///
/// - each owner gets `per_owner` calls a minute;
/// - all owners together get `global` calls a minute, a hard bound. Of those,
///   `light_reserve` are held back for light owners: an owner's first
///   `light_allowance` calls in the window may draw on the reserve once the
///   shared part is spent, so a few heavy owners emptying the shared part
///   can't starve someone creating their first task.
pub(crate) struct JudgeBudget {
    per_owner: f64,
    shared: f64,
    reserve: f64,
    light_allowance: f64,
    state: Mutex<BudgetState>,
}

impl JudgeBudget {
    pub(crate) fn new(
        per_owner_per_minute: u32,
        global_per_minute: u32,
        light_reserve_per_minute: u32,
        light_allowance: u32,
    ) -> Self {
        let reserve = f64::from(light_reserve_per_minute.min(global_per_minute));
        let shared = f64::from(global_per_minute) - reserve;
        let now = Instant::now();
        Self {
            per_owner: f64::from(per_owner_per_minute),
            shared,
            reserve,
            light_allowance: f64::from(light_allowance),
            state: Mutex::new(BudgetState {
                shared: Bucket::full(shared, now),
                reserve: Bucket::full(reserve, now),
                owners: HashMap::new(),
            }),
        }
    }

    /// Takes up to `wanted` judge calls for `owner` and returns how many were
    /// granted: limited by the owner's bucket, then drawn from the shared
    /// bucket, then (for calls within the owner's light allowance) from the
    /// reserve.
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
        state.shared.refill(self.shared, now);
        state.reserve.refill(self.reserve, now);
        let shared_available = state.shared.available();
        let reserve_available = state.reserve.available();
        let owner_bucket = state
            .owners
            .entry(owner.to_string())
            .or_insert_with(|| Bucket::full(self.per_owner, now));
        owner_bucket.refill(self.per_owner, now);

        let wanted = wanted.min(owner_bucket.available());
        // Calls this owner may still make within its light allowance.
        let light_room = (owner_bucket.tokens - (self.per_owner - self.light_allowance))
            .max(0.0)
            .floor() as usize;
        let from_shared = wanted.min(shared_available);
        let from_reserve = (wanted - from_shared)
            .min(reserve_available)
            .min(light_room.saturating_sub(from_shared));
        let granted = from_shared + from_reserve;
        owner_bucket.tokens -= granted as f64;
        state.shared.tokens -= from_shared as f64;
        state.reserve.tokens -= from_reserve as f64;
        granted
    }
}
