//! A write whose run another process adopted mid-write stops at its first
//! fenced ledger write: it leaves the run, the lease and every row to the
//! adopter, which finishes the import.

use super::*;

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_write_adopted_mid_write_hands_everything_to_its_adopter(pool: PgPool) {
    let team = Uuid::now_v7();
    let owner = teammate(&pool, "hubspot-handoff", team).await;
    let crm = crm_for(team, &[&owner]);
    let first_paused = (Arc::new(Notify::new()), Arc::new(Notify::new()));
    let second_paused = (Arc::new(Notify::new()), Arc::new(Notify::new()));
    crm.pauses
        .lock()
        .unwrap()
        .insert("Acme".into(), first_paused.clone());
    crm.pauses
        .lock()
        .unwrap()
        .insert("Person 24".into(), second_paused.clone());
    let inventory = portal("hubspot-handoff@example.com");
    let Planned {
        service: first,
        tracker: first_tracker,
        review,
    } = plan(&pool, inventory.clone(), crm.clone(), &owner).await;
    first
        .start_workspace_write(
            &owner,
            ImportSource::Hubspot,
            review,
            NotionWriteChoices::default(),
        )
        .await
        .unwrap();
    // The first write stalls in CRM; its lease runs out and another process
    // adopts the run, then stalls in CRM itself.
    first_paused.0.notified().await;
    let earlier = sqlx::query!(
        r#"SELECT lease_owner AS "owner!", adoptions FROM import_run
           WHERE user_id = $1 AND source = 'hubspot'"#,
        owner.as_ref()
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    sqlx::query!(
        "UPDATE import_run SET lease_expires_at = NOW() - INTERVAL '1 minute' WHERE user_id = $1",
        owner.as_ref()
    )
    .execute(&pool)
    .await
    .unwrap();
    let second_tracker = TaskTracker::new();
    let second = hubspot_service(&pool, inventory, crm.clone(), second_tracker.clone());
    assert_eq!(
        second
            .scoped(ImportSource::Hubspot)
            .adopt_stalled(Some(&owner))
            .await,
        1
    );
    second_paused.0.notified().await;

    // The first write wakes up and runs to its end.
    first_paused.1.notify_one();
    first_tracker.close();
    first_tracker.wait().await;

    let run = sqlx::query!(
        r#"SELECT status::text AS "status!", lease_owner, adoptions FROM import_run
           WHERE user_id = $1 AND source = 'hubspot'"#,
        owner.as_ref()
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(run.status, "importing", "the first write settled nothing");
    assert_ne!(
        run.lease_owner,
        Some(earlier.owner),
        "the adopter keeps its lease"
    );
    assert_eq!(run.adoptions, earlier.adoptions + 1);
    let failed = sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!" FROM import_entity
           WHERE user_id = $1 AND source = 'hubspot' AND last_error IS NOT NULL"#,
        owner.as_ref()
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        failed, 0,
        "the first write failed or cancelled none of the rows"
    );

    // The adopter finishes the import alone.
    second_paused.1.notify_one();
    second_tracker.close();
    second_tracker.wait().await;
    let report = second
        .workspace_import_report(&owner, ImportSource::Hubspot)
        .await
        .unwrap();
    assert_eq!(report.status, Some(RunStatus::Completed), "{report:?}");
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!(crm.companies.lock().unwrap().len(), 3);
    assert_eq!(crm.contacts.lock().unwrap().len(), 4);
    // The earlier job's lease is gone for good: it releases nothing.
    let earlier = crate::domain::ports::RunLease {
        owner: earlier.owner,
        epoch: earlier.adoptions,
        review: None,
        attempt: uuid::Uuid::nil(),
    };
    assert!(
        !PgImportRepo::new(pool.clone())
            .for_source(ImportSource::Hubspot)
            .release_lease(&owner, earlier)
            .await
            .unwrap()
    );
}
