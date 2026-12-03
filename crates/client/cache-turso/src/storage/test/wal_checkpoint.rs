//! The idle checkpoint under real I/O failures: whatever fails, every
//! committed write survives a crash or a close and the next open.
//!
//! `MemoryIO` keeps every write whether or not it was synced, so these tests
//! cannot lose an unsynced page themselves. They check what decides it in a
//! real file: after a failed checkpoint, Turso never starts the log over the
//! frames it could not sync into the database file.

use super::schema_store::{ADDED, OLD, ROOTS, adopt, pending};
use super::*;
use crate::query_telemetry::{
    CappedCheckpoint, QueryTelemetry, StorageIo, commit_totals, fingerprint, set_query_telemetry,
};
use crate::storage::migration::test_hooks;
use cache_core::engine::{IDENTITY_META_KEY, IDENTITY_VALUE_FIELD};
use cache_core::meta::Schema;
use cache_core::schema_change::{ProjectionInputs, ResetReason, Tier};
use cache_core::value::CacheValue;
use std::rc::Rc;

/// About 3 KB of hex, distinct per write: some 27 WAL frames per write of 50.
fn incompressible(write: usize, index: usize) -> String {
    let mut state = ((write as u64) << 32) | index as u64 | 1;
    (0..375)
        .map(|_| {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            format!("{:08x}", (state >> 32) as u32)
        })
        .collect()
}

const RECORDS: usize = 50;
/// Writes that take the WAL past the 500-frame due mark and stay below
/// Turso's own 1,000.
const DUE_WRITES: usize = 22;
/// Written once before every other write and never again, so a lost early
/// frame shows even when later writes rewrite the other records.
const SENTINEL: &str = "Sentinel:0";
/// The write after the checkpoint.
const AFTER: usize = 1_000;

fn keys() -> Vec<EntityKey<'static>> {
    (0..RECORDS)
        .map(|index| key(&format!("Document:{index}")))
        .collect()
}

fn write(storage: &mut TursoStorage, write: usize) -> Result<(), TursoStorageError> {
    block_on(
        storage.put_batch(
            keys()
                .into_iter()
                .enumerate()
                .map(|(index, key)| (key, record(&incompressible(write, index))))
                .collect(),
        ),
    )
}

fn sentinel() -> Record {
    record(&incompressible(usize::MAX, 0))
}

/// The sentinel and every record of write `write` read back.
fn assert_holds(storage: &TursoStorage, write: usize) {
    assert_eq!(
        block_on(storage.get_batch(&[key(SENTINEL)])).unwrap(),
        vec![Some(sentinel())]
    );
    let expected: Vec<_> = (0..RECORDS)
        .map(|index| Some(record(&incompressible(write, index))))
        .collect();
    assert_eq!(block_on(storage.get_batch(&keys())).unwrap(), expected);
}

fn open(io: &Arc<FaultIo>, path: &str, fresh: bool) -> TursoStorage {
    let io: Arc<dyn IO> = io.clone();
    open_native_database(io, path, "scope", fresh).unwrap().0
}

fn wal_frames(storage: &TursoStorage) -> u64 {
    storage
        .connection
        .checkpoint_over(u64::MAX)
        .unwrap()
        .wal_frames
}

/// A fresh database whose WAL is due for an idle checkpoint, with no
/// checkpoint yet, not even Turso's own.
fn due(io: &Arc<FaultIo>, path: &str) -> TursoStorage {
    let mut storage = open(io, path, true);
    block_on(storage.put_batch(vec![(key(SENTINEL), sentinel())])).unwrap();
    let mut previous = 0;
    for writes in 0..DUE_WRITES {
        write(&mut storage, writes).unwrap();
        let frames = wal_frames(&storage);
        assert!(
            frames > previous,
            "a commit checkpointed at {previous} frames"
        );
        previous = frames;
    }
    assert!(
        previous >= driver::CHECKPOINT_DUE_FRAMES,
        "{previous} frames"
    );
    storage
}

#[derive(Clone, Copy, Debug)]
enum End {
    /// Two more writes, then the process dies without closing.
    WriteAndCrash,
    /// A clean close with no write after the failure.
    Close,
}

