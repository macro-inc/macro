use std::collections::HashSet;

use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_user_id::user_id::MacroUserIdStr;
use sqlx::{Pool, Postgres};
use uuid::Uuid;
use {email_core::focus::FocusService, email_outbound::FocusPgRepository};

use super::*;
use crate::test_support::{
    Enrolled, NoDueDates, NoProfile, NoReaders, OTHERS_THREAD, OWNERS_LINK, RecordingClassifier,
    seed_inbox,
};

fn inbox(n: u128) -> FocusInboxOwner {
    FocusInboxOwner {
        link_id: Uuid::from_u128(n),
        owner: MacroUserIdStr::try_from_email(&format!("owner{n}@acme.example")).unwrap(),
        delegates: Vec::new(),
    }
}

/// A look that finds `enrolled`, with the store forgetting what it is told to.
fn look(backfills: &mut Backfills, enrolled: Vec<FocusInboxOwner>, now: Instant) {
    let left = backfills.found(enrolled, &[], now);
    backfills.forgot(&left);
}

/// Passes started, and each one's inbox number and pass.
type Started = (Vec<(Waiting, Pass)>, Vec<(u128, Pass)>);

/// Start every pass that may start, returning them and their inbox numbers.
fn start(backfills: &mut Backfills) -> Started {
    let passes: Vec<_> = std::iter::from_fn(|| backfills.next()).collect();
    let started = passes
        .iter()
        .map(|(waiting, pass)| (waiting.inbox.link_id.as_u128(), *pass))
        .collect();
    (passes, started)
}

/// Finish every pass in `passes` as completed.
fn complete(backfills: &mut Backfills, passes: Vec<(Waiting, Pass)>) {
    for (waiting, pass) in passes {
        backfills.done(waiting, pass, true, false);
    }
}

#[test]
fn every_first_pass_goes_before_any_rest() {
    let mut backfills = Backfills::default();
    look(&mut backfills, (1..=3).map(inbox).collect(), Instant::now());

    let (passes, started) = start(&mut backfills);
    assert_eq!(started, vec![(1, Pass::First), (2, Pass::First)]);
    complete(&mut backfills, passes);
    let (passes, started) = start(&mut backfills);
    assert_eq!(started, vec![(3, Pass::First), (1, Pass::Rest)]);
    complete(&mut backfills, passes);
    let (passes, started) = start(&mut backfills);
    assert_eq!(started, vec![(2, Pass::Rest), (3, Pass::Rest)]);
    complete(&mut backfills, passes);
    assert_eq!(start(&mut backfills).1, Vec::new());
}

#[test]
fn an_inbox_is_filled_once_while_its_owner_stays_in() {
    let mut backfills = Backfills::default();
    look(&mut backfills, vec![inbox(1)], Instant::now());
    let (passes, _) = start(&mut backfills);

    // Found again while running, waiting and after: never queued twice.
    look(&mut backfills, vec![inbox(1)], Instant::now());
    assert_eq!(start(&mut backfills).1, Vec::new());
    complete(&mut backfills, passes);
    look(&mut backfills, vec![inbox(1)], Instant::now());
    let (passes, started) = start(&mut backfills);
    assert_eq!(started, vec![(1, Pass::Rest)]);
    complete(&mut backfills, passes);
    look(&mut backfills, vec![inbox(1)], Instant::now());
    assert_eq!(start(&mut backfills).1, Vec::new());
}

#[test]
fn an_owner_who_leaves_and_comes_back_is_filled_again() {
    let mut backfills = Backfills::default();
    look(&mut backfills, vec![inbox(1)], Instant::now());
    for _ in 0..2 {
        let (passes, _) = start(&mut backfills);
        complete(&mut backfills, passes);
    }

    look(&mut backfills, Vec::new(), Instant::now());
    look(&mut backfills, vec![inbox(1)], Instant::now());
    assert_eq!(start(&mut backfills).1, vec![(1, Pass::First)]);
}

/// Inbox `n`, linked to the user at `email`.
fn linked_to(n: u128, email: &str) -> FocusInboxOwner {
    FocusInboxOwner {
        delegates: vec![MacroUserIdStr::try_from_email(email).unwrap()],
        ..inbox(n)
    }
}

