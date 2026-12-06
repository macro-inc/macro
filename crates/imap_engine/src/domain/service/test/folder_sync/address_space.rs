//! Property: whatever sequence of catalog transitions (All Mail shown or hidden,
//! folders included or excluded, mailbox and label feed swapping places, every
//! mailbox with the same numeric UIDVALIDITY) interleaves with partial passes and
//! reloads,
//! - no live locator is read through a mailbox other than the one its UID came from;
//! - rows are preserved: a folder whose indexed mailbox did not change keeps its
//!   listing across every step, and an excluded folder whose indexed mailbox is
//!   still listed keeps its rows and reads each message's exact source;
//! - a settled index equals the server.
//!
//! A second run puts Work past one FETCH window, so transitions land while its scan
//! checkpoint is partway.
use super::*;
use crate::domain::inbound::ImapMailbox;
use crate::domain::service::folder_sync::SyncLimits;
use crate::domain::service::test::fake_server::FakeFolder;
use base64::engine::general_purpose::STANDARD;
use proptest::prelude::*;

const ALL: &str = "[Gmail]/All Mail";
const SPAM: &str = "[Gmail]/Spam";
/// Message numbers: m1..m12, fillers from 1001, Spam from 5001.
const FILLER: u32 = 1_000;
const SPAM_BASE: u32 = 5_000;

#[derive(Debug, Clone, Copy)]
enum Step {
    /// Gmail's "Show in IMAP" for All Mail.
    ToggleAllMail,
    /// The owner includes or excludes the custom folder Work.
    ToggleWork,
    /// The owner includes or excludes Spam.
    ToggleSpam,
    /// One budget-limited pass.
    Pass,
    /// A new engine over the same index.
    Reload,
    /// Passes until one completes.
    Settle,
}

/// Which mailbox a folder's rows were indexed from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Space {
    AllMail,
    Own,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Visibility {
    all_mail: bool,
    work: bool,
    spam: bool,
}

impl Visibility {
    /// The mailbox a folder reads while monitored.
    fn monitored_space(self) -> Space {
        if self.all_mail {
            Space::AllMail
        } else {
            Space::Own
        }
    }
    fn listed(self, space: Space) -> bool {
        space == Space::Own || self.all_mail
    }
}

/// Every mailbox the account has, each with its own UIDs and UIDVALIDITY 1.
struct Mailboxes {
    folders: BTreeMap<String, FakeFolder>,
    work: Vec<String>,
}

fn native(n: u32) -> String {
    if n > SPAM_BASE {
        format!("g:s{}", n - SPAM_BASE)
    } else if n > FILLER {
        format!("g:f{}", n - FILLER)
    } else {
        format!("g:m{n}")
    }
}

/// m1..m12 in All Mail (UID n), then `fillers` more Work members; INBOX and Work
/// hold their members under their own UIDs, in reverse, so equal UIDs name
/// different messages, and Work's members sit past the first backfill batches.
fn mailboxes(fillers: u32) -> Mailboxes {
    let labels = |n: u32| -> &'static [&'static str] {
        match n {
            1 | 2 | 4 => &["\\Inbox"],
            8 => &["\\Inbox", "Work"],
            7 | 9..=12 => &["Work"],
            n if n > FILLER && n <= FILLER + fillers => &["Work"],
            _ => &[],
        }
    };
    let message = |n: u32| {
        let mut message = FakeMessage::numbered(n);
        let labels = if n > SPAM_BASE {
            &["\\Spam"][..]
        } else {
            labels(n)
        };
        message.labels = Some(labels.iter().map(|l| (*l).to_owned()).collect());
        message.native.message_id = Some(native(n));
        message
    };
    let all = (1..=12)
        .chain(FILLER + 1..=FILLER + fillers)
        .collect::<Vec<_>>();
    let work = all
        .iter()
        .copied()
        .filter(|n| labels(*n).contains(&"Work"))
        .collect::<Vec<_>>();
    let builder = FakeServer::new(PLAIN)
        .folder("all", ALL, FolderRole::Archive)
        .folder("inbox", "INBOX", FolderRole::Inbox)
        .folder("work", "Work", FolderRole::Other)
        .folder("spam", SPAM, FolderRole::Junk);
    builder.with(|s| {
        for n in &all {
            s.append(ALL, message(*n));
        }
        for n in [8, 4, 2, 1] {
            s.append("INBOX", message(n));
        }
        for n in work.iter().rev() {
            s.append("Work", message(*n));
        }
        for n in 1..=2 {
            s.append(SPAM, message(SPAM_BASE + n));
        }
    });
    let mut work = work.into_iter().map(native).collect::<Vec<_>>();
    work.sort();
    Mailboxes {
        folders: builder.with(|s| s.folders.clone()),
        work,
    }
}

