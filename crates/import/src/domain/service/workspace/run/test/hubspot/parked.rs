//! A row parked on a teammate's write of the same object is settled, once
//! that write finishes, as its own user can see the record and against the
//! team its own plan was staged for: never linked blindly.

use super::*;

/// A teammate writing Acme for the team in a live process, and the owner's
/// write that parked its own Acme on it. Returns the teammate's service,
/// review and lease, and the owner's parked row.
async fn parked(
    pool: &PgPool,
    crm: Arc<Crm>,
    mate: &MacroUserIdStr<'static>,
    owner: &MacroUserIdStr<'static>,
) -> (Planned, crate::domain::ports::RunLease, Uuid) {
    let inventory = portal("hubspot-parked@example.com");
    let theirs = plan(pool, inventory.clone(), crm.clone(), mate).await;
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
        )
        .await
        .unwrap()
        .unwrap();
    let holder = row_id(pool, mate, "company:10").await;
    repo.claim_importing(mate, &[holder], &[holder], Some(team_of(pool, mate).await))
        .await
        .unwrap();
    import(pool, inventory, crm, owner).await;
    let mine = row_id(pool, owner, "company:10").await;
    let row = repo.get(owner, mine).await.unwrap().unwrap();
    assert_eq!(row.status, ImportStatus::Importing, "{row:?}");
    assert_eq!(row.waiting_on, Some(holder), "parked on the teammate");
    (theirs, lease, mine)
}

async fn team_of(pool: &PgPool, user: &MacroUserIdStr<'static>) -> Uuid {
    sqlx::query_scalar!(
        "SELECT team_id FROM team_user WHERE user_id = $1",
        user.as_ref()
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_parked_member_is_not_linked_to_a_company_hidden_from_them(pool: PgPool) {
    let team = Uuid::now_v7();
    let mate = teammate(&pool, "hubspot-parked-admin", team).await;
    let owner = teammate(&pool, "hubspot-parked-member", team).await;
    let crm = crm_for(team, &[&mate, &owner]);
    let (theirs, lease, mine) = parked(&pool, crm.clone(), &mate, &owner).await;
    // The company the teammate's write files is hidden from the member.
    crm.hidden_from
        .lock()
        .unwrap()
        .insert(owner.as_ref().to_owned());

    theirs
        .service
        .scoped(ImportSource::Hubspot)
        .write_hubspot(
            &mate,
            theirs.review,
            &JobControl::new(CancellationToken::new(), lease),
        )
        .await
        .unwrap();

    let row = PgImportRepo::new(pool.clone())
        .get(&owner, mine)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(row.status, ImportStatus::Staged, "{row:?}");
    assert_eq!(
        row.last_error.as_deref(),
        Some(ImportError::CrmRecordUnavailable.to_string().as_str())
    );
    assert_eq!(row.entity_id, None);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_parked_member_who_changed_teams_is_not_linked(pool: PgPool) {
    let team = Uuid::now_v7();
    let mate = teammate(&pool, "hubspot-parked-stays", team).await;
    let owner = teammate(&pool, "hubspot-parked-moves", team).await;
    let crm = crm_for(team, &[&mate, &owner]);
    let (theirs, lease, mine) = parked(&pool, crm.clone(), &mate, &owner).await;
    // The member moves to another team while parked.
    crm.moved.lock().unwrap().insert(owner.as_ref().to_owned());

    theirs
        .service
        .scoped(ImportSource::Hubspot)
        .write_hubspot(
            &mate,
            theirs.review,
            &JobControl::new(CancellationToken::new(), lease),
        )
        .await
        .unwrap();

    let row = PgImportRepo::new(pool.clone())
        .get(&owner, mine)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(row.status, ImportStatus::Staged, "{row:?}");
    assert_eq!(
        row.last_error.as_deref(),
        Some(ImportError::CrmTeamChanged.to_string().as_str())
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_finish_cut_short_before_its_waiters_is_settled_on_resume(pool: PgPool) {
    let team = Uuid::now_v7();
    let mate = teammate(&pool, "hubspot-stranded-admin", team).await;
    let owner = teammate(&pool, "hubspot-stranded-member", team).await;
    let crm = crm_for(team, &[&mate, &owner]);
    let (theirs, _, mine) = parked(&pool, crm.clone(), &mate, &owner).await;
    // The teammate's write finished Acme, then its process stopped before
    // settling the owner's parked row; its lease ran out.
    let acme = Uuid::now_v7();
    crm.companies
        .lock()
        .unwrap()
        .push((acme, "Acme".into(), Some("acme.example".into())));
    sqlx::query!(
        "UPDATE import_entity SET status = 'imported', entity_id = $1, entity_type = 'crm_company'
         WHERE id = $2",
        acme.to_string(),
        row_id(&pool, &mate, "company:10").await,
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        "UPDATE import_run SET lease_expires_at = NOW() - INTERVAL '1 minute' WHERE user_id = $1",
        mate.as_ref()
    )
    .execute(&pool)
    .await
    .unwrap();
    crm.hidden_from
        .lock()
        .unwrap()
        .insert(owner.as_ref().to_owned());

    // The run is adopted and its write resumed.
    let adopted = theirs
        .service
        .scoped(ImportSource::Hubspot)
        .adopt_stalled(Some(&mate))
        .await;
    theirs.tracker.close();
    theirs.tracker.wait().await;

    assert_eq!(adopted, 1);
    let row = PgImportRepo::new(pool.clone())
        .get(&owner, mine)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(row.status, ImportStatus::Staged, "{row:?}");
    assert_eq!(
        row.last_error.as_deref(),
        Some(ImportError::CrmRecordUnavailable.to_string().as_str())
    );
}
