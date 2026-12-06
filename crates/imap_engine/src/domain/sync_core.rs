//! Pure per-folder synchronization core, ported from EmailEngine 2.89.0
//! (`48f2fd0`) `lib/email-client/imap/mailbox.js` and `sync-operations.js`.
//! No IMAP, SQL, clock or I/O: the driver in `service/folder_sync.rs` feeds it
//! observed counters and rows and applies what it returns.
use crate::domain::ids::{ModSeq, Uid, UidNext, UidValidity};
use chrono::{DateTime, Duration, Utc};

pub mod identity;
mod plan;
mod range;
mod reconcile;

pub use plan::*;
pub use range::*;
pub use reconcile::*;

/// UIDs per full-scan FETCH window. `lib/consts.js:434` `DEFAULT_FETCH_BATCH_SIZE`;
/// the "default: 250" comment at `sync-operations.js:15` is stale upstream.
pub const FETCH_BATCH_SIZE: u32 = 1000;
/// Fetched rows compared with the index per index read (`sync-operations.js:13`).
pub const SYNC_CHUNK_SIZE: usize = 500;
/// Minimum time between flag-checking full scans (`sync-operations.js:19`).
pub const FULL_SYNC_DELAY: Duration = Duration::minutes(30);
/// Macro: each folder's full-scan timer is spread by up to this share of
/// `FULL_SYNC_DELAY` either way, so accounts do not scan in lockstep.
pub const FULL_SYNC_JITTER_PERCENT: i64 = 20;
/// Macro: a vanished location's message stays matchable this long, so a move
/// whose halves are seen in different passes keeps its identity.
pub const VANISHED_WINDOW: Duration = Duration::minutes(10);
/// Macro: STATUS pass over folders without IDLE. Shorter than `VANISHED_WINDOW`.
pub const FOLDER_POLL_INTERVAL: Duration = Duration::minutes(5);
/// A header block larger than this is recorded as an unreadable location.
pub const MAX_MESSAGE_HEADER_BYTES: usize = 25 * 1024 * 1024;

/// Counters as STATUS or SELECT reported them (`mailbox.js:419` mailboxStatusFromInfo).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MailboxStatus {
    /// None for a missing or non-positive UIDVALIDITY (`tools.js:2508` validUidValidity).
    pub uid_validity: Option<UidValidity>,
    /// None when the server omitted UIDNEXT.
    pub uid_next: Option<UidNext>,
    /// MESSAGES or EXISTS.
    pub messages: u32,
    /// HIGHESTMODSEQ, only from a CONDSTORE server.
    pub highest_modseq: Option<ModSeq>,
}

/// The folder's last checkpoint (`mailbox.js:455` getStoredStatus) and the
/// work it still owes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct StoredStatus {
    /// Counters observed at the last checkpointed SELECT.
    pub status: Option<MailboxStatus>,
    /// When the last full scan completed.
    pub last_full_sync: Option<DateTime<Utc>>,
    /// `last_full_sync` plus the jittered `FULL_SYNC_DELAY`.
    pub full_sync_due: Option<DateTime<Utc>>,
    /// A full scan interrupted by its budget, resumed before anything else.
    pub scan: Option<ScanProgress>,
    /// A reply could not be compared in full (a row without UID); scan in full.
    pub rescan_required: bool,
    /// Pending or stale rows wait for a refetch from this time.
    pub repair_due: Option<DateTime<Utc>>,
    /// Unreadable headers are retried from this time.
    pub unreadable_due: Option<DateTime<Utc>>,
}

impl StoredStatus {
    /// Whether repair work is due at `now`.
    pub fn repair_owed(&self, now: DateTime<Utc>) -> bool {
        self.repair_due.is_some_and(|due| due <= now)
            || self.unreadable_due.is_some_and(|due| due <= now)
    }
}

/// Which plan a stored position continues.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScanKind {
    /// `runFullSync`: absences are inferred, and completion restarts the timer.
    Full,
    /// `runPartialSync` without CONDSTORE: new UIDs from the stored UIDNEXT.
    NewOnly,
    /// `runPartialSync` with CONDSTORE that ran out of budget: the rest of the folder
    /// in bounded UID windows, each `CHANGEDSINCE modseq`.
    ChangedSince {
        /// The stored HIGHESTMODSEQ the sweep compares against.
        modseq: ModSeq,
    },
}
impl ScanKind {
    /// The span and storage name.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Full => "full",
            Self::NewOnly => "new_only",
            Self::ChangedSince { .. } => "changed_since",
        }
    }
}

/// A plan's position, epoch-scoped: the last UID of a completed window, the SELECT
/// counters the work started from, which it checkpoints when it completes, and
/// which plan it continues.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScanProgress {
    /// Highest UID of the last completed window.
    pub after: u32,
    /// SELECT's counters when the work began.
    pub started: MailboxStatus,
    /// The plan being continued.
    pub kind: ScanKind,
    /// The narrowed end of the next window after an overflow or a deadline cut, so
    /// a later round does not retry the wider one.
    pub window_end: Option<Uid>,
}

/// Most server rows one full-scan window may return before it is narrowed.
pub const WINDOW_ROW_LIMIT: usize = 2 * FETCH_BATCH_SIZE as usize;
/// Full-scan windows one folder may complete in one pass before yielding.
pub const FOLDER_WINDOW_BUDGET: u32 = 64;
/// Most UIDs a header FETCH asks for at once.
pub const HEADER_BATCH_MAX: usize = 1000;
/// Locations returned per fingerprint or message id by one identity lookup.
pub const IDENTITY_FANOUT_LIMIT: usize = 64;
/// How long a move reservation without COPYUID waits for its destination UID.
pub const MOVE_RESERVATION_TTL: Duration = Duration::days(1);
/// Rows one maintenance statement changes.
pub const MAINTENANCE_BATCH: u32 = 1000;
/// Macro: an unreadable header (too large, incomplete or malformed) is retried this
/// long after it was recorded, independently of the full-scan timer.
pub const UNREADABLE_RETRY: Duration = Duration::minutes(10);

/// Extensions enabled on the session that runs the folder pass.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ServerCaps {
    /// RFC 7162 CONDSTORE (`imapClient.enabled.has('CONDSTORE')`).
    pub condstore: bool,
    /// RFC 8474 EMAILID/THREADID.
    pub objectid: bool,
    /// X-GM-EXT-1.
    pub gmail: bool,
    /// RFC 4315 COPYUID.
    pub uidplus: bool,
}

/// An inclusive UID range. Full scans never use `*`; their end is fixed at SELECT.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UidRange {
    /// First UID, at least 1.
    pub first: Uid,
    /// Last UID, at least `first`.
    pub last: Uid,
}
impl UidRange {
    /// Whether `uid` lies inside the range.
    pub fn contains(&self, uid: Uid) -> bool {
        (self.first..=self.last).contains(&uid)
    }
}

/// Spread the next full scan by ±`FULL_SYNC_JITTER_PERCENT`; `unit` is uniform in [0, 1).
pub fn full_sync_due(completed: DateTime<Utc>, unit: f64) -> DateTime<Utc> {
    let base = FULL_SYNC_DELAY.num_milliseconds();
    let spread = base * FULL_SYNC_JITTER_PERCENT / 100;
    let offset = ((unit.clamp(0.0, 1.0) * 2.0 - 1.0) * spread as f64) as i64;
    completed + Duration::milliseconds(base + offset)
}

#[cfg(test)]
mod test;
