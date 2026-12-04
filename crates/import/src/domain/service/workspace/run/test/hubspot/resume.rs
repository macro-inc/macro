//! Stopped and interrupted writes: what the next write finds again instead of duplicating.

use super::*;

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
        .with_hubspot(Arc::new(Reader(
            portal("hubspot-handover@example.com"),
            Vec::new(),
        )))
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
