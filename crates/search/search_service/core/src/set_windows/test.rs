use super::*;
use std::cell::RefCell;
use std::cmp::Reverse;
use std::collections::HashMap;
use std::future::ready;

use opensearch_types::SearchEntityType;
use opensearch_types::search::model::{Highlight, SearchGotoContent, SearchGotoEmail};
use search_cursor_types::SearchCursor;

use crate::email_search::SetThread;
use crate::unified_page::{PageCursors, SourcePage, SourcePages, merge_unified_page};

const OWN_LINK: u128 = 1;

/// One email message, a hit when the index returns it.
#[derive(Clone, Copy, Debug)]
struct Message {
    thread: u128,
    id: u128,
    /// When the index times it.
    millis: i64,
    /// The index returns it: it matches the search's terms.
    indexed: bool,
    /// A draft without a date: Postgres times it when it was saved, and the
    /// index at `millis`, when it last indexed it.
    saved_millis: Option<i64>,
}

/// One thread, the sets it is in and whether it is shared with the caller
/// from another inbox.
#[derive(Clone, Copy, Debug, Default)]
struct Thread {
    id: u128,
    sent: bool,
    calendar: bool,
    shared: bool,
}

impl Thread {
    fn in_set(&self, set: WindowedSet) -> bool {
        match set {
            WindowedSet::Sent => self.sent,
            WindowedSet::Calendar => self.calendar,
        }
    }
}

/// The content index and the mailbox in Postgres.
#[derive(Default)]
struct World {
    threads: Vec<Thread>,
    messages: Vec<Message>,
    documents: Vec<(u128, i64)>,
    chat_names: Vec<(u128, i64)>,
    index_missing: bool,
    failing_reads: bool,
}

/// Builds a world one result at a time, each older than the last.
struct Builder {
    world: World,
    millis: i64,
    next_id: u128,
}

impl Builder {
    fn new() -> Self {
        Self {
            world: World::default(),
            millis: 50_000_000,
            next_id: 0x100,
        }
    }

    fn id(&mut self) -> u128 {
        self.next_id += 1;
        self.next_id
    }

    fn older(&mut self) -> i64 {
        self.millis -= 7;
        self.millis
    }

    fn thread(&mut self, sent: bool, calendar: bool, shared: bool) -> u128 {
        let id = self.id();
        self.world.threads.push(Thread {
            id,
            sent,
            calendar,
            shared,
        });
        id
    }

    fn message_at(&mut self, thread: u128, millis: i64, indexed: bool) {
        let id = self.id();
        self.world.messages.push(Message {
            thread,
            id,
            millis,
            indexed,
            saved_millis: None,
        });
    }

    /// A matching draft without a date, saved at `saved_millis` and last
    /// indexed at `indexed_millis`.
    fn undated_draft(&mut self, thread: u128, saved_millis: i64, indexed_millis: i64) -> u128 {
        let id = self.id();
        self.world.messages.push(Message {
            thread,
            id,
            millis: indexed_millis,
            indexed: true,
            saved_millis: Some(saved_millis),
        });
        id
    }

    fn message(&mut self, thread: u128, indexed: bool) {
        let millis = self.older();
        self.message_at(thread, millis, indexed);
    }

    fn document(&mut self) {
        let id = self.id();
        let millis = self.older();
        self.world.documents.push((id, millis));
    }

    fn chat_name(&mut self) {
        let id = self.id();
        let millis = self.older();
        self.world.chat_names.push((id, millis));
    }
}

/// How a generated mailbox looks.
#[derive(Clone, Copy)]
struct Shape {
    /// Messages, newest first.
    messages: usize,
    /// The index returns one message in `indexed_every`, from the
    /// `first_indexed`th.
    indexed_every: usize,
    first_indexed: usize,
    /// Every how many messages one is a reply in an earlier thread, so a
    /// thread's newest message lies far above its oldest.
    reply_every: usize,
    /// Documents between the messages.
    documents: bool,
    chat_names: bool,
}

impl Shape {
    fn new(messages: usize) -> Self {
        Self {
            messages,
            indexed_every: 1,
            first_indexed: 0,
            reply_every: 3,
            documents: true,
            chat_names: false,
        }
    }

    fn indexed_every(self, indexed_every: usize) -> Self {
        Self {
            indexed_every,
            ..self
        }
    }

    fn first_indexed(self, first_indexed: usize) -> Self {
        Self {
            first_indexed,
            ..self
        }
    }

    fn mail_alone(self) -> Self {
        Self {
            documents: false,
            ..self
        }
    }

    fn with_names(self) -> Self {
        Self {
            chat_names: true,
            ..self
        }
    }

    /// Threads in Sent, in Calendar, in both and in neither, some shared from
    /// another inbox; every few messages a reply in a thread a dozen threads
    /// back, and documents newer, older and between.
    fn build(self) -> World {
        let mut builder = Builder::new();
        builder.document();
        let mut threads: Vec<u128> = Vec::new();
        for n in 0..self.messages {
            let indexed = n
                .checked_sub(self.first_indexed)
                .is_some_and(|n| n % self.indexed_every == 0);
            let reply_to = (n % self.reply_every == self.reply_every - 1 && threads.len() > 12)
                .then(|| threads[threads.len() - 12]);
            let thread = reply_to.unwrap_or_else(|| {
                let at = threads.len();
                builder.thread(at % 4 != 3, at % 3 != 1, at % 11 == 5)
            });
            if reply_to.is_none() {
                threads.push(thread);
            }
            builder.message(thread, indexed);
            if self.documents && n % 5 == 2 {
                builder.document();
            }
            if self.chat_names && n % 9 == 4 {
                builder.chat_name();
            }
        }
        builder.document();
        builder.world
    }
}

