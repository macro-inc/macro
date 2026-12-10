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
    let rollout = crm_core::contact_phones::ContactPhonesRollout::default();
    rollout.set(true);
    let service = CrmServiceImpl::new(
        CompaniesRepositoryImpl::new(pool.clone()),
        NoOpCompanyMetadataResolver,
    )
    .with_phone_rollout(std::sync::Arc::new(rollout));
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
        repo.get_contact_detail_for_team_for_viewer(&team, &contact, false, None)
            .await?
            .unwrap()
            .contact
            .phones,
        saved.phones
    );
    assert_eq!(
        repo.get_contact_by_email_for_team(&team, "person@phones.example.com", false, None)
            .await?
            .unwrap()
            .phones,
        saved.phones
    );
    assert_eq!(
        repo.list_contacts_for_company_for_viewer(&team, &company, false, None)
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
    let sources = repo
        .contact_phones_for_viewer(&team, &contact, false, None)
        .await?
        .unwrap();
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
        repo.contact_phones_for_viewer(&team, &contact, false, None)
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
        repo.add_contact_phones_for_viewer(
            &team,
            &[(contact, phone.clone())],
            PhoneSource::Csv,
            false,
            None
        )
        .await?,
        1
    );
    let saved = repo
        .set_contact_phones_for_viewer(&team, &contact, &[phone.clone()], false, None)
        .await?
        .unwrap();
    assert_eq!(saved[0].source, PhoneSource::Csv);
    assert!(
        repo.set_contact_phones_for_viewer(&other, &contact, &[], true, None)
            .await?
            .is_none()
    );
    repo.set_company_hidden_for_viewer(&team, &company, true, None)
        .await?;
    assert!(
        repo.set_contact_phones_for_viewer(&team, &contact, &[], false, None)
            .await?
            .is_none()
    );
    assert!(
        repo.contact_phones_for_viewer(&team, &contact, false, None)
            .await?
            .is_none()
    );
    assert_eq!(
        repo.add_contact_phones_for_viewer(
            &team,
            &[(contact, PhoneNumber::parse("+12025550144").unwrap())],
            PhoneSource::Csv,
            false,
            None,
        )
        .await?,
        0
    );
    assert_eq!(
        repo.contact_phones_for_viewer(&team, &contact, true, None)
            .await?
            .unwrap()[0]
            .phone,
        phone
    );
    assert!(
        repo.set_contact_phones_for_viewer(&team, &contact, &[], true, None)
            .await?
            .unwrap()
            .is_empty()
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn editing_first_phone_keeps_caller_order_and_appends_follow(
    pool: PgPool,
) -> anyhow::Result<()> {
    use crm_core::contact_phones::{ContactPhonesRepository, PhoneSource};
    use phone_number::PhoneNumber;
    let team = Uuid::now_v7();
    seed_team(&pool, team, OWNER).await?;
    let company = insert_company(&pool, team, true, &["order.example.com"]).await?;
    let contact = insert_contact(&pool, company, "person@order.example.com").await?;
    let repo = CompaniesRepositoryImpl::new(pool.clone());

    let first_old = PhoneNumber::parse("+1 202 555 0143").unwrap();
    let second = PhoneNumber::parse("+1 202 555 0192").unwrap();
    let first_edited = PhoneNumber::parse("+1 202 555 0195").unwrap();
    let third = PhoneNumber::parse("+1 202 555 0177").unwrap();
    let appended = PhoneNumber::parse("+1 202 555 0101").unwrap();

    // Seed an initial manual number followed by a CSV-imported number.
    repo.set_contact_phones_for_viewer(&team, &contact, &[first_old], false, None)
        .await?;
    assert_eq!(
        repo.add_contact_phones_for_viewer(
            &team,
            &[(contact, second.clone())],
            PhoneSource::Csv,
            false,
            None
        )
        .await?,
        1
    );

    // Replacing the first number in place must keep it first (even though it
    // sorts after the second lexicographically) and preserve the kept CSV source.
    let edited = repo
        .set_contact_phones_for_viewer(
            &team,
            &contact,
            &[first_edited.clone(), second.clone()],
            false,
            None,
        )
        .await?
        .unwrap();
    assert_eq!(
        edited
            .iter()
            .map(|p| (p.phone.as_str(), p.source))
            .collect::<Vec<_>>(),
        vec![
            ("+12025550195", PhoneSource::Manual),
            ("+12025550192", PhoneSource::Csv),
        ]
    );
    assert_eq!(
        repo.get_contact_detail_for_team_for_viewer(&team, &contact, false, None)
            .await?
            .unwrap()
            .contact
            .phones,
        ["+12025550195", "+12025550192"]
    );
    assert_eq!(
        repo.get_contact_by_email_for_team(&team, "person@order.example.com", false, None)
            .await?
            .unwrap()
            .phones,
        ["+12025550195", "+12025550192"]
    );
    assert_eq!(
        repo.list_contacts_for_company_for_viewer(&team, &company, false, None)
            .await?[0]
            .phones,
        ["+12025550195", "+12025550192"]
    );

    // A replace of three numbers keeps the exact client order even when not
    // sorted lexicographically.
    let three = repo
        .set_contact_phones_for_viewer(
            &team,
            &contact,
            &[second.clone(), third.clone(), first_edited.clone()],
            false,
            None,
        )
        .await?
        .unwrap();
    assert_eq!(
        three.iter().map(|p| p.phone.as_str()).collect::<Vec<_>>(),
        vec!["+12025550192", "+12025550177", "+12025550195"]
    );

    // Appending immediately after a replace places the new number last, even
    // when it sorts lexicographically before existing numbers.
    assert_eq!(
        repo.add_contact_phones_for_viewer(
            &team,
            &[(contact, appended.clone())],
            PhoneSource::Csv,
            false,
            None,
        )
        .await?,
        1
    );
    let after_append = repo
        .contact_phones_for_viewer(&team, &contact, false, None)
        .await?
        .unwrap();
    assert_eq!(
        after_append
            .iter()
            .map(|p| p.phone.as_str())
            .collect::<Vec<_>>(),
        vec![
            "+12025550192",
            "+12025550177",
            "+12025550195",
            "+12025550101"
        ]
    );
    Ok(())
}

#[tokio::test]
async fn phone_rollout_uses_one_global_identity_and_fails_closed() {
    use crm_core::contact_phones::{
        CONTACT_PHONES_FLAG, CONTACT_PHONES_FLAGS_CONTEXT, ContactPhonesGate,
    };
    use feature_flags_core::{FlagSnapshot, FlagValue, ServiceContext, fake::FakeFeatureFlags};
    for (result, expected) in [
        (Ok(FlagSnapshot::default()), Some(false)),
        (Err("flag evaluation unavailable".into()), None),
        (
            Ok(FlagSnapshot::new([(
                CONTACT_PHONES_FLAG.into(),
                FlagValue::Boolean(false),
            )])),
            Some(false),
        ),
        (
            Ok(FlagSnapshot::new([(
                CONTACT_PHONES_FLAG.into(),
                FlagValue::Boolean(true),
            )])),
            Some(true),
        ),
    ] {
        let mut flags = FakeFeatureFlags::default();
        flags.set_service(ServiceContext::new(CONTACT_PHONES_FLAGS_CONTEXT), result);
        let answer = crate::phone_rollout::FlaggedContactPhones(flags)
            .enabled()
            .await;
        match expected {
            Some(expected) => assert!(matches!(answer, Ok(enabled) if enabled == expected)),
            None => assert!(matches!(
                answer,
                Err(CrmError::ContactPhonesAvailabilityUnknown)
            )),
        }
    }
}

#[tokio::test]
async fn phone_rollout_reads_a_failed_flag_again_before_refusing() {
    use crm_core::contact_phones::{
        CONTACT_PHONES_FLAG, CONTACT_PHONES_FLAGS_CONTEXT, ContactPhonesGate,
    };
    use feature_flags_core::{FlagSnapshot, FlagValue, ServiceContext, ServiceFeatureFlags};
    use std::collections::VecDeque;
    use std::sync::Mutex;

    /// Answers each read with the next answer; an `Err` is a failed read.
    struct Flags(Mutex<VecDeque<Result<bool, &'static str>>>);

    impl ServiceFeatureFlags for Flags {
        async fn load_service(
            &self,
            context: ServiceContext,
        ) -> Result<FlagSnapshot, rootcause::Report> {
            assert_eq!(context.distinct_id(), CONTACT_PHONES_FLAGS_CONTEXT);
            let answer = self
                .0
                .lock()
                .expect("answers lock")
                .pop_front()
                .expect("an answer for every read");
            match answer {
                Ok(enabled) => Ok(FlagSnapshot::new([(
                    CONTACT_PHONES_FLAG.into(),
                    FlagValue::Boolean(enabled),
                )])),
                Err(message) => Err(rootcause::report!("{message}")),
            }
        }
    }

    let timed_out = crate::phone_rollout::FlaggedContactPhones(Flags(Mutex::new(
        [Err("PostHog request timed out"), Ok(true)].into(),
    )));
    assert!(matches!(timed_out.enabled().await, Ok(true)));
    assert!(timed_out.0.0.lock().expect("answers lock").is_empty());

    let down = crate::phone_rollout::FlaggedContactPhones(Flags(Mutex::new(
        [
            Err("PostHog request timed out"),
            Err("PostHog request timed out"),
        ]
        .into(),
    )));
    assert!(matches!(
        down.enabled().await,
        Err(CrmError::ContactPhonesAvailabilityUnknown)
    ));
    assert!(down.0.0.lock().expect("answers lock").is_empty());

    let off =
        crate::phone_rollout::FlaggedContactPhones(Flags(Mutex::new([Ok(false), Ok(true)].into())));
    assert!(matches!(off.enabled().await, Ok(false)));
    assert_eq!(off.0.0.lock().expect("answers lock").len(), 1);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn csv_phone_imports_skip_other_members_private_contacts_and_private_parents(
    pool: PgPool,
) -> anyhow::Result<()> {
    use crm_core::contact_phones::{ContactPhonesRepository, PhoneNumber, PhoneSource};

    let team = Uuid::now_v7();
    let owner = "macro|owner@example.com";
    let teammate = "macro|teammate@example.com";
    seed_team(&pool, team, owner).await?;
    let repo = CompaniesRepositoryImpl::new(pool.clone());

    let team_company = insert_company(&pool, team, true, &["team.example.com"]).await?;
    let team_contact = insert_contact(&pool, team_company, "team-person@team.example.com").await?;

    let private_company = insert_company(&pool, team, true, &["private.example.com"]).await?;
    sqlx::query("UPDATE crm_companies SET visibility = 'private', user_id = $2 WHERE id = $1")
        .bind(private_company)
        .bind(owner)
        .execute(&pool)
        .await?;
    let private_child = insert_contact(&pool, private_company, "child@private.example.com").await?;

    let private_solo = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO crm_contacts (id, team_id, email, visibility, user_id, first_interaction, last_interaction) VALUES ($1, $2, 'solo@personal.example.com', 'private', $3, now(), now())",
    )
    .bind(private_solo)
    .bind(team)
    .bind(owner)
    .execute(&pool)
    .await?;

    let p1 = PhoneNumber::parse("+12025550111").unwrap();
    let p2 = PhoneNumber::parse("+12025550112").unwrap();
    let p3 = PhoneNumber::parse("+12025550113").unwrap();

    // Non-owner (even with admin include_hidden = true) and actorless team bot
    // cannot write phones to another member's private contacts or learn their
    // existence from the returned count.
    for viewer in [Some(teammate), None] {
        assert_eq!(
            repo.add_contact_phones_for_viewer(
                &team,
                &[(private_solo, p1.clone()), (private_child, p2.clone())],
                PhoneSource::Csv,
                true,
                viewer,
            )
            .await?,
            0
        );
    }
    assert_eq!(
        repo.add_contact_phones_for_viewer(
            &team,
            &[
                (private_solo, p1.clone()),
                (private_child, p2.clone()),
                (team_contact, p3.clone()),
            ],
            PhoneSource::Csv,
            true,
            Some(teammate),
        )
        .await?,
        1
    );
    for viewer in [Some(teammate), None] {
        assert!(
            repo.contact_phones_for_viewer(&team, &private_solo, true, viewer)
                .await?
                .is_none()
        );
        assert!(
            repo.contact_phones_for_viewer(&team, &private_child, true, viewer)
                .await?
                .is_none()
        );
    }
    assert!(
        repo.contact_phones_for_viewer(&team, &private_solo, true, Some(owner))
            .await?
            .unwrap()
            .is_empty()
    );
    assert!(
        repo.contact_phones_for_viewer(&team, &private_child, true, Some(owner))
            .await?
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        repo.contact_phones_for_viewer(&team, &team_contact, true, None)
            .await?
            .unwrap()
            .len(),
        1
    );

    // The private owner can still import phones onto their own private records.
    assert_eq!(
        repo.add_contact_phones_for_viewer(
            &team,
            &[(private_solo, p1), (private_child, p2)],
            PhoneSource::Csv,
            false,
            Some(owner),
        )
        .await?,
        2
    );
    assert_eq!(
        repo.contact_phones_for_viewer(&team, &private_solo, false, Some(owner))
            .await?
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        repo.contact_phones_for_viewer(&team, &private_child, false, Some(owner))
            .await?
            .unwrap()
            .len(),
        1
    );
    Ok(())
}
