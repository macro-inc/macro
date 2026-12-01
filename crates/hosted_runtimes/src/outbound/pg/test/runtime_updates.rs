use super::*;
use crate::domain::runtime_update::{
    RuntimeBundle, RuntimeUpdateDowntime, RuntimeUpdateKind, RuntimeUpdateOutcome,
    RuntimeUpdateProgress, RuntimeUpdates,
};

/// A running agent computer on a host with a connection.
async fn running_agent_computer(pool: &PgPool, repo: &PgComputerRepo) -> (ComputerId, HostId) {
    insert_team(pool).await;
    let agent = super::agents::insert_agent(pool).await;
    let microvm = host(repo, "runtime-host", 32, 0, 3).await;
    sqlx::query!(
        "UPDATE hosted_runtime_host SET endpoint = 'https://host.invalid', server_certificate_pem = 'fixture' WHERE id = $1",
        microvm.id.into_inner(),
    )
    .execute(pool)
    .await
    .unwrap();
    let mut purchase = standard(1);
    purchase.agent = Some(agent);
    let reservation = reserve(repo, purchase).await;
    let computer = repo
        .convert_reservation(reservation.id, active(1), now())
        .await
        .unwrap()
        .unwrap();
    changed(repo, computer.id, Event::InstanceStarted, now()).await;
    changed(repo, computer.id, Event::MacrodConnected, now()).await;
    (computer.id, microvm.id)
}

