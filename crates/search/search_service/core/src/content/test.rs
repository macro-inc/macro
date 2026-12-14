use super::*;
use std::collections::HashSet;
use std::sync::Mutex;

use chrono::{DateTime, Utc};
use opensearch_types::SearchEntityType;
use opensearch_types::search::model::{Highlight, SearchGotoContent, SearchGotoEmail};
use uuid::Uuid;

use crate::email_search::{
    MAX_THREAD_SET_ALLOWLIST, ReceivedMail, SetThread, SetWindowRead, SharedThread, TagOption,
    ThreadSet,
};
use crate::set_windows::WindowedSet;

const OWN_LINK: Uuid = Uuid::from_u128(1);
const SHARED: Uuid = Uuid::from_u128(90);

fn thread(n: u128) -> Uuid {
    Uuid::from_u128(0x100 + n)
}

fn at(n: u128) -> DateTime<Utc> {
    DateTime::from_timestamp_millis(1_000_000 - 10 * i64::try_from(n).unwrap()).unwrap()
}

/// One message in each of threads 0 to 5 and in the shared thread, newest
/// first; threads 0 to 2 are in the set.
fn mail() -> Vec<SearchHit> {
    (0..6)
        .map(|n| (thread(n), at(n)))
        .chain([(SHARED, at(6))])
        .map(|(thread_id, sent)| SearchHit {
            entity_id: thread_id,
            entity_type: SearchEntityType::Emails,
            score: None,
            highlight: Highlight::default(),
            goto: Some(SearchGotoContent::Emails(SearchGotoEmail {
                email_message_id: Uuid::now_v7(),
                bcc: Vec::new(),
                cc: Vec::new(),
                link_id: OWN_LINK.to_string(),
                labels: Vec::new(),
                sent_at: None,
                sender: "ana@example.com".to_string(),
                recipients: Vec::new(),
            })),
            updated_at: Some(sent),
        })
        .collect()
}

fn in_set() -> Vec<Uuid> {
    (0..3).map(thread).collect()
}

/// The content index over [`mail`], remembering what each search asked.
#[derive(Default)]
struct Index {
    asked: Mutex<Vec<UnifiedSearchArgs>>,
}

impl ContentIndex for Index {
    type Error = ();

    async fn search_unified(
        &self,
        args: UnifiedSearchArgs,
    ) -> Result<(Vec<SearchHit>, SearchCursorOption), ()> {
        let email = &args.email_search_args;
        let hits = mail()
            .into_iter()
            .filter(|hit| !email.ids_only || email.thread_ids.contains(&hit.entity_id.to_string()))
            .filter(|_| args.search_indices.contains(&OpenSearchEntityType::Emails))
            .collect();
        self.asked.lock().unwrap().push(args);
        Ok((hits, SearchCursorOption::Done))
    }
}

impl Index {
    /// The threads each search named, or `None` for one that named none.
    fn allowlists(&self) -> Vec<Option<Vec<Uuid>>> {
        self.asked
            .lock()
            .unwrap()
            .iter()
            .map(|args| {
                let email = &args.email_search_args;
                email.ids_only.then(|| {
                    email
                        .thread_ids
                        .iter()
                        .map(|id| Uuid::parse_str(id).unwrap())
                        .collect()
                })
            })
            .collect()
    }
}

/// The caller's mailbox: what a window read gives (`None` fails), and the
/// set's threads in their inboxes (`None` fails, as a read past its
/// timeout does).
struct Mailbox {
    window: Option<SetWindowRead>,
    own: Option<Vec<Uuid>>,
    window_reads: Mutex<usize>,
    set_reads: Mutex<usize>,
    state_checks: Mutex<usize>,
}

impl Mailbox {
    fn new(window: Option<SetWindowRead>, own: Option<Vec<Uuid>>) -> EmailSearchService<Self> {
        EmailSearchService(Self {
            window,
            own,
            window_reads: Mutex::default(),
            set_reads: Mutex::default(),
            state_checks: Mutex::default(),
        })
    }

    fn reads(&self) -> (usize, usize, usize) {
        (
            *self.window_reads.lock().unwrap(),
            *self.set_reads.lock().unwrap(),
            *self.state_checks.lock().unwrap(),
        )
    }
}

fn timed_out() -> Report {
    rootcause::report!("canceling statement due to statement timeout")
}

impl EmailSearchSource for Mailbox {
    async fn shared_threads(
        &self,
        _: &MacroUserId<Lowercase<'_>>,
        _: &[Uuid],
        _: &[Uuid],
        _: usize,
    ) -> Result<Vec<SharedThread>, Report> {
        unreachable!("the scope is read before the content")
    }

    async fn project_threads(
        &self,
        _: &MacroUserId<Lowercase<'_>>,
        _: &[Uuid],
        _: &[String],
        _: &[Uuid],
        _: bool,
        _: bool,
        _: usize,
    ) -> Result<Vec<SharedThread>, Report> {
        unreachable!("the scope is read before the content")
    }

