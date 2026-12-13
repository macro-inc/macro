//! Adding a company or person kept to their creator: stored private in the
//! create's own transaction, with a person's role, profile and numbers, while
//! a person at a private company follows it.

use chrono::Utc;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use sqlx::PgPool;
use uuid::Uuid;

use crate::companies_repo::CompaniesRepositoryImpl;
use crm_core::companies_repo::{
    CompaniesRepository, ContactCompanyTarget, ManualCreateOptions, NewContactFields,
};
use crm_core::contact_phones::parse_contact_phones;
use crm_core::model::CrmError;

const TEAM: Uuid = Uuid::from_u128(0x7e000000_0000_0000_0000_000000000001);
const SAM: &str = "macro|sam@removal.example";
const KIM: &str = "macro|kim@removal.example";
const HAND_MADE: Uuid = Uuid::from_u128(0xc0000000_0000_0000_0000_0000000000aa);

async fn stored(pool: &PgPool, id: Uuid) -> (String, Option<String>) {
    sqlx::query_as(
        "SELECT visibility, user_id FROM crm_companies WHERE id = $1
         UNION ALL SELECT visibility, user_id FROM crm_contacts WHERE id = $1",
    )
    .bind(id)
    .fetch_one(pool)
    .await
    .unwrap()
}

fn sams(id: Uuid, private: bool) -> ManualCreateOptions<'static> {
    ManualCreateOptions {
        id: Some(id),
        actor: Some(SAM),
        recheck_member_access: true,
        private,
        ..Default::default()
    }
}

async fn sees_company(repo: &CompaniesRepositoryImpl, id: Uuid, actor: &str) -> bool {
    repo.get_company_for_team_for_viewer(&TEAM, &id, false, false, Some(actor))
        .await
        .unwrap()
        .is_some()
}

