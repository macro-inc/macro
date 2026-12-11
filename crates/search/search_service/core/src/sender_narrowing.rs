//! One sender's mail, read a window at a time. A `from:` naming one address
//! makes the index sort every message that sender ever sent before it can
//! return the newest, since the email times are not indexed: seconds for a
//! busy sender. Instead the sender's newest received threads are read from
//! Postgres, the index searches the sender's mail in those threads alone, and
//! the page ends where the window stops being complete, so every hit comes
//! back in the order and on the page it would have without the window.

use std::collections::HashSet;

use chrono::{DateTime, Utc};
use macro_user_id::user_id::MacroUserId;
use opensearch_types::search::emails::{EmailTextFields, NarrowedSender};
use opensearch_types::search::model::SearchHit;
use opensearch_types::search::unified::{UnifiedEmailSearchArgs, UnifiedSearchArgs};
use rootcause::Report;
use search_cursor_types::{SearchCursorOption, SearchMethodCursor};
use uuid::Uuid;

use crate::email_search::{ReceivedMail, ThreadStates};
use crate::unified_page::{ContentHits, bound_cursor, hit_millis};

#[cfg(test)]
mod test;

/// Fewest received messages one window reads.
pub const MIN_SENDER_WINDOW: usize = 50;

/// Most received messages one window reads: one heap read each, through the
/// `(from_contact_id, date)` index.
pub const MAX_SENDER_WINDOW: usize = 250;

/// Most sent messages and drafts looked through for mail the sender sent
/// from the searched inboxes themselves, such as from a send-as alias.
pub const MAX_SENDER_OWN_MAIL: usize = 250;

/// Most windows one request reads to fill its page.
pub const MAX_SENDER_ROUNDS: u8 = 3;

/// The received messages a window reads for a page of `page_size` hits: two
/// a hit, so the page fills when some of the sender's threads hold no hit.
pub fn sender_window(page_size: u32) -> usize {
    usize::try_from(page_size)
        .unwrap_or(MAX_SENDER_WINDOW)
        .saturating_mul(2)
        .clamp(MIN_SENDER_WINDOW, MAX_SENDER_WINDOW)
}

/// A search of one sender's mail alone, whose mail can be narrowed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SenderSearch {
    /// The text of the `from:` condition, as the index arguments carry it.
    pub condition_text: String,
    /// The sender's address, lowercased.
    pub address: String,
    /// The inboxes whose mail from the sender is narrowed.
    pub link_ids: Vec<Uuid>,
    /// Every inbox the caller reads, whose own addresses are searched as
    /// before.
    pub inbox_link_ids: Vec<Uuid>,
    /// Threads shared with the caller from other inboxes, searched whole.
    pub shared_thread_ids: Vec<String>,
}

