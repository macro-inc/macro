use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use chrono::{Duration, NaiveDate};
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use serde_json::Value;
use sqlx::{Pool, Postgres};

use super::*;
use crate::domain::{
    focus::{
        CheckOutcome, ClassifierLane, ClassifyOutcome, DueDateExtractor, DueDateInput,
        FocusAnswers, FocusClassifier, FocusClassifierError, FocusEnrollment, FocusInboxProgress,
        FocusNotifier, FocusQueries, FocusQuestion, FocusService, FocusThread, FocusVerdict,
        ProfileSource, ThreadDates,
    },
    models::calendar_invitation::{CalendarInvitation, InvitationDateTime, InvitationMethod},
};

const OWNER_LINK: Uuid = uuid::uuid!("00000000-0000-0000-0000-000000000f01");
const OTHER_LINK: Uuid = uuid::uuid!("00000000-0000-0000-0000-000000000f02");
const OTHER_THREAD: Uuid = uuid::uuid!("00000000-0000-0000-0000-00000000f207");
const INVOICE: Uuid = uuid::uuid!("00000000-0000-0000-0000-00000000f201");
const ARCHIVED: Uuid = uuid::uuid!("00000000-0000-0000-0000-00000000f202");
const BULK: Uuid = uuid::uuid!("00000000-0000-0000-0000-00000000f204");
const FIRST_MESSAGE: Uuid = uuid::uuid!("00000000-0000-0000-0000-00000000f501");
const LATEST_MESSAGE: Uuid = uuid::uuid!("00000000-0000-0000-0000-00000000f503");
// Threads in the email_focus_waiting fixture.
const REPLIED_LAST: Uuid = uuid::uuid!("00000000-0000-0000-0000-00000000f301");
const REPLIED_YESTERDAY: Uuid = uuid::uuid!("00000000-0000-0000-0000-00000000f302");
const REPLIED_THEN_DONE: Uuid = uuid::uuid!("00000000-0000-0000-0000-00000000f303");
const CLOSED_WITH_THANKS: Uuid = uuid::uuid!("00000000-0000-0000-0000-00000000f304");
const ONLY_SENT: Uuid = uuid::uuid!("00000000-0000-0000-0000-00000000f305");
const RESCHEDULE: Uuid = uuid::uuid!("00000000-0000-0000-0000-00000000f306");
const RSVP: Uuid = uuid::uuid!("00000000-0000-0000-0000-00000000f307");
const NOISE: Uuid = uuid::uuid!("00000000-0000-0000-0000-00000000f308");
const CALENDAR_FILE: Uuid = uuid::uuid!("00000000-0000-0000-0000-00000000f309");
const RECENT_CONTACT: Uuid = uuid::uuid!("00000000-0000-0000-0000-00000000f30a");
/// In the email_focus_waiting fixture: someone the owner never wrote to, and labels.
const STRANGER: Uuid = uuid::uuid!("00000000-0000-0000-0000-0000000cf006");
const INBOX_LABEL: Uuid = uuid::uuid!("00000000-0000-0000-0000-0000000bf002");
const UPDATES_LABEL: Uuid = uuid::uuid!("00000000-0000-0000-0000-0000000bf004");
/// Answers that earn nothing: only key mail and the wait bring a thread in.
const LOW_ANSWERS: [f32; 10] = [0.05, 0.0, 0.9, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
/// Answers that earn Focus on their own.
const HIGH_ANSWERS: [f32; 10] = [0.9, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];

struct NoProfile;

impl ProfileSource for NoProfile {
    async fn profile(&self, _owner: &MacroUserIdStr<'static>) -> Result<Option<String>, Report> {
        Ok(None)
    }

    async fn time_zone(&self, _owner: &MacroUserIdStr<'static>) -> Result<Option<String>, Report> {
        Ok(None)
    }
}

/// Finds the same dates in every thread, counting how often it is asked.
#[derive(Clone, Default)]
struct FixedDueDates {
    dates: ThreadDates,
    asked: Arc<AtomicUsize>,
}

impl DueDateExtractor for FixedDueDates {
    async fn dates(
        &self,
        _owner: &MacroUserIdStr<'static>,
        _thread_id: Uuid,
        _input: &DueDateInput,
    ) -> Result<ThreadDates, Report> {
        self.asked.fetch_add(1, Ordering::SeqCst);
        Ok(self.dates)
    }
}

/// Answers every thread the same; fails the test's expectation by being called
/// when the caller asserted it wouldn't be.
#[derive(Clone)]
struct FixedClassifier {
    answers: Result<Vec<f32>, FocusClassifierError>,
}

impl FocusClassifier for FixedClassifier {
    async fn answer(
        &self,
        _owner: &MacroUserIdStr<'static>,
        _thread_id: Uuid,
        _input: &Value,
        _questions: &[&'static str],
        _lane: ClassifierLane,
    ) -> Result<Vec<f32>, FocusClassifierError> {
        self.answers.clone()
    }

    fn model(&self) -> &'static str {
        "jev-test"
    }
}

/// Puts every owner in the Focus rollout.
struct EveryoneEnrolled;

impl FocusEnrollment for EveryoneEnrolled {
    async fn is_enrolled(&self, _owner: &MacroUserIdStr<'static>) -> Result<bool, Report> {
        Ok(true)
    }
}

struct NoReaders;

impl FocusNotifier for NoReaders {
    fn focus_changed(&self, _owner: &MacroUserIdStr<'static>, _link_id: Uuid) {}
}

fn worker(
    repo: &FocusPgRepository,
    answers: Result<Vec<f32>, FocusClassifierError>,
) -> FocusService<
    FocusPgRepository,
    NoProfile,
    FixedClassifier,
    NoReaders,
    FixedDueDates,
    EveryoneEnrolled,
> {
    due_date_worker(repo, answers, &FixedDueDates::default())
}

fn due_date_worker(
    repo: &FocusPgRepository,
    answers: Result<Vec<f32>, FocusClassifierError>,
    due_dates: &FixedDueDates,
) -> FocusService<
    FocusPgRepository,
    NoProfile,
    FixedClassifier,
    NoReaders,
    FixedDueDates,
    EveryoneEnrolled,
> {
    FocusService::new(
        repo.clone(),
        NoProfile,
        FixedClassifier { answers },
        NoReaders,
        due_dates.clone(),
        EveryoneEnrolled,
    )
}

/// A message in a fixture thread, from Casey or the owner.
async fn insert_message(
    pool: &Pool<Postgres>,
    thread_id: Uuid,
    is_sent: bool,
    at: DateTime<Utc>,
) -> Result<(), Report> {
    let from_contact_id = if is_sent {
        uuid::uuid!("00000000-0000-0000-0000-0000000cf002")
    } else {
        uuid::uuid!("00000000-0000-0000-0000-0000000cf001")
    };
    insert_message_from(pool, thread_id, from_contact_id, is_sent, at).await
}

async fn insert_message_from(
    pool: &Pool<Postgres>,
    thread_id: Uuid,
    from_contact_id: Uuid,
    is_sent: bool,
    at: DateTime<Utc>,
) -> Result<(), Report> {
    let id = macro_uuid::generate_uuid_v7();
    sqlx::query!(
        r#"
        INSERT INTO email_messages (
            id, thread_id, link_id, provider_id, is_sent, from_contact_id, internal_date_ts,
            has_attachments, is_read, is_starred, is_draft, created_at, updated_at
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7, false, true, false, false, NOW(), NOW())
        "#,
        id,
        thread_id,
        OWNER_LINK,
        id.to_string(),
        is_sent,
        from_contact_id,
        at,
    )
    .execute(pool)
    .await?;
    Ok(())
}

/// Project every fixture thread's labels onto it, as ingestion does.
async fn project_threads(pool: &Pool<Postgres>) -> Result<(), Report> {
    let mut conn = pool.acquire().await?;
    for thread in [
        REPLIED_LAST,
        REPLIED_YESTERDAY,
        REPLIED_THEN_DONE,
        CLOSED_WITH_THANKS,
        ONLY_SENT,
        RESCHEDULE,
        RSVP,
        NOISE,
        CALENDAR_FILE,
        RECENT_CONTACT,
    ] {
        email_db_client::threads::update::recompute_thread_metadata(&mut conn, thread, OWNER_LINK)
            .await?;
    }
    Ok(())
}

/// One page of the received phase of a full read.
async fn page(
    repo: &FocusPgRepository,
    link_id: Uuid,
    since: DateTime<Utc>,
    after: Option<StaleCursor>,
    limit: i64,
) -> Result<StalePage, Report> {
    repo.stale_threads(&StaleQuery {
        link_id,
        phase: StalePhase::Received,
        since,
        mail_since: None,
        after,
        limit,
        recipients: None,
    })
    .await
}

/// Every thread the stale reads return, walked as the sweep walks them: each
/// phase a page at a time, with the recipients a page read passed on.
async fn walk(
    repo: &FocusPgRepository,
    link_id: Uuid,
    since: DateTime<Utc>,
    mail_since: Option<DateTime<Utc>>,
    limit: i64,
) -> Result<Vec<StaleThread>, Report> {
    let mut threads = Vec::new();
    for &phase in StalePhase::walk(mail_since.is_some()) {
        let mut query = StaleQuery {
            link_id,
            phase,
            since,
            mail_since,
            after: None,
            limit,
            recipients: None,
        };
        loop {
            let page = repo.stale_threads(&query).await?;
            threads.extend(page.threads.into_iter().map(|paged| paged.thread));
            query.recipients = page.recipients.or(query.recipients.take());
            let Some(next) = page.next else {
                break;
            };
            query.after = Some(next);
        }
    }
    Ok(threads)
}

async fn load_thread(
    repo: &FocusPgRepository,
    thread_id: Uuid,
) -> Result<Option<FocusThread>, Report> {
    let Some(inbox) = repo.thread_inbox(thread_id).await? else {
        return Ok(None);
    };
    let mail = repo.thread_mail(&inbox).await?;
    Ok(Some(FocusThread::new(inbox, mail)))
}

fn owner() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from_email("owner@acme.example").unwrap()
}

fn record(thread_id: Uuid, message_id: Uuid, at: DateTime<Utc>, importance: u8) -> FocusRecord {
    FocusRecord {
        thread_id,
        link_id: OWNER_LINK,
        classified_message_id: message_id,
        classified_message_ts: at,
        verdict: FocusVerdict {
            is_focus: true,
            pinned: false,
            calendar_hold_until: None,
            category: FocusCategory::Customer,
            needs_reply: true,
            needs_follow_up: false,
            awaiting_reply: false,
            importance,
            importance_rate: 0,
        },
        answers: FocusAnswers::from_probabilities(&[0.5; FocusQuestion::ALL.len()]).unwrap(),
        model: "jev-test".to_owned(),
        classified_at: Utc::now(),
        dates: FocusDates::default(),
    }
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("email_focus"))
)]
async fn reads_a_thread_with_its_relationship(pool: Pool<Postgres>) -> Result<(), Report> {
    let repo = FocusPgRepository(pool);
    let thread = load_thread(&repo, INVOICE).await?.expect("thread exists");

    assert_eq!(thread.owner, owner());
    assert_eq!(thread.owner_email, "owner@acme.example");
    assert!(thread.is_signal && thread.inbox_visible);
    assert_eq!(thread.classified, None);
    // Oldest first; the trashed follow-up is left out.
    let ids = thread.messages.iter().map(|m| m.id).collect::<Vec<_>>();
    assert_eq!(ids.first(), Some(&FIRST_MESSAGE));
    assert_eq!(ids.last(), Some(&LATEST_MESSAGE));
    assert_eq!(ids.len(), 3);
    let first = &thread.messages[0];
    assert_eq!(first.from_email.as_deref(), Some("Casey@Customer.example"));
    assert_eq!(first.from_name.as_deref(), Some("Casey"));
    assert_eq!(first.to, vec!["owner@acme.example"]);
    assert_eq!(first.cc, vec!["jacob@acme.example"]);
    assert!(first.has_attachments && !first.bulk);
    assert_eq!(thread.messages[2].from_name.as_deref(), Some("Casey C."));
    assert!(thread.messages[1].is_sent);
    let [note] = thread.sent_notes.as_slice() else {
        panic!("expected one sent note, got {:?}", thread.sent_notes);
    };
    assert_eq!(note.recipient, "casey@customer.example");
    assert_eq!(
        note.body.as_deref(),
        Some("Thanks, I will take a look today.")
    );
    assert_eq!(note.at, thread.messages[1].at);
    assert!(load_thread(&repo, Uuid::new_v4()).await?.is_none());
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("email_focus"))
)]
async fn marks_bulk_mail_and_finds_brush_offs(pool: Pool<Postgres>) -> Result<(), Report> {
    let repo = FocusPgRepository(pool);
    let thread = load_thread(&repo, BULK).await?.expect("thread exists");
    assert!(thread.messages[0].bulk);
    let [note] = thread.sent_notes.as_slice() else {
        panic!("expected one sent note, got {:?}", thread.sent_notes);
    };
    assert_eq!(note.recipient, "seller@leads.example");
    assert_eq!(note.body.as_deref(), Some("No thanks"));
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("email_focus"))
)]
async fn stale_threads_cover_enabled_inbox_signal_mail_in_the_window(
    pool: Pool<Postgres>,
) -> Result<(), Report> {
    let repo = FocusPgRepository(pool);
    let since = Utc::now() - Duration::days(30);
    let stale = async |limit| -> Result<Vec<Uuid>, Report> {
        Ok(walk(&repo, OWNER_LINK, since, None, limit)
            .await?
            .into_iter()
            .map(|stale| stale.thread_id)
            .collect())
    };

    assert_eq!(stale(10).await?, vec![INVOICE, BULK]);
    // Each inbox has its own: the other inbox holds only its thread.
    assert_eq!(
        walk(&repo, OTHER_LINK, since, None, 10)
            .await?
            .into_iter()
            .map(|stale| stale.thread_id)
            .collect::<Vec<_>>(),
        vec![OTHER_THREAD]
    );
    assert!(
        walk(&repo, Uuid::new_v4(), since, None, 10)
            .await?
            .is_empty()
    );

    // Each page starts past the last thread of the one before, and the
    // walk reads them all a page at a time.
    let first = page(&repo, OWNER_LINK, since, None, 1).await?;
    assert_eq!(first.scanned, 1);
    let next = first.next.expect("a full page goes on");
    let second = page(&repo, OWNER_LINK, since, Some(next), 1).await?;
    assert_ne!(second.next, first.next);
    assert_eq!(
        walk(&repo, OWNER_LINK, since, None, 1)
            .await?
            .into_iter()
            .map(|stale| stale.thread_id)
            .collect::<Vec<_>>(),
        vec![INVOICE, BULK]
    );
    // Classified at an older message: still stale. At the latest: done.
    let thread = load_thread(&repo, INVOICE).await?.unwrap();
    repo.save(&record(INVOICE, FIRST_MESSAGE, thread.messages[0].at, 50))
        .await?;
    assert_eq!(stale(10).await?, vec![INVOICE, BULK]);
    let latest = thread.messages.last().unwrap();
    repo.save(&record(INVOICE, latest.id, latest.at, 50))
        .await?;
    assert_eq!(stale(10).await?, vec![BULK]);
    let stored = load_thread(&repo, INVOICE).await?.unwrap().classified;
    assert_eq!(stored.map(|stored| stored.message_id), Some(LATEST_MESSAGE));
    Ok(())
}

