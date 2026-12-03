//! A write's ledger updates on a team object hold only while its claim and
//! its run's lease do: a writer fenced out records nothing and finishes
//! nothing, so a teammate who took the claim over finishes it alone.

use super::*;
use crate::domain::models::{WrittenKind, WrittenObject};
use crate::domain::ports::{HeldClaim, HeldWrite, RunLease, WrittenObjects};
use std::sync::atomic::{AtomicUsize, Ordering};

/// `user`'s run, writing, held by `worker` for `lease`.
async fn writing_as(
    repo: &PgImportRepo,
    user: &MacroUserIdStr<'static>,
    worker: Uuid,
    lease: Duration,
) -> RunLease {
    repo.start_run(user, ImportSource::Notion, &[])
        .await
        .unwrap();
    repo.transition_run(
        user,
        ImportSource::Notion,
        &[RunStatus::Running],
        RunStatus::Importing,
        None,
    )
    .await
    .unwrap();
    let job = NotionJob::Plan {
        scope: import_notion::domain::model::ImportScope::Everything,
        sharing: crate::domain::models::NotionSharing::Team,
    };
    repo.take_run(user, worker, lease, &job, None)
        .await
        .unwrap()
        .unwrap()
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_writer_whose_claim_was_taken_over_can_neither_journal_nor_finish(pool: PgPool) {
    let repo = PgImportRepo::new(pool.clone());
    let team = Uuid::now_v7();
    let ana = member(&pool, "fence-ana", team).await;
    let bo = member(&pool, "fence-bo", team).await;
    let anas = roadmap_plan(&repo, &ana).await;
    let bos = roadmap_plan(&repo, &bo).await;
    let anas_worker = Uuid::now_v7();
    let bos_worker = Uuid::now_v7();
    let anas_lease = writing_as(&repo, &ana, anas_worker, Duration::from_secs(90)).await;
    repo.claim_importing(&ana, &[anas], &[anas], Some(team))
        .await
        .unwrap();
    // Ana's lease lapses and Bo takes her claim over...
    sqlx::query!(
        "UPDATE import_run SET lease_expires_at = NOW() - INTERVAL '1 minute' WHERE user_id = $1",
        ana.as_ref()
    )
    .execute(&pool)
    .await
    .unwrap();
    let bos_lease = writing_as(&repo, &bo, bos_worker, Duration::from_secs(90)).await;
    repo.claim_importing(&bo, &[bos], &[bos], Some(team))
        .await
        .unwrap();
    assert_eq!(
        repo.claim_team_object(&bo, bos, team, true).await.unwrap(),
        TeamClaim::Held
    );
    // ...then Ana's stalled writer wakes and renews its lease, which nobody
    // else took.
    sqlx::query!(
        "UPDATE import_run SET lease_expires_at = NOW() + INTERVAL '1 minute' WHERE user_id = $1",
        ana.as_ref()
    )
    .execute(&pool)
    .await
    .unwrap();
    let anas_claim = HeldClaim {
        team: Some(team),
        lease: anas_lease,
    };
    let anas_record = Uuid::now_v7();

    let journaled = repo
        .record_held_written(
            &ana,
            &WrittenObject::own(anas, WrittenKind::CrmRecord, anas_record),
            anas_claim,
        )
        .await
        .unwrap();
    let marked = repo
        .mark_held_imported(&ana, anas, &anas_record.to_string(), "md", anas_claim)
        .await
        .unwrap();

    assert_eq!(
        journaled,
        HeldWrite::Skipped,
        "a writer without the claim journals nothing"
    );
    assert!(repo.written(&ana, &[anas]).await.unwrap().is_empty());
    assert_eq!(marked, HeldWrite::Skipped);
    let anas_row = repo.get(&ana, anas).await.unwrap().unwrap();
    assert_eq!(anas_row.status, ImportStatus::Importing);
    assert_eq!(anas_row.team_id, None, "the team's claim is not restored");

    // Bo, who holds the claim, journals and finishes without a unique-index
    // error.
    let bos_claim = HeldClaim {
        team: Some(team),
        lease: bos_lease,
    };
    let bos_record = Uuid::now_v7();
    assert_eq!(
        repo.record_held_written(
            &bo,
            &WrittenObject::own(bos, WrittenKind::CrmRecord, bos_record),
            bos_claim,
        )
        .await
        .unwrap(),
        HeldWrite::Done(())
    );
    let HeldWrite::Done(bos_row) = repo
        .mark_held_imported(&bo, bos, &bos_record.to_string(), "md", bos_claim)
        .await
        .unwrap()
    else {
        panic!("Bo holds the claim");
    };
    assert_eq!(bos_row.row.status, ImportStatus::Imported);
    assert_eq!(bos_row.row.team_id, Some(team));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_writer_whose_lease_lapsed_cannot_journal_or_finish(pool: PgPool) {
    let repo = PgImportRepo::new(pool.clone());
    let team = Uuid::now_v7();
    let ana = member(&pool, "lapsed-ana", team).await;
    let anas = roadmap_plan(&repo, &ana).await;
    let worker = Uuid::now_v7();
    let lease = writing_as(&repo, &ana, worker, Duration::from_secs(90)).await;
    repo.claim_importing(&ana, &[anas], &[anas], Some(team))
        .await
        .unwrap();
    // Nobody took the claim over; the lease alone lapsed.
    sqlx::query!(
        "UPDATE import_run SET lease_expires_at = NOW() - INTERVAL '1 minute' WHERE user_id = $1",
        ana.as_ref()
    )
    .execute(&pool)
    .await
    .unwrap();
    let held = HeldClaim {
        team: Some(team),
        lease,
    };
    let record = Uuid::now_v7();

    let journaled = repo
        .record_held_written(
            &ana,
            &WrittenObject::own(anas, WrittenKind::CrmRecord, record),
            held,
        )
        .await
        .unwrap();
    let marked = repo
        .mark_held_imported(&ana, anas, &record.to_string(), "md", held)
        .await
        .unwrap();

    assert_eq!(journaled, HeldWrite::LeaseLost);
    assert_eq!(marked, HeldWrite::LeaseLost);
    let row = repo.get(&ana, anas).await.unwrap().unwrap();
    assert_eq!(row.status, ImportStatus::Importing);
    assert_eq!(row.team_id, Some(team), "the claim stays for the adopter");
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_run_its_own_process_adopted_again_fences_out_the_earlier_job(pool: PgPool) {
    let repo = PgImportRepo::new(pool.clone());
    let team = Uuid::now_v7();
    let ana = member(&pool, "readopted-ana", team).await;
    let anas = roadmap_plan(&repo, &ana).await;
    let process = Uuid::now_v7();
    let earlier = writing_as(&repo, &ana, process, Duration::from_secs(90)).await;
    repo.claim_importing(&ana, &[anas], &[anas], Some(team))
        .await
        .unwrap();
    // The earlier job could not renew for longer than its lease (a database
    // outage), and the same process's sweeper adopted the run again.
    sqlx::query!(
        "UPDATE import_run SET lease_expires_at = NOW() - INTERVAL '1 minute' WHERE user_id = $1",
        ana.as_ref()
    )
    .execute(&pool)
    .await
    .unwrap();
    let adopted = repo
        .adopt_stalled_runs(
            Some(&ana),
            process,
            Duration::from_secs(90),
            Duration::from_secs(600),
            1,
        )
        .await
        .unwrap();
    assert_eq!(adopted.len(), 1, "{adopted:?}");
    let later = adopted[0].lease;
    assert_eq!(later.owner, earlier.owner, "the same process");
    let record = Uuid::now_v7();

    let renewed = repo
        .renew_lease(&ana, earlier, Duration::from_secs(90))
        .await
        .unwrap();
    let journaled = repo
        .record_held_written(
            &ana,
            &WrittenObject::own(anas, WrittenKind::CrmRecord, record),
            HeldClaim {
                team: Some(team),
                lease: earlier,
            },
        )
        .await
        .unwrap();
    let marked = repo
        .mark_held_imported(
            &ana,
            anas,
            &record.to_string(),
            "md",
            HeldClaim {
                team: Some(team),
                lease: earlier,
            },
        )
        .await
        .unwrap();

    assert!(!renewed, "the earlier job loses its lease");
    assert!(
        !repo.release_lease(&ana, earlier).await.unwrap(),
        "nor can it release the adopter's"
    );
    assert_eq!(
        journaled,
        HeldWrite::LeaseLost,
        "the earlier job journals nothing"
    );
    assert_eq!(marked, HeldWrite::LeaseLost);
    assert!(repo.written(&ana, &[anas]).await.unwrap().is_empty());
    // The job that adopted it holds the lease and finishes the object.
    let held = HeldClaim {
        team: Some(team),
        lease: later,
    };
    assert!(
        repo.renew_lease(&ana, later, Duration::from_secs(90))
            .await
            .unwrap()
    );
    assert_eq!(
        repo.record_held_written(
            &ana,
            &WrittenObject::own(anas, WrittenKind::CrmRecord, record),
            held,
        )
        .await
        .unwrap(),
        HeldWrite::Done(())
    );
    let HeldWrite::Done(row) = repo
        .mark_held_imported(&ana, anas, &record.to_string(), "md", held)
        .await
        .unwrap()
    else {
        panic!("the adopter holds the lease");
    };
    assert_eq!(row.row.status, ImportStatus::Imported);
}

/// Wait until some backend is blocked on `holder`'s locks.
async fn blocked_by(pool: &PgPool, holder: i32) {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(30);
    while tokio::time::Instant::now() < deadline {
        let waiting = sqlx::query_scalar!(
            r#"SELECT EXISTS (
                   SELECT 1 FROM pg_stat_activity
                   WHERE wait_event_type = 'Lock' AND $1 = ANY (pg_blocking_pids(pid))
               ) AS "waiting!""#,
            holder
        )
        .fetch_one(pool)
        .await
        .unwrap();
        if waiting {
            return;
        }
    }
    panic!("no backend waited on backend {holder}'s locks before the deadline");
}

/// Let `user`'s run lease run out by the clock, reading the run unlocked.
async fn outlive_lease(pool: &PgPool, user: &MacroUserIdStr<'static>) {
    sqlx::query!(
        r#"SELECT pg_sleep(GREATEST(0, EXTRACT(EPOCH FROM lease_expires_at - clock_timestamp())::float8 + 0.05)) AS "slept"
           FROM import_run WHERE user_id = $1"#,
        user.as_ref()
    )
    .fetch_one(pool)
    .await
    .unwrap();
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_journal_waiting_on_its_row_keeps_its_run_from_being_adopted(pool: PgPool) {
    let repo = PgImportRepo::new(pool.clone());
    let team = Uuid::now_v7();
    let ana = member(&pool, "inflight-journal-ana", team).await;
    let anas = roadmap_plan(&repo, &ana).await;
    let lease = writing_as(&repo, &ana, Uuid::now_v7(), Duration::from_secs(2)).await;
    repo.claim_importing(&ana, &[anas], &[anas], Some(team))
        .await
        .unwrap();
    // Another statement holds Ana's ledger row while her journal comes in.
    let mut blocker = pool.begin().await.unwrap();
    let blocker_pid = sqlx::query_scalar!(r#"SELECT pg_backend_pid() AS "pid!""#)
        .fetch_one(&mut *blocker)
        .await
        .unwrap();
    sqlx::query!(
        "SELECT id FROM import_entity WHERE id = $1 FOR UPDATE",
        anas
    )
    .fetch_one(&mut *blocker)
    .await
    .unwrap();
    let journal = tokio::spawn({
        let repo = repo.clone();
        let ana = ana.clone();
        async move {
            repo.record_held_written(
                &ana,
                &WrittenObject::own(anas, WrittenKind::CrmRecord, Uuid::now_v7()),
                HeldClaim {
                    team: Some(team),
                    lease,
                },
            )
            .await
            .unwrap()
        }
    });
    blocked_by(&pool, blocker_pid).await;
    // Its lease runs out while it waits, and another process tries to adopt
    // the run.
    outlive_lease(&pool, &ana).await;
    let adopted = repo
        .adopt_stalled_runs(
            Some(&ana),
            Uuid::now_v7(),
            Duration::from_secs(90),
            Duration::from_secs(600),
            1,
        )
        .await
        .unwrap();
    blocker.rollback().await.unwrap();
    let journaled = journal.await.unwrap();

    assert!(
        adopted.is_empty(),
        "no adoption while a fenced write holds the run: {adopted:?}"
    );
    assert_eq!(
        journaled,
        HeldWrite::Done(()),
        "it journaled under the lease it held"
    );
    // Once it is done the run is adopted, and the earlier lease journals
    // nothing more.
    let adopted = repo
        .adopt_stalled_runs(
            Some(&ana),
            Uuid::now_v7(),
            Duration::from_secs(90),
            Duration::from_secs(600),
            1,
        )
        .await
        .unwrap();
    assert_eq!(adopted.len(), 1, "{adopted:?}");
    assert_eq!(
        repo.record_held_written(
            &ana,
            &WrittenObject::own(anas, WrittenKind::CrmRecord, Uuid::now_v7()),
            HeldClaim {
                team: Some(team),
                lease,
            },
        )
        .await
        .unwrap(),
        HeldWrite::LeaseLost
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_finish_waiting_on_its_row_keeps_its_run_from_being_adopted(pool: PgPool) {
    let repo = PgImportRepo::new(pool.clone());
    let team = Uuid::now_v7();
    let ana = member(&pool, "inflight-finish-ana", team).await;
    let anas = roadmap_plan(&repo, &ana).await;
    let lease = writing_as(&repo, &ana, Uuid::now_v7(), Duration::from_secs(2)).await;
    repo.claim_importing(&ana, &[anas], &[anas], Some(team))
        .await
        .unwrap();
    let mut blocker = pool.begin().await.unwrap();
    let blocker_pid = sqlx::query_scalar!(r#"SELECT pg_backend_pid() AS "pid!""#)
        .fetch_one(&mut *blocker)
        .await
        .unwrap();
    sqlx::query!(
        "SELECT id FROM import_entity WHERE id = $1 FOR UPDATE",
        anas
    )
    .fetch_one(&mut *blocker)
    .await
    .unwrap();
    let finish = tokio::spawn({
        let repo = repo.clone();
        let ana = ana.clone();
        async move {
            repo.mark_held_imported(
                &ana,
                anas,
                &Uuid::now_v7().to_string(),
                "md",
                HeldClaim {
                    team: Some(team),
                    lease,
                },
            )
            .await
            .unwrap()
        }
    });
    blocked_by(&pool, blocker_pid).await;
    outlive_lease(&pool, &ana).await;
    let adopted = repo
        .adopt_stalled_runs(
            Some(&ana),
            Uuid::now_v7(),
            Duration::from_secs(90),
            Duration::from_secs(600),
            1,
        )
        .await
        .unwrap();
    blocker.rollback().await.unwrap();
    let finished = finish.await.unwrap();

    assert!(
        adopted.is_empty(),
        "no adoption while a fenced write holds the run: {adopted:?}"
    );
    assert_eq!(
        match finished {
            HeldWrite::Done(finish) => Some(finish.row.status),
            _ => None,
        },
        Some(ImportStatus::Imported),
        "it finished under the lease it held"
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_fenced_write_gives_up_on_a_held_row_and_frees_its_run(pool: PgPool) {
    let repo = PgImportRepo::new(pool.clone());
    let team = Uuid::now_v7();
    let ana = member(&pool, "bounded-ana", team).await;
    let anas = roadmap_plan(&repo, &ana).await;
    let lease = writing_as(&repo, &ana, Uuid::now_v7(), Duration::from_secs(90)).await;
    repo.claim_importing(&ana, &[anas], &[anas], Some(team))
        .await
        .unwrap();
    let held = HeldClaim {
        team: Some(team),
        lease,
    };
    // Another statement holds Ana's ledger row and does not let go.
    let mut blocker = pool.begin().await.unwrap();
    sqlx::query!(
        "SELECT id FROM import_entity WHERE id = $1 FOR UPDATE",
        anas
    )
    .fetch_one(&mut *blocker)
    .await
    .unwrap();
    let bound = Duration::from_secs(20);

    let journaled = tokio::time::timeout(
        bound,
        repo.record_held_written(
            &ana,
            &WrittenObject::own(anas, WrittenKind::CrmRecord, Uuid::now_v7()),
            held,
        ),
    )
    .await
    .expect("the journal gave up within its bound");
    let finished = tokio::time::timeout(
        bound,
        repo.mark_held_imported(&ana, anas, &Uuid::now_v7().to_string(), "md", held),
    )
    .await
    .expect("the finish gave up within its bound");
    let failed = tokio::time::timeout(bound, repo.fail_held(&ana, anas, "failed", lease))
        .await
        .expect("the failure gave up within its bound");
    // The run row is free again: the job's heartbeat renews its lease.
    let renewed = repo
        .renew_lease(&ana, lease, Duration::from_secs(90))
        .await
        .unwrap();
    blocker.rollback().await.unwrap();

    assert!(
        matches!(journaled, Err(ImportError::LedgerBusy)),
        "{journaled:?}"
    );
    assert!(
        matches!(finished, Err(ImportError::LedgerBusy)),
        "{finished:?}"
    );
    assert!(matches!(failed, Err(ImportError::LedgerBusy)), "{failed:?}");
    assert!(renewed);
    let row = repo.get(&ana, anas).await.unwrap().unwrap();
    assert_eq!(row.status, ImportStatus::Importing, "nothing was written");
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn failing_a_holder_and_claiming_its_waiter_never_deadlock(pool: PgPool) {
    let repo = PgImportRepo::new(pool.clone());
    let team = Uuid::now_v7();
    let ana = member(&pool, "order-ana", team).await;
    let bo = member(&pool, "order-bo", team).await;
    let anas = roadmap_plan(&repo, &ana).await;
    let bos = roadmap_plan(&repo, &bo).await;
    writing_as(&repo, &ana, Uuid::now_v7(), Duration::from_secs(90)).await;
    repo.claim_importing(&ana, &[anas], &[anas], Some(team))
        .await
        .unwrap();
    repo.claim_importing(&bo, &[bos], &[bos], Some(team))
        .await
        .unwrap();
    assert!(repo.wait_on(&bo, bos, anas).await.unwrap());
    // Bo's claim takes his own (waiting) row first, as a claim does...
    let mut claim = pool.begin().await.unwrap();
    let claim_pid = sqlx::query_scalar!(r#"SELECT pg_backend_pid() AS "pid!""#)
        .fetch_one(&mut *claim)
        .await
        .unwrap();
    sqlx::query!("SELECT id FROM import_entity WHERE id = $1 FOR UPDATE", bos)
        .fetch_one(&mut *claim)
        .await
        .unwrap();
    // ...while Ana's row fails, which releases Bo's row too...
    let failed = tokio::spawn({
        let repo = repo.clone();
        let ana = ana.clone();
        async move { repo.mark_import_failed(&ana, anas, "failed").await }
    });
    blocked_by(&pool, claim_pid).await;
    // ...and the claim then takes the row it waits on.
    let holder = sqlx::query!(
        "SELECT id FROM import_entity WHERE id = $1 FOR UPDATE",
        anas
    )
    .fetch_one(&mut *claim)
    .await;
    claim.commit().await.unwrap();
    let failed = failed.await.unwrap();

    assert!(holder.is_ok(), "the claim took Ana's row: {holder:?}");
    assert!(failed.unwrap(), "Ana's row failed");
    let bos_row = repo.get(&bo, bos).await.unwrap().unwrap();
    assert_eq!(bos_row.status, ImportStatus::Staged);
    assert_eq!(bos_row.waiting_on, None);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_lease_that_runs_out_while_its_run_is_locked_journals_nothing(pool: PgPool) {
    let repo = PgImportRepo::new(pool.clone());
    let team = Uuid::now_v7();
    let ana = member(&pool, "locked-run-ana", team).await;
    let anas = roadmap_plan(&repo, &ana).await;
    let lease = writing_as(&repo, &ana, Uuid::now_v7(), Duration::from_secs(2)).await;
    repo.claim_importing(&ana, &[anas], &[anas], Some(team))
        .await
        .unwrap();
    // Another statement locks the run row without changing it.
    let mut locker = pool.begin().await.unwrap();
    let locker_pid = sqlx::query_scalar!(r#"SELECT pg_backend_pid() AS "pid!""#)
        .fetch_one(&mut *locker)
        .await
        .unwrap();
    sqlx::query!(
        "SELECT user_id FROM import_run WHERE user_id = $1 FOR NO KEY UPDATE",
        ana.as_ref()
    )
    .fetch_one(&mut *locker)
    .await
    .unwrap();
    let journal = tokio::spawn({
        let repo = repo.clone();
        let ana = ana.clone();
        async move {
            repo.record_held_written(
                &ana,
                &WrittenObject::own(anas, WrittenKind::CrmRecord, Uuid::now_v7()),
                HeldClaim {
                    team: Some(team),
                    lease,
                },
            )
            .await
            .unwrap()
        }
    });
    blocked_by(&pool, locker_pid).await;
    // The lease runs out while the journal waits, and the locker lets go of
    // the run unchanged.
    outlive_lease(&pool, &ana).await;
    locker.rollback().await.unwrap();

    assert_eq!(journal.await.unwrap(), HeldWrite::LeaseLost);
    assert!(repo.written(&ana, &[anas]).await.unwrap().is_empty());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn waiting_on_a_held_holder_gives_up_within_its_bound(pool: PgPool) {
    let repo = PgImportRepo::new(pool.clone());
    let team = Uuid::now_v7();
    let ana = member(&pool, "busy-wait-ana", team).await;
    let bo = member(&pool, "busy-wait-bo", team).await;
    let anas = roadmap_plan(&repo, &ana).await;
    let bos = roadmap_plan(&repo, &bo).await;
    repo.claim_importing(&ana, &[anas], &[anas], Some(team))
        .await
        .unwrap();
    repo.claim_importing(&bo, &[bos], &[bos], Some(team))
        .await
        .unwrap();
    // Another statement holds Ana's row and does not let go.
    let mut blocker = pool.begin().await.unwrap();
    sqlx::query!(
        "SELECT id FROM import_entity WHERE id = $1 FOR UPDATE",
        anas
    )
    .fetch_one(&mut *blocker)
    .await
    .unwrap();

    let waited = tokio::time::timeout(Duration::from_secs(20), repo.wait_on(&bo, bos, anas))
        .await
        .expect("the wait gave up within its bound");
    blocker.rollback().await.unwrap();

    assert!(matches!(waited, Err(ImportError::LedgerBusy)), "{waited:?}");
    assert_eq!(repo.get(&bo, bos).await.unwrap().unwrap().waiting_on, None);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn claiming_again_after_a_busy_wait_gives_up_within_its_bound(pool: PgPool) {
    let repo = PgImportRepo::new(pool.clone());
    let team = Uuid::now_v7();
    let ana = member(&pool, "busy-claim-ana", team).await;
    let bo = member(&pool, "busy-claim-bo", team).await;
    let anas = roadmap_plan(&repo, &ana).await;
    let bos = roadmap_plan(&repo, &bo).await;
    writing_as(&repo, &ana, Uuid::now_v7(), Duration::from_secs(90)).await;
    repo.claim_importing(&ana, &[anas], &[anas], Some(team))
        .await
        .unwrap();
    repo.claim_importing(&bo, &[bos], &[bos], None)
        .await
        .unwrap();
    // Bo's claim finds Ana writing the object...
    assert_eq!(
        repo.claim_team_object(&bo, bos, team, true).await.unwrap(),
        TeamClaim::Waiting { holder: anas }
    );
    // ...then another statement holds Ana's row and does not let go, past
    // Bo's wait and the claim after it.
    let mut blocker = pool.begin().await.unwrap();
    sqlx::query!(
        "SELECT id FROM import_entity WHERE id = $1 FOR UPDATE",
        anas
    )
    .fetch_one(&mut *blocker)
    .await
    .unwrap();
    let waited = repo.wait_on(&bo, bos, anas).await;
    assert!(matches!(waited, Err(ImportError::LedgerBusy)), "{waited:?}");

    let claimed = tokio::time::timeout(
        Duration::from_secs(20),
        repo.claim_team_object(&bo, bos, team, true),
    )
    .await
    .expect("the claim gave up within its bound");
    blocker.rollback().await.unwrap();

    assert!(
        matches!(claimed, Err(ImportError::LedgerBusy)),
        "{claimed:?}"
    );
    let row = repo.get(&bo, bos).await.unwrap().unwrap();
    assert_eq!((row.team_id, row.waiting_on), (None, None));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn waiting_again_and_finishing_the_holder_never_deadlock(pool: PgPool) {
    let repo = PgImportRepo::new(pool.clone());
    let team = Uuid::now_v7();
    let ana = member(&pool, "rewait-ana", team).await;
    let bo = member(&pool, "rewait-bo", team).await;
    let anas = roadmap_plan(&repo, &ana).await;
    let bos = roadmap_plan(&repo, &bo).await;
    repo.claim_importing(&ana, &[anas], &[anas], Some(team))
        .await
        .unwrap();
    repo.claim_importing(&bo, &[bos], &[bos], Some(team))
        .await
        .unwrap();
    assert!(repo.wait_on(&bo, bos, anas).await.unwrap());
    // Finishing Ana's row locks its waiters first, as a held finish does...
    let mut finish = pool.begin().await.unwrap();
    let finish_pid = sqlx::query_scalar!(r#"SELECT pg_backend_pid() AS "pid!""#)
        .fetch_one(&mut *finish)
        .await
        .unwrap();
    sqlx::query!("SELECT id FROM import_entity WHERE id = $1 FOR UPDATE", bos)
        .fetch_one(&mut *finish)
        .await
        .unwrap();
    // ...while Bo's row registers its wait on Ana's again.
    let waited = tokio::spawn({
        let repo = repo.clone();
        let bo = bo.clone();
        async move { repo.wait_on(&bo, bos, anas).await }
    });
    blocked_by(&pool, finish_pid).await;
    // The finish then updates the holder.
    let updated = sqlx::query!(
        "UPDATE import_entity SET updated_at = NOW() WHERE id = $1",
        anas
    )
    .execute(&mut *finish)
    .await;
    let committed = finish.commit().await;
    let waited = waited.await.unwrap();

    assert!(
        updated.is_ok(),
        "the finish updated the holder: {updated:?}"
    );
    assert!(committed.is_ok(), "{committed:?}");
    assert!(waited.is_ok(), "the wait finished: {waited:?}");
}

/// A review of `owner`'s, in a session of theirs.
async fn review(pool: &PgPool, owner: &MacroUserIdStr<'static>) -> Uuid {
    let session = Uuid::now_v7();
    sqlx::query!(
        r#"INSERT INTO agent_session (id, owner_id, bot_id, harness, model, workspace, for_warming) VALUES ($1, $2, '00000000-0000-0000-0000-00000000a2a2', 'macro-inmem', 'test-model', '/workspace', false)"#,
        session,
        owner.as_ref(),
    )
    .execute(pool)
    .await
    .unwrap();
    let review = Uuid::now_v7();
    sqlx::query!(
        r#"INSERT INTO agent_session_review (id, agent_session_id, record) VALUES ($1, $2, '{}'::jsonb)"#,
        review,
        session,
    )
    .execute(pool)
    .await
    .unwrap();
    review
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_write_job_is_fenced_out_of_the_review_that_replaced_its_own(pool: PgPool) {
    let repo = PgImportRepo::new(pool.clone());
    let team = Uuid::now_v7();
    let ana = member(&pool, "replaced-review-ana", team).await;
    let worker = Uuid::now_v7();
    // A write of the first review, the run never adopted (epoch 0)...
    repo.start_run(&ana, ImportSource::Notion, &[])
        .await
        .unwrap();
    repo.transition_run(
        &ana,
        ImportSource::Notion,
        &[RunStatus::Running],
        RunStatus::Importing,
        None,
    )
    .await
    .unwrap();
    let stale = repo
        .take_run(
            &ana,
            worker,
            Duration::from_secs(90),
            &NotionJob::Write {
                review_id: review(&pool, &ana).await,
            },
            None,
        )
        .await
        .unwrap()
        .unwrap();
    // ...is cancelled and planned again, and this process takes the new
    // review's write: same worker, adoptions back to 0.
    repo.transition_run(
        &ana,
        ImportSource::Notion,
        &[RunStatus::Importing],
        RunStatus::Dismissed,
        Some("Cancelled"),
    )
    .await
    .unwrap();
    assert!(
        repo.start_run(&ana, ImportSource::Notion, &[RunStatus::Dismissed])
            .await
            .unwrap()
    );
    repo.transition_run(
        &ana,
        ImportSource::Notion,
        &[RunStatus::Running],
        RunStatus::Importing,
        None,
    )
    .await
    .unwrap();
    let current = repo
        .take_run(
            &ana,
            worker,
            Duration::from_secs(90),
            &NotionJob::Write {
                review_id: review(&pool, &ana).await,
            },
            None,
        )
        .await
        .unwrap()
        .unwrap();
    let anas = roadmap_plan(&repo, &ana).await;
    repo.claim_importing(&ana, &[anas], &[anas], None)
        .await
        .unwrap();

    // The first write's job, delayed, can neither keep, give up, fail a
    // row of, nor settle the write that replaced it.
    assert_ne!(stale, current);
    assert!(
        !repo
            .renew_lease(&ana, stale, Duration::from_secs(90))
            .await
            .unwrap()
    );
    assert_eq!(
        repo.fail_held(&ana, anas, "The import stopped", stale)
            .await
            .unwrap(),
        HeldWrite::LeaseLost
    );
    assert_eq!(
        repo.get(&ana, anas).await.unwrap().unwrap().status,
        ImportStatus::Importing
    );
    let settled = repo
        .transition_reviewed_run(
            &ana,
            &[RunStatus::Importing],
            RunStatus::Completed,
            None,
            None,
            Some(stale),
            |_| None,
        )
        .await
        .unwrap();
    assert_eq!(settled, None);
    assert!(!repo.release_lease(&ana, stale).await.unwrap());
    assert!(
        repo.renew_lease(&ana, current, Duration::from_secs(90))
            .await
            .unwrap()
    );
}

/// `user`'s write of a review of two shared pages: both rows importing, the
/// first (lower id) holding the team's claim. Returns that row and the
/// other, which the caller parks on a teammate's.
async fn writing_two(
    pool: &PgPool,
    repo: &PgImportRepo,
    user: &MacroUserIdStr<'static>,
    team: Uuid,
) -> (Uuid, Uuid) {
    repo.start_run(user, ImportSource::Notion, &[])
        .await
        .unwrap();
    let page = |foreign_id: &str| PlanRow {
        kind: ImportKind::Page,
        foreign_id: foreign_id.to_string(),
        parent_foreign_id: None,
        metadata: serde_json::json!({
            "title": foreign_id, "url": null, "summary": null,
            "plan": { "decision": "copy", "path": [], "shared": true, "shareable": true }
        }),
    };
    let mut ids: Vec<Uuid> = repo
        .replace_plan(
            user,
            ImportSource::Notion,
            &[
                page(&format!("{user}-holder")),
                page(&format!("{user}-waiter")),
            ],
        )
        .await
        .unwrap()
        .iter()
        .map(|row| row.id)
        .collect();
    ids.sort();
    repo.transition_run(
        user,
        ImportSource::Notion,
        &[RunStatus::Running],
        RunStatus::Importing,
        None,
    )
    .await
    .unwrap();
    let review = review(pool, user).await;
    sqlx::query!(
        r#"UPDATE import_run SET review_id = $2,
               review_session_id = (SELECT agent_session_id FROM agent_session_review WHERE id = $2)
           WHERE user_id = $1"#,
        user.as_ref(),
        review
    )
    .execute(pool)
    .await
    .unwrap();
    repo.claim_importing(user, &ids, &ids, None).await.unwrap();
    sqlx::query!(
        "UPDATE import_entity SET review_id = $2, team_id = CASE WHEN id = $3 THEN $4::uuid END WHERE id = ANY($1)",
        &ids,
        review,
        ids[0],
        team,
    )
    .execute(pool)
    .await
    .unwrap();
    (ids[0], ids[1])
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn two_cancels_whose_rows_wait_on_each_other_both_settle(pool: PgPool) {
    let repo = PgImportRepo::new(pool.clone());
    let team = Uuid::now_v7();
    let ana = member(&pool, "crossed-cancel-ana", team).await;
    let bo = member(&pool, "crossed-cancel-bo", team).await;
    let (anas_holder, anas_waiter) = writing_two(&pool, &repo, &ana, team).await;
    let (bos_holder, bos_waiter) = writing_two(&pool, &repo, &bo, team).await;
    // Each write has a row parked on the other's.
    for (waiter, holder) in [(anas_waiter, bos_holder), (bos_waiter, anas_holder)] {
        sqlx::query!(
            "UPDATE import_entity SET waiting_on = $2 WHERE id = $1",
            waiter,
            holder
        )
        .execute(&pool)
        .await
        .unwrap();
    }
    // Another statement holds both holders, so each cancel locks the other's
    // waiting row and then waits on its own holder; letting both go makes
    // each want the row the other locked.
    let mut blocker = pool.begin().await.unwrap();
    let blocker_pid = sqlx::query_scalar!(r#"SELECT pg_backend_pid() AS "pid!""#)
        .fetch_one(&mut *blocker)
        .await
        .unwrap();
    sqlx::query!(
        "SELECT id FROM import_entity WHERE id = ANY($1) FOR UPDATE",
        &[anas_holder, bos_holder][..]
    )
    .fetch_all(&mut *blocker)
    .await
    .unwrap();
    let settled = [AtomicUsize::new(0), AtomicUsize::new(0)];
    let cancel = |user: &'static MacroUserIdStr<'static>, which: usize| {
        let settled = &settled;
        let repo = repo.clone();
        async move {
            repo.cancel_reviewed_run(user, |_| {
                settled[which].fetch_add(1, Ordering::SeqCst);
                None
            })
            .await
        }
    };
    let ana: &'static MacroUserIdStr<'static> = Box::leak(Box::new(ana));
    let bo: &'static MacroUserIdStr<'static> = Box::leak(Box::new(bo));
    let release = async {
        loop {
            let waiting = sqlx::query_scalar!(
                r#"SELECT count(*) AS "n!" FROM pg_stat_activity
                   WHERE wait_event_type = 'Lock' AND $1 = ANY (pg_blocking_pids(pid))"#,
                blocker_pid
            )
            .fetch_one(&pool)
            .await
            .unwrap();
            if waiting >= 2 {
                break;
            }
        }
        blocker.rollback().await.unwrap();
    };

    let (anas, bos, ()) = tokio::join!(cancel(ana, 0), cancel(bo, 1), release);

    assert!(matches!(anas, Ok(Some(_))), "{anas:?}");
    assert!(matches!(bos, Ok(Some(_))), "{bos:?}");
    assert_eq!(settled[0].load(Ordering::SeqCst), 1);
    assert_eq!(settled[1].load(Ordering::SeqCst), 1);
    let importing = sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!" FROM import_entity WHERE id = ANY($1) AND status = 'importing'"#,
        &[anas_holder, anas_waiter, bos_holder, bos_waiter][..]
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(importing, 0);
}
