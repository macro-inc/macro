//! Making a company or person private, or Team again: who may, what changes
//! with it, and that a refusal writes nothing.

use macro_db_migrator::MACRO_DB_MIGRATIONS;
use sqlx::PgPool;
use uuid::Uuid;

use crate::companies_repo::CompaniesRepositoryImpl;
use crate::record_visibility::advance_team_visibility_revision;
use crm_core::companies_repo::CompaniesRepository;
use crm_core::mailbox_removal::{
    RemovalCommand, RemovalScope, SharedMailbox, service::MailboxRemovalRepository,
};
use crm_core::model::CrmError;
use crm_core::record_visibility::{
    PrivateRecordEligibility, RecordVisibility, RecordVisibilityRepository,
};

const TEAM: Uuid = Uuid::from_u128(0x7e000000_0000_0000_0000_000000000001);
const SAM_MAILBOX: Uuid = Uuid::from_u128(0x11000000_0000_0000_0000_000000000001);
const ADMIN: &str = "macro|admin@removal.example";
const SAM: &str = "macro|sam@removal.example";
const KIM: &str = "macro|kim@removal.example";
const HAND_MADE: Uuid = Uuid::from_u128(0xc0000000_0000_0000_0000_0000000000aa);

fn company(n: u128) -> Uuid {
    Uuid::from_u128(0xc0000000_0000_0000_0000_000000000000 | n)
}

fn person(company: u128, m: u128) -> Uuid {
    Uuid::from_u128(((0xa0000000 | company) << 96) | m)
}

fn friend(n: u128) -> Uuid {
    Uuid::from_u128(0xf0000000_0000_0000_0000_000000000000 | n)
}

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

