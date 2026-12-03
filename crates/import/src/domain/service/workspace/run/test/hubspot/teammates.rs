//! Teammates importing the same portal: linking, and objects a teammate finishes during the write.

use super::*;
use crate::domain::models::{ImportEntity, TEAMMATE_IMPORTED};
use crate::domain::ports::{HeldClaim, HeldWrite};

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

/// A teammate's live write holding `key` for `team`: its run is taken and
/// its row claimed. Returns the row and the write's lease.
async fn holding(
    pool: &PgPool,
    crm: &Arc<Crm>,
    inventory: Inventory,
    mate: &MacroUserIdStr<'static>,
    team: Uuid,
    key: &str,
) -> (Uuid, RunLease) {
    let theirs = plan(pool, inventory, crm.clone(), mate).await;
    let repo = PgImportRepo::new(pool.clone()).for_source(ImportSource::Hubspot);
    repo.transition_run(
        mate,
        ImportSource::Hubspot,
        &[RunStatus::Ready],
        RunStatus::Importing,
        None,
    )
    .await
    .unwrap();
    let lease = repo
        .take_run(
            mate,
            Uuid::now_v7(),
            LEASE,
            &NotionJob::Write {
                review_id: theirs.review,
            },
            true,
        )
        .await
        .unwrap()
        .unwrap();
    let holder = row_id(pool, mate, key).await;
    repo.claim_importing(mate, &[holder], &[holder], Some(team))
        .await
        .unwrap();
    (holder, lease)
}

