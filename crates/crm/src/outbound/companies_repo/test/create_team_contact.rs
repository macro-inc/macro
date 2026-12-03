//! A contact created without naming a company is filed by its email domain,
//! the way email sync files one.

use super::helpers::*;
use crate::domain::auth::CrmTeamReceipt;
use crate::domain::companies_repo::CompaniesRepository;
use crate::domain::model::CrmError;
use crate::domain::service::{CrmService, CrmServiceImpl};
use crate::outbound::companies_repo::CompaniesRepositoryImpl;
use crate::outbound::no_op_resolver::NoOpCompanyMetadataResolver;
use entity_access::domain::models::MemberTeamRole;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use sqlx::PgPool;
use uuid::Uuid;

fn service(pool: &PgPool) -> CrmServiceImpl<CompaniesRepositoryImpl, NoOpCompanyMetadataResolver> {
    CrmServiceImpl::new(
        CompaniesRepositoryImpl::new(pool.clone()),
        NoOpCompanyMetadataResolver,
    )
}

async fn team(pool: &PgPool) -> anyhow::Result<(Uuid, CrmTeamReceipt<MemberTeamRole>)> {
    let team_id = Uuid::now_v7();
    seed_team(pool, team_id, "macro|owner@example.com").await?;
    enable_crm_for_team(pool, team_id).await?;
    Ok((team_id, CrmTeamReceipt::dangerously_internal(team_id)))
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn team_contact_replays_with_or_without_a_filed_company(pool: PgPool) -> anyhow::Result<()> {
    let (team_id, _) = team(&pool).await?;
    let owner = macro_user_id::user_id::MacroUserIdStr::parse_from_str("macro|owner@example.com")?;
    sqlx::query("INSERT INTO team_user (team_id, user_id, team_role) VALUES ($1, $2, 'owner')")
        .bind(team_id)
        .bind(owner.as_ref())
        .execute(&pool)
        .await?;
    let receipt = CrmTeamReceipt::from_team_receipt(
        entity_access::domain::models::EntityAccessReceipt::try_new_authenticated_user(
            owner.clone(),
            entity_access::domain::models::Entity {
                entity_id: team_id.to_string(),
                entity_type: entity_access::domain::models::EntityType::Team,
            },
            entity_access::domain::models::EntityPermission::TeamRole {
                role: entity_access::domain::models::TeamRole::Owner,
            },
        )?,
    )?;
    let crm = service(&pool);
    for email in [None, Some("jane@example.com")] {
        let id = Uuid::now_v7();
        let (first, replay) = tokio::try_join!(
            crm.create_team_contact_with_request_id(&receipt, "Jane", email, Some(id)),
            crm.create_team_contact_with_request_id(&receipt, "Jane", email, Some(id)),
        )?;
        assert_eq!(first.id, replay.id);
        assert_ne!(first.id, id);
        assert_eq!(first.company_id, replay.company_id);
        assert_eq!(first.company_id.is_some(), email.is_some());
        let events: Vec<(String, String, String)> = sqlx::query_as(
            "SELECT actor_id, subject_id, action FROM activity_events WHERE entity_type = 'crm_contact' AND entity_id = $1",
        ).bind(first.id.to_string()).fetch_all(&pool).await?;
        assert_eq!(
            events,
            vec![(owner.to_string(), owner.to_string(), "created".to_owned())]
        );
    }
    assert_eq!(
        count_companies_for_domain(&pool, team_id, "example.com").await?,
        1
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn company_address_joins_the_existing_company_for_its_domain(
    pool: PgPool,
) -> anyhow::Result<()> {
    let (team_id, receipt) = team(&pool).await?;
    let company_id = insert_company(&pool, team_id, true, &["Example.com"]).await?;

    let contact = service(&pool)
        .create_team_contact(&receipt, "Jane", Some("Jane@example.com"))
        .await?;

    assert_eq!(contact.company_id, Some(company_id));
    assert_eq!(contact.email.as_deref(), Some("jane@example.com"));
    assert_eq!(contact.company_domain_emails, ["jane@example.com"]);
    assert!(!contact.hidden);
    assert_eq!(
        count_companies_for_domain(&pool, team_id, "example.com").await?,
        1
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn company_address_creates_the_company_sync_would_create(pool: PgPool) -> anyhow::Result<()> {
    let (team_id, receipt) = team(&pool).await?;

    let contact = service(&pool)
        .create_team_contact(&receipt, "Jane", Some("jane@example.com"))
        .await?;

    let company_id = fetch_company_for_domain(&pool, team_id, "example.com")
        .await?
        .expect("company created for the domain");
    assert_eq!(contact.company_id, Some(company_id));
    let (custom_name, manually_created, hidden): (Option<String>, bool, bool) = sqlx::query_as(
        "SELECT custom_name, manually_created, hidden FROM crm_companies WHERE id = $1",
    )
    .bind(company_id)
    .fetch_one(&pool)
    .await?;
    assert_eq!(
        (custom_name, manually_created, hidden),
        (None, false, false)
    );
    // The directory entry waits for the enrichment worker to name it.
    let pending: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM crm_domain_directory WHERE domain = 'example.com' AND enriched_at IS NULL",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(pending, 1);

    // A second contact at the domain joins the same company.
    let second = service(&pool)
        .create_team_contact(&receipt, "Joe", Some("joe@example.com"))
        .await?;
    assert_eq!(second.company_id, Some(company_id));
    assert_eq!(
        count_companies_for_domain(&pool, team_id, "example.com").await?,
        1
    );

    // Creating by hand reads no mail: no mailbox is recorded as a source.
    let sources: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM crm_contact_sources WHERE contact_id = ANY($1)")
            .bind([contact.id, second.id])
            .fetch_one(&pool)
            .await?;
    assert_eq!(sources, 0);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn personal_generic_and_missing_addresses_stay_without_a_company(
    pool: PgPool,
) -> anyhow::Result<()> {
    let (team_id, receipt) = team(&pool).await?;

    for (name, email) in [
        ("Personal", Some(concat!("jane@", "gmail.com"))),
        ("Vendor", Some(concat!("jane@", "github.com"))),
        ("Nameless", None),
    ] {
        let contact = service(&pool)
            .create_team_contact(&receipt, name, email)
            .await?;
        assert_eq!(contact.company_id, None, "{name}");
    }

    let companies: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM crm_companies WHERE team_id = $1")
            .bind(team_id)
            .fetch_one(&pool)
            .await?;
    assert_eq!(companies, 0);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn blocked_domain_creates_no_company_and_joins_none(pool: PgPool) -> anyhow::Result<()> {
    let (team_id, receipt) = team(&pool).await?;
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let tracked = insert_company(&pool, team_id, true, &["tracked.example.com"]).await?;
    repo.block_domain(&team_id, "tracked.example.com").await?;
    repo.block_domain(&team_id, "untracked.example.com").await?;

    for email in ["jane@tracked.example.com", "jane@untracked.example.com"] {
        let contact = service(&pool)
            .create_team_contact(&receipt, "Jane", Some(email))
            .await?;
        assert_eq!(contact.company_id, None, "{email}");
    }

    assert_eq!(count_contacts(&pool, tracked).await?, 0);
    assert_eq!(
        fetch_company_for_domain(&pool, team_id, "untracked.example.com").await?,
        None
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn hidden_company_takes_no_new_contact(pool: PgPool) -> anyhow::Result<()> {
    let (team_id, receipt) = team(&pool).await?;
    let company_id = insert_company(&pool, team_id, true, &["example.com"]).await?;
    sqlx::query("UPDATE crm_companies SET hidden = TRUE WHERE id = $1")
        .bind(company_id)
        .execute(&pool)
        .await?;

    let contact = service(&pool)
        .create_team_contact(&receipt, "Jane", Some("jane@example.com"))
        .await?;

    assert_eq!(contact.company_id, None);
    assert!(!contact.hidden);
    assert_eq!(count_contacts(&pool, company_id).await?, 0);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_address_the_team_already_has_is_a_conflict(pool: PgPool) -> anyhow::Result<()> {
    let (team_id, receipt) = team(&pool).await?;
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let company_id = insert_company(&pool, team_id, true, &["example.com"]).await?;
    insert_contact(&pool, company_id, "filed@example.com").await?;
    repo.create_contact_for_team(
        &team_id,
        Some("unfiled@example.com"),
        "Unfiled",
        chrono::Utc::now(),
    )
    .await?;

    for email in ["filed@example.com", "Unfiled@example.com"] {
        let error = service(&pool)
            .create_team_contact(&receipt, "Again", Some(email))
            .await
            .unwrap_err();
        assert!(
            matches!(error, CrmError::ContactAlreadyExistsForCompany),
            "{email}: {error:?}"
        );
    }

    let contacts: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM crm_contacts WHERE team_id = $1")
        .bind(team_id)
        .fetch_one(&pool)
        .await?;
    assert_eq!(contacts, 2);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn creation_activity_uses_the_supplied_context_time(pool: PgPool) -> anyhow::Result<()> {
    let (team_id, _) = team(&pool).await?;
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let at =
        chrono::DateTime::parse_from_rfc3339("2026-01-01T12:00:00Z")?.with_timezone(&chrono::Utc);
    let context = || crate::domain::companies_repo::CrmCreationContext {
        now: at,
        id: None,
        attribution: activity::Attribution::direct(activity::Actor::new_from_bot(
            bot_id::MACRO_SYSTEM_BOT_ID,
        )),
        import: None,
    };
    repo.create_contact_for_team_with_id(&team_id, None, "Unfiled", context())
        .await?;
    repo.create_contact_for_email_domain_with_id(
        &team_id,
        "person@clock.example.com",
        "Filed",
        context(),
    )
    .await?;
    let times: Vec<chrono::DateTime<chrono::Utc>> =
        sqlx::query_scalar("SELECT occurred_at FROM activity_events WHERE action = 'created'")
            .fetch_all(&pool)
            .await?;
    assert_eq!(times.len(), 3);
    assert!(times.iter().all(|time| *time == at));
    Ok(())
}
