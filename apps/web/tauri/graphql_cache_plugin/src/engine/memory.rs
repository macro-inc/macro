//! Letting go of the decoded records the engine keeps in memory, when the
//! app is short of memory or about to be suspended.
//!
//! The host asks from UIKit's main thread, which expects the memory gone by
//! the time it returns, so the release runs there when the engine is free.
//! When a command holds it, the release waits for that command's release
//! instead ([`EngineState::on_release`]): no task is spawned and no handle is
//! kept, so a shutdown right after it finds none. A release still waiting
//! when the app comes back is cancelled.
use super::{EngineHandle, EngineState};
use cache_core::engine::HotTierUsage;
use std::sync::atomic::{AtomicBool, Ordering};

/// A release waiting for the command holding the engine.
#[derive(Default)]
pub(super) struct PendingRelease(AtomicBool);

/// What came of asking the engine to let go of its decoded records.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MemoryReleaseOutcome {
    /// The engine was free and let them go.
    Released(HotTierUsage),
    /// A command holds or held the engine, and lets them go as it gives it
    /// back.
    Deferred,
}

impl EngineHandle {
    /// Lets go of the decoded records now if the engine is free, or else
    /// when the command holding it is done. Never waits.
    ///
    /// The request is posted before the engine is tried, so a command that
    /// gives it back meanwhile does the release. One that has already looked
    /// for a request but not yet let the engine go leaves it to the next
    /// command's release.
    pub fn release_memory(&self) -> MemoryReleaseOutcome {
        self.memory_release.0.store(true, Ordering::SeqCst);
        let Some(mut state) = self.inner.try_now() else {
            return MemoryReleaseOutcome::Deferred;
        };
        if !self.memory_release.0.swap(false, Ordering::SeqCst) {
            // The command that gave the engine back released it.
            return MemoryReleaseOutcome::Deferred;
        }
        let released = state
            .engine
            .as_mut()
            .map(cache_core::engine::Engine::release_memory)
            .unwrap_or(HotTierUsage {
                records: 0,
                bytes: 0,
            });
        MemoryReleaseOutcome::Released(released)
    }

    /// Cancels a release still waiting for the engine: the app is back in
    /// front, and its records are what it reads next.
    pub fn cancel_memory_release(&self) {
        self.memory_release.0.store(false, Ordering::SeqCst);
    }
}

impl EngineState {
    /// Runs as every guard gives the engine back.
    pub(super) fn on_release(&mut self) {
        self.recover_if_latched();
        if self.memory_release.0.swap(false, Ordering::SeqCst)
            && let Some(engine) = self.engine.as_mut()
        {
            let released = engine.release_memory();
            tracing::info!(
                graphql_cache.release_memory.records = released.records,
                graphql_cache.release_memory.bytes = released.bytes,
                "graphql cache released memory a command held"
            );
        }
    }
}
