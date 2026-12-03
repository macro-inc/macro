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
    };
    assert!(
        !PgImportRepo::new(pool.clone())
            .for_source(ImportSource::Hubspot)
            .release_lease(&owner, earlier)
            .await
            .unwrap()
    );
}

/// Leave `planned`'s write as a process that took the run (with this build)
/// and stopped mid-write leaves it: importing, every row to copy claimed.
async fn stopped_write(pool: &PgPool, planned: &Planned, owner: &MacroUserIdStr<'static>) {
    let repo = PgImportRepo::new(pool.clone()).for_source(ImportSource::Hubspot);
    repo.transition_run(
        owner,
        ImportSource::Hubspot,
        &[RunStatus::Ready],
        RunStatus::Importing,
        None,
    )
    .await
    .unwrap();
    repo.take_run(
        owner,
        Uuid::now_v7(),
        LEASE,
        &NotionJob::Write {
            review_id: planned.review,
        },
    )
    .await
    .unwrap()
    .unwrap();
    let rows: Vec<Uuid> = repo
        .list(owner, Some(ImportSource::Hubspot), None)
        .await
        .unwrap()
        .into_iter()
        .filter(|row| {
            row.status == ImportStatus::Staged && row.metadata["plan"]["decision"] == "copy"
        })
        .map(|row| row.id)
        .collect();
    repo.claim_importing(owner, &rows, &rows, None)
        .await
        .unwrap();
}

/// Lapse the run's lease, adopt it with `planned`'s service and wait for the
/// adopted write to end.
async fn adopt(
    pool: &PgPool,
    planned: Planned,
    owner: &MacroUserIdStr<'static>,
) -> NotionImportReport {
    sqlx::query!(
        "UPDATE import_run SET lease_expires_at = NOW() - INTERVAL '1 minute' WHERE user_id = $1",
        owner.as_ref()
    )
    .execute(pool)
    .await
    .unwrap();
    assert_eq!(
        planned
            .service
            .scoped(ImportSource::Hubspot)
            .adopt_stalled(Some(owner))
            .await,
        1
    );
    planned.tracker.close();
    planned.tracker.wait().await;
    planned
        .service
        .workspace_import_report(owner, ImportSource::Hubspot)
        .await
        .unwrap()
}

