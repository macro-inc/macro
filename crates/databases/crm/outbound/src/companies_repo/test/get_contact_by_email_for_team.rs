use super::helpers::*;
use crate::companies_repo::*;
use chrono::Utc;
use crm_core::companies_repo::*;
use crm_core::model::CrmError;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use sqlx::PgPool;
use uuid::Uuid;

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn email_lookup_requires_an_unambiguous_visible_contact(pool: PgPool) -> anyhow::Result<()> {
    let team_id = Uuid::now_v7();
    seed_team(&pool, team_id, "macro|owner@example.com").await?;
    enable_crm_for_team(&pool, team_id).await?;
    let first_company = insert_company(&pool, team_id, true, &["example.com"]).await?;
    let second_company = insert_company(&pool, team_id, true, &["other.com"]).await?;
    let repo = CompaniesRepositoryImpl::new(pool);
    let first = repo
        .create_contact_for_company(
            &team_id,
            &first_company,
            Some("jane@example.com"),
            "Jane",
            Utc::now(),
            false,
        )
        .await?;
    let second = repo
        .create_contact_for_company(
            &team_id,
            &second_company,
            Some("jane@example.com"),
            "Jane",
            Utc::now(),
            false,
        )
        .await?;

    assert!(matches!(
        repo.get_contact_by_email_for_team(&team_id, "Jane@Example.com", false, None).await,
        Err(CrmError::InvalidRequest(message)) if message.contains("Select a contact by ID")
    ));

    repo.set_contact_hidden_for_viewer(&team_id, &second.id, true, None)
        .await?;
    assert_eq!(
        repo.get_contact_by_email_for_team(&team_id, "jane@example.com", false, None)
            .await?
            .unwrap()
            .id,
        first.id
    );
    assert!(matches!(
        repo.get_contact_by_email_for_team(&team_id, "jane@example.com", true, None)
            .await,
        Err(CrmError::InvalidRequest(_))
    ));
    repo.set_contact_hidden_for_viewer(&team_id, &second.id, false, None)
        .await?;
    repo.set_company_hidden_for_viewer(&team_id, &second_company, true, None)
        .await?;
    assert_eq!(
        repo.get_contact_by_email_for_team(&team_id, "jane@example.com", false, None)
            .await?
            .unwrap()
            .id,
        first.id
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn get_contact_by_email_returns_team_contact_case_insensitively(
    pool: PgPool,
) -> anyhow::Result<()> {
    let team_id = Uuid::now_v7();
    let owner_id = "macro|owner@example.com";
    seed_team(&pool, team_id, owner_id).await?;
    let company_id = insert_company(&pool, team_id, true, &["example.com"]).await?;
    let link_id = insert_email_link(&pool, owner_id, "owner@macro.test").await?;
    let contact_id =
        insert_contact_with_source(&pool, company_id, "alice@example.com", link_id).await?;

    let repo = CompaniesRepositoryImpl::new(pool);
    let contact = repo
        .get_contact_by_email_for_team(&team_id, "Alice@Example.com", false, None)
        .await?
        .expect("contact should be returned");

    assert_eq!(contact.id, contact_id);
    assert_eq!(contact.company_id, Some(company_id));
    assert_eq!(contact.email.as_deref(), Some("alice@example.com"));
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn get_contact_by_email_does_not_leak_across_teams(pool: PgPool) -> anyhow::Result<()> {
    let team_a = Uuid::now_v7();
    let team_b = Uuid::now_v7();
    let owner_a = "macro|a@example.com";
    seed_team(&pool, team_a, owner_a).await?;
    seed_team(&pool, team_b, "macro|b@example.com").await?;
    let company_a = insert_company(&pool, team_a, true, &["example.com"]).await?;
    let link_a = insert_email_link(&pool, owner_a, "a@macro.test").await?;
    insert_contact_with_source(&pool, company_a, "alice@example.com", link_a).await?;

    let repo = CompaniesRepositoryImpl::new(pool);
    let result = repo
        .get_contact_by_email_for_team(&team_b, "alice@example.com", false, None)
        .await?;

    assert!(result.is_none());
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn get_contact_by_email_applies_hidden_contact_visibility(
    pool: PgPool,
) -> anyhow::Result<()> {
    let team_id = Uuid::now_v7();
    let owner_id = "macro|owner@example.com";
    seed_team(&pool, team_id, owner_id).await?;
    let company_id = insert_company(&pool, team_id, true, &["example.com"]).await?;
    let link_id = insert_email_link(&pool, owner_id, "owner@macro.test").await?;
    let contact_id =
        insert_contact_with_source(&pool, company_id, "alice@example.com", link_id).await?;
    sqlx::query(r#"UPDATE crm_contacts SET hidden = TRUE WHERE id = $1"#)
        .bind(contact_id)
        .execute(&pool)
        .await?;

    let repo = CompaniesRepositoryImpl::new(pool);
    assert!(
        repo.get_contact_by_email_for_team(&team_id, "alice@example.com", false, None)
            .await?
            .is_none()
    );

    let admin = repo
        .get_contact_by_email_for_team(&team_id, "alice@example.com", true, None)
        .await?
        .expect("admin should see hidden contact");
    assert_eq!(admin.id, contact_id);
    assert!(admin.hidden);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn get_contact_by_email_applies_hidden_company_visibility(
    pool: PgPool,
) -> anyhow::Result<()> {
    let team_id = Uuid::now_v7();
    let owner_id = "macro|owner@example.com";
    seed_team(&pool, team_id, owner_id).await?;
    let company_id = insert_company(&pool, team_id, true, &["example.com"]).await?;
    let link_id = insert_email_link(&pool, owner_id, "owner@macro.test").await?;
    let contact_id =
        insert_contact_with_source(&pool, company_id, "alice@example.com", link_id).await?;
    sqlx::query(r#"UPDATE crm_companies SET hidden = TRUE WHERE id = $1"#)
        .bind(company_id)
        .execute(&pool)
        .await?;

    let repo = CompaniesRepositoryImpl::new(pool);
    assert!(
        repo.get_contact_by_email_for_team(&team_id, "alice@example.com", false, None)
            .await?
            .is_none()
    );

    let admin = repo
        .get_contact_by_email_for_team(&team_id, "alice@example.com", true, None)
        .await?
        .expect("admin should reach contact under hidden company");
    assert_eq!(admin.id, contact_id);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn private_email_matches_are_filtered_before_ambiguity(pool: PgPool) -> anyhow::Result<()> {
    let team = Uuid::now_v7();
    let owner = "macro|private-owner@example.com";
    seed_team(&pool, team, owner).await?;
    enable_crm_for_team(&pool, team).await?;
    let company = insert_company(&pool, team, true, &["private.example.com"]).await?;
    let other_company = insert_company(&pool, team, true, &["team.example.com"]).await?;
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let private = repo
        .create_contact_for_company(
            &team,
            &company,
            Some("person@example.com"),
            "[dev-verify] private",
            Utc::now(),
            false,
        )
        .await?;
    let visible = repo
        .create_contact_for_company(
            &team,
            &other_company,
            Some("person@example.com"),
            "[dev-verify] team",
            Utc::now(),
            false,
        )
        .await?;
    sqlx::query!(
        "INSERT INTO crm_contact_emails(contact_id,email) VALUES ($1,'alias@example.com')",
        private.id
    )
    .execute(&pool)
    .await?;
    for inherited in [false, true] {
        sqlx::query!(
            "UPDATE crm_contacts SET visibility=$2,user_id=$3 WHERE id=$1",
            private.id,
            if inherited { "team" } else { "private" },
            owner
        )
        .execute(&pool)
        .await?;
        sqlx::query!(
            "UPDATE crm_companies SET visibility=$2,user_id=$3 WHERE id=$1",
            company,
            if inherited { "private" } else { "team" },
            owner
        )
        .execute(&pool)
        .await?;
        for (actor, include_hidden) in [
            (Some("macro|member@example.com"), false),
            (Some("macro|admin@example.com"), true),
            (Some("macro|team-owner@example.com"), true),
            (None, true),
        ] {
            assert!(
                repo.get_contact_by_email_for_team(
                    &team,
                    "alias@example.com",
                    include_hidden,
                    actor
                )
                .await?
                .is_none()
            );
            assert_eq!(
                repo.get_contact_by_email_for_team(
                    &team,
                    "person@example.com",
                    include_hidden,
                    actor
                )
                .await?
                .unwrap()
                .id,
                visible.id
            );
        }
        assert_eq!(
            repo.get_contact_by_email_for_team(&team, "alias@example.com", false, Some(owner))
                .await?
                .unwrap()
                .id,
            private.id
        );
        assert!(matches!(
            repo.get_contact_by_email_for_team(&team, "person@example.com", true, Some(owner))
                .await,
            Err(CrmError::InvalidRequest(_))
        ));
    }
    Ok(())
}