#[test]
fn a_waiting_pass_asks_who_the_inbox_is_linked_to_at_the_latest_look() {
    const BEFORE: &str = "before@acme.example";
    const NOW: &str = "now@acme.example";
    let mut backfills = Backfills::default();
    look(
        &mut backfills,
        (1..=3).map(|n| linked_to(n, BEFORE)).collect(),
        Instant::now(),
    );
    let (passes, _) = start(&mut backfills);
    complete(&mut backfills, passes);

    // Inbox 3 waits for its first pass, 1 and 2 for the rest: each takes
    // whom the look read.
    look(
        &mut backfills,
        (1..=3).map(|n| linked_to(n, NOW)).collect(),
        Instant::now(),
    );
    let mut started = Vec::new();
    loop {
        let (passes, _) = start(&mut backfills);
        if passes.is_empty() {
            break;
        }
        for (waiting, pass) in &passes {
            started.push((
                waiting.inbox.link_id.as_u128(),
                *pass,
                waiting.inbox.clone(),
            ));
        }
        complete(&mut backfills, passes);
    }
    let expected: Vec<_> = [
        (3, Pass::First),
        (1, Pass::Rest),
        (2, Pass::Rest),
        (3, Pass::Rest),
    ]
    .into_iter()
    .map(|(n, pass)| (n, pass, linked_to(n, NOW)))
    .collect();
    assert_eq!(started, expected);
}

#[test]
fn a_pass_that_finds_the_inbox_out_of_the_rollout_leaves_it_for_the_next_look() {
    let metrics = FocusMetrics::default();
    let filled = SweepReport {
        inboxes: 1,
        ..SweepReport::default()
    };
    // Out at the start, or partway through.
    let out = [
        SweepReport::default(),
        SweepReport {
            inboxes_left: 1,
            ..filled
        },
    ];
    for report in out {
        let mut backfills = Backfills::default();
        // Start the one pass waiting, end it with `report` and say which it was.
        let pass_ending = |backfills: &mut Backfills, report: SweepReport| {
            let (mut passes, _) = start(backfills);
            let (waiting, pass) = passes.pop().unwrap();
            let ran = (waiting.inbox.link_id.as_u128(), pass);
            let started = Instant::now();
            finish(
                backfills,
                Finished {
                    waiting,
                    pass,
                    started,
                    report: Ok(report),
                    unstored: None,
                },
                &metrics,
            );
            ran
        };
        look(&mut backfills, vec![inbox(1)], Instant::now());
        pass_ending(&mut backfills, filled);
        pass_ending(&mut backfills, report);
        assert!(backfills.filled.is_empty(), "{report:?}");

        // In again at the next look: its top was filled while it was in.
        look(&mut backfills, vec![inbox(1)], Instant::now());
        assert_eq!(
            pass_ending(&mut backfills, report),
            (1, Pass::Rest),
            "{report:?}"
        );

        // Out at the next look: forgotten, and filled from the start if it
        // comes back.
        look(&mut backfills, Vec::new(), Instant::now());
        look(&mut backfills, vec![inbox(1)], Instant::now());
        assert_eq!(
            start(&mut backfills).1,
            vec![(1, Pass::First)],
            "{report:?}"
        );
    }
}

/// What the store holds of inbox `n`.
fn stored(n: u128, top_filled: bool, filled: bool) -> FocusInboxProgress {
    let at = top_filled.then(chrono::Utc::now);
    FocusInboxProgress {
        inbox: inbox(n),
        top_filled_at: at,
        filled_at: at.filter(|_| filled),
        full_read_at: None,
        read_at: at.filter(|_| filled),
    }
}

#[test]
fn after_a_restart_only_what_is_not_filled_is_filled() {
    let mut backfills = Backfills::default();
    backfills.load(vec![stored(1, true, true), stored(2, true, false)]);
    look(&mut backfills, (1..=3).map(inbox).collect(), Instant::now());

    let (passes, started) = start(&mut backfills);
    assert_eq!(started, vec![(3, Pass::First), (2, Pass::Rest)]);
    assert!(passes.iter().all(|(waiting, _)| !waiting.new));
    complete(&mut backfills, passes);
    assert_eq!(start(&mut backfills).1, vec![(3, Pass::Rest)]);
}

