//! Idle work. Once the engine has been quiet for a moment after a command,
//! this writes the Mail attachment facts a cache stored before it had them,
//! a batch at a time while no command waits for the engine (until then the
//! lists that read them are answered from the server), then copies the WAL.
//! Turso copies the WAL into the database file inside the COMMIT that takes
//! it to 1,000 frames, so one write pays for the copy the others caused; this
//! copies it from 500 frames instead. The browser host does the same
//! (`worker-core.ts`).
use super::access::{AccessGuard, IdleHolds};
use super::{EngineAccess, EngineState};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

/// Long enough for the commands a page sends on an answer (the re-reads after
/// a write's change notice) to arrive and run first; the browser host waits
/// as long.
const QUIET: Duration = Duration::from_millis(100);

/// Arms the idle checkpoint on `access`. The task holds only a weak reference
/// while it waits, so the engine can still close.
pub(super) fn install(access: &Arc<EngineAccess<EngineState>>) {
    let weak = Arc::downgrade(access);
    let facts_failed = Arc::new(AtomicBool::new(false));
    access.on_quiet(move |holds, released| {
        tauri::async_runtime::spawn(wait_then_checkpoint(
            weak.clone(),
            holds,
            released,
            facts_failed.clone(),
        ));
    });
}

async fn wait_then_checkpoint(
    access: Weak<EngineAccess<EngineState>>,
    holds: Arc<IdleHolds>,
    mut seen: u64,
    facts_failed: Arc<AtomicBool>,
) {
    loop {
        tokio::time::sleep(QUIET).await;
        // Counted, so shutdown waits for this reference instead of failing.
        let Some(engine) = holds.hold(&access) else {
            return;
        };
        let releases = engine.quiet_releases();
        if releases != seen {
            seen = releases;
            continue;
        }
        match work(&engine, seen, &facts_failed).await {
            Some(releases) => seen = releases,
            None => return,
        }
    }
}

/// Writes batches of the Mail attachment facts, one span each, until none is
/// left, then copies the WAL, while no command has used the engine since
/// `seen` releases. Between two batches the task stays armed, so a command
/// that takes the engine meanwhile starts no other task: this one returns
/// the release count to wait for quiet from again. `None` when the work is
/// done, or the engine was taken and its release starts the next task. A
/// failed batch is logged and stops them for this engine; the next open goes
/// on from where they stood.
async fn work(access: &EngineAccess<EngineState>, seen: u64, failed: &AtomicBool) -> Option<u64> {
    loop {
        let state = access.try_idle()?;
        let releases = access.quiet_releases();
        if releases != seen {
            // A command used the engine after the quiet check. Its release
            // found this task armed and started none, unless it came after
            // `try_idle` disarmed it.
            return access.keep_armed().then_some(releases);
        }
        let Ok(engine) = state.engine() else {
            return None;
        };
        let storage = engine.storage();
        if failed.load(Ordering::SeqCst) || !storage.attachment_facts_pending() {
            checkpoint(&state);
            return None;
        }
        let span = tracing::info_span!(
            "graphql_cache.native.attachment_facts",
            graphql_cache.attachment_facts.documents = tracing::field::Empty,
            graphql_cache.attachment_facts.done = tracing::field::Empty,
            graphql_cache.attachment_facts.failed = tracing::field::Empty,
            graphql_cache.attachment_facts.duration_ms = tracing::field::Empty,
        );
        let entered = span.enter();
        let started = Instant::now();
        let step = storage.write_attachment_facts();
        span.record(
            "graphql_cache.attachment_facts.duration_ms",
            started.elapsed().as_secs_f64() * 1_000.0,
        );
        match step {
            Ok(step) => {
                span.record("graphql_cache.attachment_facts.documents", step.documents);
                span.record("graphql_cache.attachment_facts.done", step.done);
            }
            Err(error) => {
                span.record("graphql_cache.attachment_facts.failed", true);
                tracing::warn!(error = %error, "graphql cache attachment facts batch failed; the next open goes on");
                failed.store(true, Ordering::SeqCst);
            }
        }
        drop(entered);
        // Armed again, it may let the engine go: a command meanwhile starts
        // no other task. A release already counted when this task took the
        // engine, whose notice came only after `try_idle` disarmed it, has
        // started the next task, which this one leaves the work to.
        if !access.keep_armed() {
            return None;
        }
        drop(state);
        // A command that waited for this batch runs now.
        tokio::task::yield_now().await;
    }
}

/// Copies the WAL when it is due, with the engine `state` holds for idle
/// work. A failed copy is logged and leaves Turso's own checkpoint in COMMIT;
/// it never resets.
fn checkpoint(state: &AccessGuard<'_, EngineState>) {
    let Ok(engine) = state.engine() else {
        return;
    };
    let span = tracing::info_span!(
        "graphql_cache.native.wal_checkpoint",
        graphql_cache.checkpoint.ran = tracing::field::Empty,
        graphql_cache.checkpoint.wal_frames = tracing::field::Empty,
        graphql_cache.checkpoint.backfilled_frames = tracing::field::Empty,
        graphql_cache.checkpoint.duration_ms = tracing::field::Empty,
    );
    let _entered = span.enter();
    let started = Instant::now();
    match engine.storage().checkpoint_if_due() {
        Ok(checkpoint) => {
            #[cfg(test)]
            if checkpoint.ran {
                record_for_bench(started, checkpoint);
            }
            span.record("graphql_cache.checkpoint.ran", checkpoint.ran);
            span.record("graphql_cache.checkpoint.wal_frames", checkpoint.wal_frames);
            span.record(
                "graphql_cache.checkpoint.backfilled_frames",
                checkpoint.backfilled_frames,
            );
        }
        Err(error) => {
            tracing::warn!(error = %error, "graphql cache idle checkpoint failed; COMMIT keeps checkpointing");
        }
    }
    span.record(
        "graphql_cache.checkpoint.duration_ms",
        started.elapsed().as_secs_f64() * 1_000.0,
    );
}

/// Copies that ran, with how long each took, for the native bench to read.
#[cfg(test)]
static COPIES: std::sync::Mutex<Vec<(f64, cache_turso::WalCheckpoint)>> =
    std::sync::Mutex::new(Vec::new());

#[cfg(test)]
fn record_for_bench(started: Instant, checkpoint: cache_turso::WalCheckpoint) {
    let ms = started.elapsed().as_secs_f64() * 1_000.0;
    COPIES
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .push((ms, checkpoint));
}

/// Takes the copies recorded since the last call.
#[cfg(test)]
pub(super) fn take_copies() -> Vec<(f64, cache_turso::WalCheckpoint)> {
    std::mem::take(
        &mut *COPIES
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner),
    )
}