fn bundle(version: &str) -> RuntimeBundle {
    RuntimeBundle {
        digest: "b".repeat(64),
        url: format!(
            "https://fixture.s3.amazonaws.com/agent-runtime-bundles/{version}/runtime.tar.zst?X-Amz-Signature=fixture"
        ),
        version: version.to_owned(),
        kind: RuntimeUpdateKind::Update,
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn progress_stamps_under_the_lease_pair_with_the_next_online_report(pool: PgPool) {
    let repo = PgComputerRepo::new(pool.clone(), policy());
    let (computer, microvm) = running_agent_computer(&pool, &repo).await;
    let to = "c".repeat(40);
    let from = "a".repeat(40);
    let id = repo
        .request_runtime_update(computer, &bundle(&to))
        .await
        .unwrap()
        .unwrap();
    let holder = Uuid::now_v7();
    repo.claim_runtime_update(holder, Duration::minutes(15), &[microvm])
        .await
        .unwrap()
        .unwrap();
    let fenced_at = now();
    let restarted_at = now() + Duration::milliseconds(8_400);
    let back_online_at = now() + Duration::milliseconds(11_900);

    assert!(
        !repo
            .record_runtime_update_progress(
                Uuid::now_v7(),
                id,
                &RuntimeUpdateProgress::Fenced,
                fenced_at
            )
            .await
            .unwrap()
    );
    assert_eq!(
        repo.runtime_update_back_online(computer, back_online_at)
            .await
            .unwrap(),
        None
    );
    for (progress, at) in [
        (RuntimeUpdateProgress::Replacing(from.clone()), fenced_at),
        (RuntimeUpdateProgress::Fenced, fenced_at),
        (RuntimeUpdateProgress::Restarted, restarted_at),
    ] {
        assert!(
            repo.record_runtime_update_progress(holder, id, &progress, at)
                .await
                .unwrap()
        );
    }
    // An online report from before the restart is the old process's.
    assert_eq!(
        repo.runtime_update_back_online(computer, fenced_at)
            .await
            .unwrap(),
        None
    );

    let downtime = repo
        .runtime_update_back_online(computer, back_online_at)
        .await
        .unwrap();

    assert_eq!(
        downtime,
        Some(RuntimeUpdateDowntime {
            id,
            to_version: to.clone(),
            from_version: Some(from.clone()),
            outcome: None,
            fenced_at: Some(fenced_at),
            restarted_at,
            back_online_at,
        })
    );
    assert_eq!(
        repo.runtime_update_back_online(computer, back_online_at + Duration::seconds(1))
            .await
            .unwrap(),
        None
    );
    assert!(
        repo.finish_runtime_update(holder, id, RuntimeUpdateOutcome::Applied)
            .await
            .unwrap()
    );
    assert!(
        !repo
            .record_runtime_update_progress(holder, id, &RuntimeUpdateProgress::Restarted, now())
            .await
            .unwrap()
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_newer_update_that_has_not_restarted_keeps_an_older_one_from_pairing(pool: PgPool) {
    let repo = PgComputerRepo::new(pool.clone(), policy());
    let (computer, microvm) = running_agent_computer(&pool, &repo).await;
    let older = repo
        .request_runtime_update(computer, &bundle(&"c".repeat(40)))
        .await
        .unwrap()
        .unwrap();
    let holder = Uuid::now_v7();
    repo.claim_runtime_update(holder, Duration::minutes(15), &[microvm])
        .await
        .unwrap()
        .unwrap();
    assert!(
        repo.record_runtime_update_progress(
            holder,
            older,
            &RuntimeUpdateProgress::Restarted,
            now()
        )
        .await
        .unwrap()
    );
    assert!(
        repo.finish_runtime_update(holder, older, RuntimeUpdateOutcome::RolledBack)
            .await
            .unwrap()
    );
    repo.request_runtime_update(computer, &bundle(&"d".repeat(40)))
        .await
        .unwrap()
        .unwrap();

    assert_eq!(
        repo.runtime_update_back_online(computer, now() + Duration::minutes(5))
            .await
            .unwrap(),
        None
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_online_report_long_after_a_restart_is_not_its_return(pool: PgPool) {
    let repo = PgComputerRepo::new(pool.clone(), policy());
    let (computer, microvm) = running_agent_computer(&pool, &repo).await;
    let update = repo
        .request_runtime_update(computer, &bundle(&"e".repeat(40)))
        .await
        .unwrap()
        .unwrap();
    let holder = Uuid::now_v7();
    repo.claim_runtime_update(holder, Duration::minutes(15), &[microvm])
        .await
        .unwrap()
        .unwrap();
    let restarted_at = now();
    assert!(
        repo.record_runtime_update_progress(
            holder,
            update,
            &RuntimeUpdateProgress::Restarted,
            restarted_at
        )
        .await
        .unwrap()
    );
    assert!(
        repo.finish_runtime_update(holder, update, RuntimeUpdateOutcome::RollbackFailed)
            .await
            .unwrap()
    );

    // A reboot days later is an unrelated start, not the end of this downtime.
    assert_eq!(
        repo.runtime_update_back_online(computer, restarted_at + Duration::days(2))
            .await
            .unwrap(),
        None
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_migrate_request_is_claimed_as_one_and_can_end_needing_migration(pool: PgPool) {
    let repo = PgComputerRepo::new(pool.clone(), policy());
    let (computer, microvm) = running_agent_computer(&pool, &repo).await;
    let update = repo
        .request_runtime_update(computer, &bundle(&"c".repeat(40)))
        .await
        .unwrap()
        .unwrap();
    let holder = Uuid::now_v7();
    let claimed = repo
        .claim_runtime_update(holder, Duration::minutes(15), &[microvm])
        .await
        .unwrap()
        .unwrap();
    assert_eq!(claimed.bundle.kind, RuntimeUpdateKind::Update);
    assert!(
        repo.finish_runtime_update(holder, update, RuntimeUpdateOutcome::NeedsMigration)
            .await
            .unwrap()
    );
    assert_eq!(
        repo.runtime_update_outcome(update).await.unwrap(),
        Some(RuntimeUpdateOutcome::NeedsMigration)
    );

    let migrate = repo
        .request_runtime_update(
            computer,
            &bundle(&"c".repeat(40)).with_kind(RuntimeUpdateKind::Migrate),
        )
        .await
        .unwrap()
        .unwrap();
    let claimed = repo
        .claim_runtime_update(holder, Duration::minutes(15), &[microvm])
        .await
        .unwrap()
        .unwrap();
    assert_eq!(claimed.id, migrate);
    assert_eq!(claimed.bundle.kind, RuntimeUpdateKind::Migrate);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_busy_or_incompatible_update_is_recorded_as_such(pool: PgPool) {
    let repo = PgComputerRepo::new(pool.clone(), policy());
    let (computer, microvm) = running_agent_computer(&pool, &repo).await;
    for outcome in [
        RuntimeUpdateOutcome::Busy,
        RuntimeUpdateOutcome::Incompatible,
    ] {
        let update = repo
            .request_runtime_update(computer, &bundle(&"d".repeat(40)))
            .await
            .unwrap()
            .unwrap();
        let holder = Uuid::now_v7();
        repo.claim_runtime_update(holder, Duration::minutes(15), &[microvm])
            .await
            .unwrap()
            .unwrap();
        assert!(
            repo.finish_runtime_update(holder, update, outcome)
                .await
                .unwrap()
        );
        assert_eq!(
            repo.runtime_update_outcome(update).await.unwrap(),
            Some(outcome)
        );
    }
}