fn hit_of_message(message: &Message) -> SearchHit {
    SearchHit {
        entity_id: Uuid::from_u128(message.thread),
        entity_type: SearchEntityType::Emails,
        score: None,
        highlight: Highlight::default(),
        goto: Some(SearchGotoContent::Emails(SearchGotoEmail {
            email_message_id: Uuid::from_u128(message.id),
            bcc: Vec::new(),
            cc: Vec::new(),
            link_id: Uuid::from_u128(OWN_LINK).to_string(),
            labels: Vec::new(),
            sent_at: None,
            sender: "ana@example.com".to_string(),
            recipients: Vec::new(),
        })),
        updated_at: DateTime::from_timestamp_millis(message.millis),
    }
}

fn hit_of(entity: u128, millis: i64, entity_type: SearchEntityType) -> SearchHit {
    SearchHit {
        entity_id: Uuid::from_u128(entity),
        entity_type,
        score: None,
        highlight: Highlight::default(),
        goto: None,
        updated_at: DateTime::from_timestamp_millis(millis),
    }
}

type ContentKey = (Reverse<i64>, String, String);

fn content_key(millis: i64, entity: Uuid, message: Option<Uuid>) -> ContentKey {
    (
        Reverse(millis),
        entity.to_string(),
        message.map(|m| m.to_string()).unwrap_or_default(),
    )
}

fn cursor_on(hit: &SearchHit) -> SearchCursorOption {
    SearchCursorOption::NotDone(Some(SearchMethodCursor::UpdatedAt {
        entity_id: hit.entity_id,
        updated_at: hit.updated_at.unwrap_or(DateTime::UNIX_EPOCH),
        hit_id: hit.hit_id(),
    }))
}

impl World {
    fn thread(&self, id: u128) -> Thread {
        self.threads
            .iter()
            .copied()
            .find(|thread| thread.id == id)
            .unwrap_or_default()
    }

    /// When each thread's newest message is, as Postgres has it.
    fn latest(&self) -> HashMap<u128, i64> {
        let mut latest: HashMap<u128, i64> = HashMap::new();
        for message in &self.messages {
            let millis = message.saved_millis.unwrap_or(message.millis);
            let at = latest.entry(message.thread).or_insert(millis);
            *at = (*at).max(millis);
        }
        latest
    }

    fn own_in(&self, set: WindowedSet) -> Vec<Uuid> {
        self.threads
            .iter()
            .filter(|thread| !thread.shared && thread.in_set(set))
            .map(|thread| Uuid::from_u128(thread.id))
            .collect()
    }

    fn shared_in(&self, set: WindowedSet) -> Vec<Uuid> {
        self.threads
            .iter()
            .filter(|thread| thread.shared && thread.in_set(set))
            .map(|thread| Uuid::from_u128(thread.id))
            .collect()
    }

    /// The content index: the first page after `args.cursor` in the unified
    /// sort, mail matching only in the threads named.
    fn search(&self, args: &UnifiedSearchArgs) -> (Vec<SearchHit>, SearchCursorOption) {
        let after = match &args.cursor {
            SearchCursorOption::Done => return (Vec::new(), SearchCursorOption::Done),
            SearchCursorOption::NotDone(None) => None,
            SearchCursorOption::NotDone(Some(SearchMethodCursor::UpdatedAt {
                entity_id,
                updated_at,
                hit_id,
            })) => Some(content_key(
                updated_at.timestamp_millis(),
                *entity_id,
                *hit_id,
            )),
            SearchCursorOption::NotDone(Some(SearchMethodCursor::Thread { .. })) => {
                panic!("content pages by time")
            }
        };
        let email = &args.email_search_args;
        let mut hits: Vec<SearchHit> = Vec::new();
        if args.search_indices.contains(&OpenSearchEntityType::Emails) {
            assert!(
                email.ids_only && !email.thread_ids.is_empty(),
                "a set's mail is searched by an allowlist"
            );
            let allowed: HashSet<String> = email.thread_ids.iter().cloned().collect();
            hits.extend(
                self.messages
                    .iter()
                    .filter(|message| message.indexed)
                    .filter(|message| {
                        allowed.contains(&Uuid::from_u128(message.thread).to_string())
                    })
                    .filter(|message| {
                        email
                            .sent_before_millis
                            .is_none_or(|before| message.millis < before)
                    })
                    .map(hit_of_message),
            );
        }
        if args
            .search_indices
            .contains(&OpenSearchEntityType::Documents)
        {
            hits.extend(
                self.documents
                    .iter()
                    .map(|(id, millis)| hit_of(*id, *millis, SearchEntityType::Documents)),
            );
        }
        let mut keyed: Vec<(ContentKey, SearchHit)> = hits
            .into_iter()
            .map(|hit| {
                (
                    content_key(hit_millis(&hit), hit.entity_id, hit.hit_id()),
                    hit,
                )
            })
            .filter(|(key, _)| after.as_ref().is_none_or(|after| key > after))
            .collect();
        keyed.sort_by(|(a, _), (b, _)| a.cmp(b));
        let page_size = args.page_size as usize;
        let more = keyed.len() > page_size;
        keyed.truncate(page_size);
        let cursor = match keyed.last() {
            Some((_, last)) if more => cursor_on(last),
            _ => SearchCursorOption::Done,
        };
        (keyed.into_iter().map(|(_, hit)| hit).collect(), cursor)
    }

