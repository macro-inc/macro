use super::helpers::*;
use crate::domain::auth::CrmContactReceipt;
use crate::domain::companies_repo::CompaniesRepository;
use crate::domain::model::CrmError;
use crate::domain::service::{CrmService, CrmServiceImpl};
use crate::outbound::companies_repo::CompaniesRepositoryImpl;
use crate::outbound::no_op_resolver::NoOpCompanyMetadataResolver;
use entity_access::domain::models::ViewAccessLevel;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use sqlx::PgPool;
use uuid::Uuid;

const OWNER: &str = "macro|owner@example.com";
const PROFILE: &str = "https://www.linkedin.com/in/jane-doe";

async fn stored(pool: &PgPool, contact_id: Uuid) -> (Option<String>, bool) {
    sqlx::query_as("SELECT linkedin_url, manually_created FROM crm_contacts WHERE id = $1")
        .bind(contact_id)
        .fetch_one(pool)
        .await
        .unwrap()
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_linkedin_profile_is_set_read_back_and_cleared(pool: PgPool) -> anyhow::Result<()> {
    let team_id = Uuid::now_v7();
    seed_team(&pool, team_id, OWNER).await?;
    let company_id = insert_company(&pool, team_id, true, &["people.example.com"]).await?;
    let contact_id = insert_contact(&pool, company_id, "jane@people.example.com").await?;
    let repo = CompaniesRepositoryImpl::new(pool.clone());

    repo.set_contact_linkedin(&team_id, &contact_id, Some(PROFILE), false)
        .await?;
    assert_eq!(
        stored(&pool, contact_id).await,
        (Some(PROFILE.to_owned()), true),
        "an edited person is kept by email cleanup"
    );
    let read = repo
        .get_contact_for_team(&team_id, &contact_id, false)
        .await?
        .expect("the contact reads back");
    assert_eq!(read.linkedin_url.as_deref(), Some(PROFILE));
    let detail = repo
        .get_contact_detail_for_team(&team_id, &contact_id, false)
        .await?
        .expect("the detail reads back");
    assert_eq!(detail.contact.linkedin_url.as_deref(), Some(PROFILE));
    let by_email = repo
        .get_contact_by_email_for_team(&team_id, "jane@people.example.com", false)
        .await?
        .expect("the hover card read finds it");
    assert_eq!(by_email.linkedin_url.as_deref(), Some(PROFILE));

    repo.set_contact_linkedin(&team_id, &contact_id, None, false)
        .await?;
    assert_eq!(stored(&pool, contact_id).await.0, None);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn another_teams_or_an_unknown_person_is_not_found(pool: PgPool) -> anyhow::Result<()> {
    let team_a = Uuid::now_v7();
    let team_b = Uuid::now_v7();
    seed_team(&pool, team_a, OWNER).await?;
    seed_team(&pool, team_b, "macro|other@example.com").await?;
    let company_id = insert_company(&pool, team_a, true, &["people.example.com"]).await?;
    let contact_id = insert_contact(&pool, company_id, "jane@people.example.com").await?;
    let repo = CompaniesRepositoryImpl::new(pool.clone());

    for (team, contact) in [(team_b, contact_id), (team_a, Uuid::now_v7())] {
        let result = repo
            .set_contact_linkedin(&team, &contact, Some(PROFILE), true)
            .await;
        assert!(matches!(result, Err(CrmError::ContactNotFoundForTeam)));
    }
    assert_eq!(stored(&pool, contact_id).await, (None, false));
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn only_admins_reach_an_archived_person_or_one_under_an_archived_company(
    pool: PgPool,
) -> anyhow::Result<()> {
    let team_id = Uuid::now_v7();
    seed_team(&pool, team_id, OWNER).await?;
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let company_id = insert_company(&pool, team_id, true, &["people.example.com"]).await?;
    let archived = insert_contact(&pool, company_id, "jane@people.example.com").await?;
    repo.set_contact_hidden(&team_id, &archived, true).await?;
    let archived_company = insert_company(&pool, team_id, true, &["gone.example.com"]).await?;
    let under_archived = insert_contact(&pool, archived_company, "sam@gone.example.com").await?;
    repo.set_company_hidden(&team_id, &archived_company, true)
        .await?;

    for contact_id in [archived, under_archived] {
        let member = repo
            .set_contact_linkedin(&team_id, &contact_id, Some(PROFILE), false)
            .await;
        assert!(matches!(member, Err(CrmError::ContactNotFoundForTeam)));
        assert_eq!(stored(&pool, contact_id).await.0, None);

        repo.set_contact_linkedin(&team_id, &contact_id, Some(PROFILE), true)
            .await?;
        assert_eq!(stored(&pool, contact_id).await.0.as_deref(), Some(PROFILE));
    }
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn the_service_stores_a_pasted_link_in_one_form(pool: PgPool) -> anyhow::Result<()> {
    let team_id = Uuid::now_v7();
    seed_team(&pool, team_id, OWNER).await?;
    let company_id = insert_company(&pool, team_id, true, &["people.example.com"]).await?;
    let contact_id = insert_contact(&pool, company_id, "jane@people.example.com").await?;
    let service = CrmServiceImpl::new(
        CompaniesRepositoryImpl::new(pool.clone()),
        NoOpCompanyMetadataResolver,
    );
    let access = CrmContactReceipt::<ViewAccessLevel>::dangerously_internal(contact_id, team_id);

    let contact = service
        .set_contact_linkedin(&access, Some("uk.linkedin.com/in/jane-doe/?trk=nav"))
        .await?;
    assert_eq!(contact.linkedin_url.as_deref(), Some(PROFILE));
    assert_eq!(stored(&pool, contact_id).await.0.as_deref(), Some(PROFILE));

    let refused = service
        .set_contact_linkedin(&access, Some("https://www.linkedin.com/company/people"))
        .await;
    assert!(matches!(refused, Err(CrmError::InvalidRequest(_))));
    assert_eq!(stored(&pool, contact_id).await.0.as_deref(), Some(PROFILE));
    Ok(())
}
