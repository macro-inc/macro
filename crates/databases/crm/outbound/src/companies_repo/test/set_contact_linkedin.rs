use super::helpers::*;
use crate::companies_repo::CompaniesRepositoryImpl;
use crate::no_op_resolver::NoOpCompanyMetadataResolver;
use crm_core::companies_repo::{CompaniesRepository, CrmCompanyListSort};
use crm_core::contact_listing::{CrmContactListQuery, CrmContactListScope, CrmContactListing};
use crm_core::model::{CrmCompanyContactsQuery, CrmError};
use crm_core::service::{CrmService, CrmServiceImpl};
use entity_access_core::models::ViewAccessLevel;
use filter_ast::Expr;
use item_filters::ast::crm_contact::CrmContactLiteral;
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

    repo.set_contact_linkedin_for_viewer(&team_id, &contact_id, Some(PROFILE), false, None)
        .await?;
    assert_eq!(
        stored(&pool, contact_id).await,
        (Some(PROFILE.to_owned()), true),
        "an edited person is kept by email cleanup"
    );
    let read = repo
        .get_contact_for_team_for_viewer(&team_id, &contact_id, false, None)
        .await?
        .expect("the contact reads back");
    assert_eq!(read.linkedin_url.as_deref(), Some(PROFILE));
    let detail = repo
        .get_contact_detail_for_team_for_viewer(&team_id, &contact_id, false, None)
        .await?
        .expect("the detail reads back");
    assert_eq!(detail.contact.linkedin_url.as_deref(), Some(PROFILE));
    let by_email = repo
        .get_contact_by_email_for_team(&team_id, "jane@people.example.com", false, None)
        .await?
        .expect("the hover card read finds it");
    assert_eq!(by_email.linkedin_url.as_deref(), Some(PROFILE));

    repo.set_contact_linkedin_for_viewer(&team_id, &contact_id, None, false, None)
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
            .set_contact_linkedin_for_viewer(&team, &contact, Some(PROFILE), true, None)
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
    repo.set_contact_hidden_for_viewer(&team_id, &archived, true, None)
        .await?;
    let archived_company = insert_company(&pool, team_id, true, &["gone.example.com"]).await?;
    let under_archived = insert_contact(&pool, archived_company, "sam@gone.example.com").await?;
    repo.set_company_hidden_for_viewer(&team_id, &archived_company, true, None)
        .await?;

    for contact_id in [archived, under_archived] {
        let member = repo
            .set_contact_linkedin_for_viewer(&team_id, &contact_id, Some(PROFILE), false, None)
            .await;
        assert!(matches!(member, Err(CrmError::ContactNotFoundForTeam)));
        assert_eq!(stored(&pool, contact_id).await.0, None);

        repo.set_contact_linkedin_for_viewer(&team_id, &contact_id, Some(PROFILE), true, None)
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
    let access = crate::test_receipts::contact::<ViewAccessLevel>(contact_id, team_id).await;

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

async fn stored_role(pool: &PgPool, contact_id: Uuid) -> Option<String> {
    sqlx::query_scalar("SELECT role FROM crm_contacts WHERE id = $1")
        .bind(contact_id)
        .fetch_one(pool)
        .await
        .unwrap()
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_role_is_set_listed_searched_and_cleared(pool: PgPool) -> anyhow::Result<()> {
    let team_id = Uuid::now_v7();
    seed_team(&pool, team_id, OWNER).await?;
    let company_id = insert_company(&pool, team_id, true, &["people.example.com"]).await?;
    let jane = insert_contact(&pool, company_id, "jane@people.example.com").await?;
    let sam = insert_contact(&pool, company_id, "sam@people.example.com").await?;
    let repo = CompaniesRepositoryImpl::new(pool.clone());

    repo.set_contact_role_for_viewer(&team_id, &jane, Some("Owner"), false, None)
        .await?;
    assert!(
        stored(&pool, jane).await.1,
        "an edited person is kept by email cleanup"
    );
    let read = repo
        .get_contact_for_team_for_viewer(&team_id, &jane, false, None)
        .await?
        .expect("the contact reads back");
    assert_eq!(read.role.as_deref(), Some("Owner"));

    let search = |text: &str| CrmContactListQuery {
        filter: Expr::val(CrmContactLiteral::Search(text.to_owned())),
        sort: CrmCompanyListSort::UpdatedAt,
        cursor: None,
        ascending: false,
        limit: 100,
        listing: CrmContactListing::Page,
    };
    let scope = || CrmContactListScope::Team {
        team_id,
        include_hidden: false,
    };
    let people = repo
        .list_contacts_for_soup(scope(), OWNER, &search("OWN"))
        .await?;
    assert_eq!(
        people
            .iter()
            .map(|person| (person.contact.id, person.contact.role.as_deref()))
            .collect::<Vec<_>>(),
        [(jane, Some("Owner"))],
        "People search matches the role"
    );
    let team_list = repo
        .list_company_contacts_page_for_viewer(
            &team_id,
            &company_id,
            false,
            None,
            &CrmCompanyContactsQuery {
                archived: false,
                search: "owner".into(),
                cursor: None,
                limit: 10,
            },
        )
        .await?;
    assert_eq!(
        team_list
            .contacts
            .iter()
            .map(|contact| contact.id)
            .collect::<Vec<_>>(),
        [jane],
        "the company's Team search matches the role, and {sam} has none"
    );

    repo.set_contact_role_for_viewer(&team_id, &jane, None, false, None)
        .await?;
    assert_eq!(stored_role(&pool, jane).await, None);
    assert!(
        repo.list_contacts_for_soup(scope(), OWNER, &search("owner"))
            .await?
            .is_empty()
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_role_follows_the_linkedin_scope_and_archive_guard(pool: PgPool) -> anyhow::Result<()> {
    let team_id = Uuid::now_v7();
    let other_team = Uuid::now_v7();
    seed_team(&pool, team_id, OWNER).await?;
    seed_team(&pool, other_team, "macro|other@example.com").await?;
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let company_id = insert_company(&pool, team_id, true, &["people.example.com"]).await?;
    let archived = insert_contact(&pool, company_id, "jane@people.example.com").await?;
    repo.set_contact_hidden_for_viewer(&team_id, &archived, true, None)
        .await?;

    let elsewhere = repo
        .set_contact_role_for_viewer(&other_team, &archived, Some("Owner"), true, None)
        .await;
    assert!(matches!(elsewhere, Err(CrmError::ContactNotFoundForTeam)));
    let member = repo
        .set_contact_role_for_viewer(&team_id, &archived, Some("Owner"), false, None)
        .await;
    assert!(matches!(member, Err(CrmError::ContactNotFoundForTeam)));
    assert_eq!(stored_role(&pool, archived).await, None);

    repo.set_contact_role_for_viewer(&team_id, &archived, Some("Owner"), true, None)
        .await?;
    assert_eq!(stored_role(&pool, archived).await.as_deref(), Some("Owner"));
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn private_contacts_and_private_parent_contacts_refuse_role_edits_from_other_members(
    pool: PgPool,
) -> anyhow::Result<()> {
    let team_id = Uuid::now_v7();
    let admin = "macro|admin@example.com";
    seed_team(&pool, team_id, OWNER).await?;
    let admin_uid = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, $2, 'admin-role@example.com', $3)",
    )
    .bind(admin_uid)
    .bind(admin)
    .bind(format!("cus_{admin_uid}"))
    .execute(&pool)
    .await?;
    sqlx::query(r#"INSERT INTO "User" (id, email, macro_user_id) VALUES ($1, 'admin-role@example.com', $2)"#)
        .bind(admin)
        .bind(admin_uid)
        .execute(&pool)
        .await?;
    sqlx::query(
        "INSERT INTO team_user (team_id, user_id, team_role, crm_access) VALUES ($1, $2, 'admin', TRUE)",
    )
    .bind(team_id)
    .bind(admin)
    .execute(&pool)
    .await?;
    let repo = CompaniesRepositoryImpl::new(pool.clone());

    let private_company = insert_company(&pool, team_id, true, &["priv-role.example.com"]).await?;
    sqlx::query("UPDATE crm_companies SET visibility = 'private', user_id = $2 WHERE id = $1")
        .bind(private_company)
        .bind(OWNER)
        .execute(&pool)
        .await?;
    let inherited = insert_contact(&pool, private_company, "jane@priv-role.example.com").await?;

    let team_company = insert_company(&pool, team_id, true, &["team-role.example.com"]).await?;
    let private_contact = insert_contact(&pool, team_company, "sam@team-role.example.com").await?;
    sqlx::query("UPDATE crm_contacts SET visibility = 'private', user_id = $2 WHERE id = $1")
        .bind(private_contact)
        .bind(OWNER)
        .execute(&pool)
        .await?;

    for contact_id in [inherited, private_contact] {
        for caller in [Some(admin), None] {
            let err = repo
                .set_contact_role_for_viewer(&team_id, &contact_id, Some("Founder"), true, caller)
                .await;
            assert!(
                matches!(err, Err(CrmError::ContactNotFoundForTeam)),
                "caller {caller:?} must not set role on {contact_id}"
            );
        }
        assert_eq!(stored_role(&pool, contact_id).await, None);

        repo.set_contact_role_for_viewer(
            &team_id,
            &contact_id,
            Some("Founder"),
            false,
            Some(OWNER),
        )
        .await?;
        assert_eq!(
            stored_role(&pool, contact_id).await.as_deref(),
            Some("Founder")
        );
    }
    Ok(())
}