    async fn project_shared_threads(
        &self,
        _: &MacroUserId<Lowercase<'_>>,
        _: &[Uuid],
        _: &[Uuid],
    ) -> Result<Vec<SharedThread>, Report> {
        unreachable!("the scope is read before the content")
    }

    async fn set_window(
        &self,
        link_ids: &[Uuid],
        _: WindowedSet,
        _: Option<DateTime<Utc>>,
        _: Option<usize>,
        _: usize,
    ) -> Result<SetWindowRead, Report> {
        assert_eq!(link_ids, [OWN_LINK]);
        *self.window_reads.lock().unwrap() += 1;
        self.window.clone().ok_or_else(timed_out)
    }

    async fn threads_in_set(
        &self,
        link_ids: &[Uuid],
        _: ThreadSet,
        limit: usize,
    ) -> Result<Vec<Uuid>, Report> {
        assert_eq!(link_ids, [OWN_LINK]);
        assert_eq!(limit, MAX_THREAD_SET_ALLOWLIST + 1);
        *self.set_reads.lock().unwrap() += 1;
        self.own.clone().ok_or_else(timed_out)
    }

    async fn threads_in_states(
        &self,
        _: &MacroUserId<Lowercase<'_>>,
        thread_ids: &[Uuid],
        _: &ThreadStates,
    ) -> Result<HashSet<Uuid>, Report> {
        *self.state_checks.lock().unwrap() += 1;
        let set = in_set();
        Ok(thread_ids
            .iter()
            .filter(|id| set.contains(id) || **id == SHARED)
            .copied()
            .collect())
    }

    async fn favorite_threads(
        &self,
        _: &MacroUserId<Lowercase<'_>>,
        _: usize,
    ) -> Result<Vec<Uuid>, Report> {
        unreachable!("the scope is read before the content")
    }

    async fn tag_options(&self, _: &MacroUserId<Lowercase<'_>>) -> Result<Vec<TagOption>, Report> {
        unreachable!("the scope is read before the content")
    }

    async fn inbox_labels(&self, _: &[Uuid]) -> Result<Vec<String>, Report> {
        unreachable!("the scope is read before the content")
    }

    async fn received_from(
        &self,
        _: &SenderSearch,
        _: Option<DateTime<Utc>>,
        _: usize,
    ) -> Result<ReceivedMail, Report> {
        unreachable!("no sender's mail is narrowed")
    }

    async fn own_mail_threads(
        &self,
        _: &SenderSearch,
        _: DateTime<Utc>,
        _: Option<DateTime<Utc>>,
        _: usize,
    ) -> Result<Option<Vec<Uuid>>, Report> {
        unreachable!("no sender's mail is narrowed")
    }

    async fn thread_senders(
        &self,
        _: &[Uuid],
    ) -> Result<email_contacts_core::reads::ThreadContactsMap, Report> {
        unreachable!()
    }

    async fn message_senders(
        &self,
        _: &[Uuid],
        _: &[Uuid],
    ) -> Result<
        std::collections::HashMap<Uuid, email_types::service::message::MessageSenderInfo>,
        Report,
    > {
        unreachable!()
    }
}

fn viewer() -> MacroUserId<Lowercase<'static>> {
    MacroUserId::parse_from_str("macro|viewer@example.com")
        .unwrap()
        .lowercase()
}

fn sent(shared_in_set: Vec<Uuid>) -> SetWindowSearch {
    SetWindowSearch {
        set: WindowedSet::Sent,
        link_ids: vec![OWN_LINK],
        shared_in_set,
    }
}

fn args(indices: &[OpenSearchEntityType]) -> UnifiedSearchArgs {
    UnifiedSearchArgs {
        page_size: 20,
        search_indices: indices.iter().cloned().collect(),
        ..UnifiedSearchArgs::default()
    }
}

/// The page `search_content` reads for a Sent search, by thread.
async fn read_page(
    index: &Index,
    mailbox: &EmailSearchService<Mailbox>,
    indices: &[OpenSearchEntityType],
    states: &ThreadStates,
    set: &SetWindowSearch,
) -> (Vec<Uuid>, bool) {
    let content = search_content(
        index,
        mailbox,
        &viewer(),
        args(indices),
        states,
        None,
        Some(set),
    )
    .await
    .unwrap();
    (
        content.hits.iter().map(|hit| hit.entity_id).collect(),
        content.cursor.is_done(),
    )
}

fn window_of(threads: &[Uuid]) -> SetWindowRead {
    SetWindowRead::Threads {
        undated: Vec::new(),
        newer: Vec::new(),
        window: threads
            .iter()
            .enumerate()
            .map(|(n, &thread_id)| SetThread {
                thread_id,
                latest_at: at(n as u128),
            })
            .collect(),
    }
}

const EMAILS: [OpenSearchEntityType; 1] = [OpenSearchEntityType::Emails];

