//! Optional, thread-local instrumentation for the synchronous SQL driver.
//!
//! The browser composition root supplies a monotonic clock and an exception-safe
//! sink. A slow statement is reported by the fingerprint of its text and, the
//! first time this thread reports that fingerprint, by the text itself when it
//! is a [`Sql`](crate::sql::Sql) template: text built only from this crate's
//! own fragments, with values in placeholders. Bound values and rows never
//! cross this boundary, nor does the text of a statement that embeds anything
//! else.

use crate::{driver::WalCheckpoint, sql::Reportable};
use std::{
    cell::{Cell, RefCell},
    collections::HashSet,
    rc::Rc,
};

/// Queries must strictly exceed this execution time to be reported.
pub const SLOW_QUERY_THRESHOLD_MS: f64 = 200.0;

/// Writes to storage and flushes of it, as totals since the thread started
/// or as the difference across one statement or checkpoint.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StorageIo {
    /// Write requests.
    pub writes: u64,
    /// Bytes they wrote.
    pub write_bytes: u64,
    /// Milliseconds spent writing.
    pub write_ms: f64,
    /// Flushes to disk.
    pub flushes: u64,
    /// Milliseconds spent flushing.
    pub flush_ms: f64,
}

impl StorageIo {
    /// What happened between `earlier` and these totals.
    pub fn since(self, earlier: Self) -> Self {
        Self {
            writes: self.writes.saturating_sub(earlier.writes),
            write_bytes: self.write_bytes.saturating_sub(earlier.write_bytes),
            write_ms: (self.write_ms - earlier.write_ms).max(0.0),
            flushes: self.flushes.saturating_sub(earlier.flushes),
            flush_ms: (self.flush_ms - earlier.flush_ms).max(0.0),
        }
    }
}

/// A WAL copy run right after the COMMIT that took the WAL to its cap,
/// while the request that committed still waits for its answer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CappedCheckpoint {
    /// Milliseconds the copy took.
    pub duration_ms: f64,
    /// Whether it completed; a failed copy leaves the WAL whole.
    pub success: bool,
    /// Frames in the WAL when it started.
    pub wal_frames: u64,
    /// Frames it copied into the database file.
    pub backfilled_frames: u64,
    /// What it wrote and flushed.
    pub io: StorageIo,
}

/// COMMITs that wrote, on this thread, since it started.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CommitTotals {
    /// How many.
    pub commits: u64,
    /// Milliseconds they took, the WAL append and flush included.
    pub commit_ms: f64,
}

/// Longest template text sent, in bytes. Longer texts keep their first and
/// last halves around a comment giving the full length; the longest template
/// the browser has reported slow (a 500-ID predicate selection) is about
/// 7 KB.
pub const SLOW_QUERY_TEMPLATE_BYTES: usize = 8 * 1024;

/// Fingerprints whose text this thread has sent. Past this many the set
/// starts over, so a text may be sent again; templates are a fixed set of a
/// few hundred shapes, and texts sized to their keys share a shape's prefix.
const SENT_TEMPLATES: usize = 512;

/// Host-provided instrumentation for the current cache engine thread.
pub trait QueryTelemetry {
    /// Monotonic milliseconds. Return NaN when the clock is unavailable.
    fn now_ms(&self) -> f64;
    /// The host's storage totals so far, or zero where it does not count them.
    fn storage_io(&self) -> StorageIo {
        StorageIo::default()
    }
    /// Report a slow execution and the storage writes and flushes made
    /// during it. `template` is the statement's template text the first time
    /// this thread reports its fingerprint, at most
    /// [`SLOW_QUERY_TEMPLATE_BYTES`] long, and `None` after that or when the
    /// statement is not a template. Implementations must not panic or throw.
    fn slow_query(
        &self,
        fingerprint: &str,
        duration_ms: f64,
        success: bool,
        io: StorageIo,
        template: Option<&str>,
    );
    /// Report a capped WAL copy. Implementations must not panic or throw.
    fn capped_checkpoint(&self, _checkpoint: CappedCheckpoint) {}
}

thread_local! {
    static TELEMETRY: RefCell<Option<Rc<dyn QueryTelemetry>>> = const { RefCell::new(None) };
    // The last execution's time, taken before any slow report, so a COMMIT's
    // time never includes the cost of reporting it.
    static LAST_EXECUTION_MS: Cell<f64> = const { Cell::new(f64::NAN) };
    static COMMITS: Cell<CommitTotals> = const {
        Cell::new(CommitTotals {
            commits: 0,
            commit_ms: 0.0,
        })
    };
    static SENT: RefCell<HashSet<u64>> = RefCell::new(HashSet::new());
}