/// Ends the session as `end` says, reopens, and checks every write since.
fn end_and_reopen(
    io: &Arc<FaultIo>,
    path: &str,
    mut storage: TursoStorage,
    last_written: usize,
    end: End,
) {
    let last = match end {
        End::WriteAndCrash => {
            write(&mut storage, DUE_WRITES).unwrap();
            write(&mut storage, DUE_WRITES + 1).unwrap();
            drop(storage);
            DUE_WRITES + 1
        }
        End::Close => {
            assert_eq!(
                storage.try_close().unwrap(),
                TursoStorageCloseOutcome::Healthy
            );
            last_written
        }
    };
    let mut reopened = open(io, path, false);
    assert_holds(&reopened, last);
    // The reopened WAL takes writes and checkpoints normally.
    write(&mut reopened, last + 1).unwrap();
    reopened.checkpoint_if_due().unwrap();
    assert_eq!(
        reopened.try_close().unwrap(),
        TursoStorageCloseOutcome::Healthy
    );
    assert_holds(&open(io, path, false), last + 1);
}

#[test]
fn a_checkpoint_that_fails_to_sync_keeps_the_log() {
    // The WAL sync fails before any page is copied; the database sync fails
    // after every page is copied but before Turso records them as copied.
    for (fault, end) in [IoFault::Sync, IoFault::DatabaseSync]
        .into_iter()
        .flat_map(|fault| [End::WriteAndCrash, End::Close].map(|end| (fault, end)))
    {
        let io = FaultIo::new();
        let path = format!("checkpoint-sync-{fault:?}-{end:?}.db");
        let mut storage = due(&io, &path);
        let before = wal_frames(&storage);
        io.arm(fault);
        assert_eq!(
            storage.checkpoint_if_due(),
            Err(TursoStorageError::Database)
        );
        assert!(io.is_clear(), "the checkpoint never hit {fault:?}");

        // The next write appends: Turso did not start the log over frames
        // that may be missing from the database file.
        write(&mut storage, AFTER).unwrap();
        assert!(wal_frames(&storage) > before);
        end_and_reopen(&io, &path, storage, AFTER, end);
    }
}

#[test]
fn a_checkpoint_lets_the_next_write_start_the_log_over() {
    for end in [End::WriteAndCrash, End::Close] {
        let io = FaultIo::new();
        let path = format!("checkpoint-restart-{end:?}.db");
        let mut storage = due(&io, &path);
        let before = wal_frames(&storage);
        let checkpoint = storage.checkpoint_if_due().unwrap();
        assert!(checkpoint.ran, "{checkpoint:?}");
        assert_eq!(checkpoint.wal_frames, before);
        assert_eq!(checkpoint.backfilled_frames, before);

        write(&mut storage, AFTER).unwrap();
        assert!(wal_frames(&storage) < before / 4);
        end_and_reopen(&io, &path, storage, AFTER, end);
    }
}

#[test]
fn checkpoint_failures_never_fence_the_storage() {
    let io = FaultIo::new();
    let mut storage = due(&io, "checkpoint-no-fence.db");
    io.arm(IoFault::DatabaseSync);
    assert_eq!(
        storage.checkpoint_if_due(),
        Err(TursoStorageError::Database)
    );
    write(&mut storage, DUE_WRITES).unwrap();
    let retried = storage.checkpoint_if_due().unwrap();
    assert!(retried.ran, "{retried:?}");
    assert_eq!(retried.backfilled_frames, retried.wal_frames, "{retried:?}");
    assert_holds(&storage, DUE_WRITES);
    assert_eq!(
        storage.try_close().unwrap(),
        TursoStorageCloseOutcome::Healthy
    );
}

#[test]
fn a_due_wal_with_nothing_new_to_copy_keeps_the_page_cache() {
    let io = FaultIo::new();
    let storage = due(&io, "checkpoint-page-cache.db");
    let last = DUE_WRITES - 1;
    let checkpoint = storage.checkpoint_if_due().unwrap();
    assert!(checkpoint.ran, "{checkpoint:?}");
    // Any checkpoint changes the WAL's state, and Turso drops a connection's
    // cached pages when it next reads, as after its own checkpoint in COMMIT.
    assert_holds(&storage, last);
    let warm = io.reads();
    assert_holds(&storage, last);
    assert_eq!(
        io.reads(),
        warm,
        "a second read is served from the page cache"
    );

    // Until the next write the WAL stays due with nothing to copy; the call
    // skips it rather than run a checkpoint that drops the cached pages.
    let again = storage.checkpoint_if_due().unwrap();
    assert_eq!(
        again,
        WalCheckpoint {
            ran: false,
            wal_frames: checkpoint.wal_frames,
            backfilled_frames: 0
        }
    );
    let before = io.reads();
    assert_holds(&storage, last);
    assert_eq!(io.reads(), before, "the idle call dropped cached pages");
}