    /// One window of `set`, as the Postgres read gives it.
    fn read(
        &self,
        set: WindowedSet,
        before: Option<DateTime<Utc>>,
        newer_limit: Option<usize>,
        limit: usize,
    ) -> Result<SetWindowRead, Report> {
        if self.failing_reads {
            return Err(rootcause::report!(
                "canceling statement due to statement timeout"
            ));
        }
        if self.index_missing {
            return Ok(SetWindowRead::IndexMissing);
        }
        let before_millis = before.map(|before| before.timestamp_millis());
        let latest = self.latest();
        let mut threads: Vec<SetThread> = self
            .own_in(set)
            .into_iter()
            .map(|thread_id| SetThread {
                thread_id,
                latest_at: DateTime::from_timestamp_millis(
                    latest.get(&thread_id.as_u128()).copied().unwrap_or(0),
                )
                .unwrap(),
            })
            .collect();
        threads.sort_by(|a, b| {
            b.latest_at
                .cmp(&a.latest_at)
                .then(b.thread_id.cmp(&a.thread_id))
        });
        let is_newer = |thread: &SetThread| {
            before_millis.is_some_and(|before| thread.latest_at.timestamp_millis() >= before)
        };
        let (undated, newer) = match newer_limit {
            None => (Vec::new(), Vec::new()),
            Some(newer_limit) => {
                let with_undated: HashSet<Uuid> = self
                    .messages
                    .iter()
                    .filter(|message| message.saved_millis.is_some())
                    .map(|message| Uuid::from_u128(message.thread))
                    .collect();
                let undated: Vec<Uuid> = threads
                    .iter()
                    .map(|thread| thread.thread_id)
                    .filter(|thread| with_undated.contains(thread))
                    .collect();
                let newer: Vec<Uuid> = threads
                    .iter()
                    .filter(|thread| is_newer(thread))
                    .map(|thread| thread.thread_id)
                    .collect();
                if undated.len() + newer.len() > newer_limit {
                    return Ok(SetWindowRead::TooManyNewer);
                }
                (undated, newer)
            }
        };
        let window = threads
            .into_iter()
            .filter(|thread| !is_newer(thread))
            .take(limit)
            .collect();
        Ok(SetWindowRead::Threads {
            undated,
            newer,
            window,
        })
    }

    fn chat_page(&self, from: &SearchCursorOption, page_size: usize) -> SourcePage {
        let after = match from {
            SearchCursorOption::Done => return SourcePage::done(),
            SearchCursorOption::NotDone(None) => None,
            SearchCursorOption::NotDone(Some(cursor)) => {
                let (id, at) = cursor.as_updated_at().expect("names page by time");
                Some((Reverse(at.timestamp_millis()), Reverse(id.to_string())))
            }
        };
        let mut names: Vec<_> = self
            .chat_names
            .iter()
            .map(|(entity, millis)| {
                let hit = hit_of(*entity, *millis, SearchEntityType::Chats);
                ((Reverse(*millis), Reverse(hit.entity_id.to_string())), hit)
            })
            .filter(|(key, _)| after.as_ref().is_none_or(|after| key > after))
            .collect();
        names.sort_by(|(a, _), (b, _)| a.cmp(b));
        let more = names.len() > page_size;
        names.truncate(page_size);
        let next = match names.last() {
            Some((_, last)) if more => cursor_on(last),
            _ => SearchCursorOption::Done,
        };
        SourcePage {
            hits: names.into_iter().map(|(_, hit)| hit).collect(),
            next,
        }
    }

    fn set_search(&self, set: WindowedSet) -> SetWindowSearch {
        SetWindowSearch {
            set,
            link_ids: vec![Uuid::from_u128(OWN_LINK)],
            shared_in_set: self.shared_in(set),
        }
    }

    /// Today's read of the set: every thread of it as the allowlist.
    fn search_whole_set(
        &self,
        set: WindowedSet,
        args: &UnifiedSearchArgs,
    ) -> (Vec<SearchHit>, SearchCursorOption) {
        match narrowed_to(args, &self.own_in(set), &self.shared_in(set)) {
            Some(args) => self.search(&args),
            None => (Vec::new(), SearchCursorOption::Done),
        }
    }
}

/// What a client sees paging through every page: each hit by its entity and
/// message, page after page, and how each windowed page read its mail.
struct Paged {
    hits: Vec<(u128, Option<u128>)>,
    pages: Vec<usize>,
    rounds: Vec<SetWindowRounds>,
    /// The threads each windowed search named, shared ones included.
    allowlists: Vec<usize>,
    /// Pages whose content ended at a window's bound.
    bounded: usize,
}

fn indices(documents: bool) -> HashSet<OpenSearchEntityType> {
    let mut indices = HashSet::from([OpenSearchEntityType::Emails]);
    if documents {
        indices.insert(OpenSearchEntityType::Documents);
    }
    indices
}