/// The catalog Gmail lists for `visibility`, as the real reader builds it.
fn publish(server: &FakeServer, mailboxes: &Mailboxes, visibility: Visibility) {
    let entry = |path: &str| mailboxes.folders[path].clone();
    let mut folders = BTreeMap::new();
    let shown = visibility.all_mail;
    if shown {
        let mut all = entry(ALL);
        all.catalog.virtual_label = Some("\\All".into());
        folders.insert(ALL.to_owned(), all);
    }
    let mut inbox = entry("INBOX");
    if shown {
        inbox.catalog.path = ALL.into();
        inbox.catalog.virtual_label = Some("\\Inbox".into());
        inbox.catalog.physical = false;
    }
    folders.insert("INBOX".to_owned(), inbox);
    let mut work = entry("Work");
    work.catalog.folder.sync_enabled = visibility.work;
    work.catalog.physical = visibility.work && !shown;
    if shown {
        work.catalog.virtual_label = Some("Work".into());
        if visibility.work {
            work.catalog.path = ALL.into();
        }
    }
    folders.insert("Work".to_owned(), work);
    let mut spam = entry(SPAM);
    spam.catalog.folder.sync_enabled = visibility.spam;
    spam.catalog.physical = visibility.spam;
    if shown {
        spam.catalog.virtual_label = Some("\\Spam".into());
    }
    folders.insert(SPAM.to_owned(), spam);
    server.with(|s| s.folders = folders);
}

/// The native id a source belongs to, from its Message-ID header.
fn owner(mime_base64: &str) -> Option<String> {
    let source = String::from_utf8(STANDARD.decode(mime_base64).ok()?).ok()?;
    let n = source
        .split("Message-ID: <")
        .nth(1)?
        .split('@')
        .next()?
        .parse::<u32>()
        .ok()?;
    Some(native(n))
}

async fn listed(rig: &Rig, folder: &str) -> Option<Vec<String>> {
    let mut ids = Vec::new();
    let mut position = None;
    loop {
        let page = rig
            .engine
            .changes(
                rig.binding,
                OperationClass::Interactive,
                &FolderId::from(folder),
                position.as_ref(),
            )
            .await
            .ok()?;
        ids.extend(page.changed.iter().map(MessageId::to_string));
        if !page.has_more {
            ids.sort();
            return Some(ids);
        }
        position = Some(page.position);
    }
}

/// Every live locator, read the way the transport reads it (the folder's published
/// path, its epoch and UID), names its own message or nothing.
fn locators_resolve_to_their_own_mailbox(rig: &Rig, server: &FakeServer, history: &[Step]) {
    let state = rig.state();
    for location in state.locations.iter().filter(|l| l.vanished_at.is_none()) {
        let Some(folder) = state.folders.get(&location.folder_id) else {
            continue;
        };
        if folder.uid_validity != location.uid_validity {
            // A replaced epoch: readers never address it.
            continue;
        }
        let occupant = server.with(|s| {
            s.folders
                .get(&folder.path)
                .filter(|mailbox| UidValidity::new(mailbox.uid_validity) == location.uid_validity)
                .and_then(|mailbox| mailbox.messages.get(&location.uid?.get()))
                .and_then(|message| message.native.message_id.clone())
        });
        if let Some(occupant) = occupant {
            assert_eq!(
                occupant,
                location.message_id,
                "{}:{} through {} names another message after {history:?}",
                location.folder_id,
                location.uid.map_or(0, Uid::get),
                folder.path
            );
        }
    }
}