/// The sender of a search whose mail is one `from:` address alone, or `None`.
///
/// Anything else that narrows the mail (terms, another positive condition,
/// tags, labels, dates, thread states, a set of threads) keeps the search as
/// it was: those can leave a sender's busiest window with no hit, and narrow
/// the index's sort enough on their own. Conditions a hit must not meet are
/// kept beside the sender, since they leave out little. `from:me`, an inbox's
/// own address and several senders are read elsewhere.
pub fn sender_search(args: &UnifiedEmailSearchArgs, states: &ThreadStates) -> Option<SenderSearch> {
    let narrows_otherwise = !args.terms.is_empty()
        || !args.tag_groups.is_empty()
        || args.label_conditions.iter().any(|label| !label.exclude)
        || args.sender_condition.is_some()
        || args.narrowed_sender.is_some()
        || !args.include_labels.is_empty()
        || args.importance.is_some()
        || args.sent_after_millis.is_some()
        || args.sent_before_millis.is_some()
        || !args.sender.is_empty()
        || !args.cc.is_empty()
        || !args.bcc.is_empty()
        || !args.recipients.is_empty()
        || args.ids_only
        || !args.required_thread_ids.is_empty()
        || !states.is_empty();
    if narrows_otherwise {
        return None;
    }
    let mut required = args
        .text_conditions
        .iter()
        .filter(|condition| !condition.exclude);
    let condition = required.next()?;
    if required.next().is_some() || condition.fields != EmailTextFields::From {
        return None;
    }
    // A whole address, as a person's user id holds one.
    let typed = format!("macro|{}", condition.text);
    let user_id = MacroUserId::parse_from_str(&typed).ok()?.lowercase();
    let address = user_id.email_str().to_string();

    let disconnecting: HashSet<&str> = args.exclude_link_ids.iter().map(String::as_str).collect();
    let requested: HashSet<&str> = args.link_ids.iter().map(String::as_str).collect();
    let link_ids: Vec<Uuid> = args
        .inbox_link_ids
        .iter()
        .filter(|link| !disconnecting.contains(link.as_str()))
        .filter(|link| requested.is_empty() || requested.contains(link.as_str()))
        .filter_map(|link| Uuid::parse_str(link).ok())
        .collect();
    if link_ids.is_empty() {
        return None;
    }
    Some(SenderSearch {
        condition_text: condition.text.clone(),
        address,
        link_ids,
        inbox_link_ids: args
            .inbox_link_ids
            .iter()
            .filter_map(|link| Uuid::parse_str(link).ok())
            .collect(),
        shared_thread_ids: args.thread_ids.clone(),
    })
}

/// How a sender search read its mail, as its span records it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SenderPath {
    /// The sender's newest threads narrowed the mail searched.
    Narrowed,
    /// The address is one of the searched inboxes' own.
    OwnInbox,
    /// The index the window reads is missing or not valid yet.
    IndexMissing,
    /// Fewer received messages than a window are left: the index sorts few.
    FewMessages,
    /// Every message of the window shares one millisecond, where a page
    /// that ends could not move on.
    TiedWindow,
    /// More sent mail or drafts lie in the window's span than are looked
    /// through.
    OwnMailOverCap,
    /// The page's cursor does not page by time.
    NotByTime,
    /// A window read failed.
    ReadFailed,
    /// The windows read held no hit, so the page read on unnarrowed from the
    /// last, never ending empty before the search does.
    SparseWindows,
}

impl SenderPath {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Narrowed => "narrowed",
            Self::OwnInbox => "own_inbox",
            Self::IndexMissing => "index_missing",
            Self::FewMessages => "few_messages",
            Self::TiedWindow => "tied_window",
            Self::OwnMailOverCap => "own_mail_over_cap",
            Self::NotByTime => "not_by_time",
            Self::ReadFailed => "read_failed",
            Self::SparseWindows => "sparse_windows",
        }
    }
}

/// What [`read_sender_narrowed`] read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SenderRounds {
    /// How the page was read: narrowed, or why the first window could not
    /// narrow it or the windows left it empty. A later window that cannot
    /// narrow ends the page instead.
    pub path: SenderPath,
    /// Windows searched.
    pub rounds: u8,
    /// Threads the last window searched the sender's mail in.
    pub allowlist_threads: usize,
    /// The first window read filled, so the page could end at it.
    pub window_filled: Option<bool>,
}

/// Records on `span` how a sender search read its mail: sizes and the path,
/// never the address.
pub fn record_sender_rounds(span: &tracing::Span, rounds: &SenderRounds) {
    span.record("search.sender_path", rounds.path.as_str());
    span.record("search.sender_rounds", rounds.rounds);
    span.record("search.sender_allowlist_threads", rounds.allowlist_threads);
    if let Some(filled) = rounds.window_filled {
        span.record("search.sender_window_filled", filled);
    }
}

/// The threads one window searches the sender's mail in, and the time above
/// which they hold every message of the sender.
struct Window {
    thread_ids: Vec<String>,
    bound: DateTime<Utc>,
}