#[test]
fn the_wal_position_moves_with_every_committed_write_and_only_then() {
    let io = FaultIo::new();
    let mut storage = due(&io, "wal-position.db");
    let start = storage.wal_position().unwrap();
    // Reads and a checkpoint commit nothing.
    assert_holds(&storage, DUE_WRITES - 1);
    assert!(storage.checkpoint_if_due().unwrap().ran);
    assert_eq!(storage.wal_position().unwrap(), start);

    // The write after a complete copy starts the log over; even one that
    // ended on the same frame would sit in a new log.
    write(&mut storage, AFTER).unwrap();
    let restarted = storage.wal_position().unwrap();
    let restarted_frames = wal_frames(&storage);
    assert_ne!(restarted, start);
    write(&mut storage, AFTER + 1).unwrap();
    assert_ne!(storage.wal_position().unwrap(), restarted);

    // The same write after the next copy ends on the same frame of a new
    // log: only the log's sequence tells the two positions apart.
    for later in 2..=DUE_WRITES {
        write(&mut storage, AFTER + later).unwrap();
    }
    assert!(storage.checkpoint_if_due().unwrap().ran);
    write(&mut storage, AFTER).unwrap();
    assert_eq!(wal_frames(&storage), restarted_frames);
    assert_ne!(storage.wal_position().unwrap(), restarted);
}

/// A fresh database on a connection with Turso's own checkpoint off, as the
/// browser opens it.
fn open_owned(io: &Arc<FaultIo>, path: &str) -> TursoStorage {
    let storage = open(io, path, true);
    storage.connection.disable_turso_checkpoints();
    assert!(storage.connection.owns_checkpoints());
    storage
}

/// Writes from `first` until the WAL holds `frames` frames, checking that no
/// COMMIT copied it on the way; returns the last write.
fn write_until(storage: &mut TursoStorage, first: usize, frames: u64) -> usize {
    let mut previous = wal_frames(storage);
    let mut next = first;
    while previous < frames {
        write(storage, next).unwrap();
        let now = wal_frames(storage);
        assert!(
            now > previous,
            "a commit copied the WAL at {previous} frames"
        );
        previous = now;
        next += 1;
    }
    next - 1
}

#[test]
fn an_owned_wal_passes_turso_s_mark_and_copies_when_idle_from_4000_frames() {
    let io = FaultIo::new();
    let mut storage = open_owned(&io, "owned-idle.db");
    block_on(storage.put_batch(vec![(key(SENTINEL), sentinel())])).unwrap();

    // Past Turso's 1,000 and the 500 the idle call uses elsewhere: not due.
    let last = write_until(&mut storage, 0, 1_500);
    let early = storage.checkpoint_if_due().unwrap();
    assert!(!early.ran, "{early:?}");

    let last = write_until(&mut storage, last + 1, driver::OWNED_CHECKPOINT_DUE_FRAMES);
    let before = wal_frames(&storage);
    let checkpoint = storage.checkpoint_if_due().unwrap();
    assert!(checkpoint.ran, "{checkpoint:?}");
    assert_eq!(checkpoint.wal_frames, before);
    assert_eq!(checkpoint.backfilled_frames, before);
    // The copy started the log over itself; no write had to.
    assert_eq!(wal_frames(&storage), 0);
    assert_holds(&storage, last);

    write(&mut storage, AFTER).unwrap();
    assert!(wal_frames(&storage) < before / 4);
    end_and_reopen(&io, "owned-idle.db", storage, AFTER, End::WriteAndCrash);
}

#[test]
fn an_owned_wal_is_copied_after_the_commit_that_takes_it_to_the_cap() {
    let io = FaultIo::new();
    let mut storage = open_owned(&io, "owned-cap.db");
    block_on(storage.put_batch(vec![(key(SENTINEL), sentinel())])).unwrap();
    let mut previous = 0;
    let mut most = 0;
    let mut next = 0;
    // No idle call: the WAL grows until a COMMIT reaches the cap.
    let last = loop {
        write(&mut storage, next).unwrap();
        let now = wal_frames(&storage);
        if now < previous {
            break next;
        }
        previous = now;
        most = most.max(now);
        next += 1;
        assert!(next < 1_000, "no copy at {now} frames");
    };
    assert!(
        most < driver::CHECKPOINT_CAP_FRAMES,
        "the WAL reached {most} frames"
    );
    assert!(
        most + 2 * RECORDS as u64 >= driver::CHECKPOINT_CAP_FRAMES,
        "copied early at {most} frames"
    );
    assert_eq!(wal_frames(&storage), 0, "the copy started the log over");
    assert_holds(&storage, last);
    end_and_reopen(&io, "owned-cap.db", storage, last, End::Close);
}