/// What is stored of inbox `link_id`.
async fn progress_of(
    repo: &FocusPgRepository,
    link_id: Uuid,
) -> Result<Option<FocusInboxProgress>, Report> {
    Ok(repo
        .inbox_progress()
        .await?
        .into_iter()
        .find(|row| row.inbox.link_id == link_id))
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("email_focus"))
)]
async fn an_inbox_s_fill_and_reads_are_kept_until_it_is_forgotten(
    pool: Pool<Postgres>,
) -> Result<(), Report> {
    let repo = FocusPgRepository(pool);
    // Microseconds, as Postgres keeps them.
    let at = |hours: i64| {
        DateTime::from_timestamp_micros(Utc::now().timestamp_micros()).unwrap()
            - Duration::hours(hours)
    };
    assert!(repo.inbox_progress().await?.is_empty());
    // A read of an inbox never filled stores nothing.
    repo.inbox_read(OWNER_LINK, at(0), Some(at(0))).await?;
    assert!(repo.inbox_progress().await?.is_empty());

    let (top, filled, offset_full) = (at(5), at(4), at(20));
    repo.inbox_top_filled(OWNER_LINK, top).await?;
    let topped = progress_of(&repo, OWNER_LINK).await?.expect("stored");
    assert_eq!(
        topped,
        FocusInboxProgress {
            inbox: FocusInboxOwner {
                link_id: OWNER_LINK,
                owner: owner(),
                delegates: Vec::new(),
            },
            top_filled_at: Some(top),
            filled_at: None,
            full_read_at: None,
            read_at: None,
        }
    );
    repo.inbox_filled(OWNER_LINK, filled, Some(offset_full))
        .await?;
    let stored = progress_of(&repo, OWNER_LINK).await?.expect("stored");
    assert_eq!(
        (
            stored.top_filled_at,
            stored.filled_at,
            stored.full_read_at,
            stored.read_at
        ),
        (Some(top), Some(filled), Some(offset_full), Some(filled))
    );

    // A read of recent mail keeps the last full read; a full read moves it.
    let recent = at(2);
    repo.inbox_read(OWNER_LINK, recent, None).await?;
    let stored = progress_of(&repo, OWNER_LINK).await?.expect("stored");
    assert_eq!(
        (stored.full_read_at, stored.read_at),
        (Some(offset_full), Some(recent))
    );
    let full = at(1);
    repo.inbox_read(OWNER_LINK, full, Some(full)).await?;
    let stored = progress_of(&repo, OWNER_LINK).await?.expect("stored");
    assert_eq!(
        (stored.full_read_at, stored.read_at),
        (Some(full), Some(full))
    );

    // Filled again after it left and joined: the top stays, the rest is new.
    repo.inbox_filled(OWNER_LINK, at(0), None).await?;
    let stored = progress_of(&repo, OWNER_LINK).await?.expect("stored");
    assert_eq!(
        (stored.top_filled_at, stored.full_read_at),
        (Some(top), None)
    );

    repo.inbox_top_filled(OTHER_LINK, top).await?;
    repo.forget_inboxes(&[OWNER_LINK]).await?;
    let left: Vec<_> = repo
        .inbox_progress()
        .await?
        .into_iter()
        .map(|row| row.inbox.link_id)
        .collect();
    assert_eq!(left, vec![OTHER_LINK]);
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("email_focus"))
)]
async fn an_inbox_s_progress_goes_with_its_link(pool: Pool<Postgres>) -> Result<(), Report> {
    let repo = FocusPgRepository(pool.clone());
    repo.inbox_top_filled(OTHER_LINK, Utc::now()).await?;
    sqlx::query!("DELETE FROM email_links WHERE id = $1", OTHER_LINK)
        .execute(&pool)
        .await?;
    assert!(repo.inbox_progress().await?.is_empty());
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("email_focus"))
)]
async fn syncing_inboxes_are_every_connected_inbox_still_syncing(
    pool: Pool<Postgres>,
) -> Result<(), Report> {
    let repo = FocusPgRepository(pool.clone());
    let mut inboxes = repo.syncing_inboxes().await?;
    inboxes.sort_by_key(|inbox| inbox.link_id);
    assert_eq!(
        inboxes,
        vec![
            FocusInboxOwner {
                link_id: OWNER_LINK,
                owner: owner(),
                delegates: Vec::new(),
            },
            FocusInboxOwner {
                link_id: OTHER_LINK,
                owner: MacroUserIdStr::try_from_email("other@elsewhere.example").unwrap(),
                delegates: Vec::new(),
            },
        ]
    );

    // An inbox whose sync stopped is left out.
    sqlx::query!(
        "UPDATE email_links SET is_sync_active = false WHERE id = $1",
        OTHER_LINK
    )
    .execute(&pool)
    .await?;
    let inboxes = repo.syncing_inboxes().await?;
    assert_eq!(
        inboxes
            .iter()
            .map(|inbox| inbox.link_id)
            .collect::<Vec<_>>(),
        vec![OWNER_LINK]
    );
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("email_focus"))
)]
async fn threads_with_the_same_latest_mail_do_not_fall_between_pages(
    pool: Pool<Postgres>,
) -> Result<(), Report> {
    let repo = FocusPgRepository(pool.clone());
    let since = Utc::now() - Duration::days(30);
    sqlx::query!(
        r#"
        UPDATE email_threads
        SET latest_inbound_message_ts = $1, latest_outbound_message_ts = NULL
        WHERE id = ANY($2)
        "#,
        Utc::now(),
        &[INVOICE, BULK],
    )
    .execute(&pool)
    .await?;
    let mut both = walk(&repo, OWNER_LINK, since, None, 1)
        .await?
        .iter()
        .map(|stale| stale.thread_id)
        .collect::<Vec<_>>();
    both.sort_unstable();
    assert_eq!(both, vec![INVOICE, BULK]);
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("email_focus"))
)]
async fn an_older_classification_never_replaces_a_newer_one(
    pool: Pool<Postgres>,
) -> Result<(), Report> {
    let repo = FocusPgRepository(pool);
    let thread = load_thread(&repo, INVOICE).await?.unwrap();
    let latest = thread.messages.last().unwrap();
    assert!(
        repo.save(&record(INVOICE, latest.id, latest.at, 80))
            .await?
    );
    assert!(
        !repo
            .save(&record(INVOICE, FIRST_MESSAGE, thread.messages[0].at, 10))
            .await?
    );

    let stored = repo
        .focus_for_threads(&owner(), &[INVOICE], Utc::now(), Utc::now())
        .await?;
    let focus = stored.get(&INVOICE).expect("stored");
    assert_eq!(focus.importance, 80);
    assert_eq!(focus.category, FocusCategory::Customer);
    assert!(focus.needs_reply && !focus.needs_follow_up && focus.is_focus);
    let classified = load_thread(&repo, INVOICE).await?.unwrap().classified;
    assert_eq!(
        classified.map(|stored| stored.message_id),
        Some(LATEST_MESSAGE)
    );

    // Reclassifying the same message replaces the result.
    assert!(
        repo.save(&record(INVOICE, latest.id, latest.at, 70))
            .await?
    );
    let stored = repo
        .focus_for_threads(&owner(), &[INVOICE], Utc::now(), Utc::now())
        .await?;
    assert_eq!(stored.get(&INVOICE).expect("stored").importance, 70);
    Ok(())
}

/// Mail at one instant is ordered by id, as the worker and the reads order it,
/// so a late classification of the message that sorts first is the older one.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("email_focus"))
)]
async fn a_classification_of_mail_at_the_same_instant_that_sorts_first_is_older(
    pool: Pool<Postgres>,
) -> Result<(), Report> {
    let repo = FocusPgRepository(pool);
    let at = Utc::now() - Duration::hours(1);
    let first = uuid::uuid!("00000000-0000-0000-0000-00000000f0a1");
    let second = uuid::uuid!("00000000-0000-0000-0000-00000000f0a2");
    assert!(repo.save(&record(INVOICE, second, at, 80)).await?);
    assert!(!repo.save(&record(INVOICE, first, at, 10)).await?);
    let classified = load_thread(&repo, INVOICE).await?.unwrap().classified;
    assert_eq!(classified.map(|stored| stored.message_id), Some(second));
    let stored = repo
        .focus_for_threads(&owner(), &[INVOICE], Utc::now(), Utc::now())
        .await?;
    assert_eq!(stored.get(&INVOICE).expect("stored").importance, 80);

    // The same message is decided again.
    assert!(repo.save(&record(INVOICE, second, at, 70)).await?);
    let stored = repo
        .focus_for_threads(&owner(), &[INVOICE], Utc::now(), Utc::now())
        .await?;
    assert_eq!(stored.get(&INVOICE).expect("stored").importance, 70);
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("email_focus"))
)]
async fn focus_list_is_the_owners_inbox_newest_first(pool: Pool<Postgres>) -> Result<(), Report> {
    let repo = FocusPgRepository(pool.clone());
    let now = Utc::now();
    let since = now - Duration::days(30);
    repo.save(&record(INVOICE, LATEST_MESSAGE, now, 10)).await?;
    repo.save(&record(BULK, Uuid::new_v4(), now, 90)).await?;
    // Archived threads leave Focus even with a stored verdict.
    repo.save(&record(ARCHIVED, Uuid::new_v4(), now, 99))
        .await?;
    // Someone else's inbox, not linked to the owner.
    repo.save(&FocusRecord {
        link_id: OTHER_LINK,
        ..record(OTHER_THREAD, Uuid::new_v4(), now, 95)
    })
    .await?;

    // Importance plays no part: mail from 20 hours ago at 10 comes before mail
    // from 3 days ago at 90, and the limit keeps the newer one.
    assert_eq!(
        repo.focus_thread_ids(&owner(), since, now, now, 10).await?,
        vec![INVOICE, BULK]
    );
    assert_eq!(
        repo.focus_thread_ids(&owner(), since, now, now, 1).await?,
        vec![INVOICE]
    );
    assert_eq!(
        repo.focus_thread_ids(&owner(), now - Duration::days(1), now, now, 10)
            .await?,
        vec![INVOICE]
    );

    // A newer message moves a thread up: Casey's mail an hour ago brings BULK
    // ahead of INVOICE's.
    insert_message(&pool, BULK, false, now - Duration::hours(1)).await?;
    assert_eq!(
        repo.focus_thread_ids(&owner(), since, now, now, 10).await?,
        vec![BULK, INVOICE]
    );
    assert_eq!(
        repo.focus_thread_ids(&owner(), since, now, now, 1).await?,
        vec![BULK]
    );

    // The other inbox's owner sees only their own thread.
    let stranger = MacroUserIdStr::try_from_email("other@elsewhere.example").unwrap();
    assert_eq!(
        repo.focus_thread_ids(&stranger, since, now, now, 10)
            .await?,
        vec![OTHER_THREAD]
    );
    assert!(
        repo.focus_for_threads(&stranger, &[INVOICE, BULK], now, now)
            .await?
            .is_empty()
    );
    assert_eq!(
        repo.focus_for_threads(&owner(), &[INVOICE, BULK, ARCHIVED], now, now)
            .await?
            .len(),
        3
    );
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../fixtures",
        scripts("email_focus", "email_focus_linked")
    )
)]
async fn focus_covers_inboxes_linked_to_the_owner(pool: Pool<Postgres>) -> Result<(), Report> {
    let repo = FocusPgRepository(pool);
    let now = Utc::now();
    repo.save(&FocusRecord {
        link_id: OTHER_LINK,
        ..record(OTHER_THREAD, Uuid::new_v4(), now, 70)
    })
    .await?;

    // The other inbox is linked to the owner's account, so its Focus is theirs too.
    assert_eq!(
        repo.focus_thread_ids(&owner(), now - Duration::days(30), now, now, 10)
            .await?,
        vec![OTHER_THREAD]
    );
    assert!(
        repo.focus_for_threads(&owner(), &[OTHER_THREAD], now, now)
            .await?
            .contains_key(&OTHER_THREAD)
    );
    Ok(())
}