/// Read up to 24 of `ids` (both ends): a read that answers names its own message;
/// with `exact`, every read must answer.
async fn reads(rig: &Rig, folder: &str, ids: &[String], exact: bool, history: &[Step]) {
    let sample = ids
        .iter()
        .take(12)
        .chain(ids.iter().rev().take(12))
        .collect::<BTreeSet<_>>();
    for id in sample {
        let read = rig
            .engine
            .message(
                rig.binding,
                OperationClass::Interactive,
                &MessageId::from(id.as_str()),
            )
            .await;
        let message = match read {
            Ok(message) => message,
            Err(error) => {
                assert!(
                    !exact,
                    "{id} in {folder} unreadable ({error:?}) after {history:?}"
                );
                continue;
            }
        };
        let Some(message) = message.filter(|message| message.source_complete) else {
            assert!(!exact, "{id} in {folder} has no source after {history:?}");
            continue;
        };
        assert_eq!(
            owner(&message.mime_base64).as_deref(),
            Some(id.as_str()),
            "{id} in {folder} read another message after {history:?}"
        );
    }
}

/// The model of one account: what each folder's settled listing is, and which
/// folders' listings no step may change.
struct Oracle {
    /// What the server lists now.
    visibility: Visibility,
    /// What the engine last merged: transitions happen when a pass reads the
    /// catalog, not when the server changes.
    observed: Visibility,
    /// Work's indexed mailbox, None while it has no rows.
    work_rows: Option<Space>,
    /// Work's rows were complete when last settled in their mailbox: an excluded
    /// Work keeps exactly those.
    work_complete: bool,
    /// Listings recorded at a settle that later steps must keep, by folder.
    preserved: BTreeMap<&'static str, Vec<String>>,
}

impl Oracle {
    fn expected(&self, work: &[String]) -> Vec<(&'static str, Vec<String>)> {
        let ids = |names: &[&str]| names.iter().map(|n| (*n).to_owned()).collect::<Vec<_>>();
        let mut expected = vec![
            ("inbox", ids(&["g:m1", "g:m2", "g:m4", "g:m8"])),
            ("spam", ids(&["g:s1", "g:s2"])),
        ];
        if self.visibility.all_mail {
            let mut all = (1..=12)
                .map(native)
                .chain(work.iter().filter(|id| id.starts_with("g:f")).cloned())
                .collect::<Vec<_>>();
            all.sort();
            expected.push(("all", all));
        }
        if self.work_rows.is_some() && (self.observed.work || self.work_complete) {
            expected.push(("work", work.to_vec()));
        }
        expected
    }

    /// A pass merges the current catalog: drop the preserved listings whose folder
    /// changes indexed mailbox or membership, as the engine must.
    fn observe(&mut self) {
        let before = self.observed;
        let after = self.visibility;
        self.observed = after;
        if before.monitored_space() != after.monitored_space() {
            self.preserved.remove("inbox");
            self.preserved.remove("all");
        }
        // Work: monitored, it reads the monitored space; excluded, it keeps its rows
        // while their mailbox is listed.
        let rows = if after.work {
            Some(after.monitored_space())
        } else {
            self.work_rows.filter(|space| after.listed(*space))
        };
        if rows != self.work_rows || (after.work && !before.work) {
            self.preserved.remove("work");
        }
        if rows != self.work_rows {
            self.work_complete = false;
        }
        self.work_rows = rows;
        // Spam's mailbox never changes: excluding it keeps its listing.
    }
}

/// Settle, then require every expected listing.
async fn settle(
    rig: &Rig,
    oracle: &mut Oracle,
    mailboxes: &Mailboxes,
    history: &[Step],
) -> Vec<(&'static str, Vec<String>)> {
    let expected = oracle.expected(&mailboxes.work);
    rig.settle().await;
    if oracle.observed.work {
        oracle.work_complete = true;
    }
    for (folder, ids) in &expected {
        assert_eq!(
            listed(rig, folder).await.as_ref(),
            Some(ids),
            "{folder} after {history:?}"
        );
    }
    expected
}

const PARTIAL: SyncLimits = SyncLimits {
    folder_window_budget: 1,
    exact_attempt_budget: 4,
    backfill_batch: 2,
    backfill_batches_per_pass: 1,
    pass_work_budget: crate::domain::service::folder_sync::PASS_WORK_BUDGET,
};