async fn sees_contact(repo: &CompaniesRepositoryImpl, id: Uuid, actor: &str) -> bool {
    repo.get_contact_for_team_for_viewer(&TEAM, &id, false, Some(actor))
        .await
        .unwrap()
        .is_some()
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/mailbox_removal.sql")
)]
async fn a_company_created_private_is_its_creators_alone_and_replays_as_it_is(pool: PgPool) {
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let (private, team) = (Uuid::now_v7(), Uuid::now_v7());
    for (id, keep, domain) in [
        (private, true, "hush.example"),
        (team, false, "open.example"),
    ] {
        repo.create_company_for_team_with_id(
            &TEAM,
            Some(domain),
            "New",
            Utc::now(),
            sams(id, keep),
        )
        .await
        .unwrap();
    }

    assert_eq!(
        stored(&pool, private).await,
        ("private".into(), Some(SAM.into()))
    );
    assert!(sees_company(&repo, private, SAM).await);
    assert!(!sees_company(&repo, private, KIM).await);
    assert_eq!(stored(&pool, team).await, ("team".into(), None));
    assert!(sees_company(&repo, team, KIM).await);

    // A retry of the same request returns the record as it was made.
    let replay = repo
        .create_company_for_team_with_id(
            &TEAM,
            Some("hush.example"),
            "New",
            Utc::now(),
            sams(private, false),
        )
        .await
        .unwrap();
    assert_eq!(replay.company.id, private);
    assert_eq!(
        stored(&pool, private).await,
        ("private".into(), Some(SAM.into()))
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/mailbox_removal.sql")
)]
async fn a_person_created_private_keeps_their_role_profile_and_numbers(pool: PgPool) {
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let fields = NewContactFields {
        role: Some("Head of Sales".into()),
        linkedin_url: Some("https://www.linkedin.com/in/jane-roe".into()),
        phones: parse_contact_phones(&["+12025550143".into(), "+12025550144".into()], &[]).unwrap(),
    };
    let (at_company, alone) = (Uuid::now_v7(), Uuid::now_v7());
    let contact = repo
        .create_contact_for_company_with_id(
            ContactCompanyTarget {
                team_id: TEAM,
                company_id: HAND_MADE,
                include_hidden: false,
            },
            Some("jane@handmade.example"),
            "Jane Roe",
            Utc::now(),
            ManualCreateOptions {
                contact: fields.clone(),
                ..sams(at_company, true)
            },
        )
        .await
        .unwrap();
    assert_eq!(contact.role.as_deref(), Some("Head of Sales"));
    assert_eq!(
        contact.linkedin_url.as_deref(),
        Some("https://www.linkedin.com/in/jane-roe")
    );
    repo.create_contact_for_team_with_id(
        &TEAM,
        None,
        "Lee Poe",
        Utc::now(),
        ManualCreateOptions {
            contact: fields,
            ..sams(alone, true)
        },
    )
    .await
    .unwrap();

    for id in [at_company, alone] {
        assert_eq!(
            stored(&pool, id).await,
            ("private".into(), Some(SAM.into()))
        );
        assert!(sees_contact(&repo, id, SAM).await);
        assert!(!sees_contact(&repo, id, KIM).await);
        let phones: Vec<(String, String)> = sqlx::query_as(
            "SELECT phone, source FROM crm_contact_phones WHERE contact_id = $1
             ORDER BY created_at, phone",
        )
        .bind(id)
        .fetch_all(&pool)
        .await
        .unwrap();
        assert_eq!(
            phones,
            [
                ("+12025550143".into(), "manual".into()),
                ("+12025550144".into(), "manual".into()),
            ]
        );
    }
    assert!(sees_company(&repo, HAND_MADE, KIM).await);
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/mailbox_removal.sql")
)]
async fn a_person_at_a_private_company_follows_it(pool: PgPool) {
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let company = Uuid::now_v7();
    repo.create_company_for_team_with_id(&TEAM, None, "Hush", Utc::now(), sams(company, true))
        .await
        .unwrap();
    for keep in [true, false] {
        let person = Uuid::now_v7();
        repo.create_contact_for_company_with_id(
            ContactCompanyTarget {
                team_id: TEAM,
                company_id: company,
                include_hidden: false,
            },
            None,
            "Jane Roe",
            Utc::now(),
            sams(person, keep),
        )
        .await
        .unwrap();
        assert_eq!(stored(&pool, person).await, ("team".into(), None));
        assert!(sees_contact(&repo, person, SAM).await);
        assert!(!sees_contact(&repo, person, KIM).await);
    }
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/mailbox_removal.sql")
)]
async fn a_creator_without_crm_access_makes_nothing_private(pool: PgPool) {
    sqlx::query("UPDATE team_user SET crm_access = FALSE WHERE user_id = $1")
        .bind(SAM)
        .execute(&pool)
        .await
        .unwrap();
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let id = Uuid::now_v7();
    let refused = repo
        .create_company_for_team_with_id(&TEAM, None, "Hush", Utc::now(), sams(id, true))
        .await;
    assert!(
        matches!(refused, Err(CrmError::AccessDenied)),
        "{refused:?}"
    );
    let made: i64 = sqlx::query_scalar("SELECT count(*) FROM crm_companies WHERE id = $1")
        .bind(id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(made, 0);
}

async fn companies_with_domain(pool: &PgPool, domain: &str) -> i64 {
    sqlx::query_scalar(
        "SELECT count(*) FROM crm_companies c JOIN crm_domains d ON d.company_id = c.id
         WHERE c.team_id = $1 AND LOWER(d.domain) = $2",
    )
    .bind(TEAM)
    .bind(domain)
    .fetch_one(pool)
    .await
    .unwrap()
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/mailbox_removal.sql")
)]
async fn a_private_person_filed_by_address_never_shows_teammates_a_new_company(pool: PgPool) {
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let alone = Uuid::now_v7();
    let person = repo
        .create_contact_for_email_domain_with_id(
            &TEAM,
            "jane@newco.example",
            "Jane Roe",
            Utc::now(),
            sams(alone, true),
        )
        .await
        .unwrap();
    assert_eq!(person.company_id, None);
    assert_eq!(companies_with_domain(&pool, "newco.example").await, 0);
    assert_eq!(
        stored(&pool, alone).await,
        ("private".into(), Some(SAM.into()))
    );
    assert!(!sees_contact(&repo, alone, KIM).await);

    // A Team person at a new domain still brings its company, as before.
    let shared = repo
        .create_contact_for_email_domain_with_id(
            &TEAM,
            "ann@fresh.example",
            "Ann Poe",
            Utc::now(),
            sams(Uuid::now_v7(), false),
        )
        .await
        .unwrap();
    assert!(shared.company_id.is_some());
    assert_eq!(companies_with_domain(&pool, "fresh.example").await, 1);
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/mailbox_removal.sql")
)]
async fn a_private_person_joins_only_their_creators_own_private_company(pool: PgPool) {
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let company = Uuid::now_v7();
    repo.create_company_for_team_with_id(
        &TEAM,
        Some("hush.example"),
        "Hush",
        Utc::now(),
        sams(company, true),
    )
    .await
    .unwrap();

    let person = Uuid::now_v7();
    let filed = repo
        .create_contact_for_email_domain_with_id(
            &TEAM,
            "lee@hush.example",
            "Lee Poe",
            Utc::now(),
            sams(person, true),
        )
        .await
        .unwrap();
    assert_eq!(filed.company_id, Some(company));
    assert!(sees_contact(&repo, person, SAM).await);
    assert!(!sees_contact(&repo, person, KIM).await);

    let refused = repo
        .create_contact_for_email_domain_with_id(
            &TEAM,
            "max@hush.example",
            "Max Poe",
            Utc::now(),
            ManualCreateOptions {
                actor: Some(KIM),
                ..sams(Uuid::now_v7(), true)
            },
        )
        .await;
    assert!(
        matches!(refused, Err(CrmError::CompanyDomainTaken(_))),
        "{refused:?}"
    );
    assert_eq!(companies_with_domain(&pool, "hush.example").await, 1);
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/mailbox_removal.sql")
)]
async fn a_private_create_is_refused_while_a_reader_holds_the_teams_email_privacy(pool: PgPool) {
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let mut reader = pool.begin().await.unwrap();
    CompaniesRepositoryImpl::lock_email_privacy(&mut reader, TEAM, false)
        .await
        .unwrap();

    repo.create_company_for_team_with_id(
        &TEAM,
        None,
        "Open",
        Utc::now(),
        sams(Uuid::now_v7(), false),
    )
    .await
    .unwrap();

    // The create gives up after its 5 s lock timeout rather than store a
    // private record while a reader decides what the team may see.
    let private = Uuid::now_v7();
    let waited = repo
        .create_company_for_team_with_id(&TEAM, None, "Hush", Utc::now(), sams(private, true))
        .await;
    assert!(matches!(waited, Err(CrmError::Contended)), "{waited:?}");

    reader.rollback().await.unwrap();
    repo.create_company_for_team_with_id(&TEAM, None, "Hush", Utc::now(), sams(private, true))
        .await
        .unwrap();
    assert_eq!(
        stored(&pool, private).await,
        ("private".into(), Some(SAM.into()))
    );
}