#[test]
fn a_look_has_the_store_forget_inboxes_that_left_but_not_unknown_ones() {
    let mut backfills = Backfills::default();
    backfills.load(vec![
        stored(1, true, true),
        stored(2, true, false),
        stored(3, true, true),
        stored(4, true, true),
    ]);
    let mut left = backfills.found(vec![inbox(1)], &[Uuid::from_u128(4)], Instant::now());
    left.sort();
    assert_eq!(left, vec![Uuid::from_u128(2), Uuid::from_u128(3)]);

    // Until the store forgets them they stay, and the next look asks again.
    let again = backfills.found(vec![inbox(1)], &[Uuid::from_u128(4)], Instant::now());
    assert_eq!(again.len(), 2);
    backfills.forgot(&again);
    let left = backfills.found(vec![inbox(1)], &[], Instant::now());
    assert_eq!(left, vec![Uuid::from_u128(4)]);
}

#[test]
fn a_pass_whose_end_was_not_stored_runs_again() {
    let metrics = FocusMetrics::default();
    let mut backfills = Backfills::default();
    look(&mut backfills, vec![inbox(1)], Instant::now());
    let (mut passes, _) = start(&mut backfills);
    let (waiting, pass) = passes.pop().unwrap();
    finish(
        &mut backfills,
        Finished {
            waiting,
            pass,
            started: Instant::now(),
            report: Ok(SweepReport {
                inboxes: 1,
                ..SweepReport::default()
            }),
            unstored: Some(rootcause::report!("connection reset")),
        },
        &metrics,
    );
    assert!(backfills.top_filled.is_empty());
    assert_eq!(start(&mut backfills).1, Vec::new());
    look(&mut backfills, vec![inbox(1)], Instant::now());
    assert_eq!(start(&mut backfills).1, vec![(1, Pass::First)]);
    assert_eq!(metrics.take().sums[&Metric::BackfillPassFailures], 1.0);
}

#[test]
fn a_stopped_pass_holds_the_rest_until_the_next_look_and_runs_again() {
    let mut backfills = Backfills::default();
    look(&mut backfills, (1..=3).map(inbox).collect(), Instant::now());
    let (mut passes, _) = start(&mut backfills);

    let (first, pass) = passes.remove(0);
    backfills.done(first, pass, false, true);
    assert_eq!(start(&mut backfills).1, Vec::new());

    look(&mut backfills, (1..=3).map(inbox).collect(), Instant::now());
    let (more, started) = start(&mut backfills);
    assert_eq!(started, vec![(3, Pass::First)]);
    complete(&mut backfills, passes);
    complete(&mut backfills, more);
    assert_eq!(
        start(&mut backfills).1,
        vec![(1, Pass::First), (2, Pass::Rest)]
    );
}

type TestService = FocusService<
    FocusPgRepository,
    NoProfile,
    RecordingClassifier,
    NoReaders,
    NoDueDates,
    Enrolled,
>;

#[test]
fn only_inboxes_found_after_the_first_look_are_new_and_a_retry_keeps_its_find() {
    let mut backfills = Backfills::default();
    let start_up = Instant::now();
    look(&mut backfills, vec![inbox(1)], start_up);
    let later = start_up + Duration::from_secs(60);
    look(&mut backfills, vec![inbox(1), inbox(2)], later);

    let (mut passes, _) = start(&mut backfills);
    let news: Vec<_> = passes.iter().map(|(waiting, _)| waiting.new).collect();
    assert_eq!(news, vec![false, true], "inbox 1 was there at the start");

    // Inbox 2's pass stops; found again, it is still timed from its find.
    let (second, pass) = passes.remove(1);
    backfills.done(second, pass, false, false);
    look(
        &mut backfills,
        vec![inbox(1), inbox(2)],
        later + Duration::from_secs(60),
    );
    let (passes, _) = start(&mut backfills);
    let (retried, _) = passes
        .iter()
        .find(|(waiting, _)| waiting.inbox.link_id == inbox(2).link_id)
        .unwrap();
    assert!(retried.new);
    assert_eq!(retried.found, later);
}

