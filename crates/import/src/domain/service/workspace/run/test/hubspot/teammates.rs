//! Teammates importing the same portal: linking, and objects a teammate finishes during the write.

use super::*;

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_teammate_importing_the_same_portal_links_the_team_copy(pool: PgPool) {
    let team = Uuid::now_v7();
    let first = teammate(&pool, "hubspot-first", team).await;
    let second = teammate(&pool, "hubspot-second", team).await;
    let crm = crm_for(team, &[&first, &second]);
    let inventory = portal("hubspot-first@example.com");

    import(&pool, inventory.clone(), crm.clone(), &first).await;
    let report = import(&pool, inventory, crm.clone(), &second).await;

    assert_eq!(crm.pipelines.lock().unwrap().len(), 1);
    assert_eq!(crm.companies.lock().unwrap().len(), 3);
    assert_eq!(crm.contacts.lock().unwrap().len(), 4);
    assert_eq!(crm.entries.lock().unwrap().len(), 2);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert!(report.already_in_macro > 0, "{report:?}");
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_company_a_teammate_finishes_during_the_write_is_filed_under(pool: PgPool) {
    let team = Uuid::now_v7();
    let owner = teammate(&pool, "hubspot-late-company", team).await;
    let crm = crm_for(team, &[&owner]);
    let planned = plan(
        &pool,
        portal("hubspot-late-company@example.com"),
        crm.clone(),
        &owner,
    )
    .await;
    let acme_row = row_id(&pool, &owner, "company:10").await;
    let pipeline_row = row_id(&pool, &owner, "pipeline:default").await;
    // Acme waits on a teammate's copy when the write starts...
    sqlx::query!(
        "UPDATE import_entity SET waiting_on = $1 WHERE id = $2",
        pipeline_row,
        acme_row
    )
    .execute(&pool)
    .await
    .unwrap();
    // ...and the teammate's write links it while this one makes the pipeline.
    let acme = Uuid::now_v7();
    *crm.on_pipeline.lock().unwrap() = Some((pool.clone(), acme_row, acme));

    finish(planned, &owner, NotionWriteChoices::default()).await;

    // Its contacts are filed under the linked company, not failed.
    let contacts = crm.contacts.lock().unwrap();
    assert!(
        contacts
            .iter()
            .any(|(_, contact)| contact.company == Some(acme)),
        "{contacts:?}"
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_pipeline_a_teammate_finishes_during_the_write_takes_its_deals(pool: PgPool) {
    let team = Uuid::now_v7();
    let mate = teammate(&pool, "hubspot-pipeline-holder", team).await;
    let owner = teammate(&pool, "hubspot-late-pipeline", team).await;
    let crm = crm_for(team, &[&mate, &owner]);
    let inventory = portal("hubspot-late-pipeline@example.com");
    // A teammate is writing the same pipeline in a live process...
    let theirs = plan(&pool, inventory.clone(), crm.clone(), &mate).await;
    let repo = PgImportRepo::new(pool.clone()).for_source(ImportSource::Hubspot);
    repo.transition_run(
        &mate,
        ImportSource::Hubspot,
        &[RunStatus::Ready],
        RunStatus::Importing,
        None,
    )
    .await
    .unwrap();
    repo.take_run(
        &mate,
        Uuid::now_v7(),
        LEASE,
        &NotionJob::Write {
            review_id: theirs.review,
        },
    )
    .await
    .unwrap();
    let holder = row_id(&pool, &mate, "pipeline:default").await;
    repo.claim_importing(&mate, &[holder], &[holder], Some(team))
        .await
        .unwrap();
    // ...and links it while this write makes the companies, after this
    // write's pipeline row was parked on it.
    let pipeline = Uuid::now_v7();
    *crm.on_company.lock().unwrap() = Some((pool.clone(), holder, pipeline));

    let planned = plan(&pool, inventory, crm.clone(), &owner).await;
    let report = finish(planned, &owner, NotionWriteChoices::default()).await;

    // Its deals are entered in the linked pipeline, not failed.
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert!(
        crm.pipelines.lock().unwrap().is_empty(),
        "{:?}",
        crm.pipelines.lock().unwrap()
    );
    let entries = crm.entries.lock().unwrap().clone();
    assert_eq!(entries.len(), 2, "{entries:?}");
    assert!(
        entries.iter().all(|(_, p, _)| *p == pipeline),
        "{entries:?}"
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_teammate_taking_over_a_stopped_write_reuses_the_record_it_made(pool: PgPool) {
    let team = Uuid::now_v7();
    let mate = teammate(&pool, "hubspot-stopped-holder", team).await;
    let owner = teammate(&pool, "hubspot-takeover", team).await;
    let crm = crm_for(team, &[&mate, &owner]);
    let inventory = portal("hubspot-takeover@example.com");
    // A teammate's write claimed the pipeline, made it in CRM and recorded
    // it, then stopped before marking the row imported; its lease lapsed.
    let theirs = plan(&pool, inventory.clone(), crm.clone(), &mate).await;
    let repo = PgImportRepo::new(pool.clone()).for_source(ImportSource::Hubspot);
    repo.transition_run(
        &mate,
        ImportSource::Hubspot,
        &[RunStatus::Ready],
        RunStatus::Importing,
        None,
    )
    .await
    .unwrap();
    repo.take_run(
        &mate,
        Uuid::now_v7(),
        LEASE,
        &NotionJob::Write {
            review_id: theirs.review,
        },
    )
    .await
    .unwrap();
    let holder = row_id(&pool, &mate, "pipeline:default").await;
    repo.claim_importing(&mate, &[holder], &[holder], Some(team))
        .await
        .unwrap();
    let pipeline = crm
        .create_deal_pipeline(
            &mate,
            "Sales Pipeline",
            &[],
            CrmCreateRequest::for_object(team, ImportSource::Hubspot, "248109388:pipeline:default"),
        )
        .await
        .unwrap();
    let CrmCreated::Record(pipeline) = pipeline else {
        panic!("the pipeline was made");
    };
    repo.record_written(
        &mate,
        &[WrittenObject::own(holder, WrittenKind::CrmRecord, pipeline)],
    )
    .await
    .unwrap();
    sqlx::query!(
        "UPDATE import_run SET lease_expires_at = NOW() - INTERVAL '1 minute' WHERE user_id = $1",
        mate.as_ref()
    )
    .execute(&pool)
    .await
    .unwrap();

    let report = import(&pool, inventory, crm.clone(), &owner).await;

    // The takeover files everything under that one pipeline.
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    let pipelines = crm.pipelines.lock().unwrap().clone();
    assert_eq!(pipelines.len(), 1, "{pipelines:?}");
    let row = repo
        .get(&owner, row_id(&pool, &owner, "pipeline:default").await)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(row.entity_id, Some(pipeline.to_string()));
    assert!(
        crm.entries
            .lock()
            .unwrap()
            .iter()
            .all(|(_, p, _)| *p == pipeline)
    );
}