/// The inbox in `inboxes` with id `link_id`.
fn inbox_of(inboxes: &[FocusInboxOwner], link_id: Uuid) -> &FocusInboxOwner {
    inboxes
        .iter()
        .find(|inbox| inbox.link_id == link_id)
        .expect("inbox listed")
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../fixtures",
        scripts("email_focus", "email_focus_linked")
    )
)]
async fn every_read_of_a_linked_inbox_names_the_user_it_is_linked_to(
    pool: Pool<Postgres>,
) -> Result<(), Report> {
    let repo = FocusPgRepository(pool);
    repo.save(&FocusRecord {
        link_id: OTHER_LINK,
        ..record(OTHER_THREAD, Uuid::new_v4(), Utc::now(), 70)
    })
    .await?;

    let linked = repo.thread_inbox(OTHER_THREAD).await?.expect("thread");
    assert_eq!(
        linked.owner,
        MacroUserIdStr::try_from_email("other@elsewhere.example").unwrap()
    );
    assert_eq!(linked.delegates, vec![owner()]);
    let own = repo.thread_inbox(INVOICE).await?.expect("thread");
    assert!(own.delegates.is_empty());

    repo.inbox_top_filled(OTHER_LINK, Utc::now()).await?;
    let progress = progress_of(&repo, OTHER_LINK).await?.expect("stored");
    assert_eq!(progress.inbox.delegates, vec![owner()]);
    let syncing = repo.syncing_inboxes().await?;
    assert_eq!(inbox_of(&syncing, OTHER_LINK).delegates, vec![owner()]);
    assert!(inbox_of(&syncing, OWNER_LINK).delegates.is_empty());
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../fixtures",
        scripts("email_focus", "email_focus_linked", "email_focus_linked_shared")
    )
)]
async fn a_mailbox_several_people_read_names_each_of_them_once(
    pool: Pool<Postgres>,
) -> Result<(), Report> {
    let repo = FocusPgRepository(pool);
    repo.save(&FocusRecord {
        link_id: OTHER_LINK,
        ..record(OTHER_THREAD, Uuid::new_v4(), Utc::now(), 70)
    })
    .await?;
    // Sorted, each once, and never the inbox's own owner.
    let readers = vec![
        MacroUserIdStr::try_from_email("assistant@acme.example").unwrap(),
        owner(),
    ];

    assert_eq!(
        repo.thread_inbox(OTHER_THREAD)
            .await?
            .expect("thread")
            .delegates,
        readers
    );
    repo.inbox_top_filled(OTHER_LINK, Utc::now()).await?;
    assert_eq!(
        progress_of(&repo, OTHER_LINK)
            .await?
            .expect("stored")
            .inbox
            .delegates,
        readers
    );
    assert_eq!(
        inbox_of(&repo.syncing_inboxes().await?, OTHER_LINK).delegates,
        readers
    );
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../fixtures",
        scripts("email_focus", "email_focus_waiting")
    )
)]
async fn a_thread_the_owner_answered_last_reaches_the_list_after_the_wait(
    pool: Pool<Postgres>,
) -> Result<(), Report> {
    project_threads(&pool).await?;
    let repo = FocusPgRepository(pool.clone());
    let worker = worker(&repo, Ok(LOW_ANSWERS.to_vec()));
    let queries = FocusQueries::new(repo.clone());

    // In the inbox, so the client shows it with no change: `done` is
    // `!inboxVisible`, and this thread's incoming mail keeps its INBOX label.
    let inbox = repo.thread_inbox(REPLIED_LAST).await?.expect("thread");
    assert!(inbox.inbox_visible);

    for thread in [REPLIED_LAST, REPLIED_YESTERDAY] {
        let ClassifyOutcome::Classified(verdict) = worker.classify_thread(thread).await? else {
            panic!("expected {thread} to be classified");
        };
        assert!(verdict.awaiting_reply);
    }
    let listed = queries.focus_thread_ids(&owner(), 30).await?;
    assert!(listed.contains(&REPLIED_LAST));
    assert!(!listed.contains(&REPLIED_YESTERDAY));

    let focus = queries
        .focus_for_threads(&owner(), &[REPLIED_LAST, REPLIED_YESTERDAY])
        .await?;
    let waiting = focus.get(&REPLIED_LAST).expect("stored");
    assert!(waiting.is_focus && waiting.needs_follow_up && !waiting.needs_reply);
    assert_eq!(waiting.importance, 55);
    let not_yet = focus.get(&REPLIED_YESTERDAY).expect("stored");
    assert!(!not_yet.is_focus && !not_yet.needs_follow_up);

    // Its signal score plays no part.
    sqlx::query!(
        "UPDATE email_threads SET is_signal = false WHERE id = $1",
        REPLIED_LAST
    )
    .execute(&pool)
    .await?;
    assert!(
        queries
            .focus_thread_ids(&owner(), 30)
            .await?
            .contains(&REPLIED_LAST)
    );

    // Editing a draft moves the thread's inbound time, as recompute_thread_metadata
    // does, but nobody wrote: it still waits and still reads as a follow-up.
    sqlx::query!(
        "UPDATE email_threads SET latest_inbound_message_ts = $1 WHERE id = $2",
        Utc::now(),
        REPLIED_LAST,
    )
    .execute(&pool)
    .await?;
    assert!(
        queries
            .focus_thread_ids(&owner(), 30)
            .await?
            .contains(&REPLIED_LAST)
    );
    let focus = queries.focus_for_threads(&owner(), &[REPLIED_LAST]).await?;
    let drafting = focus.get(&REPLIED_LAST).expect("stored");
    assert!(drafting.needs_follow_up && !drafting.needs_reply);

    // An answer ends the wait at once, ahead of the worker. Until the worker
    // reads it the thread keeps no label it no longer has.
    insert_message(&pool, REPLIED_LAST, false, Utc::now()).await?;
    assert!(
        !queries
            .focus_thread_ids(&owner(), 30)
            .await?
            .contains(&REPLIED_LAST)
    );
    let focus = queries.focus_for_threads(&owner(), &[REPLIED_LAST]).await?;
    let answered = focus.get(&REPLIED_LAST).expect("stored");
    assert!(!answered.is_focus && !answered.needs_follow_up);
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../fixtures",
        scripts("email_focus", "email_focus_waiting")
    )
)]
async fn the_owner_writing_again_restarts_the_wait(pool: Pool<Postgres>) -> Result<(), Report> {
    project_threads(&pool).await?;
    let repo = FocusPgRepository(pool.clone());
    let worker = worker(&repo, Ok(LOW_ANSWERS.to_vec()));
    let queries = FocusQueries::new(repo);
    worker.classify_thread(REPLIED_LAST).await?;
    assert!(
        queries
            .focus_thread_ids(&owner(), 30)
            .await?
            .contains(&REPLIED_LAST)
    );

    // Ahead of the worker, the stored row still describes the older message.
    insert_message(&pool, REPLIED_LAST, true, Utc::now()).await?;
    assert!(
        !queries
            .focus_thread_ids(&owner(), 30)
            .await?
            .contains(&REPLIED_LAST)
    );
    let focus = queries.focus_for_threads(&owner(), &[REPLIED_LAST]).await?;
    let restarted = focus.get(&REPLIED_LAST).expect("stored");
    assert!(!restarted.is_focus && !restarted.needs_follow_up);
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../fixtures",
        scripts("email_focus", "email_focus_waiting")
    )
)]
async fn an_answer_ends_the_wait_however_long_ago_it_came(
    pool: Pool<Postgres>,
) -> Result<(), Report> {
    project_threads(&pool).await?;
    let repo = FocusPgRepository(pool.clone());
    let worker = worker(&repo, Ok(LOW_ANSWERS.to_vec()));
    let queries = FocusQueries::new(repo);
    worker.classify_thread(REPLIED_LAST).await?;

    // Answered past the wait. Outside the signal inbox the worker can leave this
    // row as it is, so only who wrote last says the wait is over.
    insert_message(&pool, REPLIED_LAST, false, Utc::now() - Duration::days(4)).await?;
    assert!(
        !queries
            .focus_thread_ids(&owner(), 30)
            .await?
            .contains(&REPLIED_LAST)
    );
    let focus = queries.focus_for_threads(&owner(), &[REPLIED_LAST]).await?;
    let answered = focus.get(&REPLIED_LAST).expect("stored");
    assert!(!answered.is_focus && !answered.needs_follow_up);
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../fixtures",
        scripts("email_focus", "email_focus_waiting")
    )
)]
async fn a_thread_of_only_sent_mail_stays_out(pool: Pool<Postgres>) -> Result<(), Report> {
    project_threads(&pool).await?;
    let repo = FocusPgRepository(pool);
    let now = Utc::now();
    let since = now - Duration::days(30);

    let inbox = repo.thread_inbox(ONLY_SENT).await?.expect("thread");
    assert!(!inbox.inbox_visible);
    let stale = walk(&repo, OWNER_LINK, since, None, 100).await?;
    assert!(!stale.iter().any(|stale| stale.thread_id == ONLY_SENT));
    // Failing the classifier proves it was never asked.
    let worker = worker(&repo, Err(FocusClassifierError::Rejected));
    assert_eq!(
        worker.classify_thread(ONLY_SENT).await?,
        ClassifyOutcome::NotSignal
    );

    // Nothing classifies one, and a row could not bring it in anyway.
    let at = now - Duration::days(5);
    let mut waiting = record(ONLY_SENT, Uuid::new_v4(), at, 55);
    waiting.verdict.awaiting_reply = true;
    repo.save(&waiting).await?;
    assert!(
        !repo
            .focus_thread_ids(&owner(), since, now, now, 100)
            .await?
            .contains(&ONLY_SENT)
    );
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../fixtures",
        scripts("email_focus", "email_focus_waiting")
    )
)]
async fn done_threads_and_closed_exchanges_are_not_waiting(
    pool: Pool<Postgres>,
) -> Result<(), Report> {
    project_threads(&pool).await?;
    let repo = FocusPgRepository(pool);
    let now = Utc::now();
    let since = now - Duration::days(30);
    let worker = worker(&repo, Ok(LOW_ANSWERS.to_vec()));

    // Marked Done: out of the inbox, so never classified or listed.
    assert_eq!(
        worker.classify_thread(REPLIED_THEN_DONE).await?,
        ClassifyOutcome::NotSignal
    );
    let at = now - Duration::days(5);
    let mut waiting = record(REPLIED_THEN_DONE, Uuid::new_v4(), at, 55);
    waiting.verdict.awaiting_reply = true;
    repo.save(&waiting).await?;
    assert!(
        !repo
            .focus_thread_ids(&owner(), since, now, now, 100)
            .await?
            .contains(&REPLIED_THEN_DONE)
    );

    // "Thanks!" leaves nobody owing a reply.
    let ClassifyOutcome::Classified(verdict) = worker.classify_thread(CLOSED_WITH_THANKS).await?
    else {
        panic!("expected a classification");
    };
    assert!(!verdict.awaiting_reply);
    assert!(
        !repo
            .focus_thread_ids(&owner(), since, now, now, 100)
            .await?
            .contains(&CLOSED_WITH_THANKS)
    );
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../fixtures",
        scripts("email_focus", "email_focus_waiting")
    )
)]
async fn the_owners_answer_takes_a_thread_out_until_it_needs_following_up(
    pool: Pool<Postgres>,
) -> Result<(), Report> {
    project_threads(&pool).await?;
    let repo = FocusPgRepository(pool.clone());
    let now = Utc::now();
    // Worth reading on its own, so it earned Focus while Casey wrote last.
    let worker = worker(&repo, Ok(HIGH_ANSWERS.to_vec()));
    let ClassifyOutcome::Classified(verdict) = worker.classify_thread(REPLIED_YESTERDAY).await?
    else {
        panic!("expected a classification");
    };
    assert!(verdict.is_focus && verdict.awaiting_reply);

    // The owner answered yesterday: out, with no label, while the wait runs.
    let (listed, focus) = read_at(&repo, REPLIED_YESTERDAY, now).await?;
    assert!(!listed && !focus.is_focus && !focus.needs_reply && !focus.needs_follow_up);

    // Three days on with no answer it comes back, to follow up.
    let (listed, focus) = read_at(&repo, REPLIED_YESTERDAY, now + Duration::days(2)).await?;
    assert!(listed && focus.is_focus && focus.needs_follow_up && !focus.needs_reply);

    // An answer has it judged again, in at once ahead of the worker.
    insert_message(&pool, REPLIED_YESTERDAY, false, now).await?;
    let (listed, focus) = read_at(&repo, REPLIED_YESTERDAY, now).await?;
    assert!(listed && focus.is_focus && !focus.needs_follow_up);
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../fixtures",
        scripts("email_focus", "email_focus_waiting")
    )
)]
async fn its_due_day_brings_a_followed_up_thread_back_before_the_wait_ends(
    pool: Pool<Postgres>,
) -> Result<(), Report> {
    project_threads(&pool).await?;
    let repo = FocusPgRepository(pool.clone());
    let now = Utc::now();
    let tomorrow = (now + Duration::days(1)).date_naive();
    let due_dates = FixedDueDates {
        dates: ThreadDates {
            due_on: Some(tomorrow),
            event_on: None,
        },
        asked: Arc::default(),
    };
    let ClassifyOutcome::Classified(verdict) =
        due_date_worker(&repo, Ok(LOW_ANSWERS.to_vec()), &due_dates)
            .classify_thread(REPLIED_YESTERDAY)
            .await?
    else {
        panic!("expected a classification");
    };
    assert!(verdict.awaiting_reply);
    // With no zone for the owner, the day counts once it has begun everywhere.
    let due_at = tomorrow.and_hms_opt(12, 0, 0).expect("a time").and_utc();
    let stored = load_thread(&repo, REPLIED_YESTERDAY)
        .await?
        .and_then(|thread| thread.classified)
        .expect("stored");
    assert_eq!(stored.dates.due_at, Some(due_at));

    let (listed, focus) = read_at(&repo, REPLIED_YESTERDAY, due_at - Duration::minutes(1)).await?;
    assert!(!listed && !focus.is_focus);
    // The owner answered two days before: inside the wait, but due.
    let (listed, focus) = read_at(&repo, REPLIED_YESTERDAY, due_at).await?;
    assert!(listed && focus.is_focus && focus.needs_follow_up && !focus.needs_reply);

    // The owner writing again leaves the day to the worker's next read.
    insert_message(&pool, REPLIED_YESTERDAY, true, now).await?;
    let (listed, focus) = read_at(&repo, REPLIED_YESTERDAY, due_at).await?;
    assert!(!listed && !focus.is_focus);
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../fixtures",
        scripts("email_focus", "email_focus_waiting")
    )
)]
async fn a_closing_answer_never_comes_back(pool: Pool<Postgres>) -> Result<(), Report> {
    project_threads(&pool).await?;
    let repo = FocusPgRepository(pool.clone());
    let now = Utc::now();
    let due_dates = FixedDueDates {
        dates: ThreadDates {
            due_on: Some(now.date_naive()),
            event_on: None,
        },
        asked: Arc::default(),
    };
    let ClassifyOutcome::Classified(verdict) =
        due_date_worker(&repo, Ok(HIGH_ANSWERS.to_vec()), &due_dates)
            .classify_thread(CLOSED_WITH_THANKS)
            .await?
    else {
        panic!("expected a classification");
    };
    assert!(verdict.is_focus && !verdict.awaiting_reply);
    assert_eq!(due_dates.asked.load(Ordering::SeqCst), 1);

    // "Thanks!" five days ago: past the wait and the due day, still out.
    for at in [now, now + Duration::days(2)] {
        let (listed, focus) = read_at(&repo, CLOSED_WITH_THANKS, at).await?;
        assert!(!listed && !focus.is_focus && !focus.needs_follow_up);
    }
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("email_focus"))
)]
async fn a_thread_about_a_meeting_leaves_focus_once_the_meeting_is_over(
    pool: Pool<Postgres>,
) -> Result<(), Report> {
    let repo = FocusPgRepository(pool.clone());
    let now = Utc::now();
    let tomorrow = (now + Duration::days(1)).date_naive();
    let due_dates = FixedDueDates {
        dates: ThreadDates {
            due_on: None,
            event_on: Some(tomorrow),
        },
        asked: Arc::default(),
    };
    let answers = vec![0.9, 0.0, 0.0, 0.0, 0.0, 0.0, 0.9, 0.0, 0.0, 0.0];
    due_date_worker(&repo, Ok(answers), &due_dates)
        .classify_thread(INVOICE)
        .await?;
    // Over once the day after it has begun everywhere, with no zone for the owner.
    let over_at = (tomorrow + Duration::days(1))
        .and_hms_opt(12, 0, 0)
        .expect("a time")
        .and_utc();
    let stored = load_thread(&repo, INVOICE)
        .await?
        .and_then(|thread| thread.classified)
        .expect("stored");
    assert_eq!(stored.dates.event_over_at, Some(over_at));

    let (listed, focus) = read_at(&repo, INVOICE, over_at - Duration::minutes(1)).await?;
    assert!(listed && focus.is_focus && focus.needs_reply);
    let (listed, focus) = read_at(&repo, INVOICE, over_at).await?;
    assert!(!listed && !focus.is_focus && !focus.needs_reply && !focus.needs_follow_up);

    // Mail after the meeting leaves the thread to its verdict until that mail is
    // classified.
    insert_message(&pool, INVOICE, false, now).await?;
    let (listed, focus) = read_at(&repo, INVOICE, over_at).await?;
    assert!(listed && focus.is_focus);
    Ok(())
}

/// What a writer from before the dates does to a row: main's upsert, word for
/// word, classifying the thread's latest message with the stored verdict and the
/// due date it read. It sets `classified_at`, even for the message already
/// classified, and leaves the dates as they were.
async fn classify_as_an_older_writer(
    pool: &Pool<Postgres>,
    thread_id: Uuid,
    due_on: Option<NaiveDate>,
) -> Result<(), Report> {
    sqlx::query!(
        r#"
        INSERT INTO email_thread_focus (
            thread_id, link_id, classified_message_id, classified_message_ts, is_focus,
            category, importance, needs_reply, needs_follow_up, scores, model, classified_at,
            rule_version, pinned, awaiting_reply, calendar_hold_until, importance_rate, due_on
        )
        SELECT f.thread_id, f.link_id, latest.id, latest.at, f.is_focus, f.category,
               f.importance, f.needs_reply, f.needs_follow_up, f.scores, f.model,
               clock_timestamp(), f.rule_version, f.pinned, f.awaiting_reply,
               f.calendar_hold_until, f.importance_rate, $2
        FROM email_thread_focus f
        -- The message the worker takes as the latest, as `messages` picks it.
        CROSS JOIN LATERAL (
            SELECT m.id, COALESCE(m.internal_date_ts, m.created_at) AS at FROM email_messages m
            WHERE m.thread_id = f.thread_id
              AND NOT m.is_draft
              AND NOT EXISTS (
                  SELECT 1 FROM email_message_labels ml
                  JOIN email_labels l ON l.id = ml.label_id
                  WHERE ml.message_id = m.id AND l.name = 'TRASH'
              )
            ORDER BY COALESCE(m.internal_date_ts, m.created_at) DESC, m.id DESC
            LIMIT 1
        ) latest
        WHERE f.thread_id = $1
        ON CONFLICT (thread_id) DO UPDATE SET
            link_id = EXCLUDED.link_id,
            classified_message_id = EXCLUDED.classified_message_id,
            classified_message_ts = EXCLUDED.classified_message_ts,
            is_focus = EXCLUDED.is_focus,
            category = EXCLUDED.category,
            importance = EXCLUDED.importance,
            needs_reply = EXCLUDED.needs_reply,
            needs_follow_up = EXCLUDED.needs_follow_up,
            scores = EXCLUDED.scores,
            model = EXCLUDED.model,
            classified_at = EXCLUDED.classified_at,
            rule_version = EXCLUDED.rule_version,
            pinned = EXCLUDED.pinned,
            awaiting_reply = EXCLUDED.awaiting_reply,
            calendar_hold_until = EXCLUDED.calendar_hold_until,
            importance_rate = EXCLUDED.importance_rate,
            due_on = EXCLUDED.due_on
        WHERE email_thread_focus.classified_message_ts <= EXCLUDED.classified_message_ts
        "#,
        thread_id,
        due_on,
    )
    .execute(pool)
    .await?;
    Ok(())
}

async fn classified_message(pool: &Pool<Postgres>, thread_id: Uuid) -> Result<Uuid, Report> {
    Ok(sqlx::query_scalar!(
        "SELECT classified_message_id FROM email_thread_focus WHERE thread_id = $1",
        thread_id,
    )
    .fetch_one(pool)
    .await?)
}

/// During a rolling deploy, or after a rollback, a worker from before the dates
/// classifies newer mail; the dates it left behind belong to older mail.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../fixtures",
        scripts("email_focus", "email_focus_waiting")
    )
)]
async fn dates_count_only_for_the_mail_they_were_read_from(
    pool: Pool<Postgres>,
) -> Result<(), Report> {
    project_threads(&pool).await?;
    let repo = FocusPgRepository(pool.clone());
    let now = Utc::now();
    let tomorrow = (now + Duration::days(1)).date_naive();
    let begun_everywhere = |day: NaiveDate| day.and_hms_opt(12, 0, 0).expect("a time").and_utc();

    // A meeting that ends tomorrow, then fresh mail an older worker classified.
    let meeting = FixedDueDates {
        dates: ThreadDates {
            due_on: None,
            event_on: Some(tomorrow),
        },
        asked: Arc::default(),
    };
    let answers = vec![0.9, 0.0, 0.0, 0.0, 0.0, 0.0, 0.9, 0.0, 0.0, 0.0];
    due_date_worker(&repo, Ok(answers), &meeting)
        .classify_thread(INVOICE)
        .await?;
    let over_at = begun_everywhere(tomorrow + Duration::days(1));
    insert_message(&pool, INVOICE, false, now).await?;
    classify_as_an_older_writer(&pool, INVOICE, None).await?;
    let (listed, focus) = read_at(&repo, INVOICE, over_at).await?;
    assert!(listed && focus.is_focus);
    // Nor does the sweep carry them over when it decides the row again.
    let stored = load_thread(&repo, INVOICE)
        .await?
        .and_then(|thread| thread.classified)
        .expect("stored");
    assert_eq!(stored.dates.event_over_at, None);

    // A due day, then the owner writing again, classified by an older worker.
    let due = FixedDueDates {
        dates: ThreadDates {
            due_on: Some(tomorrow),
            event_on: None,
        },
        asked: Arc::default(),
    };
    due_date_worker(&repo, Ok(LOW_ANSWERS.to_vec()), &due)
        .classify_thread(REPLIED_YESTERDAY)
        .await?;
    let due_at = begun_everywhere(tomorrow);
    let (listed, _) = read_at(&repo, REPLIED_YESTERDAY, due_at).await?;
    assert!(listed);
    insert_message(&pool, REPLIED_YESTERDAY, true, now).await?;
    classify_as_an_older_writer(&pool, REPLIED_YESTERDAY, None).await?;
    let (listed, focus) = read_at(&repo, REPLIED_YESTERDAY, due_at).await?;
    assert!(!listed && !focus.is_focus && !focus.needs_follow_up);
    let stored = load_thread(&repo, REPLIED_YESTERDAY)
        .await?
        .and_then(|thread| thread.classified)
        .expect("stored");
    assert_eq!(stored.dates.due_at, None);
    Ok(())
}

