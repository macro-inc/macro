//! Stopped and interrupted writes: what the next write finds again instead of duplicating.

use super::*;
use crate::domain::models::{RunErrorKind, StartedWrite};
use crate::domain::ports::{ReviewedApproval, RunLease};

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn records_made_before_a_stop_are_found_again_not_duplicated(pool: PgPool) {
    let team = Uuid::now_v7();
    let owner = teammate(&pool, "hubspot-crash", team).await;
    let crm = crm_for(team, &[&owner]);
    // The process stops after CRM made these, before the ledger recorded them.
    crm.crash_after_create
        .lock()
        .unwrap()
        .extend(["Acme".to_owned(), "Deal 31".to_owned()]);
    let inventory = portal("hubspot-crash@example.com");

    let report = import(&pool, inventory.clone(), crm.clone(), &owner).await;
    assert!(!report.failures.is_empty());
    let report = import(&pool, inventory, crm.clone(), &owner).await;
    assert!(report.failures.is_empty(), "{:?}", report.failures);

    assert_eq!(crm.pipelines.lock().unwrap().len(), 1);
    assert_eq!(crm.companies.lock().unwrap().len(), 3);
    assert_eq!(crm.contacts.lock().unwrap().len(), 4);
    assert_eq!(crm.entries.lock().unwrap().len(), 2);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn records_without_a_natural_key_made_before_a_stop_are_not_made_again(pool: PgPool) {
    let team = Uuid::now_v7();
    let owner = teammate(&pool, "hubspot-keyless", team).await;
    let crm = crm_for(team, &[&owner]);
    // CRM makes these, then the process stops before the ledger records them.
    // None has a natural key to find it again by: a pipeline, a company with
    // no domain, a contact with no address.
    crm.crash_after_create.lock().unwrap().extend([
        "Sales Pipeline".to_owned(),
        "No domain".to_owned(),
        "Person 21".to_owned(),
    ]);
    let inventory = portal("hubspot-keyless@example.com");

    let report = import(&pool, inventory.clone(), crm.clone(), &owner).await;
    assert!(!report.failures.is_empty());
    let report = import(&pool, inventory, crm.clone(), &owner).await;
    assert!(report.failures.is_empty(), "{:?}", report.failures);

    let pipelines = crm.pipelines.lock().unwrap().clone();
    assert_eq!(pipelines.len(), 1, "{pipelines:?}");
    let companies = crm.companies.lock().unwrap().clone();
    assert_eq!(
        companies
            .iter()
            .filter(|(_, name, _)| name == "No domain")
            .count(),
        1,
        "{companies:?}"
    );
    let contacts = crm.contacts.lock().unwrap().clone();
    assert_eq!(
        contacts
            .iter()
            .filter(|(_, contact)| contact.name == "Person 21")
            .count(),
        1,
        "{contacts:?}"
    );
    // Each ledger row points at the one record.
    let repo = PgImportRepo::new(pool.clone()).for_source(ImportSource::Hubspot);
    for (key, id) in [
        ("pipeline:default", pipelines[0].0),
        (
            "company:13",
            companies
                .iter()
                .find(|(_, name, _)| name == "No domain")
                .unwrap()
                .0,
        ),
        (
            "contact:21",
            contacts
                .iter()
                .find(|(_, contact)| contact.name == "Person 21")
                .unwrap()
                .0,
        ),
    ] {
        let row = repo
            .get(&owner, row_id(&pool, &owner, key).await)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(row.entity_id, Some(id.to_string()), "{key}");
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_record_a_stopped_write_recorded_is_reused(pool: PgPool) {
    let team = Uuid::now_v7();
    let owner = teammate(&pool, "hubspot-marker", team).await;
    let crm = crm_for(team, &[&owner]);
    let planned = plan(
        &pool,
        portal("hubspot-marker@example.com"),
        crm.clone(),
        &owner,
    )
    .await;
    // A write that stopped after making the pipeline and recording it, before
    // the ledger row was marked imported.
    let pipeline = crm
        .create_deal_pipeline(
            &owner,
            "Sales Pipeline",
            &[],
            CrmCreateRequest::for_object(team, ImportSource::Hubspot, "248109388:pipeline:default"),
        )
        .await
        .unwrap();
    let CrmCreated::Created(pipeline) = pipeline else {
        panic!("the pipeline was made");
    };
    let row = row_id(&pool, &owner, "pipeline:default").await;
    PgImportRepo::new(pool.clone())
        .record_written(
            &owner,
            &[WrittenObject::own(row, WrittenKind::CrmRecord, pipeline)],
        )
        .await
        .unwrap();

    let report = finish(planned, &owner, NotionWriteChoices::default()).await;
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!(crm.pipelines.lock().unwrap().len(), 1);
    let entries = crm.entries.lock().unwrap().clone();
    assert_eq!(entries.len(), 2);
    assert!(entries.iter().all(|(_, p, _)| *p == pipeline));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_object_cut_short_by_shutdown_is_left_for_the_next_worker(pool: PgPool) {
    let team = Uuid::now_v7();
    let owner = teammate(&pool, "hubspot-handover", team).await;
    let crm = crm_for(team, &[&owner]);
    let shutdown = CancellationToken::new();
    *crm.stop_on_create.lock().unwrap() = Some(("Acme".into(), shutdown.clone()));
    let tracker = TaskTracker::new();
    let service = service(&pool, Writer::default(), shutdown, tracker.clone())
        .with_hubspot(Arc::new(Reader(portal("hubspot-handover@example.com"))))
        .with_crm_writer(crm.clone());
    service
        .prepare_workspace_import(&owner, ImportSource::Hubspot, None, Duration::from_secs(60))
        .await
        .unwrap();
    let review = present(&pool, &service, &owner).await;
    service
        .start_workspace_write(
            &owner,
            ImportSource::Hubspot,
            review,
            NotionWriteChoices::default(),
        )
        .await
        .unwrap();
    tracker.close();
    tracker.wait().await;

    let rows = PgImportRepo::new(pool)
        .list(&owner, Some(ImportSource::Hubspot), None)
        .await
        .unwrap();
    let acme = rows
        .iter()
        .find(|row| row.foreign_id == "248109388:company:10")
        .unwrap();
    // Still importing: the next process adopts the run and finishes it.
    assert_eq!(acme.status, ImportStatus::Importing, "{acme:?}");
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_record_the_ledger_did_not_take_is_not_linked_to(pool: PgPool) {
    let team = Uuid::now_v7();
    let owner = teammate(&pool, "hubspot-settled", team).await;
    let crm = crm_for(team, &[&owner]);
    *crm.settle_on_create.lock().unwrap() =
        Some(("Acme".into(), pool.clone(), "248109388:company:10".into()));

    import(
        &pool,
        portal("hubspot-settled@example.com"),
        crm.clone(),
        &owner,
    )
    .await;

    let acme = crm
        .companies
        .lock()
        .unwrap()
        .iter()
        .find(|(_, name, _)| name == "Acme")
        .map(|(id, ..)| *id)
        .unwrap();
    // Its row ended elsewhere, so nothing was filed under the company.
    let contacts = crm.contacts.lock().unwrap();
    assert!(
        contacts
            .iter()
            .all(|(_, contact)| contact.company != Some(acme)),
        "{contacts:?}"
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_record_deleted_in_crm_after_a_stop_is_not_made_again(pool: PgPool) {
    let team = Uuid::now_v7();
    let owner = teammate(&pool, "hubspot-deleted", team).await;
    let crm = crm_for(team, &[&owner]);
    // CRM makes the company, then the process stops before the ledger records
    // it; the user deletes it in Macro meanwhile.
    crm.crash_after_create
        .lock()
        .unwrap()
        .insert("No domain".to_owned());
    let inventory = portal("hubspot-deleted@example.com");
    import(&pool, inventory.clone(), crm.clone(), &owner).await;
    crm.companies
        .lock()
        .unwrap()
        .retain(|(_, name, _)| name != "No domain");

    let report = import(&pool, inventory, crm.clone(), &owner).await;

    assert!(!report.failures.is_empty());
    let companies = crm.companies.lock().unwrap().clone();
    assert!(
        companies.iter().all(|(_, name, _)| name != "No domain"),
        "{companies:?}"
    );
    let row = PgImportRepo::new(pool.clone())
        .for_source(ImportSource::Hubspot)
        .get(&owner, row_id(&pool, &owner, "company:13").await)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(row.entity_id, None);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_contact_whose_address_moved_to_another_contact_after_a_stop_is_still_its_own(
    pool: PgPool,
) {
    let team = Uuid::now_v7();
    let owner = teammate(&pool, "hubspot-moved", team).await;
    let crm = crm_for(team, &[&owner]);
    // CRM makes Bob's contact, then the process stops before the ledger
    // records it; the user then moves Bob's address to another contact.
    crm.crash_after_create
        .lock()
        .unwrap()
        .insert("Person 22".to_owned());
    let inventory = portal("hubspot-moved@example.com");
    import(&pool, inventory.clone(), crm.clone(), &owner).await;
    let made = {
        let mut contacts = crm.contacts.lock().unwrap();
        let (id, contact) = contacts
            .iter_mut()
            .find(|(_, contact)| contact.name == "Person 22")
            .unwrap();
        contact.emails = vec!["robert@acme.example".into()];
        *id
    };
    let holder = Uuid::now_v7();
    crm.contacts.lock().unwrap().push((
        holder,
        NewCrmContact {
            name: "Another Bob".into(),
            emails: vec!["bob@acme.example".into()],
            company: None,
        },
    ));

    let report = import(&pool, inventory, crm.clone(), &owner).await;

    assert!(report.failures.is_empty(), "{:?}", report.failures);
    let row = PgImportRepo::new(pool.clone())
        .for_source(ImportSource::Hubspot)
        .get(&owner, row_id(&pool, &owner, "contact:22").await)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(row.entity_id, Some(made.to_string()));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
/// CRM refusing a write for a team change (detected when the write's
/// request team no longer matches the user's) writes nothing. Binding the
/// reviewed plan itself to its team is a separate follow-up.
async fn a_write_crm_refuses_for_a_team_change_writes_nothing(pool: PgPool) {
    let team = Uuid::now_v7();
    let owner = teammate(&pool, "hubspot-moved-team", team).await;
    let crm = crm_for(team, &[&owner]);
    let inventory = portal("hubspot-moved-team@example.com");
    // CRM refuses every request as a team change.
    crm.team_changed
        .store(true, std::sync::atomic::Ordering::SeqCst);

    let report = import(&pool, inventory, crm.clone(), &owner).await;

    // Every pipeline, company and contact says why; deals then wait on their
    // pipeline.
    let team_changed = report
        .failures
        .iter()
        .filter(|failure| {
            failure.reason.as_deref()
                == Some("your team changed since this import was planned; plan it again")
        })
        .count();
    assert_eq!(team_changed, 10, "{:?}", report.failures);
    assert!(crm.pipelines.lock().unwrap().is_empty());
    assert!(crm.companies.lock().unwrap().is_empty());
}

/// Approve `planned` as the owner would, through the fence alone: every row
/// to copy claimed, every skipped row left out.
async fn approve(
    pool: &PgPool,
    planned: &Planned,
    owner: &MacroUserIdStr<'static>,
) -> StartedWrite {
    let repo = PgImportRepo::new(pool.clone()).for_source(ImportSource::Hubspot);
    let mut approval = ReviewedApproval::default();
    for row in repo
        .list(owner, Some(ImportSource::Hubspot), None)
        .await
        .unwrap()
        .into_iter()
        .filter(|row| row.status == ImportStatus::Staged && row.review_id == Some(planned.review))
    {
        if row.metadata["plan"]["decision"] == "copy" {
            approval.claim.push(row.id);
        } else {
            approval.discard.push(row.id);
        }
    }
    repo.approve_reviewed_write(owner, ImportSource::Hubspot, planned.review, &approval)
        .await
        .unwrap()
}

/// Take the approved write with this build, as the fence decided.
async fn take(
    pool: &PgPool,
    planned: &Planned,
    owner: &MacroUserIdStr<'static>,
    started: StartedWrite,
) -> RunLease {
    PgImportRepo::new(pool.clone())
        .for_source(ImportSource::Hubspot)
        .take_run(
            owner,
            Uuid::now_v7(),
            LEASE,
            &NotionJob::Write {
                review_id: planned.review,
            },
            !started.unreceipted,
        )
        .await
        .unwrap()
        .unwrap()
}

/// This build's write under `lease` fails, and its rows go back to staged.
async fn fail_with_this_build(pool: &PgPool, owner: &MacroUserIdStr<'static>, lease: RunLease) {
    let repo = PgImportRepo::new(pool.clone()).for_source(ImportSource::Hubspot);
    let failed = repo
        .transition_reviewed_run(
            owner,
            &[RunStatus::Importing],
            RunStatus::Failed,
            Some("The import stopped"),
            Some(RunErrorKind::Interrupted),
            Some(lease),
            |_| None,
        )
        .await
        .unwrap();
    assert!(failed.is_some());
    repo.settle_importing(owner, "The import stopped")
        .await
        .unwrap();
}

/// An older build takes the run that was just started (its `take_run`), as
/// it writes the run row: the receipts marker is left alone.
async fn take_with_an_older_build(pool: &PgPool, owner: &MacroUserIdStr<'static>) {
    sqlx::query!(
        "UPDATE import_run SET lease_owner = $2, lease_expires_at = NOW() + INTERVAL '1 minute', updated_at = NOW() WHERE user_id = $1",
        owner.as_ref(),
        Uuid::now_v7(),
    )
    .execute(pool)
    .await
    .unwrap();
}

/// An older build's write fails (its `transition_reviewed_run`), and its rows
/// go back to staged.
async fn fail_with_an_older_build(pool: &PgPool, owner: &MacroUserIdStr<'static>) {
    sqlx::query!(
        "UPDATE import_run SET status = 'failed', error = 'The import stopped', error_kind = 'interrupted', updated_at = NOW(), lease_owner = NULL, lease_expires_at = NULL WHERE user_id = $1",
        owner.as_ref(),
    )
    .execute(pool)
    .await
    .unwrap();
    PgImportRepo::new(pool.clone())
        .for_source(ImportSource::Hubspot)
        .settle_importing(owner, "The import stopped")
        .await
        .unwrap();
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn retrying_a_write_an_older_build_failed_fails_its_keyless_objects_for_a_check(
    pool: PgPool,
) {
    let team = Uuid::now_v7();
    let owner = teammate(&pool, "hubspot-retry-old", team).await;
    let crm = crm_for(team, &[&owner]);
    let planned = plan(
        &pool,
        portal("hubspot-retry-old@example.com"),
        crm.clone(),
        &owner,
    )
    .await;
    approve(&pool, &planned, &owner).await;
    take_with_an_older_build(&pool, &owner).await;
    fail_with_an_older_build(&pool, &owner).await;

    let report = finish(planned, &owner, NotionWriteChoices::default()).await;

    assert_eq!(
        refused_for_a_check(&pool, &owner).await,
        HashSet::from([
            "248109388:pipeline:default".to_owned(),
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
    assert_eq!(counted, 4, "{:?}", report.failures);
    assert!(crm.pipelines.lock().unwrap().is_empty());
    let companies = crm.companies.lock().unwrap().clone();
    assert_eq!(
        companies
            .iter()
            .map(|(_, name, _)| name.as_str())
            .collect::<Vec<_>>(),
        ["Acme"]
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn retrying_a_write_this_build_failed_writes_every_object(pool: PgPool) {
    let team = Uuid::now_v7();
    let owner = teammate(&pool, "hubspot-retry-new", team).await;
    let crm = crm_for(team, &[&owner]);
    let planned = plan(
        &pool,
        portal("hubspot-retry-new@example.com"),
        crm.clone(),
        &owner,
    )
    .await;
    let started = approve(&pool, &planned, &owner).await;
    assert!(!started.unreceipted);
    let lease = take(&pool, &planned, &owner, started).await;
    fail_with_this_build(&pool, &owner, lease).await;

    let report = finish(planned, &owner, NotionWriteChoices::default()).await;

    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert!(refused_for_a_check(&pool, &owner).await.is_empty());
    assert_eq!(crm.pipelines.lock().unwrap().len(), 1);
    assert_eq!(crm.companies.lock().unwrap().len(), 3);
    assert_eq!(crm.contacts.lock().unwrap().len(), 4);
    assert_eq!(crm.entries.lock().unwrap().len(), 2);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_older_build_retrying_between_two_newer_ones_leaves_its_write_unreceipted(pool: PgPool) {
    let team = Uuid::now_v7();
    let owner = teammate(&pool, "hubspot-retry-rolling", team).await;
    let crm = crm_for(team, &[&owner]);
    let planned = plan(
        &pool,
        portal("hubspot-retry-rolling@example.com"),
        crm.clone(),
        &owner,
    )
    .await;
    let started = approve(&pool, &planned, &owner).await;
    let lease = take(&pool, &planned, &owner, started).await;
    fail_with_this_build(&pool, &owner, lease).await;
    // An older build retries the failed write (its fence), takes it, writes
    // and fails again, leaving the receipts marker and the failure stamp of
    // this build's failure alone.
    sqlx::query!(
        "UPDATE import_run SET status = 'importing', error = NULL, error_kind = NULL, updated_at = NOW(), lease_owner = NULL, lease_expires_at = NULL, adoptions = 0, write_review_id = $2 WHERE user_id = $1",
        owner.as_ref(),
        planned.review,
    )
    .execute(&pool)
    .await
    .unwrap();
    take_with_an_older_build(&pool, &owner).await;
    fail_with_an_older_build(&pool, &owner).await;

    finish(planned, &owner, NotionWriteChoices::default()).await;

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
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_unreceipted_retry_that_dies_leaves_its_write_unreceipted(pool: PgPool) {
    let team = Uuid::now_v7();
    let owner = teammate(&pool, "hubspot-retry-died", team).await;
    let crm = crm_for(team, &[&owner]);
    let planned = plan(
        &pool,
        portal("hubspot-retry-died@example.com"),
        crm.clone(),
        &owner,
    )
    .await;
    approve(&pool, &planned, &owner).await;
    take_with_an_older_build(&pool, &owner).await;
    fail_with_an_older_build(&pool, &owner).await;
    // The import journaled the company with no domain before the failure.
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
    // This build retries it and dies before its write refuses anything.
    let started = approve(&pool, &planned, &owner).await;
    assert!(started.unreceipted);
    take(&pool, &planned, &owner, started).await;

    adopt(&pool, planned, &owner).await;

    // The adopter still refuses the keyless objects, except the one the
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