/// Records what the driver reports, on a clock that moves 250 ms at every
/// reading, so every statement is slow; storage totals come from the test IO.
struct Recorder {
    io: Arc<FaultIo>,
    now: std::cell::Cell<f64>,
    slow: std::cell::RefCell<Vec<(String, StorageIo)>>,
    capped: std::cell::RefCell<Vec<CappedCheckpoint>>,
}

impl QueryTelemetry for Recorder {
    fn now_ms(&self) -> f64 {
        let now = self.now.get();
        self.now.set(now + 250.0);
        now
    }

    fn storage_io(&self) -> StorageIo {
        StorageIo {
            writes: self.io.writes(),
            flushes: self.io.syncs(),
            ..StorageIo::default()
        }
    }

    fn slow_query(
        &self,
        fingerprint: &str,
        _duration_ms: f64,
        _success: bool,
        io: StorageIo,
        _template: Option<&str>,
    ) {
        self.slow.borrow_mut().push((fingerprint.to_owned(), io));
    }

    fn capped_checkpoint(&self, checkpoint: CappedCheckpoint) {
        self.capped.borrow_mut().push(checkpoint);
    }
}

#[test]
fn telemetry_splits_each_commit_s_writes_and_flushes_and_reports_the_capped_copy() {
    let io = FaultIo::new();
    let mut storage = open_owned(&io, "owned-cap-telemetry.db");
    let recorder = Rc::new(Recorder {
        io: io.clone(),
        now: std::cell::Cell::new(0.0),
        slow: std::cell::RefCell::default(),
        capped: std::cell::RefCell::default(),
    });
    set_query_telemetry(Some(recorder.clone()));
    struct Uninstall;
    impl Drop for Uninstall {
        fn drop(&mut self) {
            set_query_telemetry(None);
        }
    }
    let _uninstall = Uninstall;
    let commits_before = commit_totals().commits;

    let mut previous = 0;
    let mut next = 0;
    let mut most = 0;
    loop {
        write(&mut storage, next).unwrap();
        next += 1;
        let now = wal_frames(&storage);
        if now < previous {
            break;
        }
        previous = now;
        most = most.max(now);
        assert!(next < 1_000, "no copy at {now} frames");
    }

    // Every write committed once, and each COMMIT appended and flushed once.
    let totals = commit_totals();
    assert_eq!(totals.commits - commits_before, next as u64);
    // Each COMMIT's time is its statement's one clock step (this clock moves
    // 250 ms a read), without the slow report that follows it.
    assert_eq!(totals.commit_ms, 250.0 * next as f64, "{totals:?}");
    let commit = fingerprint("COMMIT");
    let commits: Vec<_> = recorder
        .slow
        .borrow()
        .iter()
        .filter(|(fingerprint, _)| *fingerprint == commit)
        .map(|(_, io)| *io)
        .collect();
    assert_eq!(commits.len(), next);
    for io in &commits {
        assert_eq!(io.flushes, 1, "{io:?}");
        assert!(io.writes >= 1, "{io:?}");
    }

    // One copy, after the COMMIT that reached the cap, outside that COMMIT.
    let capped = recorder.capped.borrow().clone();
    assert_eq!(capped.len(), 1, "{capped:?}");
    let copy = capped[0];
    assert!(copy.success);
    assert!(copy.wal_frames >= most && copy.wal_frames >= driver::CHECKPOINT_CAP_FRAMES);
    assert_eq!(copy.backfilled_frames, copy.wal_frames);
    // The WAL is synced before the copy, and the database file after it.
    assert!(copy.io.flushes >= 2, "{copy:?}");
    assert!(copy.io.writes >= 1, "{copy:?}");

    // A read commits nothing that wrote.
    let expected: Vec<_> = (0..RECORDS)
        .map(|index| Some(record(&incompressible(next - 1, index))))
        .collect();
    assert_eq!(block_on(storage.get_batch(&keys())).unwrap(), expected);
    assert_eq!(commit_totals().commits - commits_before, next as u64);
}