/// The sweep and new mail each reach a thread, so a message can be classified
/// twice; when a worker from before the dates does it the second time, the
/// dates belong to a verdict that is no longer stored.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../fixtures",
        scripts("email_focus", "email_focus_waiting")
    )
)]
async fn dates_count_only_for_the_verdict_they_were_read_with(
    pool: Pool<Postgres>,
) -> Result<(), Report> {
    project_threads(&pool).await?;
    let repo = FocusPgRepository(pool.clone());
    let now = Utc::now();
    let tomorrow = (now + Duration::days(1)).date_naive();
    let begun_everywhere = |day: NaiveDate| day.and_hms_opt(12, 0, 0).expect("a time").and_utc();

    // A meeting that ends tomorrow; an older worker reads the same message again
    // and finds a deadline a week out.
    let meeting = FixedDueDates {
        dates: ThreadDates {
            due_on: None,
            event_on: Some(tomorrow),
        },
        asked: Arc::default(),
    };
    let answers = vec![0.9, 0.0, 0.0, 0.0, 0.0, 0.0, 0.9, 0.0, 0.0, 0.0];
    due_date_worker(&repo, Ok(answers), &meeting)
        .classify_thread(INVOICE)
        .await?;
    let over_at = begun_everywhere(tomorrow + Duration::days(1));
    let (listed, _) = read_at(&repo, INVOICE, over_at).await?;
    assert!(!listed);
    let classified = classified_message(&pool, INVOICE).await?;
    classify_as_an_older_writer(&pool, INVOICE, Some(tomorrow + Duration::days(7))).await?;
    assert_eq!(classified_message(&pool, INVOICE).await?, classified);
    let (listed, focus) = read_at(&repo, INVOICE, over_at).await?;
    assert!(listed && focus.is_focus);
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../fixtures",
        scripts("email_focus", "email_focus_waiting")
    )
)]
async fn a_due_day_counts_only_for_the_verdict_it_was_read_with(
    pool: Pool<Postgres>,
) -> Result<(), Report> {
    project_threads(&pool).await?;
    let repo = FocusPgRepository(pool.clone());
    let tomorrow = (Utc::now() + Duration::days(1)).date_naive();
    // A due day for the owner's reply; an older worker reads the same reply
    // again and finds none.
    let due = FixedDueDates {
        dates: ThreadDates {
            due_on: Some(tomorrow),
            event_on: None,
        },
        asked: Arc::default(),
    };
    due_date_worker(&repo, Ok(LOW_ANSWERS.to_vec()), &due)
        .classify_thread(REPLIED_YESTERDAY)
        .await?;
    let due_at = tomorrow.and_hms_opt(12, 0, 0).expect("a time").and_utc();
    let (listed, focus) = read_at(&repo, REPLIED_YESTERDAY, due_at).await?;
    assert!(listed && focus.needs_follow_up);
    let classified = classified_message(&pool, REPLIED_YESTERDAY).await?;
    classify_as_an_older_writer(&pool, REPLIED_YESTERDAY, None).await?;
    assert_eq!(
        classified_message(&pool, REPLIED_YESTERDAY).await?,
        classified
    );
    let (listed, focus) = read_at(&repo, REPLIED_YESTERDAY, due_at).await?;
    assert!(!listed && !focus.is_focus && !focus.needs_follow_up);
    // Nor does the sweep carry them over when it decides the row again.
    let stored = load_thread(&repo, REPLIED_YESTERDAY)
        .await?
        .and_then(|thread| thread.classified)
        .expect("stored");
    assert_eq!(stored.dates.due_at, None);
    Ok(())
}

/// The worker takes the latest message by time, then id, so mail at the very
/// instant of the classified message that sorts after it is newer mail.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../fixtures",
        scripts("email_focus", "email_focus_waiting")
    )
)]
async fn mail_at_the_same_instant_that_sorts_after_is_newer(
    pool: Pool<Postgres>,
) -> Result<(), Report> {
    project_threads(&pool).await?;
    let repo = FocusPgRepository(pool.clone());
    let tomorrow = (Utc::now() + Duration::days(1)).date_naive();
    let meeting = FixedDueDates {
        dates: ThreadDates {
            due_on: None,
            event_on: Some(tomorrow),
        },
        asked: Arc::default(),
    };
    let answers = vec![0.9, 0.0, 0.0, 0.0, 0.0, 0.0, 0.9, 0.0, 0.0, 0.0];
    due_date_worker(&repo, Ok(answers), &meeting)
        .classify_thread(INVOICE)
        .await?;
    let over_at = (tomorrow + Duration::days(1))
        .and_hms_opt(12, 0, 0)
        .expect("a time")
        .and_utc();
    let (listed, _) = read_at(&repo, INVOICE, over_at).await?;
    assert!(!listed);

    let classified = sqlx::query!(
        "SELECT classified_message_id, classified_message_ts FROM email_thread_focus \
         WHERE thread_id = $1",
        INVOICE,
    )
    .fetch_one(&pool)
    .await?;
    insert_message(&pool, INVOICE, false, classified.classified_message_ts).await?;
    let thread = load_thread(&repo, INVOICE).await?.expect("thread");
    assert_ne!(thread.messages[0].id, classified.classified_message_id);
    let (listed, focus) = read_at(&repo, INVOICE, over_at).await?;
    assert!(listed && focus.is_focus);
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../fixtures",
        scripts("email_focus", "email_focus_waiting")
    )
)]
async fn a_reschedule_reaches_focus_from_outside_the_signal_inbox(
    pool: Pool<Postgres>,
) -> Result<(), Report> {
    project_threads(&pool).await?;
    let repo = FocusPgRepository(pool);
    let now = Utc::now();
    let since = now - Duration::days(30);
    let worker = worker(&repo, Ok(LOW_ANSWERS.to_vec()));

    // Gmail filed these under Updates, so they are not signal threads.
    let reschedule = load_thread(&repo, RESCHEDULE).await?.expect("thread");
    assert!(!reschedule.is_signal);
    assert!(matches!(
        reschedule.messages[0].calendar_part,
        Some(CalendarPart::Change { .. })
    ));
    let rsvp = load_thread(&repo, RSVP).await?.expect("thread");
    assert_eq!(rsvp.messages[0].calendar_part, Some(CalendarPart::Rsvp));
    let file = load_thread(&repo, CALENDAR_FILE).await?.expect("thread");
    assert_eq!(file.messages[0].calendar_part, Some(CalendarPart::Unparsed));

    // The sweep finds only the change; the others have no reason to be read.
    let stale = walk(&repo, OWNER_LINK, since, None, 100)
        .await?
        .into_iter()
        .map(|stale| stale.thread_id)
        .collect::<Vec<_>>();
    assert!(stale.contains(&RESCHEDULE));
    for other in [RSVP, CALENDAR_FILE, NOISE] {
        assert!(!stale.contains(&other), "{other}");
    }

    let ClassifyOutcome::Classified(verdict) = worker.classify_thread(RESCHEDULE).await? else {
        panic!("expected the reschedule to be classified");
    };
    assert!(verdict.calendar_hold_until.is_some());
    assert!(!verdict.is_focus);
    // None of these is key mail, so none reaches the classifier.
    for other in [RSVP, CALENDAR_FILE, NOISE] {
        assert_eq!(
            worker.classify_thread(other).await?,
            ClassifyOutcome::NotSignal,
            "{other}"
        );
    }

    let listed = repo
        .focus_thread_ids(&owner(), since, now, now, 100)
        .await?;
    assert_eq!(listed, vec![RESCHEDULE]);
    let focus = repo
        .focus_for_threads(&owner(), &[RESCHEDULE], now, now)
        .await?;
    let held = focus.get(&RESCHEDULE).expect("stored");
    assert!(held.is_focus);
    assert_eq!(held.category, FocusCategory::Calendar);
    assert_eq!(held.importance, 50);
    Ok(())
}

fn invite(method: InvitationMethod, sequence: u32, end: DateTime<Utc>) -> CalendarInvitation {
    CalendarInvitation {
        id: macro_uuid::generate_uuid_v7().to_string(),
        uid: "event@numbers.example".to_owned(),
        method,
        sequence,
        dtstamp: None,
        last_modified: None,
        status: None,
        recurrence_id: None,
        recurrence_id_raw: None,
        title: None,
        organizer: None,
        attendees: Vec::new(),
        comment: None,
        location: None,
        description: None,
        start: None,
        end: Some(InvitationDateTime::Zoned {
            value: end.to_rfc3339(),
            time_zone: "UTC".to_owned(),
        }),
        recurrence: Some(Vec::new()),
        conference_url: None,
    }
}

/// A new thread holding one message from a stranger, received `at`, with what
/// ingestion would store for it. Filed under Updates it is outside the signal
/// inbox, so only what the message is can bring it in.
async fn notice_thread(
    pool: &Pool<Postgres>,
    subject: &str,
    invite: Option<CalendarInvitation>,
    at: DateTime<Utc>,
    filed_under_updates: bool,
) -> Result<Uuid, Report> {
    let thread_id = macro_uuid::generate_uuid_v7();
    let message_id = macro_uuid::generate_uuid_v7();
    sqlx::query!(
        r#"
        INSERT INTO email_threads (id, link_id, inbox_visible, is_read, is_signal, created_at, updated_at)
        VALUES ($1, $2, false, true, false, NOW(), NOW())
        "#,
        thread_id,
        OWNER_LINK,
    )
    .execute(pool)
    .await?;
    sqlx::query!(
        r#"
        INSERT INTO email_messages (
            id, thread_id, link_id, provider_id, is_sent, from_contact_id, internal_date_ts,
            subject, body_text, has_attachments, is_read, is_starred, is_draft, created_at, updated_at
        )
        VALUES ($1, $2, $3, $4, false, $5, $6, $7, '', false, true, false, false, NOW(), NOW())
        "#,
        message_id,
        thread_id,
        OWNER_LINK,
        message_id.to_string(),
        STRANGER,
        at,
        subject,
    )
    .execute(pool)
    .await?;
    let mut labels = vec![INBOX_LABEL];
    labels.extend(filed_under_updates.then_some(UPDATES_LABEL));
    for label in labels {
        sqlx::query!(
            "INSERT INTO email_message_labels (message_id, label_id) VALUES ($1, $2)",
            message_id,
            label,
        )
        .execute(pool)
        .await?;
    }
    if let Some(invite) = invite {
        sqlx::query!(
            r#"
            INSERT INTO email_message_calendar_invites (message_id, component_id, snapshot)
            VALUES ($1, $2, $3)
            "#,
            message_id,
            invite.id,
            serde_json::to_value(&invite)?,
        )
        .execute(pool)
        .await?;
    }
    let mut conn = pool.acquire().await?;
    email_db_client::threads::update::recompute_thread_metadata(&mut conn, thread_id, OWNER_LINK)
        .await?;
    Ok(thread_id)
}

/// Whether the list holds `thread` at `now`, and how it reads then.
async fn read_at(
    repo: &FocusPgRepository,
    thread: Uuid,
    now: DateTime<Utc>,
) -> Result<(bool, ThreadFocus), Report> {
    let since = now - Duration::days(90);
    let waiting_before = now - Duration::days(3);
    let listed = repo
        .focus_thread_ids(&owner(), since, waiting_before, now, 100)
        .await?
        .contains(&thread);
    let focus = repo
        .focus_for_threads(&owner(), &[thread], waiting_before, now)
        .await?;
    Ok((listed, focus.get(&thread).expect("stored").clone()))
}

async fn is_stale(repo: &FocusPgRepository, thread: Uuid) -> Result<bool, Report> {
    let since = Utc::now() - Duration::days(30);
    let stale = walk(repo, OWNER_LINK, since, None, 100).await?;
    Ok(stale.iter().any(|stale| stale.thread_id == thread))
}

/// A change for an event that isn't over: found, classified, listed as Calendar.
async fn assert_held(repo: &FocusPgRepository, thread: Uuid) -> Result<(), Report> {
    assert!(is_stale(repo, thread).await?);
    let verdict = worker(repo, Ok(LOW_ANSWERS.to_vec()))
        .classify_thread(thread)
        .await?;
    assert!(matches!(verdict, ClassifyOutcome::Classified(_)));
    let (listed, focus) = read_at(repo, thread, Utc::now()).await?;
    assert!(listed && focus.is_focus);
    assert_eq!(focus.category, FocusCategory::Calendar);
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../fixtures",
        scripts("email_focus", "email_focus_waiting")
    )
)]
async fn an_upcoming_reschedule_is_in_until_the_event_is_over(
    pool: Pool<Postgres>,
) -> Result<(), Report> {
    let repo = FocusPgRepository(pool.clone());
    let now = Utc::now();
    let end = now + Duration::days(2);
    let thread = notice_thread(
        &pool,
        "Moved: Demo",
        Some(invite(InvitationMethod::Request, 2, end)),
        now - Duration::hours(1),
        true,
    )
    .await?;
    assert_held(&repo, thread).await?;

    let (listed, focus) = read_at(&repo, thread, end - Duration::minutes(1)).await?;
    assert!(listed && focus.is_focus);
    assert_eq!(focus.category, FocusCategory::Calendar);

    // Over: both reads agree it is out, and it no longer reads as Calendar.
    let (listed, focus) = read_at(&repo, thread, end).await?;
    assert!(!listed && !focus.is_focus);
    assert!(!focus.needs_reply && !focus.needs_follow_up);
    assert_ne!(focus.category, FocusCategory::Calendar);
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../fixtures",
        scripts("email_focus", "email_focus_waiting")
    )
)]
async fn a_held_thread_that_needs_a_reply_loses_the_flag_with_the_hold(
    pool: Pool<Postgres>,
) -> Result<(), Report> {
    let repo = FocusPgRepository(pool.clone());
    let now = Utc::now();
    let end = now + Duration::days(2);
    let thread = notice_thread(
        &pool,
        "Moved: Demo",
        Some(invite(InvitationMethod::Request, 2, end)),
        now - Duration::hours(1),
        true,
    )
    .await?;
    // Reads as automated, yet Jev says it asks the owner something.
    let asks = worker(
        &repo,
        Ok(vec![0.05, 0.0, 0.9, 0.0, 0.0, 0.0, 0.9, 0.0, 0.0, 0.0]),
    );
    assert!(matches!(
        asks.classify_thread(thread).await?,
        ClassifyOutcome::Classified(_)
    ));
    let (_, focus) = read_at(&repo, thread, now).await?;
    assert!(focus.is_focus && focus.needs_reply);

    let (_, focus) = read_at(&repo, thread, end).await?;
    assert!(!focus.is_focus && !focus.needs_reply);
    Ok(())
}

