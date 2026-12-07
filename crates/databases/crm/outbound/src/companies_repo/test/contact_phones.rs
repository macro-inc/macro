use super::helpers::*;
use crate::companies_repo::CompaniesRepositoryImpl;
use crate::no_op_resolver::NoOpCompanyMetadataResolver;
use crm_core::companies_repo::CompaniesRepository;
use crm_core::model::CrmError;
use crm_core::service::{CrmService, CrmServiceImpl};
use entity_access_core::models::ViewAccessLevel;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use sqlx::PgPool;
use uuid::Uuid;

const OWNER: &str = "macro|owner@example.com";

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn phones_are_normalized_replaced_cleared_and_read_on_every_contact_surface(
    pool: PgPool,
) -> anyhow::Result<()> {
    use crm_core::contact_phones::ContactPhonesRepository;
    let team = Uuid::now_v7();
    seed_team(&pool, team, OWNER).await?;
    let company = insert_company(&pool, team, true, &["phones.example.com"]).await?;
    let contact = insert_contact(&pool, company, "person@phones.example.com").await?;
    let service = CrmServiceImpl::new(
        CompaniesRepositoryImpl::new(pool.clone()),
        NoOpCompanyMetadataResolver,
    );
    let access = crate::test_receipts::contact::<ViewAccessLevel>(contact, team).await;
    let saved = service
        .set_contact_phones(
            &access,
            &[
                "+1 (202) 555-0143".into(),
                "001 202 555 0143".into(),
                "+1 202 555 0144".into(),
            ],
        )
        .await?;
    assert_eq!(saved.phones, ["+12025550143", "+12025550144"]);
    let refused = service
        .set_contact_phones(&access, &["202 555 0143 ext 2".into()])
        .await;
    assert!(matches!(refused, Err(CrmError::InvalidRequest(_))));
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    assert_eq!(
        repo.get_contact_detail_for_team(&team, &contact, false)
            .await?
            .unwrap()
            .contact
            .phones,
        saved.phones
    );
    assert_eq!(
        repo.get_contact_by_email_for_team(&team, "person@phones.example.com", false)
            .await?
            .unwrap()
            .phones,
        saved.phones
    );
    assert_eq!(
        repo.list_contacts_for_company(&team, &company, false)
            .await?[0]
            .phones,
        saved.phones
    );
    assert_eq!(
        service
            .set_contact_phones(&access, &["+12025550145".into()])
            .await?
            .phones,
        ["+12025550145"]
    );
    let appended = service
        .append_contact_phones(&access, &["+12025550145".into(), "+12025550146".into()])
        .await?;
    assert_eq!(appended.phones, ["+12025550145", "+12025550146"]);
    let sources = repo.contact_phones(&team, &contact, false).await?.unwrap();
    assert_eq!(
        sources[0].source,
        crm_core::contact_phones::PhoneSource::Manual
    );
    assert_eq!(
        sources[1].source,
        crm_core::contact_phones::PhoneSource::Csv
    );
    assert!(
        service
            .append_contact_phones(&access, &["2025550143".into()])
            .await
            .is_err()
    );
    assert!(
        service
            .set_contact_phones(&access, &[])
            .await?
            .phones
            .is_empty()
    );
    assert!(
        repo.contact_phones(&team, &contact, false)
            .await?
            .unwrap()
            .is_empty()
    );
    let kept = sqlx::query_scalar!(
        "SELECT manually_created FROM crm_contacts WHERE id = $1",
        contact
    )
    .fetch_one(&pool)
    .await?;
    assert!(kept);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn phone_writes_refuse_other_teams_and_hidden_people_and_keep_import_sources(
    pool: PgPool,
) -> anyhow::Result<()> {
    use crm_core::contact_phones::{ContactPhonesRepository, PhoneSource};
    use phone_number::PhoneNumber;
    let team = Uuid::now_v7();
    let other = Uuid::now_v7();
    seed_team(&pool, team, OWNER).await?;
    seed_team(&pool, other, "macro|other@example.com").await?;
    let company = insert_company(&pool, team, true, &["phones.example.com"]).await?;
    let contact = insert_contact(&pool, company, "person@phones.example.com").await?;
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let phone = PhoneNumber::parse("+1 202 555 0143").unwrap();
    assert_eq!(
        repo.add_contact_phones(&team, &[(contact, phone.clone())], PhoneSource::Csv, false)
            .await?,
        1
    );
    let saved = repo
        .set_contact_phones(&team, &contact, &[phone.clone()], false)
        .await?
        .unwrap();
    assert_eq!(saved[0].source, PhoneSource::Csv);
    assert!(
        repo.set_contact_phones(&other, &contact, &[], true)
            .await?
            .is_none()
    );
    repo.set_company_hidden(&team, &company, true).await?;
    assert!(
        repo.set_contact_phones(&team, &contact, &[], false)
            .await?
            .is_none()
    );
    assert!(repo.contact_phones(&team, &contact, false).await?.is_none());
    assert_eq!(
        repo.add_contact_phones(
            &team,
            &[(contact, PhoneNumber::parse("+12025550144").unwrap())],
            PhoneSource::Csv,
            false
        )
        .await?,
        0
    );
    assert_eq!(
        repo.contact_phones(&team, &contact, true).await?.unwrap()[0].phone,
        phone
    );
    assert!(
        repo.set_contact_phones(&team, &contact, &[], true)
            .await?
            .unwrap()
            .is_empty()
    );
    Ok(())
}
