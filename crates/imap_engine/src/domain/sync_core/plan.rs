//! The per-folder decision: `syncOnce` (STATUS) then `onOpen` (SELECT).
use super::*;
use crate::domain::ids::{ModSeq, Uid, UidNext, UidValidity};

/// What the STATUS counters allow without selecting the folder (`mailbox.js:892` syncOnce).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Precheck {
    /// Nothing changed since the checkpoint; the folder is not selected.
    Unchanged,
    /// Select the folder and run `plan`.
    Select,
}

/// Why a selected folder needs no fetch (the early `return false`s of `mailbox.js:2215` onOpen).
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::AsRefStr)]
#[strum(serialize_all = "snake_case")]
pub enum SkipReason {
    /// `hasNoModseqChanges`.
    ModseqUnchanged,
    /// Stored and selected folder are both empty.
    Empty,
    /// `canSkipSync`: counters equal and a full scan ran recently.
    Unchanged,
}

/// Why the folder is compared in full.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::AsRefStr)]
#[strum(serialize_all = "snake_case")]
pub enum FullScanReason {
    /// No checkpoint yet. Upstream reaches the same full fetch through falsy comparisons.
    FirstSync,
    /// The counter deltas disagree, which only an expunge explains.
    CountersDisagree,
    /// `FULL_SYNC_DELAY` elapsed: the only way to see flag changes without CONDSTORE.
    TimerDue,
    /// A reply could not be compared in full last time.
    Repair,
}

/// One folder's synchronization strategy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FolderPlan {
    /// Nothing to fetch; the checkpoint is left as it is, as upstream does.
    Skip(SkipReason),
    /// `runPartialSync` without CONDSTORE: `UID FETCH from_uid:*`.
    NewOnly {
        /// Stored UIDNEXT.
        from_uid: Uid,
    },
    /// `runPartialSync` with CONDSTORE: `UID FETCH 1:* (...) (CHANGEDSINCE modseq)`.
    ChangedSince {
        /// Stored HIGHESTMODSEQ.
        modseq: ModSeq,
    },
    /// `runFullSync`.
    FullScan {
        /// Why.
        reason: FullScanReason,
    },
    /// Work that yielded to its budget continues from its stored position in the
    /// same UIDVALIDITY, as the plan it was.
    Resume(ScanProgress),
    /// `seedMailboxIndex` after a UIDVALIDITY change: reset the folder, then scan it in full.
    Rebuild {
        /// The incarnation being replaced.
        previous_uid_validity: UidValidity,
    },
}
impl FolderPlan {
    /// The span value for `folder.decision`.
    pub fn decision(&self) -> &'static str {
        match self {
            Self::Skip(_) => "skip",
            Self::NewOnly { .. } => "new_only",
            Self::ChangedSince { .. } => "changedsince",
            Self::FullScan { .. } => "full_scan",
            Self::Resume(_) => "resume",
            Self::Rebuild { .. } => "rebuild",
        }
    }
}

/// `sync-operations.js:61` isRecentFullSync, against the jittered due time.
pub fn is_recent_full_sync(stored: &StoredStatus, now: DateTime<Utc>) -> bool {
    stored.full_sync_due.is_some_and(|due| now < due)
}

/// `sync-operations.js:73` hasUidValidityChanged: both sides must be valid.
pub fn has_uid_validity_changed(stored: &StoredStatus, observed: &MailboxStatus) -> bool {
    match (
        stored.status.and_then(|s| s.uid_validity),
        observed.uid_validity,
    ) {
        (Some(stored), Some(observed)) => stored != observed,
        _ => false,
    }
}

/// `sync-operations.js:86` hasNoModseqChanges.
pub fn has_no_modseq_changes(stored: &StoredStatus, observed: &MailboxStatus) -> bool {
    stored
        .status
        .and_then(|s| s.highest_modseq)
        .is_some_and(|modseq| Some(modseq) == observed.highest_modseq)
}

/// Upstream compares stored values that may be `false`, which JavaScript reads
/// as 0 in arithmetic and ordering; these accessors keep that reading explicit.
fn stored_messages(stored: &StoredStatus) -> i64 {
    stored.status.map_or(0, |s| i64::from(s.messages))
}
fn stored_uid_next(stored: &StoredStatus) -> i64 {
    stored.status.and_then(|s| s.uid_next).map_or(0, i64::from)
}
fn deltas_agree(stored: &StoredStatus, observed: &MailboxStatus) -> bool {
    observed.uid_next.map_or(0, i64::from) - stored_uid_next(stored)
        == i64::from(observed.messages) - stored_messages(stored)
}

/// `sync-operations.js:97` canUseCondstorePartialSync.
pub fn can_use_condstore_partial_sync(
    caps: &ServerCaps,
    stored: &StoredStatus,
    observed: &MailboxStatus,
) -> bool {
    let stored_modseq = stored
        .status
        .and_then(|s| s.highest_modseq)
        .map_or(0, ModSeq::get);
    caps.condstore
        && observed
            .highest_modseq
            .is_some_and(|modseq| stored_modseq < modseq.get())
        && stored_messages(stored) <= i64::from(observed.messages)
        && deltas_agree(stored, observed)
}