/// The owner's own message is never one to reply to, even on a thread a
/// calendar change holds in Focus: a row classified at the owner's answer to
/// the notice, with the hold and a follow-up flagged, reads without a label.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../fixtures",
        scripts("email_focus", "email_focus_waiting")
    )
)]
async fn a_held_thread_the_owner_wrote_last_never_needs_a_reply(
    pool: Pool<Postgres>,
) -> Result<(), Report> {
    let repo = FocusPgRepository(pool.clone());
    let now = Utc::now();
    let end = now + Duration::days(2);
    let answered_at = now - Duration::hours(1);
    let thread = notice_thread(
        &pool,
        "Moved: Demo",
        Some(invite(InvitationMethod::Request, 2, end)),
        answered_at - Duration::minutes(1),
        false,
    )
    .await?;
    insert_message(&pool, thread, true, answered_at).await?;
    let answer = sqlx::query_scalar!(
        "SELECT id FROM email_messages WHERE thread_id = $1 AND is_sent",
        thread
    )
    .fetch_one(&pool)
    .await?;
    let mut held = record(thread, answer, answered_at, 50);
    held.verdict.calendar_hold_until = Some(end);
    held.verdict.needs_reply = false;
    held.verdict.needs_follow_up = true;
    assert!(repo.save(&held).await?);

    let (listed, focus) = read_at(&repo, thread, now).await?;
    assert!(listed && focus.is_focus);
    assert!(!focus.needs_reply && !focus.needs_follow_up);
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../fixtures",
        scripts("email_focus", "email_focus_waiting")
    )
)]
async fn a_new_invite_stays_out(pool: Pool<Postgres>) -> Result<(), Report> {
    let repo = FocusPgRepository(pool.clone());
    let now = Utc::now();
    let at = now - Duration::hours(1);
    let upcoming = now + Duration::days(2);
    let refuses = worker(&repo, Err(FocusClassifierError::Rejected));
    let earns = worker(&repo, Ok(HIGH_ANSWERS.to_vec()));

    // Outside the signal inbox: never found, never read by the classifier.
    for thread in [
        notice_thread(
            &pool,
            "Demo",
            Some(invite(InvitationMethod::Request, 0, upcoming)),
            at,
            true,
        )
        .await?,
        notice_thread(&pool, "Invitation: Demo @ Thu", None, at, true).await?,
        notice_thread(&pool, "New event: Demo", None, at, true).await?,
    ] {
        assert!(!is_stale(&repo, thread).await?);
        assert_eq!(
            refuses.classify_thread(thread).await?,
            ClassifyOutcome::NotSignal
        );
    }

    // In the signal inbox: out however much Jev likes it. Calendar names why.
    let thread = notice_thread(
        &pool,
        "Invitation: Demo @ Thu",
        Some(invite(InvitationMethod::Request, 0, upcoming)),
        at,
        false,
    )
    .await?;
    let ClassifyOutcome::Classified(verdict) = earns.classify_thread(thread).await? else {
        panic!("expected a classification");
    };
    assert!(!verdict.is_focus && verdict.calendar_hold_until.is_none());
    let (listed, focus) = read_at(&repo, thread, now).await?;
    assert!(!listed && !focus.is_focus);
    assert_eq!(focus.category, FocusCategory::Calendar);
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../fixtures",
        scripts("email_focus", "email_focus_waiting")
    )
)]
async fn an_update_to_an_event_already_over_stays_out(pool: Pool<Postgres>) -> Result<(), Report> {
    let repo = FocusPgRepository(pool.clone());
    let now = Utc::now();
    let at = now - Duration::hours(3);
    let over = now - Duration::hours(1);

    // Outside the signal inbox the sweep reads it, and the classifier never does.
    let outside = notice_thread(
        &pool,
        "Updated invitation: Demo",
        Some(invite(InvitationMethod::Request, 1, over)),
        at,
        true,
    )
    .await?;
    assert_eq!(
        worker(&repo, Err(FocusClassifierError::Rejected))
            .classify_thread(outside)
            .await?,
        ClassifyOutcome::NotSignal
    );

    // In the signal inbox with nothing else going for it: out.
    let signal = notice_thread(
        &pool,
        "Updated invitation: Demo",
        Some(invite(InvitationMethod::Request, 1, over)),
        at,
        false,
    )
    .await?;
    let low = worker(&repo, Ok(LOW_ANSWERS.to_vec()));
    assert!(matches!(
        low.classify_thread(signal).await?,
        ClassifyOutcome::Classified(_)
    ));
    let (listed, focus) = read_at(&repo, signal, now).await?;
    assert!(!listed && !focus.is_focus);
    assert_ne!(focus.category, FocusCategory::Calendar);
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../fixtures",
        scripts("email_focus", "email_focus_waiting")
    )
)]
async fn a_notice_leaves_focus_once_its_event_is_over_whatever_else_it_reads_as(
    pool: Pool<Postgres>,
) -> Result<(), Report> {
    let repo = FocusPgRepository(pool.clone());
    let now = Utc::now();
    let end = now + Duration::days(2);
    let high = worker(&repo, Ok(HIGH_ANSWERS.to_vec()));

    // Jev says it is worth reading, so it earns Focus on its own too.
    let signal = notice_thread(
        &pool,
        "Rescheduled: Demo",
        Some(invite(InvitationMethod::Request, 1, end)),
        now - Duration::hours(1),
        false,
    )
    .await?;
    let ClassifyOutcome::Classified(verdict) = high.classify_thread(signal).await? else {
        panic!("expected a classification");
    };
    assert!(verdict.is_focus);
    let (listed, focus) = read_at(&repo, signal, now).await?;
    assert!(listed && focus.is_focus);
    assert_eq!(focus.category, FocusCategory::Calendar);
    let (listed, focus) = read_at(&repo, signal, end).await?;
    assert!(!listed && !focus.is_focus && !focus.needs_reply && !focus.needs_follow_up);

    // A person writing after it has the thread judged again: in once more,
    // as its sender's category, since Calendar means a live change.
    insert_message(&pool, signal, false, now).await?;
    let (listed, focus) = read_at(&repo, signal, end).await?;
    assert!(listed && focus.is_focus);
    assert_eq!(focus.category, FocusCategory::Other);

    // Outside the signal inbox only the hold had it in.
    let outside = notice_thread(
        &pool,
        "Rescheduled: Demo",
        Some(invite(InvitationMethod::Request, 1, end)),
        now - Duration::hours(1),
        true,
    )
    .await?;
    high.classify_thread(outside).await?;
    let (listed, focus) = read_at(&repo, outside, now).await?;
    assert!(listed && focus.is_focus);
    let (listed, focus) = read_at(&repo, outside, end).await?;
    assert!(!listed && !focus.is_focus);
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../fixtures",
        scripts("email_focus", "email_focus_waiting")
    )
)]
async fn a_change_subject_on_a_first_revision_holds_by_the_events_own_time(
    pool: Pool<Postgres>,
) -> Result<(), Report> {
    let repo = FocusPgRepository(pool.clone());
    let now = Utc::now();
    let at = now - Duration::hours(1);

    // Further ahead than the fallback: still held when the fallback would have ended.
    let end = now + Duration::days(20);
    let ahead = notice_thread(
        &pool,
        "Updated invitation: Demo",
        Some(invite(InvitationMethod::Request, 0, end)),
        at,
        true,
    )
    .await?;
    assert_held(&repo, ahead).await?;
    let (listed, _) = read_at(&repo, ahead, now + Duration::days(10)).await?;
    assert!(listed);
    let (listed, _) = read_at(&repo, ahead, end).await?;
    assert!(!listed);

    // Already over: not held at all, and the classifier is never asked.
    let over = notice_thread(
        &pool,
        "Updated invitation: Demo",
        Some(invite(
            InvitationMethod::Request,
            0,
            now - Duration::minutes(5),
        )),
        at,
        true,
    )
    .await?;
    assert_eq!(
        worker(&repo, Err(FocusClassifierError::Rejected))
            .classify_thread(over)
            .await?,
        ClassifyOutcome::NotSignal
    );
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../fixtures",
        scripts("email_focus", "email_focus_waiting")
    )
)]
async fn a_held_thread_marked_done_leaves_focus(pool: Pool<Postgres>) -> Result<(), Report> {
    let repo = FocusPgRepository(pool.clone());
    let now = Utc::now();
    let thread = notice_thread(
        &pool,
        "Rescheduled: Demo",
        Some(invite(
            InvitationMethod::Request,
            1,
            now + Duration::days(2),
        )),
        now - Duration::hours(1),
        true,
    )
    .await?;
    assert_held(&repo, thread).await?;
    sqlx::query!(
        "UPDATE email_threads SET inbox_visible = false WHERE id = $1",
        thread
    )
    .execute(&pool)
    .await?;
    let (listed, focus) = read_at(&repo, thread, now).await?;
    assert!(!listed && !focus.is_focus);
    assert_ne!(focus.category, FocusCategory::Calendar);
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../fixtures",
        scripts("email_focus", "email_focus_waiting")
    )
)]
async fn the_sweep_ignores_a_change_only_in_the_owners_mail_or_a_draft(
    pool: Pool<Postgres>,
) -> Result<(), Report> {
    let repo = FocusPgRepository(pool.clone());
    let now = Utc::now();
    for (is_sent, is_draft) in [(false, true), (true, false)] {
        let thread = notice_thread(&pool, "Lunch?", None, now - Duration::hours(2), true).await?;
        let id = macro_uuid::generate_uuid_v7();
        sqlx::query!(
            r#"
            INSERT INTO email_messages (
                id, thread_id, link_id, provider_id, is_sent, from_contact_id, internal_date_ts,
                subject, body_text, has_attachments, is_read, is_starred, is_draft, created_at, updated_at
            )
            VALUES ($1, $2, $3, $4, $5, $6, $7, 'Rescheduled: Demo', '', false, true, false, $8, NOW(), NOW())
            "#,
            id,
            thread,
            OWNER_LINK,
            id.to_string(),
            is_sent,
            STRANGER,
            now - Duration::hours(1),
            is_draft,
        )
        .execute(&pool)
        .await?;
        assert!(!is_stale(&repo, thread).await?, "{is_sent} {is_draft}");
    }
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../fixtures",
        scripts("email_focus", "email_focus_waiting")
    )
)]
async fn a_cancellation_is_in(pool: Pool<Postgres>) -> Result<(), Report> {
    let repo = FocusPgRepository(pool.clone());
    let now = Utc::now();
    let end = now + Duration::days(2);
    let thread = notice_thread(
        &pool,
        "Demo",
        Some(invite(InvitationMethod::Cancel, 0, end)),
        now - Duration::hours(1),
        true,
    )
    .await?;
    assert_held(&repo, thread).await?;
    let (listed, _) = read_at(&repo, thread, end).await?;
    assert!(!listed);
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../fixtures",
        scripts("email_focus", "email_focus_waiting")
    )
)]
async fn a_counter_proposal_is_in(pool: Pool<Postgres>) -> Result<(), Report> {
    let repo = FocusPgRepository(pool.clone());
    let now = Utc::now();
    let end = now + Duration::days(2);
    let thread = notice_thread(
        &pool,
        "Demo",
        Some(invite(InvitationMethod::Counter, 0, end)),
        now - Duration::hours(1),
        true,
    )
    .await?;
    assert_held(&repo, thread).await?;
    let (listed, _) = read_at(&repo, thread, end).await?;
    assert!(!listed);
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../fixtures",
        scripts("email_focus", "email_focus_waiting")
    )
)]
async fn a_series_or_a_subject_alone_holds_for_a_week_after_the_notice(
    pool: Pool<Postgres>,
) -> Result<(), Report> {
    let repo = FocusPgRepository(pool.clone());
    let now = Utc::now();
    let at = now - Duration::hours(1);
    // The series began long ago, so its own dates say nothing about what's ahead.
    let mut series = invite(InvitationMethod::Request, 3, now - Duration::days(200));
    series.recurrence = Some(vec!["RRULE:FREQ=WEEKLY".to_owned()]);
    let mut wall_time = invite(InvitationMethod::Cancel, 0, now);
    wall_time.end = Some(InvitationDateTime::Unresolved {
        value: "2026-11-05T11:00:00".to_owned(),
        time_zone: None,
    });
    for thread in [
        notice_thread(&pool, "Standup", Some(series), at, true).await?,
        notice_thread(&pool, "Standup", Some(wall_time), at, true).await?,
        notice_thread(&pool, "Rescheduled: Demo", None, at, true).await?,
        notice_thread(&pool, "Canceled event: Demo", None, at, true).await?,
    ] {
        assert_held(&repo, thread).await?;
        let last = at + Duration::days(7);
        let (listed, _) = read_at(&repo, thread, last - Duration::minutes(1)).await?;
        assert!(listed);
        let (listed, focus) = read_at(&repo, thread, last).await?;
        assert!(!listed && !focus.is_focus);
    }
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../fixtures",
        scripts("email_focus", "email_focus_waiting")
    )
)]
async fn a_person_writing_after_a_notice_makes_it_a_conversation(
    pool: Pool<Postgres>,
) -> Result<(), Report> {
    let repo = FocusPgRepository(pool.clone());
    let now = Utc::now();
    let at = now - Duration::hours(2);
    let end = now + Duration::days(2);
    let low = worker(&repo, Ok(LOW_ANSWERS.to_vec()));
    let high = worker(&repo, Ok(HIGH_ANSWERS.to_vec()));

    // A change: the reply ends the hold right away, ahead of the worker.
    let outside = notice_thread(
        &pool,
        "Rescheduled: Demo",
        Some(invite(InvitationMethod::Request, 1, end)),
        at,
        true,
    )
    .await?;
    assert_held(&repo, outside).await?;
    insert_message_from(&pool, outside, STRANGER, false, now - Duration::hours(1)).await?;
    let (listed, focus) = read_at(&repo, outside, now).await?;
    assert!(!listed && !focus.is_focus);
    assert_ne!(focus.category, FocusCategory::Calendar);
    // Filed outside the signal inbox, the conversation is no key mail either.
    assert_eq!(
        low.classify_thread(outside).await?,
        ClassifyOutcome::NotSignal
    );

    // In the signal inbox it takes the normal rule, whichever way that goes.
    let signal = notice_thread(
        &pool,
        "Rescheduled: Demo",
        Some(invite(InvitationMethod::Request, 1, end)),
        at,
        false,
    )
    .await?;
    insert_message_from(&pool, signal, STRANGER, false, now - Duration::hours(1)).await?;
    let ClassifyOutcome::Classified(verdict) = low.classify_thread(signal).await? else {
        panic!("expected a classification");
    };
    assert!(!verdict.is_focus && verdict.calendar_hold_until.is_none());
    let (listed, _) = read_at(&repo, signal, now).await?;
    assert!(!listed);

    // A hold already stored is gone with the reclassification, not just hidden.
    let held = notice_thread(
        &pool,
        "Rescheduled: Demo",
        Some(invite(InvitationMethod::Request, 1, end)),
        at,
        false,
    )
    .await?;
    assert_held(&repo, held).await?;
    insert_message_from(&pool, held, STRANGER, false, now - Duration::hours(1)).await?;
    assert!(matches!(
        low.classify_thread(held).await?,
        ClassifyOutcome::Classified(_)
    ));
    let (listed, focus) = read_at(&repo, held, now).await?;
    assert!(!listed && !focus.is_focus);

    // New invites and RSVPs are no veto once someone has written after them.
    for (subject, invite) in [
        (
            "Invitation: Demo",
            Some(invite(InvitationMethod::Request, 0, end)),
        ),
        (
            "Accepted: Demo",
            Some(invite(InvitationMethod::Reply, 0, end)),
        ),
    ] {
        let thread = notice_thread(&pool, subject, invite, at, false).await?;
        insert_message_from(&pool, thread, STRANGER, false, now - Duration::hours(1)).await?;
        let ClassifyOutcome::Classified(verdict) = high.classify_thread(thread).await? else {
            panic!("expected a classification");
        };
        assert!(verdict.is_focus, "{subject}");
        let (listed, focus) = read_at(&repo, thread, now).await?;
        assert!(listed, "{subject}");
        assert_eq!(focus.category, FocusCategory::Other, "{subject}");
    }
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../fixtures",
        scripts("email_focus", "email_focus_waiting")
    )
)]
async fn the_owner_answering_a_notice_ends_the_hold(pool: Pool<Postgres>) -> Result<(), Report> {
    let repo = FocusPgRepository(pool.clone());
    let now = Utc::now();
    let end = now + Duration::days(20);
    let thread = notice_thread(
        &pool,
        "Rescheduled: Demo",
        Some(invite(InvitationMethod::Request, 1, end)),
        now - Duration::days(6),
        true,
    )
    .await?;
    assert_held(&repo, thread).await?;

    // Ahead of the worker, and whatever it later makes of the answer.
    insert_message(&pool, thread, true, now - Duration::days(5)).await?;
    let (listed, focus) = read_at(&repo, thread, now).await?;
    assert!(!listed && !focus.is_focus);
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../fixtures",
        scripts("email_focus", "email_focus_waiting")
    )
)]
async fn mail_from_a_recent_contact_is_found_and_pinned_outside_the_signal_inbox(
    pool: Pool<Postgres>,
) -> Result<(), Report> {
    project_threads(&pool).await?;
    let repo = FocusPgRepository(pool);
    let now = Utc::now();
    let since = now - Duration::days(30);

    // No event covers mail from before an inbox was enabled: the sweep finds it.
    let thread = load_thread(&repo, RECENT_CONTACT).await?.expect("thread");
    assert!(!thread.is_signal);
    let stale = walk(&repo, OWNER_LINK, since, None, 100).await?;
    assert!(stale.iter().any(|stale| stale.thread_id == RECENT_CONTACT));

    let worker = worker(
        &repo,
        Ok(vec![0.05, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
    );
    let ClassifyOutcome::Classified(verdict) = worker.classify_thread(RECENT_CONTACT).await? else {
        panic!("expected the recent contact's mail to be classified");
    };
    assert!(verdict.is_focus && verdict.pinned);
    assert!(
        repo.focus_thread_ids(&owner(), since, now, now, 100)
            .await?
            .contains(&RECENT_CONTACT)
    );
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../fixtures",
        scripts("email_focus", "email_focus_waiting")
    )
)]
async fn a_read_of_recent_mail_leaves_older_threads_but_signal_ones(
    pool: Pool<Postgres>,
) -> Result<(), Report> {
    project_threads(&pool).await?;
    let repo = FocusPgRepository(pool.clone());
    let now = Utc::now();
    let since = now - Duration::days(30);
    let stale = async |mail_since| -> Result<Vec<Uuid>, Report> {
        Ok(walk(&repo, OWNER_LINK, since, mail_since, 100)
            .await?
            .into_iter()
            .map(|stale| stale.thread_id)
            .collect())
    };

    // Read in full: a recent contact's mail and a calendar change from a
    // day ago, and the signal threads.
    let full = stale(None).await?;
    for thread in [RECENT_CONTACT, RESCHEDULE, INVOICE, BULK] {
        assert!(full.contains(&thread), "{thread}");
    }

    // Mail from the last hours only: the signal threads, whatever their mail's
    // age, and nothing the full read leaves out.
    let recent = stale(Some(now - Duration::hours(12))).await?;
    for thread in [INVOICE, BULK] {
        assert!(recent.contains(&thread), "{thread}");
    }
    for thread in [RECENT_CONTACT, RESCHEDULE] {
        assert!(!recent.contains(&thread), "{thread}");
    }
    assert!(recent.iter().all(|thread| full.contains(thread)));

    // New mail from the recent contact: the thread is read again, with the
    // same checks as in full.
    insert_message(&pool, RECENT_CONTACT, false, now - Duration::hours(1)).await?;
    let mut conn = pool.acquire().await?;
    email_db_client::threads::update::recompute_thread_metadata(
        &mut conn,
        RECENT_CONTACT,
        OWNER_LINK,
    )
    .await?;
    assert!(
        stale(Some(now - Duration::hours(12)))
            .await?
            .contains(&RECENT_CONTACT)
    );
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../fixtures",
        scripts("email_focus", "email_focus_waiting")
    )
)]
async fn only_mail_the_owner_sent_lately_makes_a_sender_a_recent_contact(
    pool: Pool<Postgres>,
) -> Result<(), Report> {
    only_sent_mail_makes_noise_a_recent_contact(pool).await
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../fixtures",
        scripts("email_focus", "email_focus_waiting")
    )
)]
async fn a_sender_named_on_many_messages_is_judged_by_the_same_sent_mail(
    pool: Pool<Postgres>,
) -> Result<(), Report> {
    // A list address is a recipient of every message through it, in any
    // inbox: past the probe limit, the sender is looked up in the owner's
    // recent recipients instead, with the same answers.
    sqlx::query!(
        "INSERT INTO email_messages (id, thread_id, link_id, is_sent, is_draft, from_contact_id,
                                     internal_date_ts, subject)
         SELECT ('00000000-0000-0000-0000-' || lpad(to_hex(x'a0000'::int + g), 12, '0'))::uuid,
                '00000000-0000-0000-0000-00000000f207', '00000000-0000-0000-0000-000000000f02',
                false, false, '00000000-0000-0000-0000-0000000cf006', NOW() - INTERVAL '2 days', 'Weekly numbers'
         FROM generate_series(1, $1::bigint) g",
        ADDRESSED_PROBE_LIMIT + 1,
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        "INSERT INTO email_message_recipients (message_id, contact_id, recipient_type)
         SELECT ('00000000-0000-0000-0000-' || lpad(to_hex(x'a0000'::int + g), 12, '0'))::uuid,
                '00000000-0000-0000-0000-0000000cf006', 'TO'
         FROM generate_series(1, $1::bigint) g",
        ADDRESSED_PROBE_LIMIT + 1,
    )
    .execute(&pool)
    .await?;
    only_sent_mail_makes_noise_a_recent_contact(pool).await
}

