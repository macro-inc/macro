//! Making a company or person private, or Team again: who may, what changes
//! with it, and that a refusal writes nothing.

use macro_db_migrator::MACRO_DB_MIGRATIONS;
use sqlx::PgPool;
use uuid::Uuid;

use crate::companies_repo::CompaniesRepositoryImpl;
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