async fn run(steps: Vec<Step>, fillers: u32, limits: SyncLimits) {
    let mailboxes = mailboxes(fillers);
    let server = FakeServer::new(ServerCaps {
        gmail: true,
        condstore: true,
        ..PLAIN
    });
    let start = Visibility {
        all_mail: true,
        work: true,
        spam: true,
    };
    let mut oracle = Oracle {
        visibility: start,
        observed: start,
        work_rows: Some(Space::AllMail),
        work_complete: false,
        preserved: BTreeMap::new(),
    };
    publish(&server, &mailboxes, oracle.visibility);
    let mut rig = Rig::limited(server.clone(), limits);
    let mut history = Vec::new();
    let expected = settle(&rig, &mut oracle, &mailboxes, &history).await;
    oracle.preserved = expected.into_iter().collect();
    for step in steps {
        history.push(step);
        match step {
            Step::ToggleAllMail => oracle.visibility.all_mail = !oracle.visibility.all_mail,
            Step::ToggleWork => oracle.visibility.work = !oracle.visibility.work,
            Step::ToggleSpam => oracle.visibility.spam = !oracle.visibility.spam,
            Step::Pass => {
                oracle.observe();
                rig.outcome().await;
            }
            Step::Reload => rig = rig.relimit(limits),
            Step::Settle => {
                oracle.observe();
                let expected = settle(&rig, &mut oracle, &mailboxes, &history).await;
                oracle.preserved = expected.into_iter().collect();
            }
        }
        if matches!(
            step,
            Step::ToggleAllMail | Step::ToggleWork | Step::ToggleSpam
        ) {
            publish(&server, &mailboxes, oracle.visibility);
        }
        locators_resolve_to_their_own_mailbox(&rig, &server, &history);
        for (folder, ids) in &oracle.preserved {
            let now = listed(&rig, folder).await;
            assert_eq!(
                now.as_ref(),
                Some(ids),
                "{folder} lost rows after {history:?}"
            );
            // A preserved excluded Work reads every message exactly, once the engine
            // has merged what the server lists (a read meanwhile can find a mailbox
            // the server just stopped listing).
            let exact =
                *folder == "work" && !oracle.observed.work && oracle.observed == oracle.visibility;
            reads(&rig, folder, ids, exact, &history).await;
        }
        for folder in ["all", "inbox", "work", "spam"] {
            if !oracle.preserved.contains_key(folder) {
                let ids = listed(&rig, folder).await.unwrap_or_default();
                reads(&rig, folder, &ids, false, &history).await;
            }
        }
    }
    oracle.observe();
    settle(&rig, &mut oracle, &mailboxes, &history).await;
    locators_resolve_to_their_own_mailbox(&rig, &server, &history);
}

fn step() -> impl Strategy<Value = Step> {
    prop_oneof![
        2 => Just(Step::ToggleAllMail),
        2 => Just(Step::ToggleWork),
        1 => Just(Step::ToggleSpam),
        3 => Just(Step::Pass),
        1 => Just(Step::Reload),
        1 => Just(Step::Settle),
    ]
}

fn block_on(future: impl std::future::Future<Output = ()>) {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(future);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]
    #[test]
    fn catalog_transitions_never_read_a_uid_through_another_mailbox(
        steps in proptest::collection::vec(step(), 1..20)
    ) {
        block_on(run(steps, 0, PARTIAL));
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]
    #[test]
    fn catalog_transitions_during_a_partway_scan_never_read_a_uid_through_another_mailbox(
        steps in proptest::collection::vec(step(), 1..14)
    ) {
        // Work past one 1,000-UID window: its scan or backfill is partway at most
        // transitions.
        block_on(run(steps, 1_100, SyncLimits { backfill_batch: 200, ..PARTIAL }));
    }
}

/// The stale-checkpoint case, deterministically: Work is scanned partway past one
/// FETCH window as its own mailbox, becomes a feed, and its own mailbox again.
#[tokio::test]
async fn a_transition_while_works_scan_is_partway_reindexes_it_in_full() {
    run(
        vec![
            Step::ToggleAllMail,
            Step::Pass,
            Step::ToggleAllMail,
            Step::Pass,
            Step::ToggleAllMail,
            Step::Pass,
            Step::Settle,
        ],
        1_100,
        SyncLimits {
            backfill_batch: 200,
            ..PARTIAL
        },
    )
    .await;
}
