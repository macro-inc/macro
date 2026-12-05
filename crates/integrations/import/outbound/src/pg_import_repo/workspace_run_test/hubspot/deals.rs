//! Deal entries: read once per company and pipeline, and matched by their source link.

use super::*;

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_companys_entries_are_read_once_per_write(pool: PgPool) {
    let team = Uuid::now_v7();
    let owner = teammate(&pool, "hubspot-entry-reads", team).await;
    let crm = crm_for(team, &[&owner]);
    let mut inventory = portal("hubspot-entry-reads@example.com");
    // Four deals on Acme in one pipeline, one on the gmail company.
    let acme = inventory.deals[0].clone();
    for record in ["33", "34", "35"] {
        inventory.deals.push(Deal {
            id: id(record),
            name: Some(format!("Deal {record}")),
            ..acme.clone()
        });
    }

    let report = import(&pool, inventory, crm.clone(), &owner).await;
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!(crm.entries.lock().unwrap().len(), 5);
    // One read per company and pipeline, not one per deal.
    assert_eq!(crm.entry_reads.load(std::sync::atomic::Ordering::SeqCst), 2);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_deal_entry_is_found_again_whatever_host_its_link_names(pool: PgPool) {
    let team = Uuid::now_v7();
    let owner = teammate(&pool, "hubspot-host", team).await;
    let crm = crm_for(team, &[&owner]);
    // The entry is made with the EU host, then the process stops before the
    // ledger records it.
    crm.crash_after_create
        .lock()
        .unwrap()
        .insert("Deal 31".to_owned());
    let mut eu = portal("hubspot-host@example.com");
    eu.portal.ui_domain = Some("app-eu1.hubspot.com".into());
    import(&pool, eu.clone(), crm.clone(), &owner).await;

    // The next plan names no host, so links use the default one.
    let mut unnamed = eu;
    unnamed.portal.ui_domain = None;
    let report = import(&pool, unnamed, crm.clone(), &owner).await;

    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!(crm.entries.lock().unwrap().len(), 2);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_deal_entry_from_another_origin_with_the_same_path_is_not_taken(pool: PgPool) {
    let team = Uuid::now_v7();
    let owner = teammate(&pool, "hubspot-origin", team).await;
    let crm = crm_for(team, &[&owner]);
    // Deal 31's entry is made, then the process stops before the ledger
    // records it; it is then turned into another source's entry.
    crm.crash_after_create
        .lock()
        .unwrap()
        .insert("Deal 31".to_owned());
    let inventory = portal("hubspot-origin@example.com");
    import(&pool, inventory.clone(), crm.clone(), &owner).await;
    // Another source's entry now holds that path on its own host.
    let foreign = {
        let mut entries = crm.entries.lock().unwrap();
        let (id, _, entry) = entries
            .iter_mut()
            .find(|(_, _, entry)| entry.name == "Deal 31")
            .unwrap();
        entry.link = entry
            .link
            .replace("https://app.hubspot.com/", "https://crm.other.example/");
        *id
    };
    // It is another source's entry, so no request of this import made it.
    crm.requests
        .lock()
        .unwrap()
        .retain(|_, made| *made != foreign);

    let report = import(&pool, inventory, crm.clone(), &owner).await;

    assert!(report.failures.is_empty(), "{:?}", report.failures);
    let entries = crm.entries.lock().unwrap().clone();
    assert_eq!(entries.len(), 3, "{entries:?}");
    let deal = row_id(&pool, &owner, "deal:31").await;
    let linked = PgImportRepo::new(pool.clone())
        .for_source(ImportSource::Hubspot)
        .get(&owner, deal)
        .await
        .unwrap()
        .unwrap()
        .entity_id;
    assert_ne!(linked, Some(foreign.to_string()));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_deal_entry_on_another_port_of_a_hubspot_host_is_not_taken(pool: PgPool) {
    let team = Uuid::now_v7();
    let owner = teammate(&pool, "hubspot-port", team).await;
    let crm = crm_for(team, &[&owner]);
    // Deal 31's entry is made, then the process stops before the ledger
    // records it; it is then turned into another source's entry.
    crm.crash_after_create
        .lock()
        .unwrap()
        .insert("Deal 31".to_owned());
    let inventory = portal("hubspot-port@example.com");
    import(&pool, inventory.clone(), crm.clone(), &owner).await;
    // That entry's link now names another port of the same host: another
    // origin, so not this deal's record.
    let foreign = {
        let mut entries = crm.entries.lock().unwrap();
        let (id, _, entry) = entries
            .iter_mut()
            .find(|(_, _, entry)| entry.name == "Deal 31")
            .unwrap();
        entry.link = entry
            .link
            .replace("https://app.hubspot.com/", "https://app.hubspot.com:444/");
        *id
    };
    // It is another source's entry, so no request of this import made it.
    crm.requests
        .lock()
        .unwrap()
        .retain(|_, made| *made != foreign);

    let report = import(&pool, inventory, crm.clone(), &owner).await;

    assert!(report.failures.is_empty(), "{:?}", report.failures);
    let entries = crm.entries.lock().unwrap().clone();
    assert_eq!(entries.len(), 3, "{entries:?}");
    let deal = row_id(&pool, &owner, "deal:31").await;
    let linked = PgImportRepo::new(pool.clone())
        .for_source(ImportSource::Hubspot)
        .get(&owner, deal)
        .await
        .unwrap()
        .unwrap()
        .entity_id;
    assert_ne!(linked, Some(foreign.to_string()));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_deal_made_before_a_stop_is_reused_even_once_its_company_is_left_out(pool: PgPool) {
    let team = Uuid::now_v7();
    let owner = teammate(&pool, "hubspot-left-out-deal", team).await;
    let crm = crm_for(team, &[&owner]);
    // Deal 30's entry is made, then the process stops before the ledger
    // records it.
    crm.crash_after_create
        .lock()
        .unwrap()
        .insert("Deal 30".to_owned());
    let inventory = portal("hubspot-left-out-deal@example.com");
    import(&pool, inventory.clone(), crm.clone(), &owner).await;
    let made = crm
        .entries
        .lock()
        .unwrap()
        .iter()
        .find(|(_, _, entry)| entry.name == "Deal 30")
        .unwrap()
        .0;

    // The next review leaves its company, Acme, out, as a review that
    // staged it again would.
    let planned = plan(&pool, inventory, crm.clone(), &owner).await;
    sqlx::query!(
        "UPDATE import_entity SET status = 'discarded', review_id = $1 WHERE id = $2",
        planned.review,
        row_id(&pool, &owner, "company:10").await
    )
    .execute(&pool)
    .await
    .unwrap();
    let report = finish(planned, &owner, NotionWriteChoices::default()).await;

    assert!(
        report
            .failures
            .iter()
            .all(|failure| failure.title != "Deal 30"),
        "{:?}",
        report.failures
    );
    let deals = crm
        .entries
        .lock()
        .unwrap()
        .iter()
        .filter(|(_, _, entry)| entry.name == "Deal 30")
        .count();
    assert_eq!(deals, 1);
    let row = PgImportRepo::new(pool.clone())
        .for_source(ImportSource::Hubspot)
        .get(&owner, row_id(&pool, &owner, "deal:30").await)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(row.entity_id, Some(made.to_string()));
}