fn service(
    pool: Pool<Postgres>,
    classifier: RecordingClassifier,
    due_dates: NoDueDates,
    enrolled: Enrolled,
) -> Arc<TestService> {
    Arc::new(FocusService::new(
        FocusPgRepository(pool),
        NoProfile,
        classifier,
        NoReaders,
        due_dates,
        enrolled,
    ))
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../../crates/email/email/fixtures",
        scripts("email_focus")
    )
)]
async fn an_enrolled_inbox_fills_with_no_mail_arriving(pool: Pool<Postgres>) {
    seed_inbox(&pool, OWNERS_LINK, "owner@acme.example", 40, 20).await;
    let classifier = RecordingClassifier::new(Duration::ZERO);
    let mut asked = classifier.asked_count.subscribe();
    let service = service(
        pool,
        classifier.clone(),
        NoDueDates::default(),
        Enrolled::owner("owner@acme.example"),
    );
    let shutdown = CancellationToken::new();
    let metrics = FocusMetrics::default();
    let backfills = tokio::spawn(run_backfills(
        service,
        30,
        metrics.clone(),
        shutdown.clone(),
    ));

    // The seeded threads and the fixture's own signal mail in the window.
    tokio::time::timeout(
        Duration::from_secs(30),
        asked.wait_for(|asked| *asked >= 41),
    )
    .await
    .expect("the inbox fills within the first look")
    .unwrap();
    shutdown.cancel();
    backfills.await.unwrap().unwrap();

    let asked = classifier.asked.lock().unwrap().clone();
    let distinct: HashSet<_> = asked.iter().collect();
    assert_eq!(distinct.len(), asked.len(), "no thread is classified twice");
    assert!(
        !asked.contains(&OTHERS_THREAD),
        "the other owner is not enrolled"
    );
    let batch = metrics.take();
    assert_eq!(batch.samples[&Metric::EnrolledInboxes], vec![1.0]);
    assert!(
        !batch
            .samples
            .contains_key(&Metric::BackfillTopFilledSeconds),
        "an inbox the first look finds is not timed: it may have joined long before"
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../../crates/email/email/fixtures",
        scripts("email_focus")
    )
)]
async fn a_restart_leaves_a_filled_inbox_to_the_sweep(pool: Pool<Postgres>) {
    const OWNER: &str = "owner@acme.example";
    const JOINED: &str = "joined@acme.example";
    let joined_link = Uuid::from_u128(0xd001);
    seed_inbox(&pool, OWNERS_LINK, OWNER, 40, 20).await;
    seed_inbox(&pool, joined_link, JOINED, 10, 20).await;

    // Before the restart: the owner's inbox is stored as filled, though only
    // its last days were read, so a backfill after the restart would ask
    // about the rest.
    let before = service(
        pool.clone(),
        RecordingClassifier::new(Duration::ZERO),
        NoDueDates::default(),
        Enrolled::owner(OWNER),
    );
    let owners = FocusInboxOwner {
        link_id: OWNERS_LINK,
        owner: MacroUserIdStr::try_from_email(OWNER).unwrap(),
        delegates: Vec::new(),
    };
    let started = chrono::Utc::now();
    let report = before
        .backfill(
            &owners,
            chrono::Duration::days(FIRST_FILL_DAYS),
            THREADS_AT_ONCE,
            DueDates::Read,
        )
        .await
        .unwrap();
    before.filled(OWNERS_LINK, started, &report).await.unwrap();

    // After it, an inbox that joined meanwhile fills; the owner's is not read.
    let classifier = RecordingClassifier::new(Duration::ZERO);
    let mut asked = classifier.asked_count.subscribe();
    let enrolled = Enrolled(HashSet::from([
        MacroUserIdStr::try_from_email(OWNER).unwrap(),
        MacroUserIdStr::try_from_email(JOINED).unwrap(),
    ]));
    let after = service(
        pool.clone(),
        classifier.clone(),
        NoDueDates::default(),
        enrolled,
    );
    let shutdown = CancellationToken::new();
    let backfills = tokio::spawn(run_backfills(
        after,
        30,
        FocusMetrics::default(),
        shutdown.clone(),
    ));
    tokio::time::timeout(
        Duration::from_secs(30),
        asked.wait_for(|asked| *asked >= 10),
    )
    .await
    .expect("the joined inbox fills")
    .unwrap();
    shutdown.cancel();
    backfills.await.unwrap().unwrap();

    let asked: HashSet<Uuid> = classifier.asked.lock().unwrap().iter().copied().collect();
    let joined: HashSet<Uuid> = sqlx::query_scalar!(
        "SELECT id FROM email_threads WHERE link_id = $1",
        joined_link
    )
    .fetch_all(&pool)
    .await
    .unwrap()
    .into_iter()
    .collect();
    assert_eq!(asked, joined, "only the joined inbox is backfilled");
}