/// `sync-operations.js:112` canUseSimplePartialSync.
pub fn can_use_simple_partial_sync(stored: &StoredStatus, observed: &MailboxStatus) -> bool {
    stored_messages(stored) < i64::from(observed.messages) && deltas_agree(stored, observed)
}

/// `sync-operations.js:122` canSkipSync.
pub fn can_skip_sync(stored: &StoredStatus, observed: &MailboxStatus, now: DateTime<Utc>) -> bool {
    stored
        .status
        .is_some_and(|s| s.messages == observed.messages && s.uid_next == observed.uid_next)
        && is_recent_full_sync(stored, now)
}

/// `mailbox.js:892` syncOnce, after its STATUS: skip the SELECT when nothing moved.
/// The queued-notifications check is dropped: commits here are atomic.
pub fn precheck(
    stored: &StoredStatus,
    status: &MailboxStatus,
    now: DateTime<Utc>,
    force: bool,
) -> Precheck {
    let Some(previous) = stored.status.filter(|_| !force) else {
        return Precheck::Select;
    };
    // Macro: owed work bypasses the counters, so an equal HIGHESTMODSEQ cannot strand it.
    if stored.scan.is_some() || stored.rescan_required || stored.repair_owed(now) {
        return Precheck::Select;
    }
    if previous.uid_validity != status.uid_validity {
        return Precheck::Select;
    }
    // Upstream also skips a moved HIGHESTMODSEQ here: it sees flag changes of the
    // selected folder from untagged FETCH. Macro keeps no folder selected, so a
    // moved watermark always selects (PROVENANCE.md deviation).
    if status.uid_next == previous.uid_next
        && status.messages == previous.messages
        && status.highest_modseq == previous.highest_modseq
        && is_recent_full_sync(stored, now)
    {
        return Precheck::Unchanged;
    }
    if (status.messages == 0 && previous.messages == 0)
        || status
            .highest_modseq
            .is_some_and(|modseq| Some(modseq) == previous.highest_modseq)
    {
        return Precheck::Unchanged;
    }
    Precheck::Select
}

/// `mailbox.js:2215` onOpen with `sync-operations.js:639` runPartialSync's range choice.
/// The lost-index reseed (`shouldSeedLostIndex`) is dropped: PostgreSQL does not
/// evict, so a folder without a checkpoint is a first sync.
pub fn plan(
    stored: &StoredStatus,
    selected: &MailboxStatus,
    caps: &ServerCaps,
    now: DateTime<Utc>,
) -> FolderPlan {
    // The epoch the index holds: the checkpoint's, else that of work begun before the
    // first checkpoint, so a UIDVALIDITY change during a first scan is a rebuild too.
    let held_epoch = stored
        .status
        .and_then(|status| status.uid_validity)
        .or_else(|| stored.scan.and_then(|scan| scan.started.uid_validity));
    if let (Some(previous_uid_validity), Some(epoch)) = (held_epoch, selected.uid_validity)
        && previous_uid_validity != epoch
    {
        return FolderPlan::Rebuild {
            previous_uid_validity,
        };
    }
    // Work cut short by its budget resumes first, also a first sync's.
    if let Some(scan) = stored.scan
        && scan.started.uid_validity.is_some()
        && scan.started.uid_validity == selected.uid_validity
    {
        return FolderPlan::Resume(scan);
    }
    let Some(previous) = stored.status else {
        return FolderPlan::FullScan {
            reason: FullScanReason::FirstSync,
        };
    };
    if stored.rescan_required {
        return FolderPlan::FullScan {
            reason: FullScanReason::Repair,
        };
    }
    if has_no_modseq_changes(stored, selected) {
        return FolderPlan::Skip(SkipReason::ModseqUnchanged);
    }
    if previous.messages == 0 && selected.messages == 0 {
        return FolderPlan::Skip(SkipReason::Empty);
    }
    // Macro: without CONDSTORE a due timer is the only flag sweep, so it wins over new
    // mail; upstream's order lets continuous arrivals postpone it (PROVENANCE.md).
    let condstore = caps.condstore && previous.highest_modseq.is_some();
    if !condstore && !is_recent_full_sync(stored, now) {
        return FolderPlan::FullScan {
            reason: FullScanReason::TimerDue,
        };
    }
    if can_use_condstore_partial_sync(caps, stored, selected)
        || can_use_simple_partial_sync(stored, selected)
    {
        // runPartialSync:652: CHANGEDSINCE when enabled and stored, else from UIDNEXT, else 1:*.
        return match (caps.condstore, previous.highest_modseq) {
            (true, Some(modseq)) => FolderPlan::ChangedSince { modseq },
            _ => FolderPlan::NewOnly {
                from_uid: previous
                    .uid_next
                    .and_then(UidNext::last_assigned)
                    .and_then(Uid::next)
                    .unwrap_or(Uid::MIN),
            },
        };
    }
    if can_skip_sync(stored, selected, now) {
        return FolderPlan::Skip(SkipReason::Unchanged);
    }
    FolderPlan::FullScan {
        reason: if is_recent_full_sync(stored, now) {
            FullScanReason::CountersDisagree
        } else {
            FullScanReason::TimerDue
        },
    }
}
