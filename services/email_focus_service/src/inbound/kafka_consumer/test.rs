use chrono::Utc;
use email_core::focus::{FocusCategory, FocusVerdict};
use email_outbound::FocusPgRepository;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_user_id::user_id::MacroUserIdStr;
use sqlx::{Pool, Postgres};
use {
    email_core::events::EmailEventOrigin, email_core::events::MessageReceivedMetadata,
    email_core::events::MessageSentMetadata, email_core::events::ThreadReadMetadata,
};

use super::*;
use crate::outbound::ahead_drafts::AheadRollout;
use crate::test_support::{
    Enrolled, NoDueDates, NoProfile, NoReaders, OWNERS_LINK, RecordingClassifier, seed_inbox,
};

fn owner() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from_email("owner@acme.example").unwrap()
}

fn received(thread_id: Uuid, is_spam_or_trash: bool) -> EmailTopicEvent {
    EmailTopicEvent::MessageReceived(MessageReceivedMetadata {
        link_id: Uuid::new_v4(),
        owner: owner(),
        message_id: Uuid::new_v4(),
        provider_message_id: "p".to_owned(),
        thread_id,
        provider_thread_id: "t".to_owned(),
        is_new_thread: false,
        subject: None,
        from_email: None,
        from_name: None,
        to_emails: Vec::new(),
        attachment_count: 0,
        is_spam_or_trash,
        received_at: None,
        labels_gained: Vec::new(),
    })
}

#[test]
fn incoming_mail_and_replies_trigger_classification() {
    let thread_id = Uuid::new_v4();
    assert_eq!(
        thread_to_classify(&received(thread_id, false)),
        Some(thread_id)
    );
    assert_eq!(thread_to_classify(&received(thread_id, true)), None);
    let link_id = Uuid::new_v4();
    let message_id = Uuid::new_v4();
    let sent = EmailTopicEvent::MessageSent(MessageSentMetadata {
        link_id,
        owner: owner(),
        actor: None,
        message_id,
        provider_message_id: "p".to_owned(),
        thread_id,
        provider_thread_id: "t".to_owned(),
        subject: None,
        to_emails: vec!["casey@customer.example".to_owned()],
        cc_emails: vec!["jordan@customer.example".to_owned()],
        origin: EmailEventOrigin::ProviderSync,
        sent_at: Utc::now(),
    });
    assert_eq!(thread_to_classify(&sent), Some(thread_id));
    // The owner's send also rechecks threads from the people written to,
    // keyed by the message rather than the thread.
    assert_eq!(
        recheck_for(&sent),
        Some(Recheck {
            message_id,
            thread_id,
            link_id,
            recipients: vec![
                "casey@customer.example".to_owned(),
                "jordan@customer.example".to_owned()
            ],
        })
    );
    assert_eq!(recheck_for(&received(thread_id, false)), None);
}

#[test]
fn other_events_are_ignored() {
    let read = EmailTopicEvent::ThreadRead(ThreadReadMetadata {
        link_id: Uuid::new_v4(),
        owner: owner(),
        actor: None,
        thread_id: Uuid::new_v4(),
        is_read: true,
        origin: EmailEventOrigin::ProviderSync,
    });
    assert_eq!(thread_to_classify(&read), None);
}

/// Assignment reads that play `reads` in order, then repeat the last one.
fn assignments(reads: Vec<Result<usize, &'static str>>) -> impl FnMut() -> Result<usize, Report> {
    let mut reads = reads.into_iter().peekable();
    let mut last = Ok(0);
    move || {
        if let Some(read) = reads.next() {
            last = read;
        }
        last.map_err(|error| rootcause::report!(error).into_dynamic())
    }
}

#[tokio::test(start_paused = true)]
async fn a_consumer_that_never_joins_its_group_is_given_up_on() {
    let started = tokio::time::Instant::now();

    let unassigned_for = lost_group(assignments(vec![Ok(0)])).await;

    assert_eq!(unassigned_for, UNASSIGNED_LIMIT);
    assert_eq!(started.elapsed(), UNASSIGNED_LIMIT);
}

#[tokio::test(start_paused = true)]
async fn losing_every_partition_is_given_up_on_after_the_limit() {
    let started = tokio::time::Instant::now();
    // Joined at the second check, then revoked, as when a session times out.
    let reads = vec![Ok(0), Ok(6), Ok(6), Ok(0)];

    let unassigned_for = lost_group(assignments(reads)).await;

    assert_eq!(unassigned_for, UNASSIGNED_LIMIT);
    assert_eq!(
        started.elapsed(),
        3 * ASSIGNMENT_CHECK_INTERVAL + UNASSIGNED_LIMIT
    );
}

#[tokio::test(start_paused = true)]
async fn holding_partitions_again_restarts_the_count() {
    let started = tokio::time::Instant::now();
    let checks_short_of_limit =
        usize::try_from(UNASSIGNED_LIMIT.as_secs() / ASSIGNMENT_CHECK_INTERVAL.as_secs())
            .expect("checks fit");
    let mut reads = vec![Ok(0); checks_short_of_limit];
    reads.push(Ok(3));
    reads.push(Ok(0));

    let unassigned_for = lost_group(assignments(reads)).await;

    assert_eq!(unassigned_for, UNASSIGNED_LIMIT);
    let rejoined_at =
        ASSIGNMENT_CHECK_INTERVAL * u32::try_from(checks_short_of_limit).expect("checks fit");
    assert_eq!(
        started.elapsed(),
        rejoined_at + ASSIGNMENT_CHECK_INTERVAL + UNASSIGNED_LIMIT
    );
}