fn page_through(
    world: &World,
    set: WindowedSet,
    page_size: u32,
    before_millis: Option<i64>,
    windowed: bool,
) -> Paged {
    let mut paged = Paged {
        hits: Vec::new(),
        pages: Vec::new(),
        rounds: Vec::new(),
        allowlists: Vec::new(),
        bounded: 0,
    };
    let allowlists = RefCell::new(Vec::new());
    let set_search = world.set_search(set);
    let mut content_from = SearchCursorOption::default();
    let mut chat_from = SearchCursorOption::default();
    let total = world.messages.len() + world.documents.len() + world.chat_names.len();
    for _ in 0..4 * total + 4 {
        let mut args = UnifiedSearchArgs {
            page_size,
            cursor: content_from.clone(),
            search_indices: indices(!world.documents.is_empty()),
            ..UnifiedSearchArgs::default()
        };
        args.email_search_args.sent_before_millis = before_millis;
        let content = if content_from.is_done() {
            ContentHits::unbounded(Vec::new(), SearchCursorOption::Done)
        } else if windowed {
            let (read, rounds) = futures::executor::block_on(read_set_windowed(
                args,
                &set_search,
                |args: UnifiedSearchArgs| {
                    allowlists
                        .borrow_mut()
                        .push(args.email_search_args.thread_ids.len());
                    ready(Ok::<_, ()>(world.search(&args)))
                },
                |before, newer_limit, limit| ready(world.read(set, before, newer_limit, limit)),
            ))
            .expect("the fake index never fails");
            paged.rounds.push(rounds);
            match read {
                SetWindowed::Read(content) => {
                    paged.bounded += usize::from(content.bound.is_some());
                    content
                }
                SetWindowed::FallBack(args) => {
                    let (hits, cursor) = world.search_whole_set(set, &args);
                    ContentHits::unbounded(hits, cursor)
                }
            }
        } else {
            let (hits, cursor) = world.search_whole_set(set, &args);
            ContentHits::unbounded(hits, cursor)
        };
        let read_from = PageCursors {
            chat_name: chat_from.clone(),
            content: content_from.clone(),
            ..PageCursors::default()
        };
        let pages = SourcePages {
            chat_names: world.chat_page(&chat_from, page_size as usize),
            channel_names: SourcePage::done(),
            content,
            crm_companies: SourcePage::done(),
        };
        let bound = pages.content.bound;
        let (hits, next) = merge_unified_page(pages, &read_from, page_size, None, None);
        if let Some(bound) = bound {
            assert!(
                hits.iter()
                    .all(|hit| hit_millis(hit) > bound.timestamp_millis()),
                "a page bounded by a window holds nothing at or past it"
            );
        }
        paged.pages.push(hits.len());
        paged.hits.extend(
            hits.iter()
                .map(|hit| (hit.entity_id.as_u128(), hit.hit_id().map(|id| id.as_u128()))),
        );
        let Some(next) = next else {
            paged.allowlists = allowlists.into_inner();
            return paged;
        };
        let next = SearchCursor::decode(&next).expect("a cursor the merge encoded");
        content_from = next.content_cursor;
        chat_from = next.chat_name_cursor;
    }
    panic!("the pages never ended");
}

/// Every hit of the set's search, newest first: the order a client must see.
fn expected(
    world: &World,
    set: WindowedSet,
    before_millis: Option<i64>,
) -> Vec<(u128, Option<u128>)> {
    let mut all: Vec<(i64, (u128, Option<u128>))> = world
        .messages
        .iter()
        .filter(|message| message.indexed && world.thread(message.thread).in_set(set))
        .filter(|message| before_millis.is_none_or(|before| message.millis < before))
        .map(|message| (message.millis, (message.thread, Some(message.id))))
        .chain(
            world
                .documents
                .iter()
                .chain(&world.chat_names)
                .map(|(entity, millis)| (*millis, (*entity, None))),
        )
        .collect();
    all.sort_by_key(|(millis, _)| Reverse(*millis));
    all.into_iter().map(|(_, hit)| hit).collect()
}

/// Paging windowed shows every hit of today's whole-set search once, and
/// never an empty page before the end. With content alone both show it
/// newest first; beside name searches each hit still comes back once.
fn check_same_hits_before(
    world: &World,
    set: WindowedSet,
    page_size: u32,
    before_millis: Option<i64>,
) -> Paged {
    let plain = page_through(world, set, page_size, before_millis, false);
    let windowed = page_through(world, set, page_size, before_millis, true);
    if world.chat_names.is_empty() {
        assert_eq!(
            plain.hits,
            expected(world, set, before_millis),
            "{set:?}: the whole-set pages, {page_size} a page"
        );
        assert_eq!(
            windowed.hits, plain.hits,
            "{set:?}: windowed pages drop or reorder nothing, {page_size} a page"
        );
    } else {
        let mut once = expected(world, set, before_millis);
        once.sort_unstable();
        for (paged, case) in [(&plain, "whole-set"), (&windowed, "windowed")] {
            let mut seen = paged.hits.clone();
            seen.sort_unstable();
            assert_eq!(
                seen, once,
                "{set:?}: {case} pages show every hit once, {page_size} a page"
            );
        }
    }
    let (last, before_last) = windowed.pages.split_last().expect("one page at least");
    assert!(
        before_last.iter().all(|&hits| hits > 0) || *last == 0,
        "{set:?}: no empty page before the end, {page_size} a page: {:?}",
        windowed.pages
    );
    assert!(
        windowed
            .allowlists
            .iter()
            .all(|&threads| threads <= MAX_THREAD_SET_ALLOWLIST + world.shared_in(set).len()),
        "{set:?}: {:?}",
        windowed.allowlists
    );
    windowed
}

fn check_same_hits(world: &World, set: WindowedSet, page_size: u32) -> Paged {
    check_same_hits_before(world, set, page_size, None)
}

/// A count of the set's own threads around one first window of `page_size`.
fn thread_counts(page_size: u32) -> [usize; 4] {
    let window = first_set_window(page_size);
    [window - 1, window, window + 1, 3 * window + 7]
}

/// A world whose set holds about `threads` own threads.
fn world_with_threads(set: WindowedSet, threads: usize, shape: impl Fn(Shape) -> Shape) -> World {
    let mut messages = threads;
    loop {
        let world = shape(Shape::new(messages)).build();
        if world.own_in(set).len() >= threads {
            return world;
        }
        messages += 1;
    }
}