async fn only_sent_mail_makes_noise_a_recent_contact(pool: Pool<Postgres>) -> Result<(), Report> {
    project_threads(&pool).await?;
    let repo = FocusPgRepository(pool.clone());
    // The newsletter's sender is on mail the owner received, as a list address
    // is on every message sent through it: that alone doesn't count.
    sqlx::query!(
        "INSERT INTO email_message_recipients (message_id, contact_id, recipient_type)
         VALUES ('00000000-0000-0000-0000-00000000f611', '00000000-0000-0000-0000-0000000cf006', 'CC')",
    )
    .execute(&pool)
    .await?;
    assert!(!is_stale(&repo, NOISE).await?);

    // Mail to the sender counts once it is sent, not drafted, and only from
    // the last RECENT_CONTACT_DAYS before the window.
    let note = |id: &'static str, days: i64, is_draft: bool| {
        let pool = pool.clone();
        async move {
            let id = Uuid::parse_str(id)?;
            sqlx::query!(
                "INSERT INTO email_messages (id, thread_id, link_id, is_sent, is_draft, from_contact_id,
                                             internal_date_ts, subject)
                 VALUES ($1, '00000000-0000-0000-0000-00000000f305', '00000000-0000-0000-0000-000000000f01',
                         NOT $3, $3, '00000000-0000-0000-0000-0000000cf002', NOW() - make_interval(days => ($2::bigint)::int), 'Numbers')",
                id,
                days,
                is_draft,
            )
            .execute(&pool)
            .await?;
            sqlx::query!(
                "INSERT INTO email_message_recipients (message_id, contact_id, recipient_type)
                 VALUES ($1, '00000000-0000-0000-0000-0000000cf006', 'TO')",
                id,
            )
            .execute(&pool)
            .await?;
            Ok::<_, Report>(())
        }
    };
    // The walks above recorded the newsletter as checked; the owner writing to
    // its sender is what has it read again without new mail.
    let wrote = || async {
        repo.recheck_senders(
            OWNER_LINK,
            &["weekly@numbers.example".to_owned()],
            Utc::now() - Duration::days(30),
        )
        .await
    };
    note(
        "00000000-0000-0000-0000-00000000f652",
        30 + RECENT_CONTACT_DAYS + 5,
        false,
    )
    .await?;
    wrote().await?;
    assert!(!is_stale(&repo, NOISE).await?, "sent before the look-back");
    note("00000000-0000-0000-0000-00000000f653", 2, true).await?;
    wrote().await?;
    assert!(!is_stale(&repo, NOISE).await?, "only drafted");
    note(
        "00000000-0000-0000-0000-00000000f654",
        30 + RECENT_CONTACT_DAYS - 5,
        false,
    )
    .await?;
    assert!(
        !is_stale(&repo, NOISE).await?,
        "checked, until the owner's write is seen"
    );
    assert!(
        wrote().await?.iter().any(|t| t.thread_id == NOISE),
        "every checked thread from the sender is read again"
    );
    assert!(is_stale(&repo, NOISE).await?, "sent within the look-back");
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("email_focus"))
)]
async fn a_thread_that_lost_signal_leaves_focus_unless_pinned(
    pool: Pool<Postgres>,
) -> Result<(), Report> {
    let repo = FocusPgRepository(pool.clone());
    let now = Utc::now();
    let since = now - Duration::days(30);
    repo.save(&record(INVOICE, LATEST_MESSAGE, now, 60)).await?;
    sqlx::query!(
        "UPDATE email_threads SET is_signal = false WHERE id = $1",
        INVOICE
    )
    .execute(&pool)
    .await?;
    assert!(
        !repo
            .focus_thread_ids(&owner(), since, now, now, 10)
            .await?
            .contains(&INVOICE)
    );

    // The labels read the same as the list, so nothing reads as owed.
    let focus = repo
        .focus_for_threads(&owner(), &[INVOICE], now, now)
        .await?;
    let out = focus.get(&INVOICE).expect("stored");
    assert!(!out.is_focus && !out.needs_reply && !out.needs_follow_up);

    let mut pinned = record(INVOICE, LATEST_MESSAGE, now, 60);
    pinned.verdict.pinned = true;
    repo.save(&pinned).await?;
    assert!(
        repo.focus_thread_ids(&owner(), since, now, now, 10)
            .await?
            .contains(&INVOICE)
    );
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../fixtures",
        scripts("email_focus", "email_focus_waiting")
    )
)]
async fn a_follow_up_that_lost_signal_reads_as_out(pool: Pool<Postgres>) -> Result<(), Report> {
    project_threads(&pool).await?;
    let repo = FocusPgRepository(pool.clone());
    let now = Utc::now();
    let thread = load_thread(&repo, REPLIED_YESTERDAY)
        .await?
        .expect("thread");
    let latest = thread.messages.last().expect("message");
    let mut flagged = record(REPLIED_YESTERDAY, latest.id, latest.at, 60);
    flagged.verdict.needs_reply = false;
    flagged.verdict.needs_follow_up = true;
    repo.save(&flagged).await?;
    sqlx::query!(
        "UPDATE email_threads SET is_signal = false WHERE id = $1",
        REPLIED_YESTERDAY
    )
    .execute(&pool)
    .await?;
    let focus = repo
        .focus_for_threads(&owner(), &[REPLIED_YESTERDAY], now - Duration::days(3), now)
        .await?;
    let out = focus.get(&REPLIED_YESTERDAY).expect("stored");
    assert!(!out.is_focus && !out.needs_follow_up);
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("email_focus"))
)]
async fn rows_from_an_older_rule_read_right_and_are_decided_again_without_the_classifier(
    pool: Pool<Postgres>,
) -> Result<(), Report> {
    let repo = FocusPgRepository(pool.clone());
    let now = Utc::now();
    let since = now - Duration::days(30);

    // As the previous rule stored it: a follow-up on Casey's message, on answers
    // that Jev also said need a reply.
    let thread = load_thread(&repo, INVOICE).await?.expect("thread");
    let latest = thread.messages.last().expect("message");
    let scores = serde_json::to_value(FocusAnswers::from_probabilities(&[
        0.1, 0.0, 0.0, 0.0, 0.0, 0.0, 0.9, 0.9, 0.0, 0.0,
    ]))?;
    sqlx::query!(
        r#"
        INSERT INTO email_thread_focus (
            thread_id, link_id, classified_message_id, classified_message_ts, is_focus,
            category, importance, needs_reply, needs_follow_up, scores, model, classified_at
        )
        VALUES ($1, $2, $3, $4, true, 'known', 6, false, true, $5, 'jev-earlier', $6)
        "#,
        INVOICE,
        OWNER_LINK,
        latest.id,
        latest.at,
        scores,
        now,
    )
    .execute(&pool)
    .await?;

    // Right away, with no worker: someone else wrote last, so it reads as a reply.
    let focus = repo
        .focus_for_threads(&owner(), &[INVOICE], now, now)
        .await?;
    let stored = focus.get(&INVOICE).expect("stored");
    assert!(stored.needs_reply && !stored.needs_follow_up);

    // The sweep finds it even though its latest message was classified.
    let stale = walk(&repo, OWNER_LINK, since, None, 10).await?;
    assert!(stale.iter().any(|stale| stale.thread_id == INVOICE));

    // Failing the classifier proves it was never asked.
    let worker = worker(&repo, Err(FocusClassifierError::Rejected));
    let ClassifyOutcome::Redecided(verdict) = worker.classify_thread(INVOICE).await? else {
        panic!("expected the row to be decided again");
    };
    assert!(verdict.is_focus && verdict.needs_reply && !verdict.needs_follow_up);
    assert_eq!(verdict.importance, 70);

    assert!(
        repo.focus_thread_ids(&owner(), since, now, now, 10)
            .await?
            .contains(&INVOICE)
    );
    let classified = load_thread(&repo, INVOICE).await?.unwrap().classified;
    let classified = classified.expect("stored");
    assert_eq!(classified.rule_version, FOCUS_RULE_VERSION);
    assert_eq!(classified.model, "jev-earlier");
    let stale = walk(&repo, OWNER_LINK, since, None, 10).await?;
    assert!(!stale.iter().any(|stale| stale.thread_id == INVOICE));
    assert_eq!(
        worker.classify_thread(INVOICE).await?,
        ClassifyOutcome::UpToDate
    );
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../fixtures",
        scripts("email_focus", "email_focus_waiting")
    )
)]
async fn a_row_from_an_older_rule_is_swept_even_outside_the_signal_inbox(
    pool: Pool<Postgres>,
) -> Result<(), Report> {
    project_threads(&pool).await?;
    let repo = FocusPgRepository(pool.clone());
    let since = Utc::now() - Duration::days(30);
    let thread = load_thread(&repo, NOISE).await?.expect("thread");
    assert!(!thread.is_signal);
    let latest = thread.messages.last().expect("message");
    repo.save(&record(NOISE, latest.id, latest.at, 40)).await?;

    // Under the current rule there is nothing to do for it.
    let stale = walk(&repo, OWNER_LINK, since, None, 100).await?;
    assert!(!stale.iter().any(|stale| stale.thread_id == NOISE));

    sqlx::query!(
        "UPDATE email_thread_focus SET rule_version = 0 WHERE thread_id = $1",
        NOISE
    )
    .execute(&pool)
    .await?;
    let stale = walk(&repo, OWNER_LINK, since, None, 100).await?;
    assert!(stale.iter().any(|stale| stale.thread_id == NOISE));
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../fixtures",
        scripts("email_focus", "email_focus_waiting")
    )
)]
async fn editing_a_draft_never_changes_who_wrote_last(pool: Pool<Postgres>) -> Result<(), Report> {
    project_threads(&pool).await?;
    let repo = FocusPgRepository(pool.clone());
    let now = Utc::now();
    // Jev flagged an open loop on the owner's own message, answered yesterday.
    let thread = load_thread(&repo, REPLIED_YESTERDAY)
        .await?
        .expect("thread");
    let latest = thread.messages.last().expect("message");
    let mut flagged = record(REPLIED_YESTERDAY, latest.id, latest.at, 60);
    flagged.verdict.needs_reply = false;
    flagged.verdict.needs_follow_up = true;
    repo.save(&flagged).await?;

    // Editing a draft moves the thread's inbound time, as recompute_thread_metadata does.
    sqlx::query!(
        "UPDATE email_threads SET latest_inbound_message_ts = $1 WHERE id = $2",
        now,
        REPLIED_YESTERDAY,
    )
    .execute(&pool)
    .await?;
    let waiting_before = now - Duration::days(3);
    let focus = repo
        .focus_for_threads(&owner(), &[REPLIED_YESTERDAY], waiting_before, now)
        .await?;
    let drafting = focus.get(&REPLIED_YESTERDAY).expect("stored");
    // Still the owner's answer, inside the wait: out, with no label.
    assert!(!drafting.is_focus && !drafting.needs_follow_up && !drafting.needs_reply);

    // Mail from someone else does change it.
    insert_message(&pool, REPLIED_YESTERDAY, false, now).await?;
    let focus = repo
        .focus_for_threads(&owner(), &[REPLIED_YESTERDAY], waiting_before, now)
        .await?;
    let answered = focus.get(&REPLIED_YESTERDAY).expect("stored");
    assert!(answered.needs_reply && !answered.needs_follow_up);
    Ok(())
}

