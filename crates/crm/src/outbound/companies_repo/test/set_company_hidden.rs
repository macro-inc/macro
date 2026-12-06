use super::helpers::*;
use crate::domain::auth::CrmCompanyReceipt;
use crate::domain::companies_repo::*;
use crate::domain::service::{CrmService, CrmServiceImpl};
use crate::outbound::companies_repo::*;
use crate::outbound::no_op_resolver::NoOpCompanyMetadataResolver;
use entity_access::domain::models::EditAccessLevel;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use sqlx::PgPool;
use uuid::Uuid;

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn set_company_hidden_toggles_flag(pool: PgPool) -> anyhow::Result<()> {
    let team_id = Uuid::now_v7();
    seed_team(&pool, team_id, "macro|owner@test.com").await?;
    let company_id = insert_company(&pool, team_id, true, &["acme.com"]).await?;

    assert_eq!(fetch_company_hidden(&pool, company_id).await?, Some(false));

    let repo = CompaniesRepositoryImpl::new(pool.clone());
    repo.set_company_hidden(&team_id, &company_id, true).await?;
    assert_eq!(fetch_company_hidden(&pool, company_id).await?, Some(true));

    repo.set_company_hidden(&team_id, &company_id, false)
        .await?;
    assert_eq!(fetch_company_hidden(&pool, company_id).await?, Some(false));
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn set_company_hidden_returns_not_found_for_unknown_company(
    pool: PgPool,
) -> anyhow::Result<()> {
    let team_id = Uuid::now_v7();
    seed_team(&pool, team_id, "macro|owner@test.com").await?;

    let repo = CompaniesRepositoryImpl::new(pool);
    let result = repo
        .set_company_hidden(&team_id, &Uuid::now_v7(), true)
        .await;

    assert!(matches!(
        result,
        Err(crate::domain::model::CrmError::CompanyNotFoundForTeam)
    ));
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn set_company_hidden_isolates_companies_across_teams(pool: PgPool) -> anyhow::Result<()> {
    let team_a = Uuid::now_v7();
    let team_b = Uuid::now_v7();
    seed_team(&pool, team_a, "macro|owner_a@test.com").await?;
    seed_team(&pool, team_b, "macro|owner_b@test.com").await?;
    let company_a = insert_company(&pool, team_a, true, &["acme.com"]).await?;

    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let result = repo.set_company_hidden(&team_b, &company_a, true).await;
    assert!(matches!(
        result,
        Err(crate::domain::model::CrmError::CompanyNotFoundForTeam)
    ));
    assert_eq!(fetch_company_hidden(&pool, company_a).await?, Some(false));
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn service_set_company_hidden_true_soft_hides_contacts_and_disables_email_sync(
    pool: PgPool,
) -> anyhow::Result<()> {
    // Hide flips the company flag, forces email_sync = false, and
    // cascades hidden = TRUE onto every contact. Contact rows AND
    // contact_sources are preserved so un-hide can restore them.
    let team_id = Uuid::now_v7();
    let owner_id = "macro|owner@test.com";
    seed_team(&pool, team_id, owner_id).await?;
    let company_id = insert_company(&pool, team_id, true, &["acme.com"]).await?;
    let link_id = insert_email_link(&pool, owner_id, "owner@macro.test").await?;
    let alice = insert_contact_with_source(&pool, company_id, "alice@acme.com", link_id).await?;
    let bob = insert_contact_with_source(&pool, company_id, "bob@acme.com", link_id).await?;

    let service = CrmServiceImpl::new(
        CompaniesRepositoryImpl::new(pool.clone()),
        NoOpCompanyMetadataResolver,
    );
    let access = CrmCompanyReceipt::<EditAccessLevel>::dangerously_internal(company_id, team_id);
    service.set_company_hidden(&access, true).await?;

    assert_eq!(fetch_company_hidden(&pool, company_id).await?, Some(true));
    assert_eq!(fetch_email_sync(&pool, company_id).await?, Some(false));
    // Contacts and sources preserved; both contacts now hidden.
    assert_eq!(count_contacts(&pool, company_id).await?, 2);
    assert_eq!(count_sources_for_company(&pool, company_id).await?, 2);
    assert_eq!(fetch_contact_hidden(&pool, alice).await?, Some(true));
    assert_eq!(fetch_contact_hidden(&pool, bob).await?, Some(true));
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn set_company_hidden_false_cascades_contacts_visible(pool: PgPool) -> anyhow::Result<()> {
    // After un-hide, every contact under the company becomes visible —
    // including ones an admin previously hid individually. Cascade
    // overwrites individual hide state by design.
    let team_id = Uuid::now_v7();
    let owner_id = "macro|owner@test.com";
    seed_team(&pool, team_id, owner_id).await?;
    let company_id = insert_company(&pool, team_id, true, &["acme.com"]).await?;
    let link_id = insert_email_link(&pool, owner_id, "owner@macro.test").await?;
    let alice = insert_contact_with_source(&pool, company_id, "alice@acme.com", link_id).await?;
    let bob = insert_contact_with_source(&pool, company_id, "bob@acme.com", link_id).await?;

    let repo = CompaniesRepositoryImpl::new(pool.clone());
    // Individually hide `alice` before any company-level toggling.
    repo.set_contact_hidden(&team_id, &alice, true).await?;
    // Then hide the whole company (cascades `bob` to hidden too).
    repo.set_company_hidden(&team_id, &company_id, true).await?;
    assert_eq!(fetch_contact_hidden(&pool, alice).await?, Some(true));
    assert_eq!(fetch_contact_hidden(&pool, bob).await?, Some(true));

    // Un-hide cascades EVERY contact back to visible, blowing away
    // alice's individual hide too.
    repo.set_company_hidden(&team_id, &company_id, false)
        .await?;

    assert_eq!(fetch_company_hidden(&pool, company_id).await?, Some(false));
    assert_eq!(fetch_contact_hidden(&pool, alice).await?, Some(false));
    assert_eq!(fetch_contact_hidden(&pool, bob).await?, Some(false));
    // Restoring also makes the company eligible for email again.
    assert_eq!(fetch_email_sync(&pool, company_id).await?, Some(true));
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn service_restore_enables_email_sync_and_schedules_consented_history(
    pool: PgPool,
) -> anyhow::Result<()> {
    let team = Uuid::now_v7();
    let owner = "macro|owner@example.com";
    seed_team(&pool, team, owner).await?;
    let company = insert_company(&pool, team, false, &["company.example.com"]).await?;
    let link = insert_email_link(&pool, owner, "owner@example.com").await?;
    consent_to_mailbox(&pool, team, link).await?;
    let service = CrmServiceImpl::new(
        CompaniesRepositoryImpl::new(pool.clone()),
        NoOpCompanyMetadataResolver,
    );
    let access = CrmCompanyReceipt::<EditAccessLevel>::dangerously_internal(company, team);
    service.set_company_hidden(&access, true).await?;
    sqlx::query!(
        "DELETE FROM crm_email_backfill_outbox WHERE team_id = $1",
        team
    )
    .execute(&pool)
    .await?;

    service.set_company_hidden(&access, false).await?;

    assert_eq!(fetch_company_hidden(&pool, company).await?, Some(false));
    assert_eq!(fetch_email_sync(&pool, company).await?, Some(true));
    let queued = sqlx::query!(
        "SELECT user_id, requested_at FROM crm_email_backfill_outbox WHERE team_id = $1",
        team
    )
    .fetch_all(&pool)
    .await?;
    assert_eq!(queued.len(), 1);
    assert_eq!(queued[0].user_id, owner);
    // A retried restore must not restart the history scan.
    service.set_company_hidden(&access, false).await?;
    let requested_at = sqlx::query_scalar!(
        "SELECT requested_at FROM crm_email_backfill_outbox WHERE team_id = $1 AND user_id = $2",
        team,
        owner
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(requested_at, queued[0].requested_at);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn restore_preserves_team_domain_blocks_without_scheduling_history(
    pool: PgPool,
) -> anyhow::Result<()> {
    let team = Uuid::now_v7();
    let owner = "macro|owner@example.com";
    seed_team(&pool, team, owner).await?;
    let company = insert_company(
        &pool,
        team,
        true,
        &["allowed.example.com", "child.blocked.example.com"],
    )
    .await?;
    let link = insert_email_link(&pool, owner, "owner@example.com").await?;
    consent_to_mailbox(&pool, team, link).await?;
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    repo.set_company_hidden(&team, &company, true).await?;
    repo.block_domain(&team, "blocked.example.com").await?;
    sqlx::query!(
        "DELETE FROM crm_email_backfill_outbox WHERE team_id = $1",
        team
    )
    .execute(&pool)
    .await?;

    repo.set_company_hidden(&team, &company, false).await?;

    assert_eq!(fetch_company_hidden(&pool, company).await?, Some(false));
    assert_eq!(fetch_email_sync(&pool, company).await?, Some(false));
    assert_eq!(
        sqlx::query_scalar!(
            "SELECT count(*) FROM crm_email_backfill_outbox WHERE team_id = $1",
            team
        )
        .fetch_one(&pool)
        .await?,
        Some(0)
    );
    let blocks = repo.list_blocked_domains(&team).await?;
    assert_eq!(blocks.len(), 1);
    assert_eq!(blocks[0].domain, "blocked.example.com");
    repo.unblock_domain(&team, "blocked.example.com").await?;
    repo.block_domain(&team, "child.blocked.example.com")
        .await?;
    repo.set_company_hidden(&team, &company, true).await?;
    repo.set_company_hidden(&team, &company, false).await?;
    assert_eq!(fetch_email_sync(&pool, company).await?, Some(false));
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn restore_does_not_grant_consent_or_use_another_teams_blocks(
    pool: PgPool,
) -> anyhow::Result<()> {
    let team = Uuid::now_v7();
    let other_team = Uuid::now_v7();
    let owner = "macro|owner@example.com";
    seed_team(&pool, team, owner).await?;
    seed_team(&pool, other_team, "macro|other@example.com").await?;
    let company = insert_company(&pool, team, true, &["company.example.com"]).await?;
    insert_email_link(&pool, owner, "owner@example.com").await?;
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    repo.block_domain(&other_team, "company.example.com")
        .await?;
    repo.set_company_hidden(&team, &company, true).await?;
    repo.set_company_hidden(&team, &company, false).await?;
    assert_eq!(fetch_email_sync(&pool, company).await?, Some(true));
    assert_eq!(
        sqlx::query_scalar!(
            "SELECT count(*) FROM crm_email_backfill_outbox WHERE team_id = $1",
            team
        )
        .fetch_one(&pool)
        .await?,
        Some(0)
    );
    assert_eq!(
        sqlx::query_scalar!(
            "SELECT count(*) FROM crm_email_consent WHERE team_id = $1",
            team
        )
        .fetch_one(&pool)
        .await?,
        Some(0)
    );
    Ok(())
}