#[test]
fn a_first_window_reads_two_threads_a_hit_within_bounds_and_each_next_four_times_more() {
    assert_eq!(first_set_window(10), MIN_SET_WINDOW);
    assert_eq!(first_set_window(51), 102);
    assert_eq!(first_set_window(1_000), MAX_FIRST_SET_WINDOW);
    assert_eq!(next_set_window(102), 408);
    assert_eq!(next_set_window(408), MAX_SET_WINDOW);
    assert_eq!(next_set_window(MAX_SET_WINDOW), MAX_SET_WINDOW);
}

/// A thread whose newest message is at 10:00 and an older one at 08:00, with
/// more threads than a window between them: the 08:00 hit lies below later
/// pages' cursors while its thread is newer than all of them.
#[test]
fn a_threads_older_hit_below_a_later_pages_cursor_still_comes_back() {
    const HOUR: i64 = 3_600_000;
    for set in WindowedSet::ALL {
        for page_size in [3, 10, 24] {
            let mut builder = Builder::new();
            let long = builder.thread(true, true, false);
            builder.message_at(long, 10 * HOUR, true);
            let between = 3 * first_set_window(page_size);
            let step = 2 * HOUR / i64::try_from(between + 1).unwrap();
            for n in 1..=between {
                let thread = builder.thread(true, true, false);
                builder.message_at(thread, 10 * HOUR - step * i64::try_from(n).unwrap(), true);
            }
            builder.message_at(long, 8 * HOUR, true);
            let older = builder.thread(true, true, false);
            builder.message_at(older, 7 * HOUR, true);
            let world = builder.world;
            let at_eight = world
                .messages
                .iter()
                .find(|message| message.millis == 8 * HOUR)
                .map(|message| (message.thread, Some(message.id)))
                .unwrap();

            let paged = check_same_hits(&world, set, page_size);

            assert!(
                paged.hits.contains(&at_eight),
                "{set:?}, {page_size} a page: the 08:00 hit came back"
            );
            assert!(
                paged
                    .rounds
                    .iter()
                    .filter(|rounds| rounds.path == SetWindowPath::Windowed)
                    .count()
                    > 1,
                "{set:?}, {page_size} a page: windowed past the first page: {:?}",
                paged.rounds
            );
        }
    }
}

/// A draft without a date is timed by when the index last wrote it, newer
/// than any message of its thread: a Sent thread replied to long ago whose
/// draft was indexed again today has its draft hit at the top of the first
/// page, and one indexed again between other threads comes back between
/// them, while a draft in a thread outside the set stays out.
#[test]
fn a_draft_without_a_date_comes_back_where_the_index_times_it() {
    for set in WindowedSet::ALL {
        for page_size in [3, 10, 25] {
            let mut builder = Builder::new();
            let today = builder.millis + 1_000;
            let mut threads = Vec::new();
            for _ in 0..300 {
                let thread = builder.thread(true, true, false);
                builder.message(thread, true);
                threads.push(thread);
            }
            let replied = builder.thread(true, true, false);
            let sent_at = builder.older();
            builder.message_at(replied, sent_at, true);
            let top = builder.undated_draft(replied, sent_at + 1, today);
            let middle_thread = builder.thread(true, true, false);
            let middle_sent = builder.older();
            builder.message_at(middle_thread, middle_sent, true);
            let between = builder.world.messages[150].millis - 3;
            let middle = builder.undated_draft(middle_thread, middle_sent + 1, between);
            let outside = builder.thread(false, false, false);
            builder.message(outside, true);
            let outside_draft = builder.undated_draft(outside, builder.millis + 1, today + 1);
            let world = builder.world;

            let paged = check_same_hits(&world, set, page_size);

            assert_eq!(
                paged.hits.first(),
                Some(&(replied, Some(top))),
                "{set:?}, {page_size} a page: the draft indexed today leads"
            );
            assert!(
                paged.hits.contains(&(middle_thread, Some(middle))),
                "{set:?}, {page_size} a page: the draft indexed between threads came back"
            );
            assert!(
                !paged.hits.contains(&(outside, Some(outside_draft))),
                "{set:?}, {page_size} a page: a draft outside the set stays out"
            );
            assert!(
                paged
                    .rounds
                    .iter()
                    .all(|rounds| rounds.path == SetWindowPath::Windowed),
                "{set:?}, {page_size} a page: every page windowed: {:?}",
                paged.rounds
            );
        }
    }
}

#[test]
fn a_set_with_fewer_threads_than_a_window_is_searched_whole() {
    for set in WindowedSet::ALL {
        for page_size in [3, 10, 24] {
            let world = world_with_threads(set, first_set_window(page_size) - 1, |shape| {
                shape.mail_alone()
            });
            let paged = check_same_hits(&world, set, page_size);
            let first = paged.rounds.first().expect("a first page");
            assert_eq!(
                (first.path, first.rounds, first.window_filled),
                (SetWindowPath::Windowed, 1, Some(false)),
                "{set:?}, {page_size} a page"
            );
            assert_eq!(paged.bounded, 0, "{set:?}: nothing to bound");
        }
    }
}

#[test]
fn a_set_around_one_window_drops_nothing() {
    for set in WindowedSet::ALL {
        for page_size in [3, 10, 24, 30] {
            for threads in thread_counts(page_size) {
                let world = world_with_threads(set, threads, |shape| shape);
                let paged = check_same_hits(&world, set, page_size);
                assert_eq!(
                    paged.rounds.first().map(|rounds| rounds.path),
                    Some(SetWindowPath::Windowed),
                    "{set:?}, {threads} threads, {page_size} a page"
                );
            }
        }
    }
}