/// `record`, moving at `importance_rate` once stored.
fn record_moving(
    thread_id: Uuid,
    message_id: Uuid,
    at: DateTime<Utc>,
    importance: u8,
    importance_rate: i8,
) -> FocusRecord {
    let stored = record(thread_id, message_id, at, importance);
    FocusRecord {
        verdict: FocusVerdict {
            importance_rate,
            ..stored.verdict
        },
        ..stored
    }
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("email_focus"))
)]
async fn importance_moves_at_its_stored_rate_as_the_classified_message_ages(
    pool: Pool<Postgres>,
) -> Result<(), Report> {
    let repo = FocusPgRepository(pool);
    let thread = load_thread(&repo, INVOICE).await?.expect("thread");
    let latest = thread.messages.last().expect("message");
    let two_days_on = latest.at + Duration::days(2);

    repo.save(&record_moving(INVOICE, latest.id, latest.at, 50, 10))
        .await?;
    let (_, right_away) = read_at(&repo, INVOICE, latest.at).await?;
    assert_eq!(right_away.importance, 50);
    assert_eq!(right_away.importance_trend, ImportanceTrend::Up);
    let (_, growing) = read_at(&repo, INVOICE, two_days_on).await?;
    assert_eq!(growing.importance, 60);
    assert_eq!(growing.importance_trend, ImportanceTrend::Up);

    // Saving again replaces the rate, so a new verdict can never keep an old one.
    repo.save(&record_moving(INVOICE, latest.id, latest.at, 50, -10))
        .await?;
    let (_, fading) = read_at(&repo, INVOICE, two_days_on).await?;
    assert_eq!(fading.importance, 41);
    assert_eq!(fading.importance_trend, ImportanceTrend::Down);

    repo.save(&record_moving(INVOICE, latest.id, latest.at, 50, 0))
        .await?;
    let (_, flat) = read_at(&repo, INVOICE, two_days_on).await?;
    assert_eq!(flat.importance, 50);
    assert_eq!(flat.importance_trend, ImportanceTrend::Flat);
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("email_focus"))
)]
async fn importance_never_changes_who_is_on_the_list(pool: Pool<Postgres>) -> Result<(), Report> {
    let repo = FocusPgRepository(pool);
    let thread = load_thread(&repo, INVOICE).await?.expect("thread");
    let latest = thread.messages.last().expect("message");
    let month_on = latest.at + Duration::days(30);

    // Fading goes well below the 70 a thread needing a reply starts from at least.
    repo.save(&record_moving(INVOICE, latest.id, latest.at, 70, -10))
        .await?;
    let (listed, faded) = read_at(&repo, INVOICE, month_on).await?;
    assert!(listed && faded.is_focus && faded.needs_reply);
    assert_eq!(faded.importance, 3);
    assert_eq!(faded.importance_trend, ImportanceTrend::Down);

    repo.save(&record_moving(INVOICE, latest.id, latest.at, 70, 10))
        .await?;
    let (listed, grown) = read_at(&repo, INVOICE, month_on).await?;
    assert!(listed && grown.is_focus && grown.needs_reply);
    assert_eq!(grown.importance, 99);
    assert_eq!(grown.importance_trend, ImportanceTrend::Up);
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("email_focus"))
)]
async fn newer_mail_stops_importance_moving_before_the_worker_gets_to_the_thread(
    pool: Pool<Postgres>,
) -> Result<(), Report> {
    let repo = FocusPgRepository(pool);
    let thread = load_thread(&repo, INVOICE).await?.expect("thread");
    let first = thread.messages.first().expect("message");
    let latest = thread.messages.last().expect("message");

    // Classified at Casey's first message: the rate judged that, not what came after.
    repo.save(&record_moving(INVOICE, first.id, first.at, 50, 10))
        .await?;
    let (_, focus) = read_at(&repo, INVOICE, latest.at + Duration::days(10)).await?;
    assert_eq!(focus.importance, 50);
    assert_eq!(focus.importance_trend, ImportanceTrend::Flat);
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("email_focus"))
)]
async fn a_row_stored_before_the_time_questions_stays_flat_without_asking_jev_again(
    pool: Pool<Postgres>,
) -> Result<(), Report> {
    let repo = FocusPgRepository(pool.clone());
    let thread = load_thread(&repo, INVOICE).await?.expect("thread");
    let latest = thread.messages.last().expect("message");
    let later = latest.at + Duration::days(10);

    // As the previous version wrote it: eight answers and no rate.
    let scores = serde_json::json!({
        "focus": 0.1,
        "outreach": 0.0,
        "automated": 0.0,
        "customer": 0.0,
        "calendar_rsvp": 0.0,
        "needs_decision": 0.0,
        "needs_response": 0.9,
        "needs_follow_up": 0.0,
    });
    sqlx::query!(
        r#"
        INSERT INTO email_thread_focus (
            thread_id, link_id, classified_message_id, classified_message_ts, is_focus,
            category, importance, needs_reply, needs_follow_up, scores, model, classified_at,
            rule_version
        )
        VALUES ($1, $2, $3, $4, true, 'known', 70, true, false, $5, 'jev-earlier', $6, $7)
        "#,
        INVOICE,
        OWNER_LINK,
        latest.id,
        latest.at,
        scores,
        latest.at,
        FOCUS_RULE_VERSION,
    )
    .execute(&pool)
    .await?;

    let (listed, focus) = read_at(&repo, INVOICE, later).await?;
    assert!(listed && focus.is_focus);
    assert_eq!(focus.importance, 70);
    assert_eq!(focus.importance_trend, ImportanceTrend::Flat);

    // Its answers still decode, and failing the classifier proves it isn't asked.
    let classified = load_thread(&repo, INVOICE).await?.unwrap().classified;
    let answers = classified.expect("stored").answers.expect("decodes");
    assert_eq!(answers.grows_with_time, 0.0);
    assert_eq!(answers.fades_with_time, 0.0);
    let worker = worker(&repo, Err(FocusClassifierError::Rejected));
    assert_eq!(
        worker.classify_thread(INVOICE).await?,
        ClassifyOutcome::UpToDate
    );

    // Should a later rule re-decide it, that doesn't ask Jev either, and it stays flat.
    sqlx::query!(
        "UPDATE email_thread_focus SET rule_version = 0 WHERE thread_id = $1",
        INVOICE,
    )
    .execute(&pool)
    .await?;
    let ClassifyOutcome::Redecided(verdict) = worker.classify_thread(INVOICE).await? else {
        panic!("expected the row to be decided again");
    };
    assert_eq!(verdict.importance_rate, 0);
    let (_, focus) = read_at(&repo, INVOICE, later).await?;
    assert_eq!(focus.importance_trend, ImportanceTrend::Flat);
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("email_focus"))
)]
async fn the_next_message_sets_a_new_rate_and_restarts_the_clock(
    pool: Pool<Postgres>,
) -> Result<(), Report> {
    let repo = FocusPgRepository(pool.clone());
    let growing = vec![0.9, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.9, 0.1];
    let fading = vec![0.9, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.1, 0.9];

    let ClassifyOutcome::Classified(verdict) =
        worker(&repo, Ok(growing)).classify_thread(INVOICE).await?
    else {
        panic!("expected a classification");
    };
    assert_eq!(verdict.importance_rate, 8);
    let first = load_thread(&repo, INVOICE).await?.expect("thread");
    let first_at = first.messages.last().expect("message").at;
    let (_, focus) = read_at(&repo, INVOICE, first_at + Duration::days(1)).await?;
    assert!(focus.importance > verdict.importance);
    assert_eq!(focus.importance_trend, ImportanceTrend::Up);

    let next_at = first_at + Duration::days(5);
    insert_message(&pool, INVOICE, false, next_at).await?;
    let ClassifyOutcome::Classified(verdict) =
        worker(&repo, Ok(fading)).classify_thread(INVOICE).await?
    else {
        panic!("expected a classification");
    };
    assert_eq!(verdict.importance_rate, -8);
    let (_, focus) = read_at(&repo, INVOICE, next_at).await?;
    assert_eq!(focus.importance, verdict.importance);
    assert_eq!(focus.importance_trend, ImportanceTrend::Down);
    Ok(())
}

fn nov(day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 11, day).unwrap()
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("email_focus"))
)]
async fn a_stored_due_date_reads_back_as_a_calendar_date(
    pool: Pool<Postgres>,
) -> Result<(), Report> {
    let repo = FocusPgRepository(pool);
    let now = Utc::now();
    let thread = load_thread(&repo, INVOICE).await?.expect("thread");
    let latest = thread.messages.last().expect("message");
    let due = FocusRecord {
        dates: FocusDates {
            due_on: Some(nov(6)),
            ..FocusDates::default()
        },
        ..record(INVOICE, latest.id, latest.at, 50)
    };
    assert!(repo.save(&due).await?);

    let focus = repo
        .focus_for_threads(&owner(), &[INVOICE], now, now)
        .await?;
    assert_eq!(focus.get(&INVOICE).expect("stored").due_on, Some(nov(6)));
    let classified = load_thread(&repo, INVOICE).await?.unwrap().classified;
    assert_eq!(classified.expect("stored").dates.due_on, Some(nov(6)));
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("email_focus"))
)]
async fn a_classification_of_an_older_message_never_replaces_a_newer_date(
    pool: Pool<Postgres>,
) -> Result<(), Report> {
    let repo = FocusPgRepository(pool);
    let now = Utc::now();
    let thread = load_thread(&repo, INVOICE).await?.expect("thread");
    let (first, latest) = (
        &thread.messages[0],
        thread.messages.last().expect("message"),
    );
    let newer = FocusRecord {
        dates: FocusDates {
            due_on: Some(nov(6)),
            ..FocusDates::default()
        },
        ..record(INVOICE, latest.id, latest.at, 50)
    };
    let older = FocusRecord {
        dates: FocusDates {
            due_on: Some(nov(20)),
            ..FocusDates::default()
        },
        ..record(INVOICE, first.id, first.at, 50)
    };
    assert!(repo.save(&newer).await?);
    assert!(!repo.save(&older).await?);

    let focus = repo
        .focus_for_threads(&owner(), &[INVOICE], now, now)
        .await?;
    assert_eq!(focus.get(&INVOICE).expect("stored").due_on, Some(nov(6)));
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("email_focus"))
)]
async fn deciding_a_row_again_keeps_its_due_date_without_asking_the_model(
    pool: Pool<Postgres>,
) -> Result<(), Report> {
    let repo = FocusPgRepository(pool.clone());
    let due_dates = FixedDueDates {
        dates: ThreadDates {
            due_on: Some(nov(6)),
            event_on: None,
        },
        asked: Arc::default(),
    };
    let answers = vec![0.9, 0.0, 0.0, 0.0, 0.0, 0.0, 0.9, 0.0, 0.0, 0.0];
    let classified = due_date_worker(&repo, Ok(answers), &due_dates)
        .classify_thread(INVOICE)
        .await?;
    assert!(matches!(classified, ClassifyOutcome::Classified(_)));
    assert_eq!(due_dates.asked.load(Ordering::SeqCst), 1);

    sqlx::query!(
        "UPDATE email_thread_focus SET rule_version = 0 WHERE thread_id = $1",
        INVOICE
    )
    .execute(&pool)
    .await?;
    // Failing the classifier proves only the stored answers were read.
    let redecided = due_date_worker(&repo, Err(FocusClassifierError::Rejected), &due_dates)
        .classify_thread(INVOICE)
        .await?;

    assert!(matches!(redecided, ClassifyOutcome::Redecided(_)));
    assert_eq!(due_dates.asked.load(Ordering::SeqCst), 1);
    let now = Utc::now();
    let focus = repo
        .focus_for_threads(&owner(), &[INVOICE], now, now)
        .await?;
    assert_eq!(focus.get(&INVOICE).expect("stored").due_on, Some(nov(6)));
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("email_focus"))
)]
async fn a_messages_date_header_is_read_for_its_offset(pool: Pool<Postgres>) -> Result<(), Report> {
    let repo = FocusPgRepository(pool.clone());
    sqlx::query!(
        r#"
        UPDATE email_messages
        SET headers_jsonb = '[{"name":"Subject","value":"Invoice"},{"name":"DATE","value":"Wed, 7 Oct 2026 21:00:00 -0500"}]'::jsonb
        WHERE id = $1
        "#,
        FIRST_MESSAGE,
    )
    .execute(&pool)
    .await?;

    let thread = load_thread(&repo, INVOICE).await?.expect("thread");

    assert_eq!(
        thread.messages[0].date_header.as_deref(),
        Some("Wed, 7 Oct 2026 21:00:00 -0500")
    );
    assert_eq!(thread.messages[1].date_header, None);
    Ok(())
}

/// A walk as [`walk`] makes it, with how many threads its pages ruled out.
async fn walk_ruling_out(
    repo: &FocusPgRepository,
    since: DateTime<Utc>,
) -> Result<(Vec<Uuid>, usize), Report> {
    walk_with_recipients(repo, since, None).await
}

