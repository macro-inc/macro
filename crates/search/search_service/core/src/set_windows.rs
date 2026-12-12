//! One thread set's mail (the Sent or Calendar view), read a window at a
//! time. Asking for a set used to read every thread of it in the searched
//! inboxes, up to [`MAX_THREAD_SET_ALLOWLIST`], and search them all: seconds
//! for a busy mailbox, then each page checked hit by hit past the cap.
//! Instead the set's threads are read newest first by their newest message,
//! which no hit in a thread is newer than, the index searches those threads
//! alone, and the page ends where the window stops being complete, so every
//! hit comes back in the order and on the page it would have without the
//! window.
//!
//! A thread's older messages can lie below a page's cursor while its newest
//! lies above it, so every window also holds each thread of the set newer
//! than where the window starts, read again on every page. A draft without a
//! date is timed by when it was indexed, which no message bounds, so every
//! window holds the threads of the set with one too.

use std::collections::HashSet;

use chrono::{DateTime, Utc};
use opensearch_types::OpenSearchEntityType;
use opensearch_types::search::model::SearchHit;
use opensearch_types::search::unified::UnifiedSearchArgs;
use rootcause::Report;
use search_cursor_types::{SearchCursorOption, SearchMethodCursor};
use uuid::Uuid;

use crate::email_search::{MAX_THREAD_SET_ALLOWLIST, SetWindowRead, ThreadSet, set_path_fields};
use crate::unified_page::{ContentHits, bound_cursor, hit_millis};

#[cfg(test)]
mod test;

/// Fewest threads a first window reads.
pub const MIN_SET_WINDOW: usize = 50;

/// Most threads a first window reads.
pub const MAX_FIRST_SET_WINDOW: usize = 250;

/// Most threads any window reads below the last: one index entry each.
pub const MAX_SET_WINDOW: usize = 1_000;

/// How much larger each window is than the one before it in a request.
pub const SET_WINDOW_GROWTH: usize = 4;

/// Most windows one request reads to fill its page.
pub const MAX_SET_ROUNDS: u8 = 3;

/// The threads a first window reads for a page of `page_size` hits: two a
/// hit, so the page fills when some threads hold no hit.
pub fn first_set_window(page_size: u32) -> usize {
    usize::try_from(page_size)
        .unwrap_or(MAX_FIRST_SET_WINDOW)
        .saturating_mul(2)
        .clamp(MIN_SET_WINDOW, MAX_FIRST_SET_WINDOW)
}

/// The threads the window after one of `size` reads.
pub fn next_set_window(size: usize) -> usize {
    size.saturating_mul(SET_WINDOW_GROWTH).min(MAX_SET_WINDOW)
}

/// A thread set that can be read a window at a time, through an index on
/// each thread's newest message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowedSet {
    Sent,
    Calendar,
}

impl WindowedSet {
    pub const ALL: [WindowedSet; 2] = [WindowedSet::Sent, WindowedSet::Calendar];

    pub fn set(self) -> ThreadSet {
        match self {
            Self::Sent => ThreadSet::Sent,
            Self::Calendar => ThreadSet::Calendar,
        }
    }
}

/// A search of one thread set's mail, read a window at a time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetWindowSearch {
    pub set: WindowedSet,
    /// The inboxes whose threads of the set are read a window at a time.
    pub link_ids: Vec<Uuid>,
    /// The threads shared with the caller that are in the set, searched
    /// whole beside every window.
    pub shared_in_set: Vec<Uuid>,
}

/// How a set search read its mail, as its span records it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
pub enum SetWindowPath {
    /// The set's newest threads narrowed the mail searched.
    Windowed,
    /// The index the window reads is missing or not ready yet.
    IndexMissing,
    /// More threads of the set than an allowlist holds must be searched on
    /// every page (those newer than its cursor, and those holding mail
    /// without a date), so each page is checked hit by hit.
    OverCap,
    /// Every thread of the window shares one millisecond, where a page that
    /// ends could not move on.
    TiedWindow,
    /// The page's cursor does not page by time.
    NotByTime,
    /// A window read failed.
    ReadFailed,
    /// The windows read held no hit, so the page read on as before from the
    /// last, never ending empty before the search does.
    SparseWindows,
}