#[test]
fn a_busy_set_pages_window_after_window_beside_documents_and_names() {
    for set in WindowedSet::ALL {
        for page_size in [1, 3, 10, 24] {
            for indexed_every in [1, 3, 10, 25, 100] {
                for threads in thread_counts(page_size) {
                    for (names, alone) in [(false, false), (true, false), (false, true)] {
                        let world = world_with_threads(set, threads, |shape| {
                            let shape = shape.indexed_every(indexed_every);
                            let shape = if names { shape.with_names() } else { shape };
                            if alone { shape.mail_alone() } else { shape }
                        });
                        check_same_hits(&world, set, page_size);
                    }
                }
            }
        }
    }
}

#[test]
fn a_page_that_reaches_its_window_ends_there_and_the_next_starts_at_it() {
    for set in WindowedSet::ALL {
        for page_size in [3, 10, 24] {
            let mut bounded = 0;
            let mut later_rounds = false;
            for indexed_every in [10, 40, 100, 200] {
                for names in [false, true] {
                    // Documents beside the mail would fill each page first.
                    let shape = Shape::new(4_000).indexed_every(indexed_every).mail_alone();
                    let world = if names { shape.with_names() } else { shape }.build();
                    let paged = check_same_hits(&world, set, page_size);
                    bounded += paged.bounded;
                    later_rounds |= paged.rounds.iter().any(|rounds| rounds.rounds > 1);
                }
            }
            assert!(
                bounded > 0,
                "{set:?}: a page reached its window, {page_size} a page"
            );
            assert!(
                later_rounds,
                "{set:?}: a request read a later window, {page_size} a page"
            );
        }
    }
}

#[test]
fn before_starts_the_first_window_below_it_and_drops_nothing() {
    for set in WindowedSet::ALL {
        for page_size in [3, 10] {
            for indexed_every in [1, 10] {
                let world = Shape::new(6 * first_set_window(page_size))
                    .indexed_every(indexed_every)
                    .build();
                let newest = world.messages.first().unwrap().millis;
                let oldest = world.messages.last().unwrap().millis;
                for before in [newest + 1, (newest + oldest) / 2, oldest + 30] {
                    check_same_hits_before(&world, set, page_size, Some(before));
                }
            }
        }
    }
}

#[test]
fn windows_without_a_hit_read_on_as_before() {
    for set in WindowedSet::ALL {
        for page_size in [3, 10] {
            let mut world = Shape::new(4_000)
                .indexed_every(2_000)
                .first_indexed(3_500)
                .mail_alone()
                .build();
            // A shared thread is searched beside every window, whatever its
            // time, and documents are hits of their own.
            for thread in &mut world.threads {
                thread.shared = false;
            }
            world.documents.clear();
            let paged = check_same_hits(&world, set, page_size);
            assert!(
                paged
                    .rounds
                    .iter()
                    .any(|rounds| rounds.path == SetWindowPath::SparseWindows),
                "{set:?}, {page_size} a page: {:?}",
                paged.rounds
            );
        }
    }
}

#[test]
fn a_window_whose_threads_share_one_millisecond_is_searched_as_before() {
    for set in WindowedSet::ALL {
        let mut builder = Builder::new();
        builder.document();
        let millis = builder.older();
        for _ in 0..MIN_SET_WINDOW + 5 {
            let thread = builder.thread(true, true, false);
            builder.message_at(thread, millis, true);
        }
        builder.document();
        let world = builder.world;
        let paged = check_same_hits(&world, set, 10);
        assert_eq!(
            paged
                .rounds
                .first()
                .map(|rounds| (rounds.path, rounds.window_filled)),
            Some((SetWindowPath::TiedWindow, Some(false))),
            "{set:?}"
        );
    }
}

#[test]
fn a_missing_index_or_a_failed_read_is_searched_as_before() {
    for set in WindowedSet::ALL {
        for (index_missing, failing_reads, path) in [
            (true, false, SetWindowPath::IndexMissing),
            (false, true, SetWindowPath::ReadFailed),
        ] {
            let mut world = Shape::new(300).with_names().build();
            world.index_missing = index_missing;
            world.failing_reads = failing_reads;
            let paged = check_same_hits(&world, set, 10);
            assert!(paged.allowlists.is_empty(), "{path:?}: nothing windowed");
            assert!(
                paged
                    .rounds
                    .iter()
                    .all(|rounds| rounds.path == path && rounds.window_filled.is_none()),
                "{set:?} {path:?}: {:?}",
                paged.rounds
            );
        }
    }
}

#[test]
fn a_set_without_threads_searches_the_rest_without_mail() {
    for set in WindowedSet::ALL {
        let mut builder = Builder::new();
        for _ in 0..30 {
            builder.document();
        }
        let neither = builder.thread(false, false, false);
        builder.message(neither, true);
        let world = builder.world;
        let paged = check_same_hits(&world, set, 10);
        assert_eq!(paged.hits.len(), 30, "{set:?}: every document");

        let args = UnifiedSearchArgs {
            page_size: 10,
            search_indices: indices(false),
            ..UnifiedSearchArgs::default()
        };
        let searches = RefCell::new(0);
        let (read, _) = futures::executor::block_on(read_set_windowed(
            args,
            &world.set_search(set),
            |args: UnifiedSearchArgs| {
                *searches.borrow_mut() += 1;
                ready(Ok::<_, ()>(world.search(&args)))
            },
            |before, newer_limit, limit| ready(world.read(set, before, newer_limit, limit)),
        ))
        .expect("the fake index never fails");
        let SetWindowed::Read(content) = read else {
            panic!("{set:?}: an empty set is read, not fallen back on");
        };
        assert!(
            content.hits.is_empty() && content.cursor.is_done(),
            "{set:?}"
        );
        assert_eq!(
            *searches.borrow(),
            0,
            "{set:?}: mail alone searches nothing"
        );
    }
}

