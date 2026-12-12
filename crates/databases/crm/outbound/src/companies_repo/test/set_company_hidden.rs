use super::helpers::*;
use crate::companies_repo::*;
use crate::no_op_resolver::NoOpCompanyMetadataResolver;
use crm_core::companies_repo::*;
use crm_core::service::{CrmService, CrmServiceImpl};
use entity_access_core::models::EditAccessLevel;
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
    repo.set_company_hidden_for_viewer(&team_id, &company_id, true, None)
        .await?;
    assert_eq!(fetch_company_hidden(&pool, company_id).await?, Some(true));

    repo.set_company_hidden_for_viewer(&team_id, &company_id, false, None)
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
        .set_company_hidden_for_viewer(&team_id, &Uuid::now_v7(), true, None)
        .await;

    assert!(matches!(
        result,
        Err(crm_core::model::CrmError::CompanyNotFoundForTeam)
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
    let result = repo
        .set_company_hidden_for_viewer(&team_b, &company_a, true, None)
        .await;
    assert!(matches!(
        result,
        Err(crm_core::model::CrmError::CompanyNotFoundForTeam)
    ));
    assert_eq!(fetch_company_hidden(&pool, company_a).await?, Some(false));
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn service_set_company_hidden_true_soft_hides_contacts_and_disables_email_sync(
    pool: PgPool,
) -> anyhow::Result<()> {
    // This compatibility release still disables email when archiving, and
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
    let access = crate::test_receipts::company::<EditAccessLevel>(company_id, team_id).await;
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
    repo.set_contact_hidden_for_viewer(&team_id, &alice, true, None)
        .await?;
    // Then hide the whole company (cascades `bob` to hidden too).
    repo.set_company_hidden_for_viewer(&team_id, &company_id, true, None)
        .await?;
    assert_eq!(fetch_contact_hidden(&pool, alice).await?, Some(true));
    assert_eq!(fetch_contact_hidden(&pool, bob).await?, Some(true));

    // Un-hide cascades EVERY contact back to visible, blowing away
    // alice's individual hide too.
    repo.set_company_hidden_for_viewer(&team_id, &company_id, false, None)
        .await?;

    assert_eq!(fetch_company_hidden(&pool, company_id).await?, Some(false));
    assert_eq!(fetch_contact_hidden(&pool, alice).await?, Some(false));
    assert_eq!(fetch_contact_hidden(&pool, bob).await?, Some(false));
    // Restoring also makes the company eligible for email again.
    assert_eq!(fetch_email_sync(&pool, company_id).await?, Some(true));
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn service_legacy_restore_enables_email_sync_and_schedules_consented_history(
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
    let access = crate::test_receipts::company::<EditAccessLevel>(company, team).await;
    sqlx::query!(
        "UPDATE crm_companies SET hidden = TRUE WHERE id = $1",
        company
    )
    .execute(&pool)
    .await?;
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
async fn legacy_restore_preserves_team_domain_blocks_without_scheduling_history(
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
    // This row predates archive-preserves-email behavior.
    sqlx::query!(
        "UPDATE crm_companies SET hidden = TRUE, email_sync = FALSE WHERE id = $1",
        company
    )
    .execute(&pool)
    .await?;
    repo.block_domain(&team, "blocked.example.com").await?;
    sqlx::query!(
        "DELETE FROM crm_email_backfill_outbox WHERE team_id = $1",
        team
    )
    .execute(&pool)
    .await?;

    repo.set_company_hidden_for_viewer(&team, &company, false, None)
        .await?;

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
    let blocks = repo.list_blocked_domains_for_viewer(&team, None).await?;
    assert_eq!(blocks.len(), 1);
    assert_eq!(blocks[0].domain, "blocked.example.com");
    repo.unblock_domain_for_viewer(&team, "blocked.example.com", None)
        .await?;
    repo.block_domain(&team, "child.blocked.example.com")
        .await?;
    repo.set_company_hidden_for_viewer(&team, &company, true, None)
        .await?;
    repo.set_company_hidden_for_viewer(&team, &company, false, None)
        .await?;
    assert_eq!(fetch_email_sync(&pool, company).await?, Some(false));
    repo.set_company_hidden_for_viewer(&team, &company, false, None)
        .await?;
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
    repo.set_company_hidden_for_viewer(&team, &company, true, None)
        .await?;
    repo.set_company_hidden_for_viewer(&team, &company, false, None)
        .await?;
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

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn restore_honors_future_archive_markers_without_domains(pool: PgPool) -> anyhow::Result<()> {
    let team = Uuid::now_v7();
    seed_team(&pool, team, "macro|user@example.com").await?;
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    for email_sync in [false, true] {
        for repeat_archive in [false, true] {
            let company = insert_company(&pool, team, email_sync, &[]).await?;
            // The follow-up writes this shape only after this binary is live.
            sqlx::query!(
                "UPDATE crm_companies SET hidden = TRUE, archive_preserves_email = TRUE WHERE id = $1",
                company
            )
            .execute(&pool)
            .await?;
            if repeat_archive {
                repo.set_company_hidden_for_viewer(&team, &company, true, None)
                    .await?;
                assert_eq!(fetch_email_sync(&pool, company).await?, Some(email_sync));
            }
            repo.set_company_hidden_for_viewer(&team, &company, false, None)
                .await?;
            assert_eq!(fetch_email_sync(&pool, company).await?, Some(email_sync));
            repo.set_company_hidden_for_viewer(&team, &company, false, None)
                .await?;
            assert_eq!(fetch_email_sync(&pool, company).await?, Some(email_sync));
        }
    }
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn restoring_migrated_archive_keeps_explicit_overlaps(pool: PgPool) -> anyhow::Result<()> {
    let team = Uuid::now_v7();
    seed_team(&pool, team, "macro|user@example.com").await?;
    let company = insert_company(
        &pool,
        team,
        false,
        &["derived.example.com", "explicit.example.com"],
    )
    .await?;
    sqlx::query!(
        "UPDATE crm_companies SET hidden = TRUE WHERE id = $1",
        company
    )
    .execute(&pool)
    .await?;
    sqlx::query!("INSERT INTO crm_blocked_domains (team_id, domain, archive_company_id) VALUES ($1, 'derived.example.com', $2), ($1, 'explicit.example.com', $2)", team, company).execute(&pool).await?;
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    // The compatibility endpoint must promote sourced rows just like settings.
    repo.block_domain(&team, "explicit.example.com").await?;
    repo.set_company_hidden_for_viewer(&team, &company, false, None)
        .await?;
    let domains = sqlx::query_scalar!(
        "SELECT domain FROM crm_blocked_domains WHERE team_id = $1",
        team
    )
    .fetch_all(&pool)
    .await?;
    assert_eq!(domains, ["explicit.example.com"]);
    assert_eq!(fetch_email_sync(&pool, company).await?, Some(false));
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn archive_and_restore_return_the_people_they_reach(pool: PgPool) -> anyhow::Result<()> {
    let team_id = Uuid::now_v7();
    let owner = "macro|owner@example.com";
    let other = "macro|other@example.com";
    seed_team(&pool, team_id, owner).await?;
    let other_macro_user = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, $2, $2, $2)",
        other_macro_user,
        other,
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        r#"INSERT INTO "User" (id, email, macro_user_id) VALUES ($1, $1, $2)"#,
        other,
        other_macro_user,
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        "INSERT INTO team_user (team_id, user_id, team_role) VALUES ($1, $2, 'member')",
        team_id,
        other,
    )
    .execute(&pool)
    .await?;
    let company_id = insert_company(&pool, team_id, true, &["example.com"]).await?;
    let link_id = insert_email_link(&pool, owner, "owner@example.com").await?;
    let team_person =
        insert_contact_with_source(&pool, company_id, "ann@example.com", link_id).await?;
    let archived_alone =
        insert_contact_with_source(&pool, company_id, "dee@example.com", link_id).await?;
    let own_private =
        insert_contact_with_source(&pool, company_id, "ben@example.com", link_id).await?;
    let others_private =
        insert_contact_with_source(&pool, company_id, "cy@example.com", link_id).await?;
    for (person, user) in [(own_private, owner), (others_private, other)] {
        sqlx::query!(
            "UPDATE crm_contacts SET visibility = 'private', user_id = $2 WHERE id = $1",
            person,
            user,
        )
        .execute(&pool)
        .await?;
    }
    sqlx::query!(
        "UPDATE crm_contacts SET hidden = TRUE WHERE id = $1",
        archived_alone
    )
    .execute(&pool)
    .await?;
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let private = |mut people: Vec<(Uuid, String)>| {
        people.sort();
        people
    };
    let mut both_private = vec![
        (own_private, owner.to_owned()),
        (others_private, other.to_owned()),
    ];
    both_private.sort();

    // The archive reaches only people it changes: not one archived on their
    // own, whom plain members never saw.
    let archived = repo
        .set_company_hidden_for_viewer(&team_id, &company_id, true, Some(owner))
        .await?;
    assert_eq!(archived.team, [team_person]);
    assert_eq!(private(archived.private), both_private);

    // A restore brings every Team person back, that one too.
    let restored = repo
        .set_company_hidden_for_viewer(&team_id, &company_id, false, Some(owner))
        .await?;
    let mut team = restored.team.clone();
    team.sort();
    let mut expected = vec![team_person, archived_alone];
    expected.sort();
    assert_eq!(team, expected);
    assert_eq!(private(restored.private), both_private);
    // Another member's private person keeps their own archive state.
    assert_eq!(
        fetch_contact_hidden(&pool, others_private).await?,
        Some(false)
    );
    Ok(())
}
