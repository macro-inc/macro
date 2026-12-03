//! A CRM object whose ledger row stays held past every bound fails alone:
//! the rest of the import still writes.

use super::*;

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_company_held_past_its_bounds_leaves_the_others_written(pool: PgPool) {
    let team = Uuid::now_v7();
    let owner = teammate(&pool, "hubspot-busy-owner", team).await;
    let crm = crm_for(team, &[&owner]);
    let paused = (Arc::new(Notify::new()), Arc::new(Notify::new()));
    crm.pauses
        .lock()
        .unwrap()
        .insert("Acme".into(), paused.clone());
    let planned = plan(
        &pool,
        portal("hubspot-busy-owner@example.com"),
        crm.clone(),
        &owner,
    )
    .await;
    let repo = PgImportRepo::new(pool.clone()).for_source(ImportSource::Hubspot);
    repo.transition_run(
        &owner,
        ImportSource::Hubspot,
        &[RunStatus::Ready],
        RunStatus::Importing,
        None,
    )
    .await
    .unwrap();
    let lease = repo
        .take_run(
            &owner,
            Uuid::now_v7(),
            LEASE,
            &NotionJob::Write {
                review_id: planned.review,
            },
            None,
        )
        .await
        .unwrap()
        .unwrap();
    let rows: Vec<Uuid> = repo
        .list(&owner, Some(ImportSource::Hubspot), None)
        .await
        .unwrap()
        .into_iter()
        .filter(|row| row.status == ImportStatus::Staged)
        .map(|row| row.id)
        .collect();
    repo.claim_importing(&owner, &rows, &rows, Some(team))
        .await
        .unwrap();
    let acme = row_id(&pool, &owner, "company:10").await;
    let service = planned.service.scoped(ImportSource::Hubspot);
    let control = JobControl::new(CancellationToken::new(), lease);
    // Once Acme is claimed and in CRM, another statement takes its ledger
    // row and keeps it while the write journals, then fails, Acme.
    let (written, blocker) = tokio::join!(
        service.write_hubspot(&owner, planned.review, &control),
        async {
            paused.0.notified().await;
            let mut blocker = pool.begin().await.unwrap();
            sqlx::query!(
                "SELECT id FROM import_entity WHERE id = $1 FOR UPDATE",
                acme
            )
            .fetch_one(&mut *blocker)
            .await
            .unwrap();
            paused.1.notify_one();
            blocker
        }
    );
    blocker.rollback().await.unwrap();

    assert!(written.is_ok(), "{written:?}");
    for key in ["company:12", "company:13"] {
        let row = repo
            .get(&owner, row_id(&pool, &owner, key).await)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(row.status, ImportStatus::Imported, "{key}: {row:?}");
    }
    let acme = repo.get(&owner, acme).await.unwrap().unwrap();
    assert_eq!(acme.status, ImportStatus::Importing, "left for a retry");
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_refusal_held_past_its_bound_keeps_its_reason_in_the_settlement(pool: PgPool) {
    use super::cancel::{Sessions, approved, presented};

    let team = Uuid::now_v7();
    let owner = teammate(&pool, "hubspot-busy-refusal", team).await;
    let crm = crm_for(team, &[&owner]);
    let paused = (Arc::new(Notify::new()), Arc::new(Notify::new()));
    crm.pauses
        .lock()
        .unwrap()
        .insert("Acme".into(), paused.clone());
    let sessions = Arc::new(Sessions::default());
    let tracker = TaskTracker::new();
    let (service, review) = presented(&pool, &owner, &crm, &sessions, &tracker).await;
    let repo = PgImportRepo::new(pool.clone()).for_source(ImportSource::Hubspot);
    approved(&repo, &owner, review).await;
    // An older build held the write and stopped: its lease is long gone and
    // the receipts marker names none of it.
    sqlx::query(
        "UPDATE import_run SET lease_expires_at = NOW() - INTERVAL '1 minute', updated_at = NOW() - INTERVAL '1 hour' WHERE user_id = $1",
    )
    .bind(owner.as_ref())
    .execute(&pool)
    .await
    .unwrap();
    // Another statement holds the pipeline's ledger row past the refusal's
    // bound, and lets it go before the adopted write could settle.
    let pipeline = row_id(&pool, &owner, "pipeline:default").await;
    let mut blocker = pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM import_entity WHERE id = $1 FOR UPDATE")
        .bind(pipeline)
        .fetch_one(&mut *blocker)
        .await
        .unwrap();
    let service = service.scoped(ImportSource::Hubspot);
    assert_eq!(service.adopt_stalled(Some(&owner)).await, 1);
    tracker.close();
    let reached_acme = tokio::select! {
        () = paused.0.notified() => true,
        () = tracker.wait() => false,
    };
    blocker.rollback().await.unwrap();
    if reached_acme {
        paused.1.notify_one();
    }
    crm.pauses.lock().unwrap().remove("Acme");
    tracker.wait().await;
    // Whatever the write left for a later process is adopted and finished.
    tracker.reopen();
    service.adopt_stalled(Some(&owner)).await;
    tracker.close();
    tracker.wait().await;

    let reason = ImportError::CrmStartedBeforeUpgrade.to_string();
    let refused = HashSet::from([
        "248109388:pipeline:default".to_owned(),
        "248109388:company:12".to_owned(),
        "248109388:company:13".to_owned(),
        "248109388:contact:21".to_owned(),
    ]);
    assert_eq!(refused_for_a_check(&pool, &owner).await, refused);
    let report = service
        .workspace_import_report(&owner, ImportSource::Hubspot)
        .await
        .unwrap();
    assert_eq!(
        report
            .failures
            .iter()
            .filter(|failure| failure.reason.as_deref() == Some(reason.as_str()))
            .count(),
        refused.len(),
        "{:?}",
        report.failures
    );
    let settlements: Vec<_> = sessions
        .0
        .lock()
        .unwrap()
        .iter()
        .filter_map(|produced| match &produced.notification.event {
            NotificationEvent::ReviewSettled(ReviewSettlement::Import { import }) => {
                Some(import.clone())
            }
            _ => None,
        })
        .collect();
    assert_eq!(settlements.len(), 1, "{settlements:?}");
    assert_eq!(
        settlements[0]
            .failures
            .iter()
            .filter(|failure| failure.reason.as_deref() == Some(reason.as_str()))
            .count(),
        refused.len(),
        "{:?}",
        settlements[0].failures
    );
}
