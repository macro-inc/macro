//! CRM records an import recorded earlier (a stopped write's marker, a
//! teammate's link) are read through CRM before they are reused: a merged
//! record files its survivor, and one that is gone is reported unavailable,
//! never written again.

use super::*;

/// A pipeline that is no longer there, a company merged into another, and
/// a deleted contact, as CRM holds them.
struct Gone {
    pipeline: Uuid,
    company: Uuid,
    survivor: Uuid,
    contact: Uuid,
}

fn gone(crm: &Crm) -> Gone {
    let survivor = Uuid::now_v7();
    crm.companies.lock().unwrap().push((
        survivor,
        "Acme (survivor)".into(),
        Some("acme.example".into()),
    ));
    let company = Uuid::now_v7();
    crm.merged.lock().unwrap().insert(company, survivor);
    Gone {
        pipeline: Uuid::now_v7(),
        company,
        survivor,
        contact: Uuid::now_v7(),
    }
}

/// The owner's rows for the pipeline, company 10 and contact 24, which the
/// write reported unavailable or finished with the survivor.
async fn assert_resolved(pool: &PgPool, owner: &MacroUserIdStr<'static>, crm: &Crm, gone: &Gone) {
    let repo = PgImportRepo::new(pool.clone()).for_source(ImportSource::Hubspot);
    let row = async |key: &str| {
        repo.get(owner, row_id(pool, owner, key).await)
            .await
            .unwrap()
            .unwrap()
    };

    let pipeline = row("pipeline:default").await;
    assert_eq!(pipeline.status, ImportStatus::Staged, "{pipeline:?}");
    assert_eq!(
        pipeline.last_error.as_deref(),
        Some(ImportError::CrmRecordUnavailable.to_string().as_str())
    );
    assert!(crm.pipelines.lock().unwrap().is_empty(), "never made again");

    let company = row("company:10").await;
    assert_eq!(company.status, ImportStatus::Imported, "{company:?}");
    assert_eq!(company.entity_id, Some(gone.survivor.to_string()));

    let contact = row("contact:24").await;
    assert_eq!(contact.status, ImportStatus::Staged, "{contact:?}");
    assert_eq!(
        contact.last_error.as_deref(),
        Some(ImportError::CrmRecordUnavailable.to_string().as_str())
    );
    let contacts = crm.contacts.lock().unwrap();
    assert!(
        !contacts.iter().any(|(_, c)| c.name == "Person 24"),
        "{contacts:?}"
    );
    assert_ne!(contact.entity_id, Some(gone.contact.to_string()));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn records_a_stopped_write_journaled_are_read_through_crm(pool: PgPool) {
    let team = Uuid::now_v7();
    let owner = teammate(&pool, "hubspot-journaled-gone", team).await;
    let crm = crm_for(team, &[&owner]);
    let gone = gone(&crm);
    let planned = plan(
        &pool,
        portal("hubspot-journaled-gone@example.com"),
        crm.clone(),
        &owner,
    )
    .await;
    // A write journaled these, then stopped; since, the pipeline was
    // trashed, the company merged and the contact deleted.
    let repo = PgImportRepo::new(pool.clone()).for_source(ImportSource::Hubspot);
    repo.record_written(
        &owner,
        &[
            WrittenObject::own(
                row_id(&pool, &owner, "pipeline:default").await,
                WrittenKind::CrmRecord,
                gone.pipeline,
            ),
            WrittenObject::own(
                row_id(&pool, &owner, "company:10").await,
                WrittenKind::CrmRecord,
                gone.company,
            ),
            WrittenObject::own(
                row_id(&pool, &owner, "contact:24").await,
                WrittenKind::CrmRecord,
                gone.contact,
            ),
        ],
    )
    .await
    .unwrap();

    finish(planned, &owner, NotionWriteChoices::default()).await;

    assert_resolved(&pool, &owner, &crm, &gone).await;
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn records_a_teammate_linked_are_read_through_crm(pool: PgPool) {
    let team = Uuid::now_v7();
    let mate = teammate(&pool, "hubspot-linked-holder", team).await;
    let owner = teammate(&pool, "hubspot-linked-gone", team).await;
    let crm = crm_for(team, &[&mate, &owner]);
    let gone = gone(&crm);
    let inventory = portal("hubspot-linked-gone@example.com");
    // A teammate imported these for the team; since, the pipeline was
    // trashed, the company merged and the contact deleted.
    plan(&pool, inventory.clone(), crm.clone(), &mate).await;
    let repo = PgImportRepo::new(pool.clone()).for_source(ImportSource::Hubspot);
    for (key, entity_id, entity_type) in [
        ("pipeline:default", gone.pipeline, "crm_pipeline"),
        ("company:10", gone.company, "crm_company"),
        ("contact:24", gone.contact, "crm_contact"),
    ] {
        let theirs = row_id(&pool, &mate, key).await;
        repo.claim_importing(&mate, &[theirs], &[theirs], Some(team))
            .await
            .unwrap();
        repo.mark_imported(
            &mate,
            theirs,
            &entity_id.to_string(),
            entity_type,
            Some(team),
        )
        .await
        .unwrap()
        .unwrap();
    }

    import(&pool, inventory, crm.clone(), &owner).await;

    assert_resolved(&pool, &owner, &crm, &gone).await;
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_linked_deal_whose_linked_pipeline_is_gone_is_unavailable(pool: PgPool) {
    let team = Uuid::now_v7();
    let mate = teammate(&pool, "hubspot-linked-pair-holder", team).await;
    let owner = teammate(&pool, "hubspot-linked-pair", team).await;
    let crm = crm_for(team, &[&mate, &owner]);
    let inventory = portal("hubspot-linked-pair@example.com");
    // A teammate imported the pipeline and a deal entry in it for the team;
    // the pipeline was trashed since.
    plan(&pool, inventory.clone(), crm.clone(), &mate).await;
    let repo = PgImportRepo::new(pool.clone()).for_source(ImportSource::Hubspot);
    for (key, entity_id, entity_type) in [
        ("pipeline:default", Uuid::now_v7(), "crm_pipeline"),
        ("deal:30", Uuid::now_v7(), "database_row"),
    ] {
        let theirs = row_id(&pool, &mate, key).await;
        repo.claim_importing(&mate, &[theirs], &[theirs], Some(team))
            .await
            .unwrap();
        repo.mark_imported(
            &mate,
            theirs,
            &entity_id.to_string(),
            entity_type,
            Some(team),
        )
        .await
        .unwrap()
        .unwrap();
    }

    import(&pool, inventory, crm.clone(), &owner).await;

    let deal = repo
        .get(&owner, row_id(&pool, &owner, "deal:30").await)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(deal.status, ImportStatus::Staged, "{deal:?}");
    assert_eq!(
        deal.last_error.as_deref(),
        Some(ImportError::CrmRecordUnavailable.to_string().as_str())
    );
    assert!(crm.entries.lock().unwrap().is_empty(), "never made again");
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_linked_deal_of_a_user_who_moved_mid_write_is_a_team_change(pool: PgPool) {
    let team = Uuid::now_v7();
    let mate = teammate(&pool, "hubspot-moved-deal-holder", team).await;
    let owner = teammate(&pool, "hubspot-moved-deal", team).await;
    let crm = crm_for(team, &[&mate, &owner]);
    let inventory = portal("hubspot-moved-deal@example.com");
    // A teammate imported the pipeline and a deal entry in it for the team,
    // and both are still in CRM.
    plan(&pool, inventory.clone(), crm.clone(), &mate).await;
    let repo = PgImportRepo::new(pool.clone()).for_source(ImportSource::Hubspot);
    let (pipeline, entry) = (Uuid::now_v7(), Uuid::now_v7());
    crm.pipelines
        .lock()
        .unwrap()
        .push((pipeline, "Sales Pipeline".into(), Vec::new()));
    for (key, entity_id, entity_type) in [
        ("pipeline:default", pipeline, "crm_pipeline"),
        ("deal:30", entry, "database_row"),
    ] {
        let theirs = row_id(&pool, &mate, key).await;
        repo.claim_importing(&mate, &[theirs], &[theirs], Some(team))
            .await
            .unwrap();
        repo.mark_imported(
            &mate,
            theirs,
            &entity_id.to_string(),
            entity_type,
            Some(team),
        )
        .await
        .unwrap()
        .unwrap();
    }
    let planned = plan(&pool, inventory, crm.clone(), &owner).await;
    crm.entries.lock().unwrap().push((
        entry,
        pipeline,
        NewDealEntry {
            company: Uuid::now_v7(),
            name: "Deal 30".into(),
            stage: None,
            outcome: DealOutcome::Won,
            amount: None,
            currency: None,
            close_date: None,
            owner: None,
            link: "https://app.hubspot.com/contacts/248109388/record/0-3/30".into(),
        },
    ));
    // The owner leaves the pipeline out, so the deal finds it through the
    // team's copy, and moves to another team while the write makes Acme:
    // after the write read its team, before the deal is linked.
    let paused = (Arc::new(Notify::new()), Arc::new(Notify::new()));
    crm.pauses
        .lock()
        .unwrap()
        .insert("Acme".into(), paused.clone());
    let elsewhere = Uuid::now_v7();
    teammate(&pool, "hubspot-moved-deal-elsewhere", elsewhere).await;
    let choices = NotionWriteChoices {
        excluded: vec![row_id(&pool, &owner, "pipeline:default").await],
        ..NotionWriteChoices::default()
    };
    let moved = async {
        paused.0.notified().await;
        sqlx::query!(
            "UPDATE team_user SET team_id = $1 WHERE user_id = $2",
            elsewhere,
            owner.as_ref()
        )
        .execute(&pool)
        .await
        .unwrap();
        crm.memberships
            .lock()
            .unwrap()
            .insert(owner.as_ref().to_owned(), elsewhere);
        paused.1.notify_one();
    };
    tokio::join!(finish(planned, &owner, choices), moved);

    // The deal is refused as a team change, not as a missing pipeline.
    let deal = repo
        .get(&owner, row_id(&pool, &owner, "deal:30").await)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(deal.status, ImportStatus::Staged, "{deal:?}");
    assert_eq!(
        deal.last_error.as_deref(),
        Some(ImportError::CrmTeamChanged.to_string().as_str())
    );
}