#[tokio::test]
async fn a_set_alone_is_searched_a_window_at_a_time_without_reading_the_set() {
    let index = Index::default();
    let mailbox = Mailbox::new(Some(window_of(&in_set())), None);

    let page = read_page(
        &index,
        &mailbox,
        &EMAILS,
        &ThreadStates::of_set(ThreadSet::Sent),
        &sent(vec![SHARED]),
    )
    .await;

    let mut expected = in_set();
    expected.push(SHARED);
    assert_eq!(page, (expected.clone(), true));
    assert_eq!(index.allowlists(), vec![Some(expected)]);
    assert_eq!(
        mailbox.0.reads(),
        (1, 0, 0),
        "one window, no set, no checks"
    );
}

#[tokio::test]
async fn without_the_windows_index_the_whole_set_is_searched_as_an_allowlist() {
    let index = Index::default();
    let mailbox = Mailbox::new(Some(SetWindowRead::IndexMissing), Some(in_set()));

    let page = read_page(
        &index,
        &mailbox,
        &EMAILS,
        &ThreadStates::of_set(ThreadSet::Sent),
        &sent(vec![SHARED]),
    )
    .await;

    let mut expected = in_set();
    expected.push(SHARED);
    assert_eq!(page, (expected.clone(), true));
    assert_eq!(index.allowlists(), vec![Some(expected)]);
    assert_eq!(mailbox.0.reads(), (1, 1, 0));
}

#[tokio::test]
async fn too_many_newer_threads_check_each_page_without_reading_the_set() {
    let index = Index::default();
    let mailbox = Mailbox::new(Some(SetWindowRead::TooManyNewer), Some(in_set()));

    let page = read_page(
        &index,
        &mailbox,
        &EMAILS,
        &ThreadStates::of_set(ThreadSet::Sent),
        &sent(vec![SHARED]),
    )
    .await;

    let mut expected = in_set();
    expected.push(SHARED);
    assert_eq!(page, (expected, true));
    assert_eq!(index.allowlists(), vec![None]);
    let (window_reads, set_reads, state_checks) = mailbox.0.reads();
    assert_eq!((window_reads, set_reads), (1, 0));
    assert!(state_checks > 0, "each page is checked against the set");
}

/// A window read that failed, mostly past its timeout, is not followed by
/// the whole set's read, which would take longer still.
#[tokio::test]
async fn a_failed_window_read_checks_each_page_without_reading_the_set() {
    let index = Index::default();
    let mailbox = Mailbox::new(None, Some(in_set()));

    let page = read_page(
        &index,
        &mailbox,
        &EMAILS,
        &ThreadStates::of_set(ThreadSet::Sent),
        &sent(vec![SHARED]),
    )
    .await;

    let mut expected = in_set();
    expected.push(SHARED);
    assert_eq!(page, (expected, true));
    assert_eq!(index.allowlists(), vec![None]);
    let (window_reads, set_reads, state_checks) = mailbox.0.reads();
    assert_eq!((window_reads, set_reads), (1, 0));
    assert!(state_checks > 0);
}

#[tokio::test]
async fn an_empty_set_searches_no_mail() {
    for window in [window_of(&[]), SetWindowRead::IndexMissing] {
        let index = Index::default();
        let mailbox = Mailbox::new(Some(window.clone()), Some(Vec::new()));

        let page = read_page(
            &index,
            &mailbox,
            &EMAILS,
            &ThreadStates::of_set(ThreadSet::Sent),
            &sent(Vec::new()),
        )
        .await;

        assert_eq!(page, (Vec::new(), true), "{window:?}");
        assert!(
            index.allowlists().is_empty(),
            "{window:?}: nothing is searched"
        );

        let index = Index::default();
        read_page(
            &index,
            &mailbox,
            &[
                OpenSearchEntityType::Emails,
                OpenSearchEntityType::Documents,
            ],
            &ThreadStates::of_set(ThreadSet::Sent),
            &sent(Vec::new()),
        )
        .await;
        let asked = index.asked.lock().unwrap();
        assert_eq!(asked.len(), 1, "{window:?}");
        assert_eq!(
            asked[0].search_indices,
            HashSet::from([OpenSearchEntityType::Documents]),
            "{window:?}: the rest is searched without mail"
        );
    }
}

#[tokio::test]
async fn a_set_beside_another_state_checks_each_page_without_a_window() {
    let index = Index::default();
    let mailbox = Mailbox::new(None, None);
    let states = ThreadStates {
        is_read: Some(false),
        ..ThreadStates::of_set(ThreadSet::Sent)
    };

    read_page(&index, &mailbox, &EMAILS, &states, &sent(Vec::new())).await;

    assert_eq!(index.allowlists(), vec![None]);
    let (window_reads, set_reads, state_checks) = mailbox.0.reads();
    assert_eq!((window_reads, set_reads), (0, 0));
    assert!(state_checks > 0);
}