/// [`walk_ruling_out`], its first page given `recipients` as if an earlier
/// page had read them.
async fn walk_with_recipients(
    repo: &FocusPgRepository,
    since: DateTime<Utc>,
    mut recipients: Option<OwnerRecipients>,
) -> Result<(Vec<Uuid>, usize), Report> {
    let mut threads = Vec::new();
    let mut ruled_out = 0;
    for &phase in StalePhase::walk(false) {
        let mut query = StaleQuery {
            link_id: OWNER_LINK,
            phase,
            since,
            mail_since: None,
            after: None,
            limit: 2,
            recipients: None,
        };
        loop {
            query.recipients = recipients.take();
            let page = repo.stale_threads(&query).await?;
            threads.extend(page.threads.iter().map(|paged| paged.thread.thread_id));
            ruled_out += page.ruled_out;
            recipients = page.recipients.or(query.recipients.take());
            let Some(next) = page.next else {
                break;
            };
            query.after = Some(next);
        }
    }
    Ok((threads, ruled_out))
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../fixtures",
        scripts("email_focus", "email_focus_waiting")
    )
)]
async fn a_walk_records_what_it_rules_out_and_reads_it_again_only_once_it_changes(
    pool: Pool<Postgres>,
) -> Result<(), Report> {
    project_threads(&pool).await?;
    let repo = FocusPgRepository(pool.clone());
    let since = Utc::now() - Duration::days(30);

    let (first, ruled_out) = walk_ruling_out(&repo, since).await?;
    assert!(ruled_out > 0 && !first.contains(&NOISE));
    let recorded = sqlx::query_scalar!(
        "SELECT count(*) AS \"n!\" FROM email_thread_focus_checks WHERE outcome = 'ruled_out'"
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(usize::try_from(recorded)?, ruled_out);

    // As after a restart: nothing ruled out is read again, and what still
    // needs the service's check comes back as before.
    assert_eq!(walk_ruling_out(&repo, since).await?, (first.clone(), 0));

    // Each change to what the check saw reads the thread again, once: new
    // mail, the signal or inbox bit, the rule, the check coming due, and
    // mail removed so the thread's latest moved back.
    for change in 0..6_i32 {
        sqlx::query!(
            "UPDATE email_thread_focus_checks
             SET checked_latest_at = checked_latest_at
                     - CASE WHEN $2 = 0 THEN INTERVAL '1 second' ELSE INTERVAL '0' END
                     + CASE WHEN $2 = 5 THEN INTERVAL '1 second' ELSE INTERVAL '0' END,
                 is_signal = is_signal <> ($2 = 1),
                 inbox_visible = inbox_visible <> ($2 = 2),
                 rule_version = rule_version - ($2 = 3)::int::int2,
                 recheck_at = CASE WHEN $2 = 4 THEN now() - INTERVAL '1 second' ELSE recheck_at END
             WHERE thread_id = $1",
            NOISE,
            change,
        )
        .execute(&pool)
        .await?;
        assert_eq!(
            walk_ruling_out(&repo, since).await?,
            (first.clone(), 1),
            "change {change}"
        );
        assert_eq!(
            walk_ruling_out(&repo, since).await?,
            (first.clone(), 0),
            "change {change}"
        );
    }
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../fixtures",
        scripts("email_focus", "email_focus_waiting")
    )
)]
async fn a_thread_with_more_mail_than_the_probe_reads_is_judged_by_its_latest_mail_and_senders(
    pool: Pool<Postgres>,
) -> Result<(), Report> {
    project_threads(&pool).await?;
    let repo = FocusPgRepository(pool.clone());
    let since = Utc::now() - Duration::days(30);
    let ruled_out_again = || async {
        sqlx::query!("DELETE FROM email_thread_focus_checks")
            .execute(&pool)
            .await?;
        let (threads, _) = walk_ruling_out(&repo, since).await?;
        Ok::<_, Report>(!threads.contains(&NOISE))
    };
    // The stranger's noise, up to as many messages as the probe reads of a
    // thread, and then more than that: ruled out either way. (The thread row
    // is left as projected: the labels that file it under Updates are on its
    // first message only.)
    for older in 1..THREAD_PROBE_LIMIT {
        insert_message_from(
            &pool,
            NOISE,
            STRANGER,
            false,
            Utc::now() - Duration::days(2) - Duration::minutes(older),
        )
        .await?;
    }
    assert!(ruled_out_again().await?);
    let now = Utc::now();
    insert_message_from(&pool, NOISE, STRANGER, false, now).await?;
    sqlx::query!(
        "UPDATE email_threads SET latest_inbound_message_ts = $2 WHERE id = $1",
        NOISE,
        now,
    )
    .execute(&pool)
    .await?;
    assert!(ruled_out_again().await?);

    // A recent contact's message past the newest ones still keeps it: each
    // sender is looked up.
    insert_message(&pool, NOISE, false, now - Duration::days(20)).await?;
    assert!(!ruled_out_again().await?);
    sqlx::query!(
        "DELETE FROM email_messages
         WHERE thread_id = $1 AND from_contact_id = '00000000-0000-0000-0000-0000000cf001'",
        NOISE,
    )
    .execute(&pool)
    .await?;
    assert!(ruled_out_again().await?);

    // So does a calendar change among its newest messages.
    sqlx::query!(
        "UPDATE email_messages SET subject = 'Meeting rescheduled: Weekly numbers'
         WHERE thread_id = $1 AND internal_date_ts = $2",
        NOISE,
        now,
    )
    .execute(&pool)
    .await?;
    assert!(!ruled_out_again().await?);
    sqlx::query!(
        "UPDATE email_messages SET subject = NULL WHERE thread_id = $1 AND internal_date_ts = $2",
        NOISE,
        now,
    )
    .execute(&pool)
    .await?;
    assert!(ruled_out_again().await?);

    // A calendar change with more newer drafts than the probe reads is still
    // the latest message as the service reads the thread: kept.
    sqlx::query!(
        "UPDATE email_messages SET subject = 'Meeting rescheduled: Weekly numbers'
         WHERE thread_id = $1 AND internal_date_ts = $2",
        NOISE,
        now,
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        "INSERT INTO email_messages (id, thread_id, link_id, is_sent, is_draft, from_contact_id,
                                     internal_date_ts)
         SELECT ('00000000-0000-0000-0000-f' || lpad(to_hex(g), 11, '0'))::uuid, $1,
                '00000000-0000-0000-0000-000000000f01', false, true,
                '00000000-0000-0000-0000-0000000cf002', $2::timestamptz + make_interval(secs => g)
         FROM generate_series(1, $3::int) g",
        NOISE,
        now,
        i32::try_from(THREAD_PROBE_LIMIT)? + 50,
    )
    .execute(&pool)
    .await?;
    assert!(!ruled_out_again().await?);
    sqlx::query!(
        "UPDATE email_messages SET subject = NULL WHERE thread_id = $1 AND internal_date_ts = $2",
        NOISE,
        now,
    )
    .execute(&pool)
    .await?;
    assert!(ruled_out_again().await?);

    // A calendar change with more drafts at its own time than the service
    // reads of a thread: the service reads the newest by id at that time,
    // the change among them. Which it reads hangs on ids no index orders,
    // so the thread is left to the service: kept.
    sqlx::query!(
        "DELETE FROM email_messages WHERE thread_id = $1 AND is_draft",
        NOISE,
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        "UPDATE email_messages SET subject = 'Meeting rescheduled: Weekly numbers'
         WHERE thread_id = $1 AND internal_date_ts = $2",
        NOISE,
        now,
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        "INSERT INTO email_messages (id, thread_id, link_id, is_sent, is_draft, from_contact_id,
                                     internal_date_ts)
         SELECT ('00000000-0000-0000-0000-f' || lpad(to_hex(g), 11, '0'))::uuid, $1,
                '00000000-0000-0000-0000-000000000f01', false, true,
                '00000000-0000-0000-0000-0000000cf002', $2::timestamptz
         FROM generate_series(1, $3::int) g",
        NOISE,
        now,
        i32::try_from(THREAD_READ_LIMIT)? * 2,
    )
    .execute(&pool)
    .await?;
    let latest = repo.messages(NOISE).await?.into_iter().next();
    assert_eq!(
        latest.and_then(|message| message.subject).as_deref(),
        Some("Meeting rescheduled: Weekly numbers")
    );
    assert!(!ruled_out_again().await?);
    sqlx::query!(
        "DELETE FROM email_messages WHERE thread_id = $1 AND is_draft",
        NOISE,
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        "UPDATE email_messages SET subject = NULL WHERE thread_id = $1 AND internal_date_ts = $2",
        NOISE,
        now,
    )
    .execute(&pool)
    .await?;
    assert!(ruled_out_again().await?);

    // As many senders as it looks up one by one, the stranger's among them:
    // ruled out. More, none of them written to lately: ruled out too.
    let add_senders = |first: i64, last: i64| {
        let pool = pool.clone();
        async move {
            sqlx::query!(
                "WITH senders AS (
                     INSERT INTO email_contacts (id, link_id, email_address)
                     SELECT ('00000000-0000-0000-0000-' || lpad(to_hex(x'd0000'::int + g::int), 12, '0'))::uuid,
                            '00000000-0000-0000-0000-000000000f01', 'sender' || g || '@numbers.example'
                     FROM generate_series($2::bigint, $3::bigint) g
                     RETURNING id
                 )
                 INSERT INTO email_messages (id, thread_id, link_id, is_sent, is_draft, from_contact_id,
                                             internal_date_ts)
                 SELECT ('00000000-0000-0000-0000-e' || substr(s.id::text, 26, 11))::uuid,
                        $1, '00000000-0000-0000-0000-000000000f01', false, false, s.id,
                        NOW() - INTERVAL '10 days'
                 FROM senders s",
                NOISE,
                first,
                last,
            )
            .execute(&pool)
            .await?;
            Ok::<_, Report>(())
        }
    };
    add_senders(1, OVERFLOW_SENDERS - 1).await?;
    assert!(ruled_out_again().await?);
    add_senders(OVERFLOW_SENDERS, OVERFLOW_SENDERS + 1).await?;
    assert!(ruled_out_again().await?);

    // One more, whom the owner wrote to lately, past those looked up one by
    // one: kept.
    add_senders(OVERFLOW_SENDERS + 2, OVERFLOW_SENDERS + 2).await?;
    assert!(ruled_out_again().await?);
    sqlx::query!(
        "INSERT INTO email_message_recipients (message_id, contact_id, recipient_type)
         SELECT (
             SELECT m.id FROM email_messages m
             WHERE m.link_id = '00000000-0000-0000-0000-000000000f01'
               AND m.is_sent AND NOT m.is_draft
             ORDER BY m.internal_date_ts DESC
             LIMIT 1
         ), c.id, 'TO'
         FROM email_contacts c
         WHERE c.link_id = '00000000-0000-0000-0000-000000000f01' AND c.email_address = $1",
        format!("sender{}@numbers.example", OVERFLOW_SENDERS + 2),
    )
    .execute(&pool)
    .await?;
    assert!(!ruled_out_again().await?);

    // Without that recipient: ruled out again.
    sqlx::query!(
        "DELETE FROM email_message_recipients r
         USING email_contacts c
         WHERE c.id = r.contact_id AND c.email_address = $1",
        format!("sender{}@numbers.example", OVERFLOW_SENDERS + 2),
    )
    .execute(&pool)
    .await?;
    assert!(ruled_out_again().await?);

    // A copy of it just after it, and more recent recipients than a page may
    // look up in both: the page judges the first and ends before the second,
    // which the next page judges, never ruled out unread nor left unjudged.
    const COPY: Uuid = uuid::uuid!("00000000-0000-0000-0000-00000000f3c8");
    sqlx::query!(
        "INSERT INTO email_threads
         SELECT (jsonb_populate_record(
             NULL::email_threads,
             to_jsonb(t) || jsonb_build_object(
                 'id', $2::uuid,
                 'latest_inbound_message_ts', t.latest_inbound_message_ts - INTERVAL '1 second'
             )
         )).*
         FROM email_threads t WHERE t.id = $1",
        NOISE,
        COPY,
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        "INSERT INTO email_messages
         SELECT (jsonb_populate_record(
             NULL::email_messages,
             to_jsonb(m) || jsonb_build_object(
                 'id', ('1' || substr(m.id::text, 2))::uuid,
                 'provider_id', '1' || substr(m.id::text, 2),
                 'thread_id', $2::uuid
             )
         )).*
         FROM email_messages m WHERE m.thread_id = $1",
        NOISE,
        COPY,
    )
    .execute(&pool)
    .await?;
    let wrote_in_copy = sqlx::query_scalar!(
        "INSERT INTO email_contacts (id, link_id, email_address)
         VALUES ('00000000-0000-0000-0000-0000000d0fff', '00000000-0000-0000-0000-000000000f01',
                 'late@numbers.example')
         RETURNING id",
    )
    .fetch_one(&pool)
    .await?;
    let many = |last: Option<Uuid>| OwnerRecipients {
        contact_ids: (0..WIDE_PROBES)
            .map(|_| macro_uuid::generate_uuid_v7())
            .chain(last)
            .collect(),
        read_at: Utc::now(),
    };
    let checked = |thread_id: Uuid| {
        let pool = pool.clone();
        async move {
            sqlx::query_scalar!(
                r#"SELECT EXISTS (
                       SELECT 1 FROM email_thread_focus_checks WHERE thread_id = $1
                   ) AS "checked!""#,
                thread_id,
            )
            .fetch_one(&pool)
            .await
        }
    };
    assert!(ruled_out_again().await?);
    sqlx::query!("DELETE FROM email_thread_focus_checks")
        .execute(&pool)
        .await?;
    let first = repo
        .stale_threads(&StaleQuery {
            link_id: OWNER_LINK,
            phase: StalePhase::Received,
            since,
            mail_since: None,
            after: None,
            limit: 250,
            recipients: Some(many(None)),
        })
        .await?;
    assert_eq!(
        first.next.map(|next| next.thread_id),
        Some(NOISE),
        "the page ends before the thread it deferred"
    );
    assert!(checked(NOISE).await? && !checked(COPY).await?);
    let (threads, _) = walk_with_recipients(&repo, since, Some(many(None))).await?;
    assert!(!threads.contains(&NOISE) && !threads.contains(&COPY));
    assert!(checked(COPY).await?);

    // One of them wrote in the copy alone: the copy is kept once judged.
    sqlx::query!(
        "INSERT INTO email_messages (id, thread_id, link_id, provider_id, is_sent, is_draft,
                                     from_contact_id, internal_date_ts)
         VALUES ('00000000-0000-0000-0000-0000000e0fff', $1,
                 '00000000-0000-0000-0000-000000000f01', 'late-1', false, false, $2,
                 NOW() - INTERVAL '10 days')",
        COPY,
        wrote_in_copy,
    )
    .execute(&pool)
    .await?;
    sqlx::query!("DELETE FROM email_thread_focus_checks")
        .execute(&pool)
        .await?;
    let (threads, _) = walk_with_recipients(&repo, since, Some(many(Some(wrote_in_copy)))).await?;
    assert!(threads.contains(&COPY) && !threads.contains(&NOISE));

    // Who wrote in it only drafts, more than a lookup reads: kept rather
    // than read on.
    sqlx::query!(
        "UPDATE email_messages SET is_draft = true WHERE id = '00000000-0000-0000-0000-0000000e0fff'"
    )
    .execute(&pool)
    .await?;
    sqlx::query!("DELETE FROM email_thread_focus_checks")
        .execute(&pool)
        .await?;
    let (threads, _) = walk_with_recipients(&repo, since, Some(many(Some(wrote_in_copy)))).await?;
    assert!(!threads.contains(&COPY));
    sqlx::query!(
        "INSERT INTO email_messages (id, thread_id, link_id, provider_id, is_sent, is_draft,
                                     from_contact_id, internal_date_ts)
         SELECT ('00000000-0000-0000-0000-00000e1' || lpad(to_hex(g), 5, '0'))::uuid, $1,
                '00000000-0000-0000-0000-000000000f01', 'late-draft-' || g, false, true, $2,
                NOW() - INTERVAL '10 days'
         FROM generate_series(1, $3::int) g",
        COPY,
        wrote_in_copy,
        i32::try_from(THREAD_PROBE_LIMIT)?,
    )
    .execute(&pool)
    .await?;
    sqlx::query!("DELETE FROM email_thread_focus_checks")
        .execute(&pool)
        .await?;
    let (threads, _) = walk_with_recipients(&repo, since, Some(many(Some(wrote_in_copy)))).await?;
    assert!(threads.contains(&COPY) && !threads.contains(&NOISE));
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("email_focus"))
)]
async fn a_check_records_the_mail_last_read_even_if_older(
    pool: Pool<Postgres>,
) -> Result<(), Report> {
    let repo = FocusPgRepository(pool.clone());
    let at = Utc::now() - Duration::hours(1);
    let check = |latest_at, outcome| FocusCheck {
        thread_id: INVOICE,
        latest_at,
        is_signal: true,
        inbox_visible: true,
        read_at: Utc::now(),
        outcome,
    };
    let outcome = || async {
        sqlx::query_scalar!(
            "SELECT outcome FROM email_thread_focus_checks WHERE thread_id = $1",
            INVOICE
        )
        .fetch_one(&pool)
        .await
    };
    repo.record_check(&check(at, CheckOutcome::NotSignal))
        .await?;
    // Removed mail moves a thread's latest back: the check follows, or the
    // stale read would find it mismatched on every sweep. A late check of
    // mail since replaced lands too, and only leaves the thread stale.
    repo.record_check(&check(at - Duration::minutes(5), CheckOutcome::Missing))
        .await?;
    assert_eq!(outcome().await?, "missing");
    repo.record_check(&check(at + Duration::minutes(5), CheckOutcome::Rejected))
        .await?;
    assert_eq!(outcome().await?, "rejected");
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../fixtures",
        scripts("email_focus", "email_focus_waiting")
    )
)]
async fn the_owner_writing_rechecks_only_that_sender_s_threads_ruled_out(
    pool: Pool<Postgres>,
) -> Result<(), Report> {
    project_threads(&pool).await?;
    let repo = FocusPgRepository(pool.clone());
    let since = Utc::now() - Duration::days(30);
    let (first, _) = walk_ruling_out(&repo, since).await?;
    let sender = |email: &str| vec![email.to_owned()];
    let rechecked =
        |threads: Vec<StaleThread>| threads.into_iter().map(|t| t.thread_id).collect::<Vec<_>>();

    // The owner's own address and mail checked before `since` read nothing.
    assert!(
        repo.recheck_senders(OWNER_LINK, &sender("owner@acme.example"), since)
            .await?
            .is_empty()
    );
    assert!(
        repo.recheck_senders(
            OWNER_LINK,
            &sender("weekly@numbers.example"),
            Utc::now() + Duration::days(1)
        )
        .await?
        .is_empty()
    );
    // Nor does another inbox's contact of the same address.
    assert!(
        repo.recheck_senders(OTHER_LINK, &sender("weekly@numbers.example"), since)
            .await?
            .is_empty()
    );

    // A check that didn't rule the thread out on its mail stays.
    sqlx::query!(
        "UPDATE email_thread_focus_checks SET outcome = 'up_to_date' WHERE thread_id = $1",
        CALENDAR_FILE
    )
    .execute(&pool)
    .await?;
    let threads = rechecked(
        repo.recheck_senders(OWNER_LINK, &sender("weekly@numbers.example"), since)
            .await?,
    );
    assert!(threads.contains(&NOISE) && !threads.contains(&CALENDAR_FILE));
    // Writing again stamps the checks again, though already due.
    assert_eq!(
        rechecked(
            repo.recheck_senders(OWNER_LINK, &sender("weekly@numbers.example"), since)
                .await?
        ),
        threads
    );
    // The next walk reads them again.
    let (again, ruled_out) = walk_ruling_out(&repo, since).await?;
    assert_eq!((again, ruled_out), (first, threads.len()));

    // Nor does a check of the thread as read before the owner's write.
    let read_at = Utc::now() - Duration::minutes(1);
    let latest_at = sqlx::query_scalar!(
        "SELECT checked_latest_at FROM email_thread_focus_checks WHERE thread_id = $1",
        NOISE
    )
    .fetch_one(&pool)
    .await?;
    let made_due = repo
        .recheck_senders(OWNER_LINK, &sender("weekly@numbers.example"), since)
        .await?;
    assert!(made_due.iter().any(|t| t.thread_id == NOISE));
    repo.record_check(&FocusCheck {
        thread_id: NOISE,
        latest_at,
        is_signal: false,
        inbox_visible: true,
        read_at,
        outcome: CheckOutcome::NotSignal,
    })
    .await?;
    let due = sqlx::query_scalar!(
        r#"SELECT recheck_at <= now() AS "due!" FROM email_thread_focus_checks WHERE thread_id = $1"#,
        NOISE
    )
    .fetch_one(&pool)
    .await?;
    assert!(due);

    // A read that began before the owner's write doesn't put the check back.
    sqlx::query!(
        "UPDATE email_thread_focus_checks
         SET recheck_at = now(), checked_at = now() + interval '1 hour'
         WHERE thread_id = $1",
        NOISE
    )
    .execute(&pool)
    .await?;
    walk_ruling_out(&repo, since).await?;
    let due = sqlx::query_scalar!(
        r#"SELECT recheck_at <= now() AS "due!" FROM email_thread_focus_checks WHERE thread_id = $1"#,
        NOISE
    )
    .fetch_one(&pool)
    .await?;
    assert!(due);

    // Nor does a page using recipients read before the write.
    sqlx::query!(
        "UPDATE email_thread_focus_checks
         SET recheck_at = now(), checked_at = now() - interval '30 minutes'
         WHERE thread_id = $1",
        NOISE
    )
    .execute(&pool)
    .await?;
    let read_before = OwnerRecipients {
        contact_ids: Vec::new(),
        read_at: Utc::now() - Duration::hours(1),
    };
    walk_with_recipients(&repo, since, Some(read_before)).await?;
    let due = sqlx::query_scalar!(
        r#"SELECT recheck_at <= now() AS "due!" FROM email_thread_focus_checks WHERE thread_id = $1"#,
        NOISE
    )
    .fetch_one(&pool)
    .await?;
    assert!(due);
    Ok(())
}