/// Reads one page of `set` with `read` in place of Postgres, the index
/// returning nothing, and what each read was asked.
type ReadOnce = (
    SetWindowed,
    SetWindowRounds,
    Vec<(Option<usize>, usize)>,
    Vec<usize>,
);

fn read_once(
    args: UnifiedSearchArgs,
    read: impl Fn(Option<DateTime<Utc>>, Option<usize>, usize) -> SetWindowRead,
) -> ReadOnce {
    read_once_in(1, args, read)
}

/// [`read_once`] over `inboxes` inboxes.
fn read_once_in(
    inboxes: u128,
    args: UnifiedSearchArgs,
    read: impl Fn(Option<DateTime<Utc>>, Option<usize>, usize) -> SetWindowRead,
) -> ReadOnce {
    let asked = RefCell::new(Vec::new());
    let searched = RefCell::new(Vec::new());
    let set = SetWindowSearch {
        set: WindowedSet::Sent,
        link_ids: (0..inboxes)
            .map(|n| Uuid::from_u128(OWN_LINK + n))
            .collect(),
        shared_in_set: Vec::new(),
    };
    let (windowed, rounds) = futures::executor::block_on(read_set_windowed(
        args,
        &set,
        |args: UnifiedSearchArgs| {
            searched
                .borrow_mut()
                .push(args.email_search_args.thread_ids.len());
            ready(Ok::<_, ()>((Vec::new(), SearchCursorOption::Done)))
        },
        |before, newer_limit, limit| {
            asked.borrow_mut().push((newer_limit, limit));
            ready(Ok(read(before, newer_limit, limit)))
        },
    ))
    .expect("the fake index never fails");
    (windowed, rounds, asked.into_inner(), searched.into_inner())
}

fn threads_from(first: u128, count: usize, newest_millis: i64) -> Vec<SetThread> {
    (0..count)
        .map(|n| SetThread {
            thread_id: Uuid::from_u128(first + n as u128),
            latest_at: DateTime::from_timestamp_millis(newest_millis - 10 * n as i64).unwrap(),
        })
        .collect()
}

#[test]
fn too_many_threads_newer_than_the_cursor_are_checked_as_before() {
    let args = UnifiedSearchArgs {
        page_size: 51,
        cursor: SearchCursorOption::NotDone(Some(bound_cursor(
            DateTime::from_timestamp_millis(1_000_000).unwrap(),
        ))),
        search_indices: indices(false),
        ..UnifiedSearchArgs::default()
    };
    let (windowed, rounds, asked, searched) =
        read_once(args, |_, _, _| SetWindowRead::TooManyNewer);
    assert!(matches!(windowed, SetWindowed::FallBack(_)));
    assert_eq!(rounds.path, SetWindowPath::OverCap);
    assert_eq!(
        asked,
        vec![(Some(MAX_THREAD_SET_ALLOWLIST), 102)],
        "the threads every page searches fit one allowlist"
    );
    assert!(searched.is_empty());
}

#[test]
fn no_window_searches_past_the_allowlist_cap() {
    let args = UnifiedSearchArgs {
        page_size: 51,
        search_indices: indices(false),
        ..UnifiedSearchArgs::default()
    };
    let (windowed, rounds, asked, searched) = read_once(args, |before, newer_limit, limit| {
        let newest = before.map_or(9_000_000, |before| before.timestamp_millis() - 1);
        SetWindowRead::Threads {
            undated: Vec::new(),
            newer: if newer_limit.is_some() {
                (0..9_000).map(|n| Uuid::from_u128(1_000_000 + n)).collect()
            } else {
                Vec::new()
            },
            window: threads_from(newest as u128, limit, newest),
        }
    });
    assert_eq!(
        asked,
        vec![(Some(MAX_THREAD_SET_ALLOWLIST), 102), (None, 408)]
    );
    assert_eq!(
        searched,
        vec![9_102, 9_510],
        "the next window would pass the cap"
    );
    assert_eq!(rounds.rounds, 2);
    assert!(
        matches!(windowed, SetWindowed::FallBack(_)) && rounds.path == SetWindowPath::SparseWindows,
        "the windows held no hit, so the page reads on as before: {rounds:?}"
    );
}

