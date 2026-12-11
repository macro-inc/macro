use super::*;
use std::cell::RefCell;
use std::cmp::Reverse;
use std::collections::HashSet;
use std::future::ready;

use item_filters::NotificationState;
use opensearch_types::OpenSearchEntityType;
use opensearch_types::SearchEntityType;
use opensearch_types::search::emails::{
    EmailLabelCondition, EmailSenderCondition, EmailTextCondition,
};
use opensearch_types::search::model::{Highlight, SearchGotoContent, SearchGotoEmail};
use search_cursor_types::SearchCursor;

use crate::email_search::ReceivedMessage;
use crate::unified_page::{PageCursors, SourcePage, SourcePages, merge_unified_page};

const SENDER: &str = "ana@example.com";

/// What a message is to the inboxes searched.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Mail {
    /// Received from the sender.
    Received,
    /// Sent from one of the inboxes as the sender, such as from an alias.
    Sent,
    /// A draft from the sender.
    Draft,
    /// From another sender whose address or name `from:` also matches.
    FromOther,
}

/// One result of the content index, and for mail what it is.
#[derive(Clone, Copy, Debug)]
struct Item {
    entity: u128,
    message: u128,
    millis: i64,
    mail: Option<Mail>,
    /// The index returns it. Mail it leaves out, as a condition the hit must
    /// not meet does, still counts toward a window in Postgres.
    indexed: bool,
    /// For mail without a sent time, when Postgres has it received: the index
    /// sorts it by `millis`, when it was indexed, and always matches it.
    stored_millis: Option<i64>,
}

impl Item {
    fn received_millis(&self) -> i64 {
        self.stored_millis.unwrap_or(self.millis)
    }
}

/// The content index, the sender's mail in Postgres, and chat names found by
/// name beside them.
#[derive(Default)]
struct World {
    items: Vec<Item>,
    chat_names: Vec<(u128, i64)>,
    own_inbox: bool,
    index_missing: bool,
}

/// Builds a world one result at a time, each older than the last, so no two
/// share a time unless asked to.
struct Builder {
    world: World,
    millis: i64,
    next_id: u128,
    names: bool,
    /// Every how many received messages the index returns one.
    indexed_every: usize,
    received: usize,
    /// Content and names older than all of the sender's mail.
    trailing: bool,
    /// Other results between the sender's messages.
    interleaved: bool,
    /// Every how many received messages one has no sent time, if any.
    undated_every: Option<usize>,
}

impl Builder {
    fn new() -> Self {
        Self {
            world: World::default(),
            millis: 1_000_000,
            next_id: 0x100,
            names: false,
            indexed_every: 1,
            received: 0,
            trailing: true,
            interleaved: true,
            undated_every: None,
        }
    }

    /// One received message in `every` has no sent time, so the index sorts
    /// it by when it was indexed: some well before Postgres has them
    /// received, some well after.
    fn undated_every(mut self, every: usize) -> Self {
        self.undated_every = Some(every);
        self
    }

    /// Nothing but the sender's received mail between the newest and oldest
    /// other results.
    fn sender_mail_alone(mut self) -> Self {
        self.interleaved = false;
        self
    }

    /// The index returns one received message in `every`.
    fn indexed_every(mut self, every: usize) -> Self {
        self.indexed_every = every;
        self
    }

    /// Nothing older than the sender's mail.
    fn sender_mail_oldest(mut self) -> Self {
        self.trailing = false;
        self
    }

    /// Chat names found by name beside the content.
    fn with_names(mut self) -> Self {
        self.names = true;
        self
    }

    fn id(&mut self) -> u128 {
        self.next_id += 1;
        self.next_id
    }

    fn older(&mut self) -> i64 {
        self.millis -= 7;
        self.millis
    }

    fn mail(&mut self, thread: u128, mail: Mail) -> &mut Self {
        let indexed = if mail == Mail::Received {
            self.received += 1;
            self.received.is_multiple_of(self.indexed_every)
        } else {
            true
        };
        let item = Item {
            entity: thread,
            message: self.id(),
            millis: self.older(),
            mail: Some(mail),
            indexed,
            stored_millis: None,
        };
        self.world.items.push(item);
        self
    }