#[test]
fn an_owned_wal_survives_a_crash_and_a_failed_copy() {
    for (fault, end) in [IoFault::Sync, IoFault::DatabaseSync]
        .into_iter()
        .flat_map(|fault| [End::WriteAndCrash, End::Close].map(|end| (fault, end)))
    {
        let io = FaultIo::new();
        let path = format!("owned-sync-{fault:?}-{end:?}.db");
        let mut storage = open_owned(&io, &path);
        block_on(storage.put_batch(vec![(key(SENTINEL), sentinel())])).unwrap();
        write_until(&mut storage, 0, driver::OWNED_CHECKPOINT_DUE_FRAMES);
        let before = wal_frames(&storage);
        io.arm(fault);
        assert_eq!(
            storage.checkpoint_if_due(),
            Err(TursoStorageError::Database)
        );
        assert!(io.is_clear(), "the checkpoint never hit {fault:?}");
        // The log was not started over the frames the copy may have lost.
        write(&mut storage, AFTER).unwrap();
        let after = wal_frames(&storage);
        assert!(after > before, "{fault:?}: {before} -> {after}");
        end_and_reopen(&io, &path, storage, AFTER, end);
    }
}

#[test]
fn an_owned_wal_is_copied_and_emptied_on_close() {
    let io = FaultIo::new();
    let mut storage = open_owned(&io, "owned-close.db");
    block_on(storage.put_batch(vec![(key(SENTINEL), sentinel())])).unwrap();
    let last = write_until(&mut storage, 0, 1_500);
    assert_eq!(
        storage.try_close().unwrap(),
        TursoStorageCloseOutcome::Healthy
    );
    let reopened = open(&io, "owned-close.db", false);
    // The open itself writes a frame or two.
    let frames = wal_frames(&reopened);
    assert!(frames < 10, "the close left {frames} frames to read back");
    assert_holds(&reopened, last);
}

#[test]
fn an_owned_checkpoint_keeps_the_page_cache() {
    let io = FaultIo::new();
    let mut storage = open_owned(&io, "owned-page-cache.db");
    block_on(storage.put_batch(vec![(key(SENTINEL), sentinel())])).unwrap();
    let last = write_until(&mut storage, 0, driver::OWNED_CHECKPOINT_DUE_FRAMES);
    assert_holds(&storage, last);
    let warm = io.reads();
    let checkpoint = storage.checkpoint_if_due().unwrap();
    assert!(checkpoint.ran, "{checkpoint:?}");
    // The copy reads the WAL; what follows is served from the cache, since
    // starting the log over leaves this connection's view of it current.
    let copied = io.reads();
    assert!(copied > warm);
    assert_holds(&storage, last);
    assert_eq!(io.reads(), copied, "the checkpoint dropped cached pages");
}

#[test]
fn a_close_right_after_an_owned_copy_still_empties_the_file() {
    let io = FaultIo::new();
    let mut storage = open_owned(&io, "owned-close-after-copy.db");
    block_on(storage.put_batch(vec![(key(SENTINEL), sentinel())])).unwrap();
    let last = write_until(&mut storage, 0, driver::OWNED_CHECKPOINT_DUE_FRAMES);
    assert!(storage.checkpoint_if_due().unwrap().ran);
    assert_eq!(wal_frames(&storage), 0);
    assert_eq!(
        storage.try_close().unwrap(),
        TursoStorageCloseOutcome::Healthy
    );
    // The restart left the old frames in the file; an open would read them
    // back unless the close emptied it.
    let reopened = open(&io, "owned-close-after-copy.db", false);
    let frames = wal_frames(&reopened);
    assert!(frames < 10, "the close left {frames} frames to read back");
    assert_holds(&reopened, last);
}

#[test]
fn a_read_never_retries_a_failed_cap_copy() {
    let io = FaultIo::new();
    let mut storage = open_owned(&io, "owned-cap-read.db");
    block_on(storage.put_batch(vec![(key(SENTINEL), sentinel())])).unwrap();
    // Writes up to the cap; the copy after the one that reaches it fails to
    // sync the database file.
    let last = write_until(
        &mut storage,
        0,
        driver::CHECKPOINT_CAP_FRAMES - 4 * RECORDS as u64,
    );
    io.arm(IoFault::DatabaseSync);
    let mut next = last;
    while !io.is_clear() {
        next += 1;
        write(&mut storage, next).unwrap();
        assert!(next < last + 20, "the cap copy never ran");
    }
    let frames = wal_frames(&storage);
    assert!(frames >= driver::CHECKPOINT_CAP_FRAMES, "{frames} frames");

    let reads = io.reads();
    assert_holds(&storage, next);
    assert_eq!(wal_frames(&storage), frames, "a read copied the WAL");
    assert!(io.reads() - reads < 100, "a read copied the WAL");
    // The next write copies it.
    write(&mut storage, AFTER).unwrap();
    assert_eq!(wal_frames(&storage), 0);
}