/// Where the window below `cursor` starts, exclusive: the millisecond after
/// the cursor's, whose hits it may still have ahead. `None` when the page is
/// the first; `Err` when the cursor does not page by time.
fn window_before(cursor: &SearchCursorOption) -> Result<Option<DateTime<Utc>>, SenderPath> {
    match cursor {
        SearchCursorOption::NotDone(None) => Ok(None),
        SearchCursorOption::NotDone(Some(SearchMethodCursor::UpdatedAt { updated_at, .. })) => {
            DateTime::from_timestamp_millis(updated_at.timestamp_millis().saturating_add(1))
                .map(Some)
                .ok_or(SenderPath::NotByTime)
        }
        SearchCursorOption::NotDone(Some(SearchMethodCursor::Thread { .. }))
        | SearchCursorOption::Done => Err(SenderPath::NotByTime),
    }
}

/// Reads one window below `before`: the newest `window` messages received
/// from the sender, and the threads where the inboxes sent mail as the sender
/// or hold a draft from it at or after the oldest of them.
async fn read_window<Received, ReceivedRead, Own, OwnRead>(
    before: Option<DateTime<Utc>>,
    window: usize,
    received: &mut Received,
    own: &mut Own,
) -> Result<Window, SenderPath>
where
    Received: FnMut(Option<DateTime<Utc>>, usize) -> ReceivedRead,
    ReceivedRead: Future<Output = Result<ReceivedMail, Report>>,
    Own: FnMut(DateTime<Utc>, Option<DateTime<Utc>>, usize) -> OwnRead,
    OwnRead: Future<Output = Result<Option<Vec<Uuid>>, Report>>,
{
    let messages = match received(before, window).await {
        Err(error) => {
            tracing::warn!(error = ?error, "reading a sender's received mail failed");
            return Err(SenderPath::ReadFailed);
        }
        Ok(ReceivedMail::OwnInbox) => return Err(SenderPath::OwnInbox),
        Ok(ReceivedMail::IndexMissing) => return Err(SenderPath::IndexMissing),
        Ok(ReceivedMail::Messages(messages)) => messages,
    };
    let (Some(newest), Some(oldest)) = (messages.first(), messages.last()) else {
        return Err(SenderPath::FewMessages);
    };
    if messages.len() < window {
        return Err(SenderPath::FewMessages);
    }
    let bound_millis = oldest.received_at.timestamp_millis();
    if newest.received_at.timestamp_millis() == bound_millis {
        return Err(SenderPath::TiedWindow);
    }
    let bound = DateTime::from_timestamp_millis(bound_millis).ok_or(SenderPath::NotByTime)?;
    let own_threads = match own(bound, before, MAX_SENDER_OWN_MAIL).await {
        Err(error) => {
            tracing::warn!(error = ?error, "reading a sender's own mail failed");
            return Err(SenderPath::ReadFailed);
        }
        Ok(None) => return Err(SenderPath::OwnMailOverCap),
        Ok(Some(threads)) => threads,
    };
    let mut seen = HashSet::new();
    let thread_ids = messages
        .iter()
        .map(|message| message.thread_id)
        .chain(own_threads)
        .filter(|thread| seen.insert(*thread))
        .map(|thread| thread.to_string())
        .collect();
    Ok(Window { thread_ids, bound })
}

