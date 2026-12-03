//! A row parked on a teammate's write of the same object is never linked by
//! that write: once it finishes, the row is staged to be planned again, and
//! its own write then links the teammate's copy as its own user can see it,
//! for the team its plan was staged for.

use super::*;
use crate::domain::models::TEAMMATE_IMPORTED;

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
            true,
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
    // Who the teammate's write pushes a progress nudge to.
    let pushed: Arc<Mutex<Vec<String>>> = Arc::default();

    theirs
        .service
        .scoped(ImportSource::Hubspot)
        .with_notifier(Arc::new({
            let pushed = Arc::clone(&pushed);
            move |user| {
                pushed.lock().unwrap().push(user.as_ref().to_owned());
                Box::pin(async {})
            }
        }))
        .write_hubspot(
            &mate,
            theirs.review,
            &JobControl::new(CancellationToken::new(), lease),
        )
        .await
        .unwrap();

    let repo = PgImportRepo::new(pool.clone());
    let row = repo.get(&owner, mine).await.unwrap().unwrap();
    assert_eq!(row.status, ImportStatus::Staged, "{row:?}");
    assert_eq!(row.waiting_on, None);
    assert_eq!(row.entity_id, None, "never linked by the teammate's write");
    assert_eq!(row.last_error.as_deref(), Some(TEAMMATE_IMPORTED));
    // The member's open review hears that its row was released.
    assert!(
        pushed.lock().unwrap().contains(&owner.as_ref().to_owned()),
        "{:?}",
        pushed.lock().unwrap()
    );

    // Planned again, the member's own write reads the copy as the member.
    let report = import(
        &pool,
        portal("hubspot-parked@example.com"),
        crm.clone(),
        &owner,
    )
    .await;

    // The new plan stages the object as a row of its own.
    let replanned = row_id(&pool, &owner, "company:10").await;
    let row = repo.get(&owner, replanned).await.unwrap().unwrap();
    assert_eq!(row.status, ImportStatus::Staged, "{row:?}");
    assert_eq!(row.entity_id, None);
    let unavailable = ImportError::CrmRecordUnavailable.to_string();
    assert_eq!(row.last_error.as_deref(), Some(unavailable.as_str()));
    // The review reports the refusal as a failure, not as a copy already in
    // Macro, though the plan found the teammate's copy.
    assert_eq!(report.already_in_macro, 0, "{report:?}");
    assert_eq!(report.hubspot.as_ref().unwrap().already_imported, 0);
    assert!(report.failure_count >= 1, "{report:?}");
    assert!(
        report
            .failures
            .iter()
            .any(|failure| failure.reason.as_deref() == Some(unavailable.as_str())),
        "{:?}",
        report.failures
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_parked_member_who_changed_teams_is_not_linked(pool: PgPool) {
    let team = Uuid::now_v7();
    let mate = teammate(&pool, "hubspot-parked-stays", team).await;
    let owner = teammate(&pool, "hubspot-parked-moves", team).await;
    let elsewhere = Uuid::now_v7();
    teammate(&pool, "hubspot-parked-elsewhere", elsewhere).await;
    let crm = crm_for(team, &[&mate, &owner]);
    let (theirs, lease, mine) = parked(&pool, crm.clone(), &mate, &owner).await;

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
    let repo = PgImportRepo::new(pool.clone());
    let row = repo.get(&owner, mine).await.unwrap().unwrap();
    assert_eq!(row.status, ImportStatus::Staged, "{row:?}");
    assert_eq!(row.last_error.as_deref(), Some(TEAMMATE_IMPORTED));
    // The member plans again for the team, then moves to another one after
    // the write read its team: CRM sees the move when the copy is resolved.
    let planned = plan(
        &pool,
        portal("hubspot-parked@example.com"),
        crm.clone(),
        &owner,
    )
    .await;
    crm.memberships
        .lock()
        .unwrap()
        .insert(owner.as_ref().to_owned(), elsewhere);
    finish(planned, &owner, NotionWriteChoices::default()).await;

    // The teammate's company was resolved for the staged team, as the member.
    assert!(
        crm.resolved
            .lock()
            .unwrap()
            .contains(&(owner.as_ref().to_owned(), team)),
        "{:?}",
        crm.resolved.lock().unwrap()
    );

    // The new plan stages the object as a row of its own.
    let replanned = row_id(&pool, &owner, "company:10").await;
    let row = repo.get(&owner, replanned).await.unwrap().unwrap();
    assert_eq!(row.status, ImportStatus::Staged, "{row:?}");
    assert_eq!(row.entity_id, None);
    assert_eq!(
        row.last_error.as_deref(),
        Some(ImportError::CrmTeamChanged.to_string().as_str())
    );
}