async fn revision(pool: &PgPool) -> i64 {
    sqlx::query_scalar(
        "SELECT COALESCE((SELECT visibility_revision FROM team_crm_settings WHERE team_id = $1), 0)::bigint",
    )
    .bind(TEAM)
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn member_revision(repo: &CompaniesRepositoryImpl, user: &str) -> u64 {
    repo.current_member_authority(user)
        .await
        .unwrap()
        .and_then(|authority| authority.visibility_revision())
        .expect("an allowed member has a revision")
}

async fn source_events(pool: &PgPool, kind: &str, id: Uuid) -> i64 {
    sqlx::query_scalar(
        "SELECT count(*) FROM crm_email_policy_source_events
         WHERE team_id = $1 AND source_kind = $2 AND source_id = $3",
    )
    .bind(TEAM)
    .bind(kind)
    .bind(id)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// The Trash copies of Team people whose company is `id`, directly or by an
/// id merged into it, with the company visibility each one keeps and who
/// alone sees them there.
async fn trash_parents(pool: &PgPool, ids: &[Uuid]) -> Vec<(Option<String>, Option<String>)> {
    sqlx::query!(
        r#"SELECT snapshot->>'parent_visibility' AS parent, user_id FROM crm_removed_records
           WHERE record_type = 'contact' AND (snapshot->'contact'->>'company_id')::uuid = ANY($1)
             AND snapshot->'contact'->>'visibility' IS DISTINCT FROM 'private'
           ORDER BY record_id"#,
        ids,
    )
    .fetch_all(pool)
    .await
    .unwrap()
    .into_iter()
    .map(|row| (row.parent, row.user_id))
    .collect()
}

/// Sam removes his own mailbox; what it alone found goes to the Trash.
async fn remove_sams_mailbox(repo: &CompaniesRepositoryImpl) {
    let found = repo.qualify(TEAM, SAM_MAILBOX, false).await.unwrap();
    let command = RemovalCommand {
        link_id: SAM_MAILBOX,
        revision: found.revision(SAM_MAILBOX),
        request_key: Uuid::now_v7(),
    };
    let mailbox = SharedMailbox {
        link_id: SAM_MAILBOX,
        email: "sam@removal.example".into(),
        user_id: SAM.into(),
        sharing: false,
        is_shared_inbox: false,
    };
    let scope = RemovalScope {
        team_id: TEAM,
        actor: SAM.into(),
        admin: false,
    };
    repo.remove(&scope, &mailbox, &command).await.unwrap();
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/mailbox_removal.sql")
)]
async fn a_company_turns_private_for_its_owner_and_team_again(pool: PgPool) {
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let visibility = CompaniesRepositoryImpl::new(pool.clone());
    // Nu (company 0d) is named by Kim's rule, so its changes reach the email
    // policy. Sam added nu himself.
    remove_sams_mailbox(&repo).await;
    let nu = company(0x0d);
    let retired = Uuid::now_v7();
    sqlx::query("UPDATE crm_companies SET created_by = $2 WHERE id = $1")
        .bind(nu)
        .bind(SAM)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO crm_company_aliases (retired_id, company_id, merge_id)
         VALUES ($1, $2, '9e000000-0000-0000-0000-000000000001')",
    )
    .bind(retired)
    .bind(nu)
    .execute(&pool)
    .await
    .unwrap();
    // Two people in the Trash while their company stays: one filed under nu,
    // one under an id later merged into it.
    for parent in [nu, retired] {
        sqlx::query(
            "INSERT INTO crm_removed_records (removal_id, record_type, record_id, snapshot)
             SELECT removal_id, 'contact', $2,
                    jsonb_set(snapshot, '{contact,company_id}', to_jsonb($1::text))
                        || jsonb_build_object('parent_visibility', 'team')
             FROM crm_removed_records WHERE record_type = 'contact'
             ORDER BY record_id LIMIT 1",
        )
        .bind(parent)
        .bind(Uuid::now_v7())
        .execute(&pool)
        .await
        .unwrap();
    }
    // And Kim's private person there, who stays hers whatever nu becomes.
    let kims = Uuid::now_v7();
    sqlx::query!(
        r#"INSERT INTO crm_removed_records (removal_id, record_type, record_id, user_id, snapshot)
           SELECT removal_id, 'contact', $2, $3,
                  jsonb_set(jsonb_set(jsonb_set(snapshot, '{contact,company_id}', to_jsonb($1::uuid::text)),
                                      '{contact,visibility}', '"private"'),
                            '{contact,user_id}', to_jsonb($3::text))
                      || jsonb_build_object('parent_visibility', 'team')
           FROM crm_removed_records WHERE record_type = 'contact'
           ORDER BY record_id LIMIT 1"#,
        nu,
        kims,
        KIM,
    )
    .execute(&pool)
    .await
    .unwrap();
    let kims_owner = || async {
        sqlx::query_scalar!(
            "SELECT user_id FROM crm_removed_records WHERE record_id = $1",
            kims
        )
        .fetch_one(&pool)
        .await
        .unwrap()
    };
    let team_parents = trash_parents(&pool, &[nu, retired]).await;
    assert_eq!(
        team_parents.len(),
        2,
        "nu's removed person and the merged one"
    );
    assert!(
        team_parents
            .iter()
            .all(|(parent, owner)| parent.as_deref() == Some("team") && owner.is_none())
    );
    let revision_before = revision(&pool).await;
    let sams_before = member_revision(&repo, SAM).await;
    let kims_before = member_revision(&repo, KIM).await;
    let events_before = source_events(&pool, "company", nu).await;

    let set = visibility
        .set_company_visibility(TEAM, nu, SAM, RecordVisibility::Private)
        .await
        .unwrap()
        .expect("Sam sees nu");
    assert!(set.changed && set.facts.private && set.facts.is_owner);
    assert_eq!(
        stored(&pool, nu).await,
        ("private".into(), Some(SAM.into()))
    );
    assert_eq!(revision(&pool).await, revision_before + 1);
    // Sam keeps nu, so only his teammates' caches retire.
    assert_eq!(member_revision(&repo, SAM).await, sams_before);
    assert_eq!(member_revision(&repo, KIM).await, kims_before + 1);
    let sams = (Some("private".to_owned()), Some(SAM.to_owned()));
    assert_eq!(
        trash_parents(&pool, &[nu, retired]).await,
        [sams.clone(), sams]
    );
    assert_eq!(kims_owner().await.as_deref(), Some(KIM));
    assert!(source_events(&pool, "company", nu).await > events_before);
    // Teammates and admins no longer see it, so they can't change it either.
    for other in [KIM, ADMIN] {
        assert!(
            visibility
                .set_company_visibility(TEAM, nu, other, RecordVisibility::Team)
                .await
                .unwrap()
                .is_none()
        );
    }
    // Asking again changes nothing.
    let again = visibility
        .set_company_visibility(TEAM, nu, SAM, RecordVisibility::Private)
        .await
        .unwrap()
        .expect("Sam sees nu");
    assert!(!again.changed && again.facts.private);
    assert_eq!(revision(&pool).await, revision_before + 1);

    let events_before = source_events(&pool, "company", nu).await;
    let set = visibility
        .set_company_visibility(TEAM, nu, SAM, RecordVisibility::Team)
        .await
        .unwrap()
        .expect("Sam still sees nu");
    assert!(set.changed && !set.facts.private);
    assert_eq!(stored(&pool, nu).await, ("team".into(), None));
    // Seeing more retires no cache.
    assert_eq!(revision(&pool).await, revision_before + 1);
    assert_eq!(
        trash_parents(&pool, &[nu, retired]).await,
        [
            (Some("team".to_owned()), None),
            (Some("team".to_owned()), None)
        ]
    );
    assert_eq!(kims_owner().await.as_deref(), Some(KIM));
    assert!(source_events(&pool, "company", nu).await > events_before);
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/mailbox_removal.sql")
)]
async fn each_member_sees_only_what_others_hid(pool: PgPool) {
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let seen = || async {
        [
            member_revision(&repo, ADMIN).await,
            member_revision(&repo, SAM).await,
            member_revision(&repo, KIM).await,
        ]
    };
    let [admin, sam, kim] = seen().await;
    let mut conn = pool.acquire().await.unwrap();

    advance_team_visibility_revision(&mut conn, TEAM, Some(SAM))
        .await
        .unwrap();
    assert_eq!(seen().await, [admin + 1, sam, kim + 1]);

    advance_team_visibility_revision(&mut conn, TEAM, Some(KIM))
        .await
        .unwrap();
    assert_eq!(seen().await, [admin + 2, sam + 1, kim + 1]);

    advance_team_visibility_revision(&mut conn, TEAM, None)
        .await
        .unwrap();
    assert_eq!(seen().await, [admin + 3, sam + 2, kim + 2]);
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/mailbox_removal.sql")
)]
async fn a_member_whose_row_is_held_is_told_like_a_teammate(pool: PgPool) {
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let sam = member_revision(&repo, SAM).await;
    let mut leaving = pool.begin().await.unwrap();
    sqlx::query("SELECT 1 FROM team_user WHERE team_id = $1 AND user_id = $2 FOR UPDATE")
        .bind(TEAM)
        .bind(SAM)
        .execute(&mut *leaving)
        .await
        .unwrap();

    let mut conn = pool.acquire().await.unwrap();
    tokio::time::timeout(
        std::time::Duration::from_secs(5),
        advance_team_visibility_revision(&mut conn, TEAM, Some(SAM)),
    )
    .await
    .expect("the advance does not wait for the held row")
    .unwrap();
    leaving.rollback().await.unwrap();
    assert_eq!(member_revision(&repo, SAM).await, sam + 1);
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/mailbox_removal.sql")
)]
async fn a_refused_change_writes_nothing(pool: PgPool) {
    let visibility = CompaniesRepositoryImpl::new(pool.clone());
    let revision_before = revision(&pool).await;
    let refusals = [
        // Delta's second person was also found by Kim's mailbox.
        (
            company(0x04),
            SAM,
            PrivateRecordEligibility::SharedWithOthers,
        ),
        // Made by hand before creators were recorded, by no one's mail.
        (
            HAND_MADE,
            SAM,
            PrivateRecordEligibility::NoOwnershipEvidence,
        ),
        // Kim's mail never found beta; Sam's did.
        (
            company(0x02),
            KIM,
            PrivateRecordEligibility::SharedWithOthers,
        ),
        // An admin has no ownership of a record either.
        (
            HAND_MADE,
            ADMIN,
            PrivateRecordEligibility::NoOwnershipEvidence,
        ),
    ];
    for (id, actor, eligibility) in refusals {
        let refused = visibility
            .set_company_visibility(TEAM, id, actor, RecordVisibility::Private)
            .await;
        assert!(
            matches!(refused, Err(CrmError::PrivateRecordRefused(e)) if e == eligibility),
            "{id} as {actor}: {refused:?}"
        );
        assert_eq!(stored(&pool, id).await, ("team".into(), None));
    }
    let refused = visibility
        .set_contact_visibility(TEAM, person(0x04, 2), SAM, RecordVisibility::Private)
        .await;
    assert!(matches!(
        refused,
        Err(CrmError::PrivateRecordRefused(
            PrivateRecordEligibility::SharedWithOthers
        ))
    ));
    assert_eq!(stored(&pool, person(0x04, 2)).await, ("team".into(), None));
    // A teammate's private child keeps its company Team.
    sqlx::query("UPDATE crm_contacts SET visibility = 'private', user_id = $2 WHERE id = $1")
        .bind(person(0x02, 2))
        .bind(KIM)
        .execute(&pool)
        .await
        .unwrap();
    assert!(matches!(
        visibility
            .set_company_visibility(TEAM, company(0x02), SAM, RecordVisibility::Private)
            .await,
        Err(CrmError::PrivateRecordRefused(
            PrivateRecordEligibility::SharedWithOthers
        ))
    ));
    assert_eq!(stored(&pool, company(0x02)).await, ("team".into(), None));
    assert_eq!(revision(&pool).await, revision_before);
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/mailbox_removal.sql")
)]
async fn a_person_turns_private_unless_their_company_decides(pool: PgPool) {
    let visibility = CompaniesRepositoryImpl::new(pool.clone());
    // Friend 5, found only by Sam's mailbox, is named by Kim's rule.
    let friend5 = friend(5);
    let revision_before = revision(&pool).await;
    let sams_before = member_revision(&visibility, SAM).await;
    let kims_before = member_revision(&visibility, KIM).await;
    let events_before = source_events(&pool, "contact", friend5).await;
    let set = visibility
        .set_contact_visibility(TEAM, friend5, SAM, RecordVisibility::Private)
        .await
        .unwrap()
        .expect("Sam sees friend 5");
    assert!(set.changed && set.facts.private && set.facts.is_owner);
    assert_eq!(
        stored(&pool, friend5).await,
        ("private".into(), Some(SAM.into()))
    );
    assert_eq!(revision(&pool).await, revision_before + 1);
    assert_eq!(member_revision(&visibility, SAM).await, sams_before);
    assert_eq!(member_revision(&visibility, KIM).await, kims_before + 1);
    assert!(source_events(&pool, "contact", friend5).await > events_before);
    let again = visibility
        .set_contact_visibility(TEAM, friend5, SAM, RecordVisibility::Private)
        .await
        .unwrap()
        .expect("Sam sees friend 5");
    assert!(!again.changed && again.facts.private);
    assert_eq!(revision(&pool).await, revision_before + 1);
    assert!(
        visibility
            .set_contact_visibility(TEAM, friend5, KIM, RecordVisibility::Team)
            .await
            .unwrap()
            .is_none()
    );
    visibility
        .set_contact_visibility(TEAM, friend5, SAM, RecordVisibility::Team)
        .await
        .unwrap()
        .expect("Sam still sees friend 5");
    assert_eq!(stored(&pool, friend5).await, ("team".into(), None));
    assert_eq!(revision(&pool).await, revision_before + 1);

    // Under a private company, the company decides, either way.
    visibility
        .set_company_visibility(TEAM, company(0x02), SAM, RecordVisibility::Private)
        .await
        .unwrap()
        .expect("Sam sees beta");
    for to in [RecordVisibility::Private, RecordVisibility::Team] {
        assert!(matches!(
            visibility
                .set_contact_visibility(TEAM, person(0x02, 1), SAM, to)
                .await,
            Err(CrmError::PrivateRecordRefused(
                PrivateRecordEligibility::Inherited
            ))
        ));
    }
    assert_eq!(stored(&pool, person(0x02, 1)).await, ("team".into(), None));
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/mailbox_removal.sql")
)]
async fn a_companys_team_people_are_listed_by_id_a_page_at_a_time(pool: PgPool) {
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let acme = company(0x7a);
    let other = company(0x7b);
    sqlx::query(
        "INSERT INTO crm_companies (id, team_id, first_interaction, last_interaction)
         VALUES ($1, $3, now(), now()), ($2, $3, now(), now())",
    )
    .bind(acme)
    .bind(other)
    .bind(TEAM)
    .execute(&pool)
    .await
    .unwrap();
    let people: Vec<Uuid> = (1..=5).map(|m| person(0x7a, m)).collect();
    for (at, id) in people.iter().enumerate() {
        sqlx::query(
            "INSERT INTO crm_contacts (id, team_id, company_id, first_interaction, last_interaction, hidden)
             VALUES ($1, $2, $3, now(), now(), $4)",
        )
        .bind(id)
        .bind(TEAM)
        .bind(acme)
        .bind(at == 3)
        .execute(&pool)
        .await
        .unwrap();
    }
    sqlx::query("UPDATE crm_contacts SET visibility = 'private', user_id = $2 WHERE id = $1")
        .bind(people[4])
        .bind(SAM)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO crm_contacts (id, team_id, company_id, first_interaction, last_interaction)
         VALUES ($1, $2, $3, now(), now())",
    )
    .bind(person(0x7b, 1))
    .bind(TEAM)
    .bind(other)
    .execute(&pool)
    .await
    .unwrap();

    let first = repo.company_people_page(TEAM, acme, None, 2).await.unwrap();
    let second = repo
        .company_people_page(TEAM, acme, first.last().copied(), 2)
        .await
        .unwrap();
    let third = repo
        .company_people_page(TEAM, acme, second.last().copied(), 2)
        .await
        .unwrap();

    // The fourth person, archived on their own, was never seen by members
    // who see the company; Sam's private fifth never followed it, and the
    // other company's person isn't its.
    assert_eq!(first, people[..2]);
    assert_eq!(second, people[2..3]);
    assert!(third.is_empty());
    // Once the company is archived, its archived people are seen with it.
    sqlx::query("UPDATE crm_companies SET hidden = TRUE WHERE id = $1")
        .bind(acme)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        repo.company_people_page(TEAM, acme, None, 10)
            .await
            .unwrap(),
        people[..4]
    );
    assert!(
        repo.company_people_page(Uuid::from_u128(1), acme, None, 10)
            .await
            .unwrap()
            .is_empty()
    );
}