/// A set just under the cap, paged deep: the threads newer than the cursor
/// and the first window together pass one allowlist, so the window is cut
/// to what is left and the page ends at its last thread, rather than each
/// page being checked hit by hit.
#[test]
fn a_first_window_past_the_cap_is_cut_to_fit() {
    let args = UnifiedSearchArgs {
        page_size: 51,
        cursor: SearchCursorOption::NotDone(Some(bound_cursor(
            DateTime::from_timestamp_millis(9_000_000).unwrap(),
        ))),
        search_indices: indices(false),
        ..UnifiedSearchArgs::default()
    };
    let (windowed, rounds, asked, searched) =
        read_once(args, |_, newer_limit, limit| SetWindowRead::Threads {
            undated: Vec::new(),
            newer: if newer_limit.is_some() {
                (0..9_980).map(|n| Uuid::from_u128(1_000_000 + n)).collect()
            } else {
                Vec::new()
            },
            window: threads_from(1, limit, 8_000_000),
        });
    assert_eq!(asked, vec![(Some(MAX_THREAD_SET_ALLOWLIST), 102)]);
    assert_eq!(
        searched,
        vec![MAX_THREAD_SET_ALLOWLIST],
        "20 of the window's 102 threads fit"
    );
    assert_eq!(
        (rounds.window_threads, rounds.window_filled),
        (MAX_THREAD_SET_ALLOWLIST, Some(true))
    );
    assert!(
        matches!(windowed, SetWindowed::FallBack(_)) && rounds.path == SetWindowPath::SparseWindows,
        "no room for a second window, and the first held no hit: {rounds:?}"
    );

    let (windowed, rounds, _, searched) = read_once(
        UnifiedSearchArgs {
            page_size: 51,
            search_indices: indices(false),
            ..UnifiedSearchArgs::default()
        },
        |_, _, limit| SetWindowRead::Threads {
            undated: Vec::new(),
            newer: (0..MAX_THREAD_SET_ALLOWLIST as u128)
                .map(|n| Uuid::from_u128(1_000_000 + n))
                .collect(),
            window: threads_from(1, limit, 8_000_000),
        },
    );
    assert!(matches!(windowed, SetWindowed::FallBack(_)));
    assert_eq!(
        rounds.path,
        SetWindowPath::OverCap,
        "a full allowlist of newer threads leaves no room for a window"
    );
    assert!(searched.is_empty());
}

/// The threads holding a draft without a date are read beside the first
/// window and searched by every window after it, once each.
#[test]
fn threads_with_an_undated_draft_are_searched_by_every_window() {
    let args = UnifiedSearchArgs {
        page_size: 51,
        search_indices: indices(false),
        ..UnifiedSearchArgs::default()
    };
    let (_, rounds, asked, searched) = read_once(args, |before, newer_limit, limit| {
        let newest = before.map_or(9_000_000, |before| before.timestamp_millis() - 1);
        let window = threads_from(newest as u128, limit, newest);
        SetWindowRead::Threads {
            undated: if newer_limit.is_some() {
                (0..5)
                    .map(|n| Uuid::from_u128(2_000_000 + n))
                    .chain([window[0].thread_id])
                    .collect()
            } else {
                Vec::new()
            },
            newer: Vec::new(),
            window,
        }
    });
    assert_eq!(
        asked,
        vec![
            (Some(MAX_THREAD_SET_ALLOWLIST), 102),
            (None, 408),
            (None, 1_000)
        ],
        "the undated threads are read once"
    );
    assert_eq!(
        searched,
        vec![5 + 102, 5 + 102 + 408, 5 + 102 + 408 + 1_000],
        "and searched by every window, the one also in a window once"
    );
    assert_eq!(rounds.rounds, 3);
}

/// Each inbox reads a window's size, so with many inboxes the windows
/// shrink to what is left of one allowlist's worth of index entries.
#[test]
fn the_windows_of_a_request_read_one_allowlist_across_the_inboxes() {
    let full_windows = |before: Option<DateTime<Utc>>, _: Option<usize>, limit: usize| {
        let newest = before.map_or(9_000_000, |before| before.timestamp_millis() - 1);
        SetWindowRead::Threads {
            undated: Vec::new(),
            newer: Vec::new(),
            window: threads_from(newest as u128, limit, newest),
        }
    };
    let page = |page_size| UnifiedSearchArgs {
        page_size,
        search_indices: indices(false),
        ..UnifiedSearchArgs::default()
    };
    let sizes =
        |read: ReadOnce| -> Vec<usize> { read.2.into_iter().map(|(_, size)| size).collect() };

    assert_eq!(
        sizes(read_once_in(1, page(20), full_windows)),
        [50, 200, 800]
    );
    assert_eq!(
        sizes(read_once_in(14, page(20), full_windows)),
        [50, 200, 464],
        "14 × 714 entries"
    );
    let (_, rounds, asked, _) = read_once_in(300, page(20), full_windows);
    assert_eq!(asked, [(Some(MAX_THREAD_SET_ALLOWLIST), 33)]);
    assert_eq!(rounds.rounds, 1, "300 inboxes leave no room past the first");
}

#[test]
fn a_cursor_that_does_not_page_by_time_is_searched_as_before() {
    let args = UnifiedSearchArgs {
        page_size: 10,
        cursor: SearchCursorOption::NotDone(Some(SearchMethodCursor::Thread {
            thread_id: Uuid::from_u128(5),
            message_id: Uuid::from_u128(6),
        })),
        search_indices: indices(false),
        ..UnifiedSearchArgs::default()
    };
    let (windowed, rounds, asked, _) = read_once(args, |_, _, _| unreachable!("no window is read"));
    assert!(matches!(windowed, SetWindowed::FallBack(_)));
    assert_eq!(
        (rounds.path, rounds.window_filled),
        (SetWindowPath::NotByTime, None)
    );
    assert!(asked.is_empty());
}

#[test]
fn every_path_has_a_name_the_span_records() {
    let names: Vec<&str> = [
        SetWindowPath::Windowed,
        SetWindowPath::IndexMissing,
        SetWindowPath::OverCap,
        SetWindowPath::TiedWindow,
        SetWindowPath::NotByTime,
        SetWindowPath::ReadFailed,
        SetWindowPath::SparseWindows,
    ]
    .into_iter()
    .map(<&'static str>::from)
    .collect();
    assert_eq!(
        names,
        [
            "windowed",
            "index_missing",
            "over_cap",
            "tied_window",
            "not_by_time",
            "read_failed",
            "sparse_windows"
        ]
    );
}
