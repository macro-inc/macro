//! Full-scan windows: `sync-operations.js:36` getFetchRange, in UID space.
use super::*;

/// Where a full scan stands between windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScanCursor {
    /// Highest UID covered by a completed window; 0 before the first.
    pub after: u32,
    /// SELECT's UIDNEXT - 1: arrivals at or above SELECT's UIDNEXT wait for the next pass.
    pub end: u32,
    /// SELECT's message count minus the rows already returned, saturating.
    pub remaining_messages: u32,
}

/// The next window after `cursor.after`, or None when the scan reached `cursor.end`.
///
/// Upstream steps sequence numbers `FETCH_BATCH_SIZE` at a time. UIDs are sparse,
/// so the window is sized to hold about `FETCH_BATCH_SIZE` server messages at the
/// folder's remaining density, and never more than `FETCH_BATCH_SIZE` stored rows:
/// `index_window_end` is the UID of the `FETCH_BATCH_SIZE`-th live stored row after
/// `cursor.after`, if there are that many.
pub fn get_fetch_range(cursor: ScanCursor, index_window_end: Option<Uid>) -> Option<UidRange> {
    let first = cursor
        .after
        .checked_add(1)
        .filter(|first| *first <= cursor.end)?;
    let span = u64::from(cursor.end - cursor.after);
    let width = if cursor.remaining_messages == 0 {
        span
    } else {
        (u64::from(FETCH_BATCH_SIZE) * span)
            .div_ceil(u64::from(cursor.remaining_messages))
            .max(u64::from(FETCH_BATCH_SIZE))
    };
    let density_end = u64::from(cursor.after).saturating_add(width);
    let last = [
        u64::from(cursor.end),
        density_end,
        index_window_end.map_or(u64::MAX, |uid| u64::from(uid.get())),
    ]
    .into_iter()
    .min()
    .unwrap_or(u64::from(cursor.end))
    .max(u64::from(first));
    // `first` is at least 1 and `last` at least `first`.
    let last = u32::try_from(last).unwrap_or(cursor.end);
    Some(UidRange {
        first: Uid::new(first)?,
        last: Uid::new(last)?,
    })
}

/// A narrower window after `range` overflowed `WINDOW_ROW_LIMIT`: it ends at the
/// `WINDOW_ROW_LIMIT`-th smallest distinct UID inside `range` that the abandoned FETCH
/// returned, and never past the midpoint, so every retry at least halves the window
/// whatever order, duplicates or stray UIDs the reply had. A window of one UID is
/// returned as is; at most 32 narrowings reach it. Nothing is inferred from the
/// abandoned FETCH.
pub fn narrow_window(range: UidRange, seen: &[Uid]) -> UidRange {
    let mut inside = seen
        .iter()
        .copied()
        .filter(|uid| range.contains(*uid))
        .collect::<Vec<_>>();
    inside.sort_unstable();
    inside.dedup();
    let (first, last) = (range.first.get(), range.last.get());
    // `first` is at least 1, so the midpoint is a valid UID.
    let halfway = Uid::new(first + (last - first) / 2).unwrap_or(range.first);
    let estimate = inside
        .get(WINDOW_ROW_LIMIT.saturating_sub(1))
        .copied()
        .unwrap_or(halfway);
    UidRange {
        first: range.first,
        last: estimate.min(halfway).max(range.first),
    }
}