/// The plan keys whose rows were refused as started before an upgrade.
async fn refused_for_a_check(pool: &PgPool, owner: &MacroUserIdStr<'static>) -> HashSet<String> {
    let reason = ImportError::CrmStartedBeforeUpgrade.to_string();
    PgImportRepo::new(pool.clone())
        .list(owner, Some(ImportSource::Hubspot), None)
        .await
        .unwrap()
        .into_iter()
        .filter(|row| row.last_error.as_deref() == Some(reason.as_str()))
        .map(|row| {
            assert_eq!(row.status, ImportStatus::Staged, "{row:?}");
            row.foreign_id
        })
        .collect()
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_adopted_run_an_older_build_held_fails_its_keyless_objects_for_a_check(pool: PgPool) {
    let team = Uuid::now_v7();
    let owner = teammate(&pool, "hubspot-pre-upgrade", team).await;
    let crm = crm_for(team, &[&owner]);
    let planned = plan(
        &pool,
        portal("hubspot-pre-upgrade@example.com"),
        crm.clone(),
        &owner,
    )
    .await;
    stopped_write(&pool, &planned, &owner).await;
    // An older build held the run, so the marker names no lease of it. It
    // wrote the pipeline before it stopped.
    sqlx::query!(
        "UPDATE import_run SET crm_receipts_owner = NULL, crm_receipts_epoch = NULL WHERE user_id = $1",
        owner.as_ref()
    )
    .execute(&pool)
    .await
    .unwrap();
    let CrmCreated::Created(pipeline) = crm
        .create_deal_pipeline(
            &owner,
            "Sales Pipeline",
            &[],
            CrmCreateRequest::for_object(team, ImportSource::Hubspot, "248109388:pipeline:default"),
        )
        .await
        .unwrap()
    else {
        panic!("the pipeline was made");
    };
    sqlx::query!(
        "UPDATE import_entity SET status = 'imported', entity_id = $2 WHERE id = $1",
        row_id(&pool, &owner, "pipeline:default").await,
        pipeline.to_string(),
    )
    .execute(&pool)
    .await
    .unwrap();

    let report = adopt(&pool, planned, &owner).await;

    // The companies with no domain (a personal provider's is dropped) and
    // the contact with no address are not made again; each asks for a check.
    assert_eq!(
        refused_for_a_check(&pool, &owner).await,
        HashSet::from([
            "248109388:company:12".to_owned(),
            "248109388:company:13".to_owned(),
            "248109388:contact:21".to_owned(),
        ])
    );
    let reason = ImportError::CrmStartedBeforeUpgrade.to_string();
    let counted = report
        .failures
        .iter()
        .filter(|failure| failure.reason.as_deref() == Some(reason.as_str()))
        .count();
    assert_eq!(counted, 3, "{:?}", report.failures);
    // Objects with a natural key, and the deal linked into its pipeline, are
    // written as usual.
    let companies = crm.companies.lock().unwrap().clone();
    assert_eq!(
        companies
            .iter()
            .map(|(_, name, _)| name.as_str())
            .collect::<Vec<_>>(),
        ["Acme"]
    );
    let contacts = crm.contacts.lock().unwrap().clone();
    assert_eq!(contacts.len(), 3, "{contacts:?}");
    assert!(
        contacts
            .iter()
            .all(|(_, contact)| contact.name != "Person 21")
    );
    let entries = crm.entries.lock().unwrap().clone();
    assert_eq!(entries.len(), 1, "{entries:?}");
    assert!(entries.iter().all(|(_, into, _)| *into == pipeline));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_older_build_adopting_between_two_newer_ones_leaves_its_run_unreceipted(pool: PgPool) {
    let team = Uuid::now_v7();
    let owner = teammate(&pool, "hubspot-rolling", team).await;
    let crm = crm_for(team, &[&owner]);
    let planned = plan(
        &pool,
        portal("hubspot-rolling@example.com"),
        crm.clone(),
        &owner,
    )
    .await;
    // This build took the run; an older build then adopted it, moving the
    // lease on and leaving the marker.
    stopped_write(&pool, &planned, &owner).await;
    sqlx::query!(
        "UPDATE import_run SET lease_owner = $2, adoptions = adoptions + 1 WHERE user_id = $1",
        owner.as_ref(),
        Uuid::now_v7(),
    )
    .execute(&pool)
    .await
    .unwrap();

    adopt(&pool, planned, &owner).await;

    assert_eq!(
        refused_for_a_check(&pool, &owner).await,
        HashSet::from([
            "248109388:pipeline:default".to_owned(),
            "248109388:company:12".to_owned(),
            "248109388:company:13".to_owned(),
            "248109388:contact:21".to_owned(),
        ])
    );
    assert!(crm.pipelines.lock().unwrap().is_empty());
    let companies = crm.companies.lock().unwrap().clone();
    assert_eq!(
        companies
            .iter()
            .map(|(_, name, _)| name.as_str())
            .collect::<Vec<_>>(),
        ["Acme"]
    );
    let contacts = crm.contacts.lock().unwrap().clone();
    assert!(
        contacts
            .iter()
            .all(|(_, contact)| contact.name != "Person 21")
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_adopted_run_this_build_held_writes_every_object(pool: PgPool) {
    let team = Uuid::now_v7();
    let owner = teammate(&pool, "hubspot-post-upgrade", team).await;
    let crm = crm_for(team, &[&owner]);
    let planned = plan(
        &pool,
        portal("hubspot-post-upgrade@example.com"),
        crm.clone(),
        &owner,
    )
    .await;
    stopped_write(&pool, &planned, &owner).await;

    let report = adopt(&pool, planned, &owner).await;

    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert!(refused_for_a_check(&pool, &owner).await.is_empty());
    assert_eq!(crm.pipelines.lock().unwrap().len(), 1);
    assert_eq!(crm.companies.lock().unwrap().len(), 3);
    assert_eq!(crm.contacts.lock().unwrap().len(), 4);
    assert_eq!(crm.entries.lock().unwrap().len(), 2);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_unreceipted_adopter_that_dies_leaves_its_run_unreceipted(pool: PgPool) {
    let team = Uuid::now_v7();
    let owner = teammate(&pool, "hubspot-adopter-died", team).await;
    let crm = crm_for(team, &[&owner]);
    let planned = plan(
        &pool,
        portal("hubspot-adopter-died@example.com"),
        crm.clone(),
        &owner,
    )
    .await;
    stopped_write(&pool, &planned, &owner).await;
    // An older build held the run, and the import journaled the company it
    // made with no domain before it stopped.
    sqlx::query!(
        "UPDATE import_run SET crm_receipts_owner = NULL, crm_receipts_epoch = NULL, lease_expires_at = NOW() - INTERVAL '1 minute' WHERE user_id = $1",
        owner.as_ref()
    )
    .execute(&pool)
    .await
    .unwrap();
    let CrmCreated::Created(journaled) = crm
        .create_company(
            &owner,
            "No domain",
            None,
            CrmCreateRequest::for_object(team, ImportSource::Hubspot, "248109388:company:13"),
        )
        .await
        .unwrap()
    else {
        panic!("the company was made");
    };
    let row = row_id(&pool, &owner, "company:13").await;
    PgImportRepo::new(pool.clone())
        .record_written(
            &owner,
            &[WrittenObject::own(row, WrittenKind::CrmRecord, journaled)],
        )
        .await
        .unwrap();
    // A process adopts it and dies before refusing anything.
    let adopted = PgImportRepo::new(pool.clone())
        .for_source(ImportSource::Hubspot)
        .adopt_stalled_runs(Some(&owner), Uuid::now_v7(), LEASE, LEASE, 1)
        .await
        .unwrap();
    assert_eq!(adopted.len(), 1);
    assert!(adopted[0].unreceipted);

    adopt(&pool, planned, &owner).await;

    // The next adopter still refuses the keyless objects, except the one the
    // import journaled, which it reuses.
    assert_eq!(
        refused_for_a_check(&pool, &owner).await,
        HashSet::from([
            "248109388:pipeline:default".to_owned(),
            "248109388:company:12".to_owned(),
            "248109388:contact:21".to_owned(),
        ])
    );
    let companies = crm.companies.lock().unwrap().clone();
    assert_eq!(
        companies
            .iter()
            .filter(|(_, name, _)| name == "No domain")
            .count(),
        1,
        "{companies:?}"
    );
    let row = PgImportRepo::new(pool.clone())
        .for_source(ImportSource::Hubspot)
        .get(&owner, row)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(row.status, ImportStatus::Imported, "{row:?}");
    assert_eq!(row.entity_id, Some(journaled.to_string()));
}