/// The COMMITs that wrote so far on this thread, while instrumentation was
/// installed.
pub fn commit_totals() -> CommitTotals {
    COMMITS.with(Cell::get)
}

/// Counts a COMMIT that wrote, with the time its statement took. Call it
/// right after the COMMIT ran; it does nothing without instrumentation.
pub(crate) fn record_commit() {
    let duration_ms = LAST_EXECUTION_MS.with(|last| last.replace(f64::NAN));
    if TELEMETRY.with(|slot| slot.borrow().is_none()) {
        return;
    }
    COMMITS.with(|totals| {
        let mut next = totals.get();
        next.commits += 1;
        if duration_ms.is_finite() && duration_ms >= 0.0 {
            next.commit_ms += duration_ms;
        }
        totals.set(next);
    });
}

/// Install (or disable) instrumentation on the current cache engine thread.
/// Native hosts remain uninstrumented unless they explicitly install a sink.
pub fn set_query_telemetry(telemetry: Option<Rc<dyn QueryTelemetry>>) {
    TELEMETRY.with(|slot| *slot.borrow_mut() = telemetry);
    SENT.with(|sent| sent.borrow_mut().clear());
}

pub(crate) struct QueryTimer {
    telemetry: Rc<dyn QueryTelemetry>,
    started_at: f64,
    io: StorageIo,
}

impl QueryTimer {
    pub(crate) fn start() -> Option<Self> {
        let telemetry = TELEMETRY.with(|slot| slot.borrow().clone())?;
        let io = telemetry.storage_io();
        let started_at = telemetry.now_ms();
        Some(Self {
            telemetry,
            started_at,
            io,
        })
    }

    fn elapsed_ms(&self) -> f64 {
        self.telemetry.now_ms() - self.started_at
    }

    fn io(&self) -> StorageIo {
        self.telemetry.storage_io().since(self.io)
    }

    /// `reportable` says whether `sql` is a template whose text may be sent.
    pub(crate) fn finish(self, sql: &str, reportable: Reportable, success: bool) {
        let duration_ms = self.elapsed_ms();
        LAST_EXECUTION_MS.with(|last| last.set(duration_ms));
        if !(duration_ms.is_finite() && duration_ms > SLOW_QUERY_THRESHOLD_MS) {
            return;
        }
        let hash = fnv1a(sql);
        let template = (reportable.text_may_be_sent() && first_report(hash)).then(|| bounded(sql));
        self.telemetry.slow_query(
            &format!("{hash:016x}"),
            duration_ms,
            success,
            self.io(),
            template.as_deref(),
        );
    }

    /// Reports the capped copy timed from `start`, when it ran or failed.
    pub(crate) fn finish_capped_checkpoint<E>(self, copy: &Result<WalCheckpoint, E>) {
        let (success, wal_frames, backfilled_frames) = match copy {
            Ok(checkpoint) if !checkpoint.ran => return,
            Ok(checkpoint) => (true, checkpoint.wal_frames, checkpoint.backfilled_frames),
            Err(_) => (false, 0, 0),
        };
        let duration_ms = self.elapsed_ms();
        if !duration_ms.is_finite() {
            return;
        }
        self.telemetry.capped_checkpoint(CappedCheckpoint {
            duration_ms,
            success,
            wal_frames,
            backfilled_frames,
            io: self.io(),
        });
    }
}

/// Whether this thread has not sent the text of `hash` yet; records it.
fn first_report(hash: u64) -> bool {
    SENT.with(|sent| {
        let mut sent = sent.borrow_mut();
        if sent.contains(&hash) {
            return false;
        }
        if sent.len() >= SENT_TEMPLATES {
            sent.clear();
        }
        sent.insert(hash)
    })
}

/// `sql`, or its first and last halves around a comment giving its length.
fn bounded(sql: &str) -> String {
    if sql.len() <= SLOW_QUERY_TEMPLATE_BYTES {
        return sql.to_owned();
    }
    let marker = format!(" /* {} bytes */ ", sql.len());
    let half = (SLOW_QUERY_TEMPLATE_BYTES - marker.len()) / 2;
    let head = sql.floor_char_boundary(half);
    let tail = sql.ceil_char_boundary(sql.len() - half);
    format!("{}{marker}{}", &sql[..head], &sql[tail..])
}

// Stable FNV-1a of the unexpanded statement template, never of bound values.
// Hash only slow queries, keeping the hot path to two clock reads.
fn fnv1a(sql: &str) -> u64 {
    sql.bytes().fold(0xcbf29ce484222325_u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3)
    })
}

#[cfg(test)]
pub(crate) fn fingerprint(sql: &str) -> String {
    format!("{:016x}", fnv1a(sql))
}

#[cfg(test)]
mod test;