/// What [`read_set_windowed`] read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SetWindowRounds {
    /// How the page was read: windowed, or why the first window could not
    /// narrow it or the windows left it empty.
    pub path: SetWindowPath,
    /// Windows searched.
    pub rounds: u8,
    /// The set's threads the last window searched, besides shared ones.
    pub window_threads: usize,
    /// The first window read filled, so the page could end at it.
    pub window_filled: Option<bool>,
}

/// Records on `span` how a set search read its mail: sizes and the path.
pub fn record_set_windows(span: &tracing::Span, set: WindowedSet, rounds: &SetWindowRounds) {
    let (path_field, _) = set_path_fields(set.set());
    span.record(path_field, <&'static str>::from(rounds.path));
    span.record("search.email_set_window_rounds", rounds.rounds);
    span.record("search.email_set_window_threads", rounds.window_threads);
    if let Some(filled) = rounds.window_filled {
        span.record("search.email_set_window_filled", filled);
    }
}

/// What [`read_set_windowed`] made of the page.
pub enum SetWindowed {
    /// The page, read through windows.
    Read(ContentHits),
    /// The windows could not narrow the page: read it as before, from these
    /// arguments.
    FallBack(Box<UnifiedSearchArgs>),
}

/// `args` searching the mail of `threads` and `shared` alone. Without either
/// no mail matches, so mail leaves the search, and `None` when nothing else
/// is searched.
pub(crate) fn narrowed_to(
    args: &UnifiedSearchArgs,
    threads: &[Uuid],
    shared: &[Uuid],
) -> Option<UnifiedSearchArgs> {
    let mut args = args.clone();
    args.email_search_args.ids_only = true;
    args.email_search_args.thread_ids = threads.iter().chain(shared).map(Uuid::to_string).collect();
    if args.email_search_args.thread_ids.is_empty() {
        args.search_indices.remove(&OpenSearchEntityType::Emails);
        if args.search_indices.is_empty() {
            return None;
        }
    }
    Some(args)
}

/// The threads one window adds to the search, and the time above which the
/// window's threads hold every hit of the set.
struct Window {
    threads: Vec<Uuid>,
    /// `None` when fewer threads were left than the window reads: they are
    /// the rest of the set.
    bound: Option<DateTime<Utc>>,
}

/// Where the first window starts, exclusive: the millisecond after the
/// cursor's, whose hits it may still have ahead, or a `before:` below it.
/// `None` when the page is the first; `Err` when the cursor does not page by
/// time.
fn window_before(
    cursor: &SearchCursorOption,
    before_millis: Option<i64>,
) -> Result<Option<DateTime<Utc>>, SetWindowPath> {
    let after_cursor = match cursor {
        SearchCursorOption::NotDone(None) => None,
        SearchCursorOption::NotDone(Some(SearchMethodCursor::UpdatedAt { updated_at, .. })) => {
            Some(updated_at.timestamp_millis().saturating_add(1))
        }
        SearchCursorOption::NotDone(Some(SearchMethodCursor::Thread { .. }))
        | SearchCursorOption::Done => return Err(SetWindowPath::NotByTime),
    };
    let millis = match (after_cursor, before_millis) {
        (Some(after_cursor), Some(before)) => Some(after_cursor.min(before)),
        (after_cursor, before) => after_cursor.or(before),
    };
    millis
        .map(|millis| DateTime::from_timestamp_millis(millis).ok_or(SetWindowPath::NotByTime))
        .transpose()
}

/// Reads one window of `size` threads below `before`, with every thread at
/// or after it and every thread holding mail without a date when
/// `newer_limit` is given, keeping at most `room` threads: a window cut short
/// ends at the last thread it keeps.
async fn read_window<Read, ReadFuture>(
    read: &mut Read,
    before: Option<DateTime<Utc>>,
    newer_limit: Option<usize>,
    size: usize,
    room: usize,
) -> Result<Window, SetWindowPath>
where
    Read: FnMut(Option<DateTime<Utc>>, Option<usize>, usize) -> ReadFuture,
    ReadFuture: Future<Output = Result<SetWindowRead, Report>>,
{
    let (undated, newer, mut window) = match read(before, newer_limit, size).await {
        Err(error) => {
            tracing::warn!(error = ?error, "reading a thread set's window failed");
            return Err(SetWindowPath::ReadFailed);
        }
        Ok(SetWindowRead::IndexMissing) => return Err(SetWindowPath::IndexMissing),
        Ok(SetWindowRead::TooManyNewer) => return Err(SetWindowPath::OverCap),
        Ok(SetWindowRead::Threads {
            undated,
            newer,
            window,
        }) => (undated, newer, window),
    };
    let mut seen = HashSet::new();
    let mut threads: Vec<Uuid> = undated
        .into_iter()
        .chain(newer)
        .filter(|thread| seen.insert(*thread))
        .collect();
    let mut kept = 0;
    for thread in &window {
        if !seen.contains(&thread.thread_id) {
            if threads.len() >= room {
                break;
            }
            seen.insert(thread.thread_id);
            threads.push(thread.thread_id);
        }
        kept += 1;
    }
    let cut = kept < window.len();
    window.truncate(kept);
    if cut && window.is_empty() {
        return Err(SetWindowPath::OverCap);
    }
    let bound = match (window.first(), window.last()) {
        (Some(newest), Some(oldest)) if cut || window.len() >= size => {
            let bound_millis = oldest.latest_at.timestamp_millis();
            if newest.latest_at.timestamp_millis() == bound_millis {
                return Err(SetWindowPath::TiedWindow);
            }
            Some(DateTime::from_timestamp_millis(bound_millis).ok_or(SetWindowPath::NotByTime)?)
        }
        _ => None,
    };
    Ok(Window { threads, bound })
}

/// Reads the page from `args.cursor` with the set's mail narrowed to its
/// newest threads, window after window, until `args.page_size` hits are
/// kept, a page lies wholly inside a window, or [`MAX_SET_ROUNDS`] windows
/// are read.
///
/// A window holds every hit of the set after its oldest thread's newest
/// message (`bound`), so only hits after it are kept, of every kind; once a
/// page reached it, [`ContentHits::bound`] carries it, the merge cuts every
/// source there and the next page starts at it. A window searches every
/// thread the windows before it in the request searched, and the first every
/// thread of the set newer than where it starts and every thread holding mail
/// without a date; past [`MAX_THREAD_SET_ALLOWLIST`] the page ends at the
/// last window, the first is cut short to fit, or the page is read as before
/// when the first cannot hold even those. Each inbox reads a window's
/// size of threads, so the windows of one request read at most
/// [`MAX_THREAD_SET_ALLOWLIST`] across the inboxes, each the most what is
/// left allows. When the first window cannot
/// narrow ([`SetWindowPath`]), or the windows read hold no hit, the page is
/// read as before from where they left it.
pub async fn read_set_windowed<Search, Page, Read, ReadFuture, Error>(
    mut args: UnifiedSearchArgs,
    set: &SetWindowSearch,
    mut search: Search,
    mut read: Read,
) -> Result<(SetWindowed, SetWindowRounds), Error>
where
    Search: FnMut(UnifiedSearchArgs) -> Page,
    Page: Future<Output = Result<(Vec<SearchHit>, SearchCursorOption), Error>>,
    Read: FnMut(Option<DateTime<Utc>>, Option<usize>, usize) -> ReadFuture,
    ReadFuture: Future<Output = Result<SetWindowRead, Report>>,
{
    let page_size = args.page_size as usize;
    let inboxes = set.link_ids.len().max(1);
    let mut size = first_set_window(args.page_size)
        .min(MAX_THREAD_SET_ALLOWLIST / inboxes)
        .max(1);
    let mut window_rows = inboxes.saturating_mul(size);
    let mut stats = SetWindowRounds {
        path: SetWindowPath::Windowed,
        rounds: 0,
        window_threads: 0,
        window_filled: None,
    };
    let first = match window_before(&args.cursor, args.email_search_args.sent_before_millis) {
        Ok(before) => {
            read_window(
                &mut read,
                before,
                Some(MAX_THREAD_SET_ALLOWLIST),
                size,
                MAX_THREAD_SET_ALLOWLIST,
            )
            .await
        }
        Err(path) => Err(path),
    };
    stats.window_filled = match &first {
        Ok(window) => Some(window.bound.is_some()),
        Err(SetWindowPath::TiedWindow) => Some(false),
        Err(_) => None,
    };
    let mut current = match first {
        Ok(window) => window,
        Err(path) => {
            stats.path = path;
            return Ok((SetWindowed::FallBack(Box::new(args)), stats));
        }
    };

    let mut searched: Vec<Uuid> = Vec::new();
    let mut seen = HashSet::new();
    let mut kept: Vec<SearchHit> = Vec::new();
    let mut bound;
    loop {
        stats.rounds += 1;
        searched.extend(
            current
                .threads
                .into_iter()
                .filter(|thread| seen.insert(*thread)),
        );
        stats.window_threads = searched.len();
        let (hits, cursor) = match narrowed_to(&args, &searched, &set.shared_in_set) {
            Some(narrowed) => search(narrowed).await?,
            None => (Vec::new(), SearchCursorOption::Done),
        };
        let Some(window_bound) = current.bound else {
            // The windows hold every thread of the set left.
            kept.extend(hits);
            return Ok((
                SetWindowed::Read(ContentHits::unbounded(kept, cursor)),
                stats,
            ));
        };
        let bound_millis = window_bound.timestamp_millis();
        let reached = cursor.is_done() || hits.iter().any(|hit| hit_millis(hit) <= bound_millis);
        if !reached {
            // The whole page lies after the window's oldest thread.
            kept.extend(hits);
            return Ok((
                SetWindowed::Read(ContentHits::unbounded(kept, cursor)),
                stats,
            ));
        }
        kept.extend(
            hits.into_iter()
                .filter(|hit| hit_millis(hit) > bound_millis),
        );
        bound = window_bound;
        if kept.len() >= page_size || stats.rounds >= MAX_SET_ROUNDS {
            break;
        }
        args.cursor = SearchCursorOption::NotDone(Some(bound_cursor(window_bound)));
        size = next_set_window(size)
            .min(MAX_THREAD_SET_ALLOWLIST.saturating_sub(window_rows) / inboxes);
        if size == 0 || searched.len().saturating_add(size) > MAX_THREAD_SET_ALLOWLIST {
            break;
        }
        window_rows = window_rows.saturating_add(inboxes.saturating_mul(size));
        // Every thread newer than the next window was in this one. A window
        // that cannot narrow leaves the page at the last; the next page reads
        // on from there.
        let next_before = DateTime::from_timestamp_millis(bound_millis.saturating_add(1));
        let room = MAX_THREAD_SET_ALLOWLIST.saturating_sub(searched.len());
        match read_window(&mut read, next_before, None, size, room).await {
            Ok(next) => current = next,
            Err(_) => break,
        }
    }
    if kept.is_empty() {
        stats.path = SetWindowPath::SparseWindows;
        return Ok((SetWindowed::FallBack(Box::new(args)), stats));
    }
    Ok((
        SetWindowed::Read(ContentHits {
            hits: kept,
            cursor: SearchCursorOption::NotDone(Some(bound_cursor(bound))),
            email_states_checked: false,
            bound: Some(bound),
        }),
        stats,
    ))
}