/// How fast inboxes fill with the classifier and due date latencies measured
/// on dev (Jev about 150 ms; a due date about 250 ms for the 3 threads in 10
/// that land in Focus). Run with
/// `cargo test -p email_focus_worker fill_speed -- --ignored --nocapture`.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
#[ignore = "a timing measurement, not a check"]
async fn fill_speed(pool: Pool<Postgres>) {
    let classifier = RecordingClassifier::new(Duration::from_millis(150)).focus_in_tenths(3);
    let due_dates = NoDueDates {
        latency: Duration::from_millis(250),
        ..NoDueDates::default()
    };

    // One new inbox, by its threads in the window.
    for (n, threads) in [(1_u128, 300), (2, 1_000), (3, 3_000)] {
        let owner = format!("size{n}@acme.example");
        let link_id = Uuid::from_u128(0xb000 + n);
        seed_inbox(&pool, link_id, &owner, threads, 29).await;
        let service = service(
            pool.clone(),
            classifier.clone(),
            due_dates.clone(),
            Enrolled::owner(&owner),
        );
        let started = Instant::now();
        let report = service
            .backfill(
                &FocusInboxOwner {
                    link_id,
                    owner: MacroUserIdStr::try_from_email(&owner).unwrap(),
                    delegates: Vec::new(),
                },
                chrono::Duration::days(30),
                THREADS_AT_ONCE,
                DueDates::Read,
            )
            .await
            .unwrap();
        println!(
            "one inbox, {threads} threads: classified {} in {:.1}s",
            report.classified,
            started.elapsed().as_secs_f64()
        );
    }

    // A rollout step: many inboxes found at once, filled by the worker's loop.
    let inboxes: u128 = 24;
    let threads: i32 = 500;
    let mut owners = HashSet::new();
    for n in 0..inboxes {
        let owner = format!("step{n}@acme.example");
        seed_inbox(&pool, Uuid::from_u128(0xc000 + n), &owner, threads, 29).await;
        owners.insert(MacroUserIdStr::try_from_email(&owner).unwrap());
    }
    let classifier = RecordingClassifier::new(Duration::from_millis(150)).focus_in_tenths(3);
    let mut asked = classifier.asked_count.subscribe();
    let due_dates = NoDueDates {
        latency: Duration::from_millis(250),
        ..NoDueDates::default()
    };
    let service = service(pool, classifier, due_dates.clone(), Enrolled(owners));
    let shutdown = CancellationToken::new();
    let started = Instant::now();
    let backfills = tokio::spawn(run_backfills(
        service,
        30,
        FocusMetrics::default(),
        shutdown.clone(),
    ));
    let total = usize::try_from(inboxes).unwrap() * usize::try_from(threads).unwrap();
    // The first passes cover 3 of the 29 days seeded.
    asked
        .wait_for(|asked| *asked >= total * 3 / 29)
        .await
        .unwrap();
    let first = started.elapsed().as_secs_f64();
    asked.wait_for(|asked| *asked >= total).await.unwrap();
    let took = started.elapsed().as_secs_f64();
    shutdown.cancel();
    backfills.await.unwrap().unwrap();
    println!(
        "rollout step, {inboxes} inboxes of {threads} threads: last 3 days of every inbox \
         in {first:.1}s, all {total} in {took:.1}s ({:.1} threads/s, due dates {})",
        f64::from(u32::try_from(total).unwrap()) / took,
        due_dates.calls.lock().unwrap()
    );
}

#[test]
fn a_completed_pass_times_a_new_inbox_and_not_one_found_at_the_start() {
    let metrics = FocusMetrics::default();
    let mut backfills = Backfills::default();
    let filled = SweepReport {
        inboxes: 1,
        ..SweepReport::default()
    };
    let cases = [
        (false, filled, false),
        (true, filled, true),
        // Not enrolled, or a thread failed: not filled.
        (true, SweepReport::default(), false),
        (
            true,
            SweepReport {
                failed: 1,
                ..filled
            },
            false,
        ),
    ];
    for (new, report, timed_expected) in cases {
        let now = Instant::now();
        let finished = Finished {
            waiting: Waiting {
                inbox: inbox(1),
                found: now,
                new,
            },
            pass: Pass::First,
            started: now,
            report: Ok(report),
            unstored: None,
        };
        finish(&mut backfills, finished, &metrics);
        let timed = metrics
            .take()
            .samples
            .get(&Metric::BackfillTopFilledSeconds)
            .map(Vec::len);
        assert_eq!(timed, timed_expected.then_some(1), "new: {new}");
    }
}
