//! Contacts and their companies: waiting for a failed company, and what the report counts for a left-out one.

use super::*;

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_contact_whose_company_failed_waits_for_it_instead_of_losing_it(pool: PgPool) {
    let team = Uuid::now_v7();
    let owner = teammate(&pool, "hubspot-orphan", team).await;
    let crm = crm_for(team, &[&owner]);
    crm.failing_companies
        .lock()
        .unwrap()
        .extend(["Acme".to_owned(), "Acme EU".to_owned()]);
    let mut inventory = portal("hubspot-orphan@example.com");
    // No twin address: Ada's record must be her own.
    inventory
        .contacts
        .retain(|contact| contact.id.as_str() != "23");

    let report = import(&pool, inventory.clone(), crm.clone(), &owner).await;
    let failed: HashSet<_> = report
        .failures
        .iter()
        .map(|failure| failure.title.as_str())
        .collect();
    for name in ["Person 20", "Person 22", "Person 24", "Deal 30"] {
        assert!(failed.contains(name), "{name} in {failed:?}");
    }
    // Nothing filed under Acme was created without it.
    assert!(
        crm.contacts
            .lock()
            .unwrap()
            .iter()
            .all(|(_, contact)| contact.name == "Person 21"),
        "{:?}",
        crm.contacts.lock().unwrap()
    );

    crm.failing_companies.lock().unwrap().clear();
    let report = import(&pool, inventory, crm.clone(), &owner).await;
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    let acme = crm
        .companies
        .lock()
        .unwrap()
        .iter()
        .find(|(_, _, domain)| domain.as_deref() == Some("acme.example"))
        .unwrap()
        .0;
    let contacts = crm.contacts.lock().unwrap().clone();
    assert_eq!(contacts.len(), 4);
    for (_, contact) in contacts.iter().filter(|(_, c)| c.name != "Person 21") {
        assert_eq!(contact.company, Some(acme), "{contact:?}");
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn contacts_of_a_left_out_company_are_counted(pool: PgPool) {
    let team = Uuid::now_v7();
    let owner = teammate(&pool, "hubspot-excluded", team).await;
    let crm = crm_for(team, &[&owner]);
    // Bob's create fails: he is a failed write, not a contact without a company.
    crm.failing_contacts
        .lock()
        .unwrap()
        .insert("Person 22".to_owned());
    let planned = plan(
        &pool,
        portal("hubspot-excluded@example.com"),
        crm.clone(),
        &owner,
    )
    .await;
    let choices = NotionWriteChoices {
        excluded: vec![
            row_id(&pool, &owner, "company:10").await,
            row_id(&pool, &owner, "company:11").await,
        ],
        ..NotionWriteChoices::default()
    };
    let report = finish(planned, &owner, choices).await;

    // Ada and Carol are created without a company, and counted.
    let contacts = crm.contacts.lock().unwrap().clone();
    assert_eq!(contacts.len(), 3, "{contacts:?}");
    assert!(
        contacts
            .iter()
            .all(|(_, contact)| contact.company.is_none())
    );
    let losses = report.hubspot.unwrap().losses;
    assert!(
        losses.contains(&CrmLossCount {
            loss: CrmLoss::ContactWithoutCompany,
            count: 2
        }),
        "{losses:?}"
    );
    assert!(
        report
            .failures
            .iter()
            .any(|failure| failure.title == "Person 22"),
        "{:?}",
        report.failures
    );
    // The deal that tracks Acme cannot be written and says why.
    assert!(
        report
            .failures
            .iter()
            .any(|failure| failure.title == "Deal 30"
                && failure
                    .reason
                    .as_deref()
                    .is_some_and(|r| r.contains("left out"))),
        "{:?}",
        report.failures
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_contact_matched_to_one_with_a_company_keeps_it_and_is_not_counted(pool: PgPool) {
    let team = Uuid::now_v7();
    let owner = teammate(&pool, "hubspot-kept-company", team).await;
    let crm = crm_for(team, &[&owner]);
    // Ada is already in the CRM, filed under a company.
    let kept = Uuid::now_v7();
    let ada = Uuid::now_v7();
    crm.contacts.lock().unwrap().push((
        ada,
        NewCrmContact {
            name: "Ada".into(),
            emails: vec!["ada@acme.example".into()],
            company: Some(kept),
        },
    ));
    let planned = plan(
        &pool,
        portal("hubspot-kept-company@example.com"),
        crm.clone(),
        &owner,
    )
    .await;
    let choices = NotionWriteChoices {
        excluded: vec![
            row_id(&pool, &owner, "company:10").await,
            row_id(&pool, &owner, "company:11").await,
        ],
        ..NotionWriteChoices::default()
    };
    let report = finish(planned, &owner, choices).await;

    // Ada keeps her company; only Bob and Carol are created without one.
    let contacts = crm.contacts.lock().unwrap().clone();
    assert_eq!(contacts.len(), 4, "{contacts:?}");
    assert_eq!(
        contacts
            .iter()
            .find(|(id, _)| *id == ada)
            .unwrap()
            .1
            .company,
        Some(kept)
    );
    let losses = report.hubspot.unwrap().losses;
    assert!(
        losses.contains(&CrmLossCount {
            loss: CrmLoss::ContactWithoutCompany,
            count: 2
        }),
        "{losses:?}"
    );
}