/// Reads the page from `args.cursor` with the sender's mail narrowed to its
/// newest threads, window after window, until `args.page_size` hits are kept,
/// a page lies wholly inside a window, or [`MAX_SENDER_ROUNDS`] windows are
/// read.
///
/// A window holds every message the sender sent after its oldest (`bound`),
/// so only hits after it are kept, of every kind; once a page reached it,
/// [`ContentHits::bound`] carries it, the merge cuts every source there and
/// the next page starts at it. When the first window cannot narrow
/// ([`SenderPath`]) the page is read as it was, unnarrowed, as `search`, and
/// when the windows read hold no hit it reads on unnarrowed from the last.
pub async fn read_sender_narrowed<Search, Page, Received, ReceivedRead, Own, OwnRead, Error>(
    mut args: UnifiedSearchArgs,
    sender: &SenderSearch,
    mut search: Search,
    mut received: Received,
    mut own: Own,
) -> Result<(ContentHits, SenderRounds), Error>
where
    Search: FnMut(UnifiedSearchArgs) -> Page,
    Page: Future<Output = Result<(Vec<SearchHit>, SearchCursorOption), Error>>,
    Received: FnMut(Option<DateTime<Utc>>, usize) -> ReceivedRead,
    ReceivedRead: Future<Output = Result<ReceivedMail, Report>>,
    Own: FnMut(DateTime<Utc>, Option<DateTime<Utc>>, usize) -> OwnRead,
    OwnRead: Future<Output = Result<Option<Vec<Uuid>>, Report>>,
{
    let page_size = args.page_size as usize;
    let window = sender_window(args.page_size);
    let mut stats = SenderRounds {
        path: SenderPath::Narrowed,
        rounds: 0,
        allowlist_threads: 0,
        window_filled: None,
    };
    let mut kept: Vec<SearchHit> = Vec::new();
    let mut bound = None;
    while stats.rounds < MAX_SENDER_ROUNDS {
        let read = match window_before(&args.cursor) {
            Ok(before) => read_window(before, window, &mut received, &mut own).await,
            Err(path) => Err(path),
        };
        if stats.rounds == 0 {
            stats.window_filled = match &read {
                Ok(_) => Some(true),
                Err(SenderPath::FewMessages | SenderPath::TiedWindow) => Some(false),
                Err(_) => None,
            };
        }
        let current = match read {
            Ok(current) => current,
            Err(path) if stats.rounds == 0 => {
                stats.path = path;
                let (hits, cursor) = search(args).await?;
                return Ok((ContentHits::unbounded(hits, cursor), stats));
            }
            // A later window that cannot narrow leaves the page at the last
            // one; the next page reads on from there.
            Err(_) => break,
        };
        stats.rounds += 1;
        stats.allowlist_threads = current.thread_ids.len();
        let mut thread_ids = current.thread_ids;
        thread_ids.extend(sender.shared_thread_ids.iter().cloned());
        args.email_search_args.narrowed_sender = Some(NarrowedSender {
            condition_text: sender.condition_text.clone(),
            address: sender.address.clone(),
            thread_ids,
        });
        let (hits, cursor) = search(args.clone()).await?;
        let bound_millis = current.bound.timestamp_millis();
        let reached = cursor.is_done() || hits.iter().any(|hit| hit_millis(hit) <= bound_millis);
        if !reached {
            // The whole page lies after the window's oldest message.
            kept.extend(hits);
            return Ok((ContentHits::unbounded(kept, cursor), stats));
        }
        kept.extend(
            hits.into_iter()
                .filter(|hit| hit_millis(hit) > bound_millis),
        );
        bound = Some(current.bound);
        if kept.len() >= page_size {
            break;
        }
        args.cursor = SearchCursorOption::NotDone(Some(bound_cursor(current.bound)));
    }
    if kept.is_empty() && bound.is_some() {
        stats.path = SenderPath::SparseWindows;
        args.email_search_args.narrowed_sender = None;
        let (hits, cursor) = search(args).await?;
        return Ok((ContentHits::unbounded(hits, cursor), stats));
    }
    let content = match bound {
        Some(bound) => ContentHits {
            hits: kept,
            cursor: SearchCursorOption::NotDone(Some(bound_cursor(bound))),
            email_states_checked: false,
            bound: Some(bound),
        },
        None => ContentHits::unbounded(kept, args.cursor),
    };
    Ok((content, stats))
}