/// The teammate's write finishing `holder` as `entity_id`, as its write does.
fn finishes(
    pool: &PgPool,
    mate: &MacroUserIdStr<'static>,
    holder: Uuid,
    (entity_id, entity_type): (Uuid, &'static str),
    held: HeldClaim,
) -> Hook {
    let repo = PgImportRepo::new(pool.clone()).for_source(ImportSource::Hubspot);
    let mate = mate.clone();
    Box::pin(async move {
        let finished = repo
            .mark_held_imported(&mate, holder, &entity_id.to_string(), entity_type, held)
            .await
            .unwrap();
        assert!(matches!(finished, HeldWrite::Done(_)), "{finished:?}");
    })
}

/// The owner's row for `key`.
async fn owned(pool: &PgPool, owner: &MacroUserIdStr<'static>, key: &str) -> ImportEntity {
    PgImportRepo::new(pool.clone())
        .for_source(ImportSource::Hubspot)
        .get(owner, row_id(pool, owner, key).await)
        .await
        .unwrap()
        .unwrap()
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_company_a_teammate_finishes_during_the_write_is_linked_on_the_next_plan(pool: PgPool) {
    let team = Uuid::now_v7();
    let mate = teammate(&pool, "hubspot-company-holder", team).await;
    let owner = teammate(&pool, "hubspot-late-company", team).await;
    let crm = crm_for(team, &[&mate, &owner]);
    let inventory = portal("hubspot-late-company@example.com");
    // A teammate is writing Acme in a live process, as a record CRM has
    // under no domain (so this write could not find it on its own)...
    let (holder, lease) = holding(&pool, &crm, inventory.clone(), &mate, team, "company:10").await;
    let acme = Uuid::now_v7();
    crm.companies
        .lock()
        .unwrap()
        .push((acme, "Acme".into(), None));
    // ...and finishes it while this write makes the next company, after
    // this write's Acme row was parked on it.
    *crm.on_company.lock().unwrap() = Some(finishes(
        &pool,
        &mate,
        holder,
        (acme, "crm_company"),
        HeldClaim {
            team: Some(team),
            lease,
        },
    ));

    let planned = plan(&pool, inventory.clone(), crm.clone(), &owner).await;
    finish(planned, &owner, NotionWriteChoices::default()).await;

    // The finish sends Acme back to be planned again, and what is filed
    // under it waits for that plan.
    let company = owned(&pool, &owner, "company:10").await;
    assert_eq!(company.status, ImportStatus::Staged, "{company:?}");
    assert_eq!(company.waiting_on, None);
    assert_eq!(company.last_error.as_deref(), Some(TEAMMATE_IMPORTED));
    let contact = owned(&pool, &owner, "contact:24").await;
    assert_eq!(contact.status, ImportStatus::Staged, "{contact:?}");
    assert_eq!(
        contact.last_error.as_deref(),
        Some("Its company has not been imported. Plan again to retry this contact.")
    );
    let deal = owned(&pool, &owner, "deal:30").await;
    assert_eq!(deal.status, ImportStatus::Staged, "{deal:?}");
    assert_eq!(
        deal.last_error.as_deref(),
        Some("Its company has not been imported. Plan again to retry this deal.")
    );

    // Planned again, Acme links the teammate's record and its contacts are
    // filed under it.
    let report = import(&pool, inventory, crm.clone(), &owner).await;

    assert!(report.failures.is_empty(), "{:?}", report.failures);
    let company = owned(&pool, &owner, "company:10").await;
    assert_eq!(company.status, ImportStatus::Imported, "{company:?}");
    assert_eq!(company.entity_id, Some(acme.to_string()));
    let companies = crm.companies.lock().unwrap().clone();
    assert_eq!(
        companies
            .iter()
            .filter(|(_, name, _)| name == "Acme")
            .count(),
        1,
        "{companies:?}"
    );
    // The contact and the deal that waited for Acme are written, and filed
    // under the teammate's record.
    let contact = owned(&pool, &owner, "contact:24").await;
    assert_eq!(contact.status, ImportStatus::Imported, "{contact:?}");
    let contacts = crm.contacts.lock().unwrap().clone();
    let (_, filed) = contacts
        .iter()
        .find(|(id, _)| Some(id.to_string()) == contact.entity_id)
        .unwrap_or_else(|| panic!("{contact:?} {contacts:?}"));
    assert_eq!(filed.company, Some(acme), "{filed:?}");
    let deal = owned(&pool, &owner, "deal:30").await;
    assert_eq!(deal.status, ImportStatus::Imported, "{deal:?}");
    let entries = crm.entries.lock().unwrap().clone();
    let (_, _, entered) = entries
        .iter()
        .find(|(id, ..)| Some(id.to_string()) == deal.entity_id)
        .unwrap_or_else(|| panic!("{deal:?} {entries:?}"));
    assert_eq!(entered.company, acme, "{entered:?}");
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_pipeline_a_teammate_finishes_during_the_write_takes_its_deals_on_the_next_plan(
    pool: PgPool,
) {
    let team = Uuid::now_v7();
    let mate = teammate(&pool, "hubspot-pipeline-holder", team).await;
    let owner = teammate(&pool, "hubspot-late-pipeline", team).await;
    let crm = crm_for(team, &[&mate, &owner]);
    let inventory = portal("hubspot-late-pipeline@example.com");
    // A teammate is writing the same pipeline in a live process...
    let (holder, lease) = holding(
        &pool,
        &crm,
        inventory.clone(),
        &mate,
        team,
        "pipeline:default",
    )
    .await;
    let pipeline = Uuid::now_v7();
    crm.pipelines.lock().unwrap().push((
        pipeline,
        "Sales Pipeline".into(),
        vec!["Open".into(), "Closed won".into(), "Closed lost".into()],
    ));
    // ...and finishes it while this write makes the companies, after this
    // write's pipeline row was parked on it.
    *crm.on_company.lock().unwrap() = Some(finishes(
        &pool,
        &mate,
        holder,
        (pipeline, "crm_pipeline"),
        HeldClaim {
            team: Some(team),
            lease,
        },
    ));

    let planned = plan(&pool, inventory.clone(), crm.clone(), &owner).await;
    finish(planned, &owner, NotionWriteChoices::default()).await;

    // The finish sends the pipeline back to be planned again, and its deals
    // wait for that plan.
    let row = owned(&pool, &owner, "pipeline:default").await;
    assert_eq!(row.status, ImportStatus::Staged, "{row:?}");
    assert_eq!(row.waiting_on, None);
    assert_eq!(row.last_error.as_deref(), Some(TEAMMATE_IMPORTED));
    for key in ["deal:30", "deal:31"] {
        let deal = owned(&pool, &owner, key).await;
        assert_eq!(deal.status, ImportStatus::Staged, "{deal:?}");
        assert_eq!(
            deal.last_error.as_deref(),
            Some("Its pipeline has not been imported. Plan again to retry this deal.")
        );
    }
    assert!(crm.entries.lock().unwrap().is_empty());

    // Planned again, the deals are entered in the teammate's pipeline.
    let report = import(&pool, inventory, crm.clone(), &owner).await;

    assert!(report.failures.is_empty(), "{:?}", report.failures);
    let row = owned(&pool, &owner, "pipeline:default").await;
    assert_eq!(row.status, ImportStatus::Imported, "{row:?}");
    assert_eq!(row.entity_id, Some(pipeline.to_string()));
    assert_eq!(crm.pipelines.lock().unwrap().len(), 1);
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
        true,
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
    let CrmCreated::Created(pipeline) = pipeline else {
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
    let entries = crm.entries.lock().unwrap().clone();
    // Deals 30 and 31; 32 has no company.
    assert_eq!(entries.len(), 2, "{entries:?}");
    assert!(entries.iter().all(|(_, p, _)| *p == pipeline));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_takeover_reuses_records_a_stopped_teammate_made_before_recording_them(pool: PgPool) {
    let team = Uuid::now_v7();
    let mate = teammate(&pool, "hubspot-premarker-holder", team).await;
    let owner = teammate(&pool, "hubspot-premarker", team).await;
    let crm = crm_for(team, &[&mate, &owner]);
    let inventory = portal("hubspot-premarker@example.com");
    // The teammate's write claimed these objects, then stopped before
    // recording what it made; its lease lapsed.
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
        true,
    )
    .await
    .unwrap();
    let mut held = Vec::new();
    for key in [
        "pipeline:default",
        "company:10",
        "company:13",
        "contact:24",
        "deal:30",
    ] {
        held.push(row_id(&pool, &mate, key).await);
    }
    repo.claim_importing(&mate, &held, &held, Some(team))
        .await
        .unwrap();
    let request = |key: &str| CrmCreateRequest::for_object(team, ImportSource::Hubspot, key);
    let record = |created: CrmCreated| match created {
        CrmCreated::Created(id) => id,
        other => panic!("not made: {other:?}"),
    };
    // A teammate's write made these in CRM, then stopped before its ledger
    // recorded any: a keyless company, a contact whose further address was
    // not added yet, and a deal entry.
    let pipeline = record(
        crm.create_deal_pipeline(
            &mate,
            "Sales Pipeline",
            &[],
            request("248109388:pipeline:default"),
        )
        .await
        .unwrap(),
    );
    let acme = record(
        crm.create_company(
            &mate,
            "Acme",
            Some("acme.example"),
            request("248109388:company:10"),
        )
        .await
        .unwrap(),
    );
    let keyless = record(
        crm.create_company(&mate, "No domain", None, request("248109388:company:13"))
            .await
            .unwrap(),
    );
    let carol = record(
        crm.create_contact(
            &mate,
            &NewCrmContact {
                name: "Person 24".into(),
                emails: vec!["carol@acme.example".into()],
                company: Some(acme),
            },
            request("248109388:contact:24"),
        )
        .await
        .unwrap(),
    );
    crm.unfinished
        .lock()
        .unwrap()
        .insert(request("248109388:contact:24"));
    let deal = record(
        crm.add_deal_entry(
            &mate,
            pipeline,
            &NewDealEntry {
                company: acme,
                name: "Deal 30".into(),
                stage: None,
                outcome: DealOutcome::Won,
                amount: None,
                currency: None,
                close_date: None,
                owner: None,
                link: "https://app.hubspot.com/contacts/248109388/record/0-3/30".into(),
            },
            request("248109388:deal:30"),
        )
        .await
        .unwrap(),
    );

    sqlx::query!(
        "UPDATE import_run SET lease_expires_at = NOW() - INTERVAL '1 minute' WHERE user_id = $1",
        mate.as_ref()
    )
    .execute(&pool)
    .await
    .unwrap();

    let report = import(&pool, inventory, crm.clone(), &owner).await;

    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!(crm.pipelines.lock().unwrap().len(), 1);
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
    let carols: Vec<_> = contacts
        .iter()
        .filter(|(_, contact)| contact.name == "Person 24")
        .collect();
    assert_eq!(carols.len(), 1, "{contacts:?}");
    // Finished: its further address was added.
    assert!(
        carols[0]
            .1
            .emails
            .contains(&"carol.home@example.net".to_owned())
    );
    let entries = crm.entries.lock().unwrap().clone();
    assert_eq!(
        entries
            .iter()
            .filter(|(_, _, entry)| entry.name == "Deal 30")
            .count(),
        1,
        "{entries:?}"
    );
    for (key, id) in [
        ("pipeline:default", pipeline),
        ("company:13", keyless),
        ("contact:24", carol),
        ("deal:30", deal),
    ] {
        let row = repo
            .get(&owner, row_id(&pool, &owner, key).await)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(row.entity_id, Some(id.to_string()), "{key}");
    }
}
