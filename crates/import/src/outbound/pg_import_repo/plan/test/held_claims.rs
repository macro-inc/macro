//! A write's ledger updates on a team object hold only while its claim and
//! its run's lease do: a writer fenced out records nothing and finishes
//! nothing, so a teammate who took the claim over finishes it alone.

use super::*;
use crate::domain::models::{WrittenKind, WrittenObject};
use crate::domain::ports::{HeldClaim, RunLease, WrittenObjects};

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
    repo.take_run(user, worker, lease, &job)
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
        team,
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

    assert!(!journaled, "a writer without the claim journals nothing");
    assert!(repo.written(&ana, &[anas]).await.unwrap().is_empty());
    assert!(marked.is_none(), "{marked:?}");
    let anas_row = repo.get(&ana, anas).await.unwrap().unwrap();
    assert_eq!(anas_row.status, ImportStatus::Importing);
    assert_eq!(anas_row.team_id, None, "the team's claim is not restored");

    // Bo, who holds the claim, journals and finishes without a unique-index
    // error.
    let bos_claim = HeldClaim {
        team,
        lease: bos_lease,
    };
    let bos_record = Uuid::now_v7();
    assert!(
        repo.record_held_written(
            &bo,
            &WrittenObject::own(bos, WrittenKind::CrmRecord, bos_record),
            bos_claim,
        )
        .await
        .unwrap()
    );
    let bos_row = repo
        .mark_held_imported(&bo, bos, &bos_record.to_string(), "md", bos_claim)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(bos_row.status, ImportStatus::Imported);
    assert_eq!(bos_row.team_id, Some(team));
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
    let held = HeldClaim { team, lease };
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

    assert!(!journaled);
    assert!(marked.is_none(), "{marked:?}");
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
                team,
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
                team,
                lease: earlier,
            },
        )
        .await
        .unwrap();

    assert!(!renewed, "the earlier job loses its lease");
    assert!(!journaled, "the earlier job journals nothing");
    assert!(marked.is_none(), "{marked:?}");
    assert!(repo.written(&ana, &[anas]).await.unwrap().is_empty());
    // The job that adopted it holds the lease and finishes the object.
    let held = HeldClaim { team, lease: later };
    assert!(
        repo.renew_lease(&ana, later, Duration::from_secs(90))
            .await
            .unwrap()
    );
    assert!(
        repo.record_held_written(
            &ana,
            &WrittenObject::own(anas, WrittenKind::CrmRecord, record),
            held,
        )
        .await
        .unwrap()
    );
    let row = repo
        .mark_held_imported(&ana, anas, &record.to_string(), "md", held)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(row.status, ImportStatus::Imported);
}