/// A cache on the browser's connection that stores [`OLD`], holds the
/// account a salvage needs and a queued write, and has a WAL past Turso's
/// own 1,000 frames that nothing has copied. Returns its WAL frames.
fn owned_with_a_queue(io: &Arc<FaultIo>, path: &str) -> (TursoStorage, u64) {
    let mut storage = open_owned(io, path);
    assert_eq!(adopt(&storage, OLD, &ProjectionInputs::none()).change, None);
    let mut account = Record::default();
    account.fields.insert(
        IDENTITY_VALUE_FIELD.into(),
        CacheValue::String("identity".into()),
    );
    block_on(storage.put_batch(vec![
        (key(IDENTITY_META_KEY), account),
        (key(SENTINEL), sentinel()),
        (key("Thing:1"), record("thing")),
    ]))
    .unwrap();
    write_until(&mut storage, 0, 1_500);
    block_on(storage.enqueue_mutation(pending(
        "Rename",
        "mutation Rename { rename(id: \"1\") { id value } }",
        serde_json::json!({ "rename": { "id": "1", "value": "renamed" } }),
        &["Thing:1"],
    )))
    .unwrap();
    let frames = wal_frames(&storage);
    assert!(
        frames < driver::OWNED_CHECKPOINT_DUE_FRAMES,
        "{frames} frames"
    );
    (storage, frames)
}

#[test]
fn a_reset_tier_on_an_owned_wal_stands_through_a_crash_before_any_copy() {
    let io = FaultIo::new();
    let path = "owned-reset-tier.db";
    let (storage, before) = owned_with_a_queue(&io, path);
    let adoption = adopt(&storage, ROOTS, &ProjectionInputs::none());
    assert_eq!(adoption.change, Some(Tier::Reset(ResetReason::Roots)));
    assert_eq!(adoption.retired_overlays, 1);
    // The tier's COMMIT leaves the WAL to the storage's own copies, as any
    // other COMMIT below the cap does.
    let after = wal_frames(&storage);
    assert!(
        before < after && after < driver::CHECKPOINT_CAP_FRAMES,
        "{before} -> {after} frames"
    );
    drop(storage);

    let reopened = open(&io, path, false);
    assert_eq!(
        adopt(&reopened, ROOTS, &ProjectionInputs::none()).change,
        None,
        "the crash lost the stored schema"
    );
    assert_eq!(
        block_on(reopened.get_batch(&[key(SENTINEL), key("Thing:1")])).unwrap(),
        vec![None, None]
    );
    assert_eq!(block_on(reopened.load_mutation_queue()).unwrap().len(), 1);
}

#[test]
fn a_failed_adoption_on_an_owned_wal_leaves_the_log_whole_for_the_wipe_to_read() {
    let io = FaultIo::new();
    let path = "owned-failed-adoption.db";
    let (storage, frames) = owned_with_a_queue(&io, path);
    let written = io.database_writes();
    test_hooks::corrupt_next_adoption();
    let failed = storage
        .adopt_schema(
            &Schema::from_sdl(ADDED).unwrap(),
            &ProjectionInputs::none(),
            Unrecorded::Guess,
        )
        .unwrap_err();
    assert!(failed.requires_physical_reset(), "{failed:?}");
    assert_eq!(
        storage.try_close().unwrap(),
        TursoStorageCloseOutcome::ResetRequired(PhysicalResetReason::Corruption)
    );

    // The close copied nothing into the file the wipe deletes, and the read
    // before the wipe replays the whole log.
    assert_eq!(io.database_writes(), written, "the close copied the WAL");
    let reopened = open(&io, path, false);
    let left = wal_frames(&reopened);
    assert!(
        left >= frames,
        "the close copied the WAL: {frames} -> {left}"
    );
    let queue = reopened.salvage_queue("scope", None, 0).queue.unwrap();
    assert_eq!(queue.len(), 1);
    // With the schema it was queued under.
    let mut next = TursoStorage::open_in_memory("scope").unwrap();
    next.import_queue(&queue, 0).unwrap();
    assert_eq!(adopt(&next, OLD, &ProjectionInputs::none()).change, None);
}
