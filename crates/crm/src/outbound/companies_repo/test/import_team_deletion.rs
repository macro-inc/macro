//! An import that reads after its authorization loses to a team deletion
//! committed in between with a team change, never a missing record: its
//! reads come after the team row.

use super::helpers::*;
use crate::domain::{
    auth::CrmTeamReceipt,
    companies_repo::CompaniesRepository,
    contact_update::ContactFieldUpdate,
    import_requests::ImportRequest,
    model::CrmError,
    service::{CrmService, CrmServiceImpl},
};
use crate::outbound::{
    companies_repo::CompaniesRepositoryImpl, no_op_resolver::NoOpCompanyMetadataResolver,
};
use entity_access::domain::models::MemberTeamRole;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use sqlx::PgPool;
use uuid::Uuid;

const OWNER: &str = "macro|user@macro.com";

/// A deletion that holds `team`'s row and `table`, so the next read of
/// either waits for it, with its backend.
async fn deletion_holding(
    pool: &PgPool,
    team: Uuid,
    table: &str,
) -> (sqlx::Transaction<'static, sqlx::Postgres>, i32) {
    let mut deleting = pool.begin().await.unwrap();
    sqlx::query!("SELECT id FROM team WHERE id = $1 FOR UPDATE", team)
        .fetch_one(&mut *deleting)
        .await
        .unwrap();
    // A fixed table name; the lock blocks the plain read a writer before
    // this fix made of it.
    #[allow(
        clippy::disallowed_methods,
        reason = "LOCK TABLE takes no bind parameters"
    )]
    sqlx::query(&format!("LOCK TABLE {table} IN ACCESS EXCLUSIVE MODE"))
        .execute(&mut *deleting)
        .await
        .unwrap();
    let pid = sqlx::query_scalar!(r#"SELECT pg_backend_pid() AS "pid!""#)
        .fetch_one(&mut *deleting)
        .await
        .unwrap();
    (deleting, pid)
}

/// Commit `team`'s deletion once a backend waits on `deleting`.
async fn delete_once_waited_on(
    pool: &PgPool,
    mut deleting: sqlx::Transaction<'static, sqlx::Postgres>,
    deleter: i32,
    team: Uuid,
) {
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(30);
    while !sqlx::query_scalar!(
        r#"SELECT EXISTS (
               SELECT 1 FROM pg_stat_activity
               WHERE wait_event_type = 'Lock' AND $1 = ANY (pg_blocking_pids(pid))
           ) AS "waiting!""#,
        deleter
    )
    .fetch_one(pool)
    .await
    .unwrap()
    {
        assert!(
            tokio::time::Instant::now() < deadline,
            "nothing waited on the deletion"
        );
    }
    sqlx::query!("DELETE FROM team WHERE id = $1", team)
        .execute(&mut *deleting)
        .await
        .unwrap();
    deleting.commit().await.unwrap();
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_contact_finished_after_its_team_is_deleted_is_a_team_change(pool: PgPool) {
    let team = Uuid::now_v7();
    seed_team(&pool, team, OWNER).await.unwrap();
    enable_crm_for_team(&pool, team).await.unwrap();
    let company = insert_company(&pool, team, true, &["example.org"])
        .await
        .unwrap();
    let contact = insert_contact(&pool, company, "pat@example.org")
        .await
        .unwrap();
    let request = ImportRequest {
        team_id: team,
        id: Uuid::now_v7(),
    };
    sqlx::query!(
        "INSERT INTO crm_import_requests (team_id, request_id, kind, record_id, made_at)
         VALUES ($1, $2, 'contact', $3, now())",
        team,
        request.id,
        contact
    )
    .execute(&pool)
    .await
    .unwrap();
    let service = CrmServiceImpl::new(
        CompaniesRepositoryImpl::new(pool.clone()),
        NoOpCompanyMetadataResolver,
    );
    let access = CrmTeamReceipt::<MemberTeamRole>::dangerously_internal(team);
    // The completion is authorized, then waits on the deletion at its next
    // read (the receipt, or the team row before it).
    let (deleting, deleter) = deletion_holding(&pool, team, "crm_import_requests").await;

    let (finished, ()) = tokio::join!(
        service.complete_import(&access, request),
        delete_once_waited_on(&pool, deleting, deleter, team),
    );

    assert!(
        matches!(finished, Err(CrmError::ImportTeamChanged)),
        "{finished:?}"
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_further_address_added_after_its_team_is_deleted_finds_no_team(pool: PgPool) {
    let team = Uuid::now_v7();
    seed_team(&pool, team, OWNER).await.unwrap();
    enable_crm_for_team(&pool, team).await.unwrap();
    let company = insert_company(&pool, team, true, &["example.org"])
        .await
        .unwrap();
    let contact = insert_contact(&pool, company, "pat@example.org")
        .await
        .unwrap();
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    // The address write waits on the deletion at its first read (the
    // contact, or the team row before it).
    let (deleting, deleter) = deletion_holding(&pool, team, "crm_contacts").await;
    let update = ContactFieldUpdate::AddEmail("pat.home@example.org".into());

    let (added, ()) = tokio::join!(
        repo.update_contact(&team, &contact, &update, true),
        delete_once_waited_on(&pool, deleting, deleter, team),
    );

    // The team is gone, which the import names a team change; never a
    // missing contact.
    assert!(
        matches!(added, Err(CrmError::CrmDisabledForTeam)),
        "{added:?}"
    );
}