#[tokio::test(start_paused = true)]
async fn failed_reads_neither_start_nor_end_a_loss() {
    let started = tokio::time::Instant::now();
    let reads = vec![Ok(6), Err("no client"), Ok(0), Err("no client"), Ok(0)];

    let unassigned_for = lost_group(assignments(reads)).await;

    // The count starts at the first empty read, the third check, and a failed
    // read after it does not end it.
    assert_eq!(unassigned_for, UNASSIGNED_LIMIT);
    assert_eq!(
        started.elapsed(),
        2 * ASSIGNMENT_CHECK_INTERVAL + UNASSIGNED_LIMIT
    );
}

#[test]
fn only_new_incoming_mail_can_draft_ahead_of_time() {
    let thread_id = Uuid::new_v4();
    assert_eq!(
        owner_of_incoming(&received(thread_id, false)),
        Some(owner())
    );
    assert_eq!(owner_of_incoming(&received(thread_id, true)), None);
    let sent = EmailTopicEvent::MessageSent(MessageSentMetadata {
        link_id: Uuid::new_v4(),
        owner: owner(),
        actor: None,
        message_id: Uuid::new_v4(),
        provider_message_id: "p".to_owned(),
        thread_id,
        provider_thread_id: "t".to_owned(),
        subject: None,
        to_emails: Vec::new(),
        cc_emails: Vec::new(),
        origin: EmailEventOrigin::ProviderSync,
        sent_at: Utc::now(),
    });
    assert_eq!(owner_of_incoming(&sent), None);
}

fn verdict(is_focus: bool, needs_reply: bool) -> FocusVerdict {
    FocusVerdict {
        is_focus,
        pinned: false,
        calendar_hold_until: None,
        category: FocusCategory::Customer,
        needs_reply,
        needs_follow_up: false,
        awaiting_reply: false,
        importance: 60,
        importance_rate: 0,
    }
}

#[test]
fn only_new_focus_mail_waiting_on_a_reply_is_drafted_ahead_of_time() {
    let new_mail =
        |is_focus, needs_reply| ClassifyOutcome::Classified(verdict(is_focus, needs_reply));

    assert!(drafts_ahead(&new_mail(true, true)));
    assert!(!drafts_ahead(&new_mail(false, true)));
    assert!(!drafts_ahead(&new_mail(true, false)));
    let redecided = ClassifyOutcome::Redecided(verdict(true, true));
    assert!(!drafts_ahead(&redecided));
    assert!(!drafts_ahead(&ClassifyOutcome::UpToDate));
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../../crates/email/email/fixtures",
        scripts("email_focus")
    )
)]
async fn a_recheck_under_way_finishes_though_its_work_is_dropped(pool: Pool<Postgres>) {
    seed_inbox(&pool, OWNERS_LINK, "owner@acme.example", 3, 5).await;
    // The vendor's threads, each ruled out by a check good for a week.
    let threads = sqlx::query_scalar!(
        r#"
        INSERT INTO email_thread_focus_checks (thread_id, checked_latest_at, rule_version,
                                               is_signal, inbox_visible, outcome, recheck_at)
        SELECT t.id, t.latest_inbound_message_ts, 1, t.is_signal, t.inbox_visible,
               'ruled_out', now() + interval '7 days'
        FROM email_threads t
        JOIN email_messages m ON m.thread_id = t.id
        WHERE t.link_id = $1
          AND m.from_contact_id = md5($1::uuid::text || 'vendor')::uuid
        RETURNING thread_id
        "#,
        OWNERS_LINK,
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(threads.len(), 3);

    let service = Arc::new(FocusService::new(
        FocusPgRepository(pool.clone()),
        NoProfile,
        RecordingClassifier::new(Duration::ZERO),
        NoReaders,
        NoDueDates::default(),
        Enrolled::owner("owner@acme.example"),
    ));
    let shutdown = CancellationToken::new();
    // Nothing listens there: no draft is asked for before the work drops.
    let ahead = AheadDrafts::new(
        email_service_rpc::client::EmailRpcClient::over_channel(
            tonic::transport::Endpoint::from_static("http://127.0.0.1:9").connect_lazy(),
        ),
        AheadRollout::Everyone,
        TaskTracker::new(),
        shutdown.clone(),
    );
    let rechecks = TaskTracker::new();
    let work = classification(
        service,
        FocusWork::Recheck(Recheck {
            message_id: Uuid::now_v7(),
            thread_id: threads[0],
            link_id: OWNERS_LINK,
            recipients: vec!["Billing@Vendor.example".to_owned()],
        }),
        rechecks.clone(),
        None,
        ahead,
        None,
        FocusMetrics::default(),
        tracing::Span::none(),
    );
    // Started, then dropped as a stopping worker drops its work in flight.
    let started = tokio::time::timeout(Duration::ZERO, work).await;
    assert!(started.is_err(), "the recheck is still under way");

    rechecks.close();
    rechecks.wait().await;
    let due = sqlx::query_scalar!(
        r#"SELECT count(*) AS "due!" FROM email_thread_focus_checks WHERE recheck_at <= now()"#
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(due, 3);
}