    /// A message received from the sender in a thread of its own, or in
    /// `thread`.
    fn received(&mut self, thread: Option<u128>) -> u128 {
        let thread = thread.unwrap_or_else(|| self.id());
        self.mail(thread, Mail::Received);
        thread
    }

    fn other(&mut self) -> &mut Self {
        let item = Item {
            entity: self.id(),
            message: self.id(),
            millis: self.older(),
            mail: None,
            indexed: true,
            stored_millis: None,
        };
        self.world.items.push(item);
        self
    }

    fn chat_name(&mut self) -> &mut Self {
        if !self.names {
            return self;
        }
        let entity = self.id();
        let millis = self.older();
        self.world.chat_names.push((entity, millis));
        self
    }

    /// `count` messages from the sender, newest first, every third a reply in
    /// an earlier thread, so a window's threads hold older mail of the sender
    /// too; other content, chat names, mail of other senders, sent mail and a
    /// draft between them, and other content newer and older than all of it.
    fn sender_mail(mut self, count: usize) -> World {
        self.other().chat_name().other();
        let mut threads: Vec<u128> = Vec::new();
        for n in 0..count {
            let reply_to = (n % 3 == 2).then(|| threads[threads.len() - 2]);
            threads.push(self.received(reply_to));
            if self
                .undated_every
                .is_some_and(|every| n % every == every - 1)
                && let Some(item) = self.world.items.last_mut()
            {
                let shift = if n % 2 == 0 {
                    7 * 40 + 3
                } else {
                    -(7 * 90 + 3)
                };
                item.stored_millis = Some(item.millis);
                item.millis -= shift;
            }
            if !self.interleaved {
                continue;
            }
            match n % 11 {
                1 => {
                    self.other();
                }
                4 => {
                    self.chat_name();
                }
                6 => {
                    let thread = self.id();
                    self.mail(thread, Mail::FromOther);
                }
                8 if n % 2 == 0 => {
                    let thread = self.id();
                    self.mail(thread, Mail::Sent);
                }
                9 if n % 3 == 0 => {
                    let thread = self.id();
                    self.mail(thread, Mail::Draft);
                }
                _ => {}
            }
        }
        if self.trailing {
            self.other().chat_name().other();
        }
        self.world
    }
}

