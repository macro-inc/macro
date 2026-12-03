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
            true,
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
