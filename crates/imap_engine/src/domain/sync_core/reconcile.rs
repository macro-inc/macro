//! Comparing one fetched page with the matching index range:
//! `sync-operations.js:510` syncFetchedChunk, `:588` gapDeletions, `:616` expungeTrailing,
//! and `tools.js:1082` compareExisting, by UID only.
use super::*;
use crate::domain::ids::{MessageId, ModSeq, ThreadId};

/// Native identities a FETCH row may carry.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NativeIds {
    /// `g:<hex>` from X-GM-MSGID or `o:<base64url>` from EMAILID.
    pub message_id: Option<String>,
    /// `g:<hex>` from X-GM-THRID or `o:<base64url>` from THREADID.
    pub thread_id: Option<ThreadId>,
}

/// One server FETCH row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerRow {
    /// UID.
    pub uid: Uid,
    /// None for a partial row that came back without FLAGS (`classifyFetchRow`).
    pub flags: Option<Vec<String>>,
    /// MODSEQ, on a CONDSTORE session.
    pub modseq: Option<ModSeq>,
    /// X-GM-LABELS, on Gmail.
    pub labels: Option<Vec<String>>,
    /// INTERNALDATE.
    pub internal_date: Option<DateTime<Utc>>,
    /// RFC822.SIZE.
    pub size: Option<u32>,
    /// X-GM-MSGID / EMAILID and their thread ids.
    pub native: NativeIds,
}

/// The rows one FETCH returned for a range.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ServerPage {
    /// Rows that carried a UID, in any order, possibly repeated.
    pub rows: Vec<ServerRow>,
    /// Rows without a UID: an unknown message, so no deletion can be inferred
    /// (`gapDeletions` with `unseen != 0`).
    pub unidentified: u32,
}

/// One live index location.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredRow {
    /// UID.
    pub uid: Uid,
    /// Logical message, or None for an unreadable location.
    pub message_id: Option<MessageId>,
    /// Flags at the last comparison, without `\Recent`, sorted.
    pub flags: Vec<String>,
    /// MODSEQ at the last comparison.
    pub modseq: Option<ModSeq>,
    /// Gmail labels at the last comparison.
    pub labels: Option<Vec<String>>,
    /// A reply without FLAGS left the stored flags stale.
    pub needs_refresh: bool,
}

/// Flag and label changes of one message (compareExisting's `changes`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangedRow {
    /// The stored row before the change.
    pub stored: StoredRow,
    /// The new flags, without `\Recent`, sorted.
    pub flags: Vec<String>,
    /// The new MODSEQ.
    pub modseq: Option<ModSeq>,
    /// The new Gmail labels.
    pub labels: Option<Vec<String>>,
    /// Whether flags or labels differ, as opposed to MODSEQ alone.
    pub visible: bool,
}

/// What one page changed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PageDiff {
    /// Server UIDs the index has no readable location for, ascending. Unreadable
    /// stored locations are retried here.
    pub fresh: Vec<ServerRow>,
    /// Known messages whose flags, labels or MODSEQ moved, ascending.
    pub changed: Vec<ChangedRow>,
    /// Stored rows in range the server no longer has, ascending.
    pub vanished: Vec<StoredRow>,
    /// Rows outside the range (mid-pass arrivals, unsolicited FETCH), ignored.
    pub ignored: u32,
    /// Known UIDs that came back without FLAGS: present, not compared, refetched.
    pub stale: Vec<Uid>,
}

/// Flags as compared and stored: without the session-only `\Recent`, sorted, unique.
pub fn normalize_flags(flags: &[String]) -> Vec<String> {
    let mut flags = flags
        .iter()
        .filter(|flag| !flag.eq_ignore_ascii_case("\\Recent"))
        .cloned()
        .collect::<Vec<_>>();
    flags.sort();
    flags.dedup();
    flags
}

fn normalize_labels(labels: Option<&[String]>) -> Option<Vec<String>> {
    labels.map(|labels| {
        let mut labels = labels.to_vec();
        labels.sort();
        labels.dedup();
        labels
    })
}

/// Compare a page with the stored rows of the same range.
///
/// `complete` means `server` is everything the server returned for exactly
/// `range` (a full-scan window); only then are absent stored rows vanished. A
/// partial-sync FETCH (`UID FETCH n:*` or CHANGEDSINCE) is never complete.
pub fn reconcile_page(
    server: &ServerPage,
    stored: &[StoredRow],
    range: UidRange,
    complete: bool,
) -> PageDiff {
    let mut diff = PageDiff::default();
    // classifyFetchRow:765 drops repeats; here a row with FLAGS wins over a partial one.
    let mut rows = std::collections::BTreeMap::<Uid, &ServerRow>::new();
    for row in &server.rows {
        if !range.contains(row.uid) {
            diff.ignored += 1;
            continue;
        }
        let entry = rows.entry(row.uid).or_insert(row);
        if entry.flags.is_none() && row.flags.is_some() {
            *entry = row;
        }
    }
    let stored = stored
        .iter()
        .filter(|row| range.contains(row.uid))
        .map(|row| (row.uid, row))
        .collect::<std::collections::BTreeMap<_, _>>();
    for (uid, row) in &rows {
        let Some(known) = stored.get(uid).filter(|known| known.message_id.is_some()) else {
            diff.fresh.push(ServerRow {
                flags: row.flags.as_deref().map(normalize_flags),
                ..(*row).clone()
            });
            continue;
        };
        let Some(flags) = row.flags.as_deref() else {
            diff.stale.push(*uid);
            continue;
        };
        let flags = normalize_flags(flags);
        let labels = normalize_labels(row.labels.as_deref());
        // `tools.js:1082` compareExisting: a missing label set compares as empty.
        let visible = flags != known.flags
            || labels.clone().unwrap_or_default()
                != normalize_labels(known.labels.as_deref()).unwrap_or_default();
        if visible || row.modseq.is_some() && row.modseq != known.modseq || known.needs_refresh {
            diff.changed.push(ChangedRow {
                stored: (*known).clone(),
                flags,
                modseq: row.modseq.or(known.modseq),
                labels,
                visible,
            });
        }
    }
    if complete && server.unidentified == 0 {
        diff.vanished = stored
            .iter()
            .filter(|(uid, _)| !rows.contains_key(uid))
            .map(|(_, row)| (*row).clone())
            .collect();
    }
    diff
}

/// What an exact-UID FETCH says about the UIDs it asked for.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Presence {
    /// Asked for and not returned, in a reply that accounted for every row: gone.
    pub absent: Vec<Uid>,
    /// Asked for and not returned, in a reply with rows without a UID: unknown.
    pub ambiguous: Vec<Uid>,
}

/// Classify `requested` UIDs by an exact FETCH's `returned` UIDs. A UID FETCH of an
/// explicit set returns every UID that exists; a reply with a row it could not
/// parse a UID from proves nothing about the UIDs it left out.
pub fn presence(requested: &[Uid], returned: &[Uid], unidentified: u32) -> Presence {
    let returned = returned
        .iter()
        .copied()
        .collect::<std::collections::BTreeSet<_>>();
    let missing = requested
        .iter()
        .copied()
        .filter(|uid| !returned.contains(uid))
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>();
    if unidentified > 0 {
        Presence {
            absent: Vec::new(),
            ambiguous: missing,
        }
    } else {
        Presence {
            absent: missing,
            ambiguous: Vec::new(),
        }
    }
}