fn hit(item: &Item) -> SearchHit {
    let goto = item.mail.map(|mail| {
        SearchGotoContent::Emails(SearchGotoEmail {
            email_message_id: Uuid::from_u128(item.message),
            bcc: Vec::new(),
            cc: Vec::new(),
            link_id: Uuid::from_u128(1).to_string(),
            labels: Vec::new(),
            sent_at: None,
            sender: if mail == Mail::FromOther {
                "x.ana@example.com".to_string()
            } else {
                SENDER.to_string()
            },
            recipients: Vec::new(),
        })
    });
    SearchHit {
        entity_id: Uuid::from_u128(item.entity),
        entity_type: if item.mail.is_some() {
            SearchEntityType::Emails
        } else {
            SearchEntityType::Documents
        },
        score: None,
        highlight: Highlight::default(),
        goto,
        updated_at: DateTime::from_timestamp_millis(item.millis),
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
    /// The content index: the first page after `args.cursor` in the unified
    /// sort, the sender's own mail matching only in the narrowed threads.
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
        let narrowed: Option<HashSet<&str>> = args
            .email_search_args
            .narrowed_sender
            .as_ref()
            .map(|narrowed| narrowed.thread_ids.iter().map(String::as_str).collect());
        let mut hits: Vec<(ContentKey, SearchHit)> = self
            .items
            .iter()
            .filter(|item| item.indexed)
            .filter(|item| match (item.mail, &narrowed) {
                (Some(Mail::FromOther) | None, _) | (Some(_), None) => true,
                (Some(_), Some(_)) if item.stored_millis.is_some() => true,
                (Some(_), Some(threads)) => {
                    threads.contains(Uuid::from_u128(item.entity).to_string().as_str())
                }
            })
            .map(hit)
            .map(|hit| {
                (
                    content_key(millis_of(&hit), hit.entity_id, hit.hit_id()),
                    hit,
                )
            })
            .filter(|(key, _)| after.as_ref().is_none_or(|after| key > after))
            .collect();
        hits.sort_by(|(a, _), (b, _)| a.cmp(b));
        let page_size = args.page_size as usize;
        let more = hits.len() > page_size;
        hits.truncate(page_size);
        let cursor = match hits.last() {
            Some((_, last)) if more => cursor_on(last),
            _ => SearchCursorOption::Done,
        };
        (hits.into_iter().map(|(_, hit)| hit).collect(), cursor)
    }

    fn received(&self, before: Option<DateTime<Utc>>, limit: usize) -> ReceivedMail {
        if self.own_inbox {
            return ReceivedMail::OwnInbox;
        }
        if self.index_missing {
            return ReceivedMail::IndexMissing;
        }
        let mut messages: Vec<&Item> = self
            .items
            .iter()
            .filter(|item| item.mail == Some(Mail::Received))
            .filter(|item| {
                before.is_none_or(|before| item.received_millis() < before.timestamp_millis())
            })
            .collect();
        messages.sort_by_key(|item| Reverse(item.received_millis()));
        ReceivedMail::Messages(
            messages
                .into_iter()
                .take(limit)
                .map(|item| ReceivedMessage {
                    thread_id: Uuid::from_u128(item.entity),
                    received_at: DateTime::from_timestamp_millis(item.received_millis()).unwrap(),
                })
                .collect(),
        )
    }

    fn own_mail(
        &self,
        after: DateTime<Utc>,
        before: Option<DateTime<Utc>>,
        limit: usize,
    ) -> Option<Vec<Uuid>> {
        let threads: Vec<Uuid> = self
            .items
            .iter()
            .filter(|item| match item.mail {
                Some(Mail::Draft) => true,
                Some(Mail::Sent) => {
                    item.millis >= after.timestamp_millis()
                        && before.is_none_or(|before| item.millis < before.timestamp_millis())
                }
                _ => false,
            })
            .map(|item| Uuid::from_u128(item.entity))
            .collect();
        (threads.len() <= limit).then_some(threads)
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
                let hit = SearchHit {
                    entity_id: Uuid::from_u128(*entity),
                    entity_type: SearchEntityType::Chats,
                    score: None,
                    highlight: Highlight::default(),
                    goto: None,
                    updated_at: DateTime::from_timestamp_millis(*millis),
                };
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
}

fn millis_of(hit: &SearchHit) -> i64 {
    hit.updated_at.map_or(0, |at| at.timestamp_millis())
}

fn sender() -> SenderSearch {
    SenderSearch {
        condition_text: SENDER.to_string(),
        address: SENDER.to_string(),
        link_ids: vec![Uuid::from_u128(1)],
        inbox_link_ids: vec![Uuid::from_u128(1)],
        shared_thread_ids: Vec::new(),
    }
}

/// What a client sees paging through every page: each hit by its entity and
/// message, page after page, and how each narrowed page read its mail.
struct Paged {
    hits: Vec<(u128, Option<u128>)>,
    pages: Vec<usize>,
    rounds: Vec<SenderRounds>,
    allowlists: Vec<usize>,
    /// Pages whose content ended at a window's bound.
    bounded: usize,
}

fn page_through(world: &World, page_size: u32, narrowed: bool) -> Paged {
    let mut paged = Paged {
        hits: Vec::new(),
        pages: Vec::new(),
        rounds: Vec::new(),
        allowlists: Vec::new(),
        bounded: 0,
    };
    let allowlists = RefCell::new(Vec::new());
    let mut content_from = SearchCursorOption::default();
    let mut chat_from = SearchCursorOption::default();
    let total = world.items.len() + world.chat_names.len();
    for _ in 0..4 * total + 4 {
        let args = UnifiedSearchArgs {
            page_size,
            cursor: content_from.clone(),
            search_indices: HashSet::from([OpenSearchEntityType::Emails]),
            ..UnifiedSearchArgs::default()
        };
        let content = if content_from.is_done() {
            ContentHits::unbounded(Vec::new(), SearchCursorOption::Done)
        } else if narrowed {
            let (content, rounds) = futures::executor::block_on(read_sender_narrowed(
                args,
                &sender(),
                |args: UnifiedSearchArgs| {
                    if let Some(narrowed) = &args.email_search_args.narrowed_sender {
                        allowlists.borrow_mut().push(narrowed.thread_ids.len());
                    }
                    ready(Ok::<_, ()>(world.search(&args)))
                },
                |before, limit| ready(Ok(world.received(before, limit))),
                |after, before, limit| ready(Ok(world.own_mail(after, before, limit))),
            ))
            .expect("the fake index never fails");
            paged.rounds.push(rounds);
            paged.bounded += usize::from(content.bound.is_some());
            content
        } else {
            let (hits, cursor) = world.search(&args);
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
                    .all(|hit| millis_of(hit) > bound.timestamp_millis()),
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

/// Every hit in the world, newest first: the order a client must see.
fn expected(world: &World) -> Vec<(u128, Option<u128>)> {
    let mut all: Vec<(i64, (u128, Option<u128>))> = world
        .items
        .iter()
        .filter(|item| item.indexed)
        .map(|item| {
            let id = item.mail.map(|_| item.message);
            (item.millis, (item.entity, id))
        })
        .chain(
            world
                .chat_names
                .iter()
                .map(|(entity, millis)| (*millis, (*entity, None))),
        )
        .collect();
    all.sort_by_key(|(millis, _)| Reverse(*millis));
    all.into_iter().map(|(_, hit)| hit).collect()
}

/// Paging narrowed shows every hit of the unnarrowed search once, and never an
/// empty page before the end. With content alone both show it newest first.
///
/// Beside name searches neither does: a content page counts hits, several a
/// thread, so a name older than content not read yet can join a page ahead
/// of it, wherever a page ends. Then each hit still comes back once.
fn check_same_hits(world: &World, page_size: u32) -> Paged {
    let plain = page_through(world, page_size, false);
    let narrowed = page_through(world, page_size, true);
    if world.chat_names.is_empty() {
        assert_eq!(
            plain.hits,
            expected(world),
            "the unnarrowed pages, {page_size} a page"
        );
        assert_eq!(
            narrowed.hits, plain.hits,
            "narrowed pages drop or reorder nothing, {page_size} a page"
        );
    } else {
        let mut once = expected(world);
        once.sort_unstable();
        for (paged, case) in [(&plain, "unnarrowed"), (&narrowed, "narrowed")] {
            let mut seen = paged.hits.clone();
            seen.sort_unstable();
            assert_eq!(
                seen, once,
                "{case} pages show every hit once, {page_size} a page"
            );
        }
    }
    let (last, before_last) = narrowed.pages.split_last().expect("one page at least");
    assert!(
        before_last.iter().all(|&hits| hits > 0) || *last == 0,
        "no empty page before the end, {page_size} a page: {:?}",
        narrowed.pages
    );
    narrowed
}

#[test]
fn a_window_reads_two_messages_a_hit_within_bounds() {
    assert_eq!(sender_window(10), MIN_SENDER_WINDOW);
    assert_eq!(sender_window(24), MIN_SENDER_WINDOW);
    assert_eq!(sender_window(60), 120);
    assert_eq!(sender_window(1_000), MAX_SENDER_WINDOW);
}

#[test]
fn a_sender_with_fewer_messages_than_a_window_is_searched_as_before() {
    for page_size in [3, 10, 24] {
        let world = Builder::new().sender_mail(sender_window(page_size) - 1);
        let paged = check_same_hits(&world, page_size);
        assert!(paged.allowlists.is_empty(), "nothing narrowed");
        assert_eq!(
            paged
                .rounds
                .first()
                .map(|rounds| (rounds.path, rounds.window_filled)),
            Some((SenderPath::FewMessages, Some(false)))
        );
    }
}

#[test]
fn a_sender_with_exactly_a_window_of_messages_is_narrowed_and_drops_nothing() {
    for page_size in [3, 10, 24, 30] {
        let world = Builder::new().sender_mail(sender_window(page_size));
        let paged = check_same_hits(&world, page_size);
        let first = paged.rounds.first().expect("a first page");
        assert_eq!(
            (first.path, first.window_filled),
            (SenderPath::Narrowed, Some(true)),
            "{page_size} a page"
        );
        assert!(
            paged
                .allowlists
                .iter()
                .all(|&threads| threads <= sender_window(page_size) + MAX_SENDER_OWN_MAIL),
            "{:?}",
            paged.allowlists
        );
    }
}

#[test]
fn a_sender_with_one_message_past_a_window_drops_nothing() {
    for page_size in [3, 10, 24, 30] {
        let world = Builder::new().sender_mail(sender_window(page_size) + 1);
        let paged = check_same_hits(&world, page_size);
        assert_eq!(
            paged.rounds.first().map(|rounds| rounds.path),
            Some(SenderPath::Narrowed)
        );
    }
}

#[test]
fn a_busy_sender_pages_window_after_window_beside_newer_and_older_results() {
    for page_size in [1, 3, 10, 24, 30] {
        let world = Builder::new().sender_mail(3 * sender_window(page_size) + 7);
        let paged = check_same_hits(&world, page_size);
        let narrowed_pages = paged
            .rounds
            .iter()
            .filter(|rounds| rounds.path == SenderPath::Narrowed)
            .count();
        assert!(narrowed_pages > 1, "{page_size} a page: {:?}", paged.rounds);
    }
}

#[test]
fn chat_names_past_a_window_wait_for_the_page_that_reaches_them() {
    for page_size in [1, 3, 10, 24] {
        for count in [
            sender_window(page_size) - 1,
            sender_window(page_size),
            sender_window(page_size) + 1,
            3 * sender_window(page_size) + 7,
        ] {
            let world = Builder::new().with_names().sender_mail(count);
            check_same_hits(&world, page_size);
        }
    }
}

fn window_sizes(page_size: u32) -> [usize; 4] {
    let window = sender_window(page_size);
    [window - 1, window, window + 1, 3 * window + 7]
}

#[test]
fn a_page_that_reaches_its_window_ends_there_and_the_next_starts_at_it() {
    for page_size in [1, 3, 10, 24] {
        let mut bounded = 0;
        for indexed_every in [3, 10, 25, 100] {
            for count in window_sizes(page_size) {
                for (names, alone) in [(false, false), (true, false), (false, true), (true, true)] {
                    let mut builder = Builder::new().indexed_every(indexed_every);
                    if names {
                        builder = builder.with_names();
                    }
                    if alone {
                        builder = builder.sender_mail_alone();
                    }
                    let paged = check_same_hits(&builder.sender_mail(count), page_size);
                    bounded += paged.bounded;
                }
            }
        }
        // A page of one hit keeps it or reaches the window with none.
        assert!(
            page_size == 1 || bounded > 0,
            "a page reached its window, {page_size} a page"
        );
    }
}

#[test]
fn received_mail_without_a_sent_time_comes_back_where_the_index_sorts_it() {
    for page_size in [3, 10, 24] {
        for indexed_every in [1, 10] {
            for count in window_sizes(page_size) {
                let world = Builder::new()
                    .indexed_every(indexed_every)
                    .undated_every(5)
                    .sender_mail_alone()
                    .sender_mail(count);
                check_same_hits(&world, page_size);
            }
        }
    }
}

#[test]
fn a_sender_whose_mail_is_the_oldest_drops_nothing_once_its_threads_run_out() {
    for indexed_every in [1, 3, 10] {
        for page_size in [1, 3, 10, 24] {
            for count in window_sizes(page_size) {
                for alone in [false, true] {
                    let mut builder = Builder::new()
                        .indexed_every(indexed_every)
                        .sender_mail_oldest();
                    if alone {
                        builder = builder.sender_mail_alone();
                    }
                    check_same_hits(&builder.sender_mail(count), page_size);
                }
            }
        }
    }
}

#[test]
fn windows_without_a_hit_read_on_unnarrowed() {
    for page_size in [3, 10] {
        let world = Builder::new()
            .indexed_every(1_000)
            .sender_mail_alone()
            .sender_mail(5 * sender_window(page_size));
        let paged = check_same_hits(&world, page_size);
        assert!(
            paged
                .rounds
                .iter()
                .any(|rounds| rounds.path == SenderPath::SparseWindows),
            "{page_size} a page: {:?}",
            paged.rounds
        );
    }
}

#[test]
fn a_window_whose_messages_share_one_millisecond_is_searched_as_before() {
    let mut builder = Builder::new();
    builder.other();
    let millis = builder.older();
    for _ in 0..MIN_SENDER_WINDOW + 5 {
        let item = Item {
            entity: builder.id(),
            message: builder.id(),
            millis,
            mail: Some(Mail::Received),
            indexed: true,
            stored_millis: None,
        };
        builder.world.items.push(item);
    }
    builder.other();
    let world = builder.world;
    let paged = page_through(&world, 10, true);
    assert_eq!(paged.hits, page_through(&world, 10, false).hits);
    assert_eq!(
        paged
            .rounds
            .first()
            .map(|rounds| (rounds.path, rounds.window_filled)),
        Some((SenderPath::TiedWindow, Some(false)))
    );
}

#[test]
fn an_inbox_address_or_a_missing_index_is_searched_as_before() {
    for (own_inbox, index_missing, path) in [
        (true, false, SenderPath::OwnInbox),
        (false, true, SenderPath::IndexMissing),
    ] {
        let mut world = Builder::new().with_names().sender_mail(200);
        world.own_inbox = own_inbox;
        world.index_missing = index_missing;
        let paged = check_same_hits(&world, 10);
        assert_eq!(paged.hits, page_through(&world, 10, false).hits, "{path:?}");
        assert!(paged.allowlists.is_empty(), "{path:?}: nothing narrowed");
        assert!(
            paged
                .rounds
                .iter()
                .all(|rounds| rounds.path == path && rounds.window_filled.is_none()),
            "{path:?}: {:?}",
            paged.rounds
        );
    }
}

#[test]
fn too_much_sent_mail_in_a_window_is_searched_as_before() {
    let mut builder = Builder::new();
    for _ in 0..80 {
        builder.received(None);
    }
    for _ in 0..=MAX_SENDER_OWN_MAIL {
        let thread = builder.id();
        builder.mail(thread, Mail::Sent);
    }
    for _ in 0..80 {
        builder.received(None);
    }
    let world = builder.world;
    let paged = check_same_hits(&world, 10);
    assert!(
        paged
            .rounds
            .iter()
            .any(|rounds| rounds.path == SenderPath::OwnMailOverCap),
        "{:?}",
        paged.rounds
    );
}

#[test]
fn a_failed_window_read_searches_as_before() {
    let world = Builder::new().sender_mail(200);
    let args = UnifiedSearchArgs {
        page_size: 10,
        search_indices: HashSet::from([OpenSearchEntityType::Emails]),
        ..UnifiedSearchArgs::default()
    };
    let searched = RefCell::new(Vec::new());
    let (content, rounds) = futures::executor::block_on(read_sender_narrowed(
        args,
        &sender(),
        |args: UnifiedSearchArgs| {
            searched
                .borrow_mut()
                .push(args.email_search_args.narrowed_sender.is_some());
            ready(Ok::<_, ()>(world.search(&args)))
        },
        |_, _| ready(Err(rootcause::report!("the replica went away"))),
        |after, before, limit| ready(Ok(world.own_mail(after, before, limit))),
    ))
    .expect("the fake index never fails");
    assert_eq!(rounds.path, SenderPath::ReadFailed);
    assert_eq!(*searched.borrow(), vec![false], "one unnarrowed search");
    assert_eq!(content.hits.len(), 10);
    assert!(content.bound.is_none());
}

type ArgsChange = Box<dyn Fn(&mut UnifiedEmailSearchArgs)>;

fn email_args() -> UnifiedEmailSearchArgs {
    UnifiedEmailSearchArgs {
        inbox_link_ids: vec![
            Uuid::from_u128(1).to_string(),
            Uuid::from_u128(2).to_string(),
        ],
        text_conditions: vec![EmailTextCondition {
            fields: EmailTextFields::From,
            text: "Ana@Example.com".to_string(),
            exclude: false,
        }],
        ..UnifiedEmailSearchArgs::default()
    }
}

#[test]
fn a_search_of_one_senders_mail_alone_is_narrowed() {
    let searched = sender_search(&email_args(), &ThreadStates::default()).expect("narrowed");
    assert_eq!(searched.condition_text, "Ana@Example.com");
    assert_eq!(searched.address, "ana@example.com");
    assert_eq!(
        searched.link_ids,
        vec![Uuid::from_u128(1), Uuid::from_u128(2)]
    );
    assert_eq!(searched.inbox_link_ids, searched.link_ids);

    let mut args = email_args();
    args.text_conditions.push(EmailTextCondition {
        fields: EmailTextFields::Subject,
        text: "newsletter".to_string(),
        exclude: true,
    });
    args.label_conditions.push(EmailLabelCondition {
        labels: vec!["Promotions".to_string()],
        tag_option_ids: Vec::new(),
        exclude: true,
    });
    args.exclude_link_ids = vec![Uuid::from_u128(2).to_string()];
    args.thread_ids = vec![Uuid::from_u128(9).to_string()];
    let searched =
        sender_search(&args, &ThreadStates::default()).expect("what a hit must not meet");
    assert_eq!(
        searched.link_ids,
        vec![Uuid::from_u128(1)],
        "a disconnecting inbox"
    );
    assert_eq!(
        searched.inbox_link_ids,
        vec![Uuid::from_u128(1), Uuid::from_u128(2)],
        "its address is still the caller's own"
    );
    assert_eq!(
        searched.shared_thread_ids,
        vec![Uuid::from_u128(9).to_string()]
    );

    let mut args = email_args();
    args.link_ids = vec![Uuid::from_u128(2).to_string()];
    let searched = sender_search(&args, &ThreadStates::default()).expect("one inbox");
    assert_eq!(searched.link_ids, vec![Uuid::from_u128(2)]);
    assert_eq!(
        searched.inbox_link_ids.len(),
        2,
        "the other inbox's address is still own"
    );
}

#[test]
fn anything_else_narrowing_the_mail_keeps_the_search_as_it_was() {
    let unread = ThreadStates {
        is_read: Some(false),
        ..ThreadStates::default()
    };
    assert_eq!(
        sender_search(&email_args(), &unread),
        None,
        "a thread state"
    );
    let notified = ThreadStates {
        notification_states: vec![NotificationState::Done],
        ..ThreadStates::default()
    };
    assert_eq!(
        sender_search(&email_args(), &notified),
        None,
        "a notification state"
    );

    let cases: Vec<(&str, ArgsChange)> = vec![
        (
            "a term",
            Box::new(|args| args.terms = vec!["invoice".to_string()]),
        ),
        (
            "a name, not an address",
            Box::new(|args| args.text_conditions[0].text = "ana".to_string()),
        ),
        (
            "a domain",
            Box::new(|args| args.text_conditions[0].text = "@example.com".to_string()),
        ),
        (
            "a second sender",
            Box::new(|args| {
                let mut second = args.text_conditions[0].clone();
                second.text = "bea@example.com".to_string();
                args.text_conditions.push(second);
            }),
        ),
        (
            "a subject",
            Box::new(|args| {
                args.text_conditions.push(EmailTextCondition {
                    fields: EmailTextFields::Subject,
                    text: "invoice".to_string(),
                    exclude: false,
                })
            }),
        ),
        (
            "an excluded sender alone",
            Box::new(|args| args.text_conditions[0].exclude = true),
        ),
        (
            "from:me or senders joined by OR",
            Box::new(|args| {
                args.sender_condition = Some(EmailSenderCondition {
                    addresses: vec!["me@example.com".to_string()],
                    exclude: false,
                })
            }),
        ),
        (
            "a label",
            Box::new(|args| {
                args.label_conditions.push(EmailLabelCondition {
                    labels: vec!["Receipts".to_string()],
                    tag_option_ids: Vec::new(),
                    exclude: false,
                })
            }),
        ),
        (
            "a tag",
            Box::new(|args| args.tag_groups = vec![vec!["option".to_string()]]),
        ),
        ("a date", Box::new(|args| args.sent_after_millis = Some(1))),
        ("importance", Box::new(|args| args.importance = Some(true))),
        (
            "a set of threads",
            Box::new(|args| {
                args.ids_only = true;
                args.thread_ids = vec![Uuid::from_u128(9).to_string()];
            }),
        ),
        (
            "named threads",
            Box::new(|args| args.required_thread_ids = vec![Uuid::from_u128(9).to_string()]),
        ),
        (
            "no inbox left",
            Box::new(|args| args.exclude_link_ids = args.inbox_link_ids.clone()),
        ),
    ];
    for (case, change) in cases {
        let mut args = email_args();
        change(&mut args);
        assert_eq!(
            sender_search(&args, &ThreadStates::default()),
            None,
            "{case}"
        );
    }
}
