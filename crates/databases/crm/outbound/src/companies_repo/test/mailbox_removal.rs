use chrono::Utc;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use sqlx::PgPool;
use uuid::Uuid;

#[cfg(feature = "trash_purge")]
use super::helpers::purge_trash;
use super::helpers::{insert_company, insert_company_alias};
use crate::companies_repo::CompaniesRepositoryImpl;
use crm_core::email_rules::{EmailInclusionRule, EmailRuleSet};
use crm_core::mailbox_removal::{
    RemovalCommand, RemovalError, RemovalKind, RemovalScope, RemovedRecord, SharedMailbox,
    service::MailboxRemovalRepository,
};
use crm_core::model::CrmError;

const TEAM: Uuid = Uuid::from_u128(0x7e000000_0000_0000_0000_000000000001);
const SAM_MAILBOX: Uuid = Uuid::from_u128(0x11000000_0000_0000_0000_000000000001);
const KIM_MAILBOX: Uuid = Uuid::from_u128(0x11000000_0000_0000_0000_000000000002);
const ADMIN: &str = "macro|admin@removal.example";
const SAM: &str = "macro|sam@removal.example";
const KIM: &str = "macro|kim@removal.example";

fn company(n: u128) -> Uuid {
    Uuid::from_u128(0xc0000000_0000_0000_0000_000000000000 | n)
}

fn person(company: u128, m: u128) -> Uuid {
    Uuid::from_u128(((0xa0000000 | company) << 96) | m)
}

fn friend(n: u128) -> Uuid {
    Uuid::from_u128(0xf0000000_0000_0000_0000_000000000000 | n)
}

fn scope(actor: &str, admin: bool) -> RemovalScope {
    RemovalScope {
        team_id: TEAM,
        actor: actor.into(),
        admin,
    }
}

fn sams_mailbox() -> SharedMailbox {
    SharedMailbox {
        link_id: SAM_MAILBOX,
        email: "sam@removal.example".into(),
        user_id: SAM.into(),
        sharing: false,
        is_shared_inbox: false,
    }
}

fn sorted(mut ids: Vec<Uuid>) -> Vec<Uuid> {
    ids.sort_unstable();
    ids
}

/// Everything Sam's mailbox alone added, untouched: two companies, their four
/// people, two people at companies that stay and two without a company.
fn removable_people() -> Vec<Uuid> {
    sorted(vec![
        person(1, 1),
        person(1, 2),
        person(2, 1),
        person(2, 2),
        person(4, 1),
        person(5, 2),
        friend(1),
        friend(10),
    ])
}

/// What a member's removal takes from Sam's mailbox: the archived company is
/// the team's exclusion of its domain, so it stays, with its people.
fn members_removable_people() -> Vec<Uuid> {
    removable_people()
        .into_iter()
        .filter(|id| ![person(1, 1), person(1, 2)].contains(id))
        .collect()
}

async fn command(repo: &CompaniesRepositoryImpl, link_id: Uuid, admin: bool) -> RemovalCommand {
    let found = repo.qualify(TEAM, link_id, admin).await.unwrap();
    RemovalCommand {
        link_id,
        revision: found.revision(link_id),
        request_key: Uuid::now_v7(),
    }
}

/// The team's records as stored, without their edit times.
async fn records(pool: &PgPool) -> serde_json::Value {
    sqlx::query_scalar!(
        r#"SELECT jsonb_build_object(
               'companies', (SELECT jsonb_agg(to_jsonb(c.*) - 'updated_at' ORDER BY c.id)
                             FROM crm_companies c WHERE c.team_id = $1),
               'domains', (SELECT jsonb_agg(to_jsonb(d.*) ORDER BY d.id)
                           FROM crm_domains d WHERE d.team_id = $1),
               'contacts', (SELECT jsonb_agg(to_jsonb(c.*) - 'updated_at' ORDER BY c.id)
                            FROM crm_contacts c WHERE c.team_id = $1),
               'emails', (SELECT jsonb_agg(to_jsonb(e.*) ORDER BY e.contact_id, e.email)
                          FROM crm_contact_emails e JOIN crm_contacts c ON c.id = e.contact_id
                          WHERE c.team_id = $1),
               'sources', (SELECT jsonb_agg(to_jsonb(s.*) ORDER BY s.id)
                           FROM crm_contact_sources s JOIN crm_contacts c ON c.id = s.contact_id
                           WHERE c.team_id = $1),
               'blocked', (SELECT jsonb_agg(domain ORDER BY domain)
                           FROM crm_blocked_domains WHERE team_id = $1)
           ) AS "records!""#,
        TEAM,
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn existing(pool: &PgPool, ids: &[Uuid]) -> i64 {
    sqlx::query_scalar!(
        r#"SELECT (SELECT count(*) FROM crm_companies WHERE id = ANY($1))
                + (SELECT count(*) FROM crm_contacts WHERE id = ANY($1)) AS "n!""#,
        ids,
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/mailbox_removal.sql")
)]
async fn qualifies_what_only_the_mailbox_added_and_nobody_worked_on(pool: PgPool) {
    let repo = CompaniesRepositoryImpl::new(pool);
    let found = repo.qualify(TEAM, SAM_MAILBOX, true).await.unwrap();
    assert_eq!(found.companies, [company(1), company(2)]);
    assert_eq!(found.contacts, removable_people());
    assert_eq!(found.archived_companies, 1);
    // Only an admin or owner lifts the archived company's exclusion.
    let members = repo.qualify(TEAM, SAM_MAILBOX, false).await.unwrap();
    assert_eq!(members.companies, [company(2)]);
    assert_eq!(members.contacts, members_removable_people());
    assert_eq!(members.archived_companies, 0);
    // Kim's mailbox found one person, whom Sam's found too.
    assert!(
        repo.qualify(TEAM, KIM_MAILBOX, true)
            .await
            .unwrap()
            .is_empty()
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/mailbox_removal.sql")
)]
async fn a_removal_moves_them_to_the_trash_and_a_restore_puts_them_back_as_they_were(pool: PgPool) {
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    sqlx::query!(
        "UPDATE crm_contacts SET hidden = TRUE WHERE id = $1",
        friend(10)
    )
    .execute(&pool)
    .await
    .unwrap();
    let before = records(&pool).await;
    let removed = repo
        .remove(
            &scope(SAM, false),
            &sams_mailbox(),
            &command(&repo, SAM_MAILBOX, false).await,
        )
        .await
        .unwrap();
    let removal_id = removed.removal_id.unwrap();
    assert_eq!(removed.companies, [company(2)]);
    assert_eq!(removed.contacts, members_removable_people());
    assert!(!removed.replayed);
    let gone: Vec<Uuid> = removed
        .companies
        .iter()
        .chain(&removed.contacts)
        .copied()
        .collect();
    assert_eq!(existing(&pool, &gone).await, 0);
    let after: serde_json::Value = records(&pool).await;
    assert_eq!(after["companies"].as_array().unwrap().len(), 17);
    assert_eq!(after["blocked"], before["blocked"]);

    let trash = repo.removals(&scope(SAM, false)).await.unwrap();
    assert_eq!(trash.len(), 1);
    assert_eq!(
        (
            trash[0].companies,
            trash[0].contacts,
            trash[0].removed_by.as_str()
        ),
        (1, 6, SAM)
    );
    assert_eq!(trash[0].kind, RemovalKind::Mailbox);
    assert_eq!(trash[0].mailbox.as_deref(), Some("sam@removal.example"));
    assert!(repo.removals(&scope(KIM, false)).await.unwrap().is_empty());
    assert!(
        repo.removal(&scope(KIM, false), removal_id)
            .await
            .unwrap()
            .is_none()
    );
    let detail = repo
        .removal(&scope(ADMIN, true), removal_id)
        .await
        .unwrap()
        .unwrap();
    let companies: Vec<_> = detail
        .companies
        .iter()
        .map(|c| (c.domain.as_deref(), c.contacts, c.hidden))
        .collect();
    assert_eq!(companies, [(Some("beta.example"), 2, false)]);
    let people: Vec<_> = detail
        .contacts
        .iter()
        .map(|c| (c.id, c.company_id))
        .collect();
    assert_eq!(
        people,
        [
            (friend(1), None),
            (friend(10), None),
            (person(4, 1), Some(company(4))),
            (person(5, 2), Some(company(5))),
        ]
    );
    // A member reads no archived records elsewhere, so their Trash lists none
    // of them; its counts and Restore all still cover them.
    let sams = repo
        .removal(&scope(SAM, false), removal_id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!((sams.removal.companies, sams.removal.contacts), (1, 6));
    let listed: Vec<_> = sams.companies.iter().map(|c| c.id).collect();
    assert_eq!(listed, [company(2)]);
    let listed: Vec<_> = sams.contacts.iter().map(|c| c.id).collect();
    assert_eq!(listed, [friend(1), person(4, 1), person(5, 2)]);

    let restored = repo
        .restore(&scope(SAM, false), removal_id, None)
        .await
        .unwrap();
    assert_eq!(restored.restored_companies, [company(2)]);
    assert_eq!(restored.restored_contacts, members_removable_people());
    assert_eq!(
        (
            restored.skipped_companies,
            restored.skipped_contacts,
            restored.remaining_companies,
            restored.remaining_contacts
        ),
        (0, 0, 0, 0)
    );
    assert_eq!(records(&pool).await, before);
    assert!(repo.removals(&scope(ADMIN, true)).await.unwrap().is_empty());
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/mailbox_removal.sql")
)]
async fn a_restore_brings_a_company_with_its_people_and_a_person_with_their_company(pool: PgPool) {
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let removal_id = repo
        .remove(
            &scope(ADMIN, true),
            &sams_mailbox(),
            &command(&repo, SAM_MAILBOX, true).await,
        )
        .await
        .unwrap()
        .removal_id
        .unwrap();

    let alpha = repo
        .restore(
            &scope(ADMIN, true),
            removal_id,
            Some(&[RemovedRecord::Company { id: company(1) }]),
        )
        .await
        .unwrap();
    assert_eq!(alpha.restored_companies, [company(1)]);
    assert_eq!(alpha.restored_contacts, [person(1, 1), person(1, 2)]);
    assert_eq!(
        (alpha.remaining_companies, alpha.remaining_contacts),
        (1, 6)
    );

    let beta = repo
        .restore(
            &scope(ADMIN, true),
            removal_id,
            Some(&[RemovedRecord::Contact { id: person(2, 1) }]),
        )
        .await
        .unwrap();
    assert_eq!(beta.restored_companies, [company(2)]);
    assert_eq!(beta.restored_contacts, [person(2, 1), person(2, 2)]);
    assert_eq!((beta.remaining_companies, beta.remaining_contacts), (0, 4));
    let trash = repo.removals(&scope(ADMIN, true)).await.unwrap();
    assert_eq!((trash[0].companies, trash[0].contacts), (0, 4));
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/mailbox_removal.sql")
)]
async fn a_restore_leaves_out_what_the_crm_holds_again(pool: PgPool) {
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let removal_id = repo
        .remove(
            &scope(ADMIN, true),
            &sams_mailbox(),
            &command(&repo, SAM_MAILBOX, true).await,
        )
        .await
        .unwrap()
        .removal_id
        .unwrap();
    // Meanwhile: beta.example is a company again, friend 1's address a new
    // person, delta was merged into gamma, and Sam disconnected the mailbox.
    insert_company(&pool, TEAM, true, &["Beta.example"])
        .await
        .unwrap();
    sqlx::query!(
        "INSERT INTO crm_contacts (id, team_id, email, first_interaction, last_interaction)
         VALUES ($1, $2, 'friend1@personal.example', now(), now())",
        Uuid::now_v7(),
        TEAM,
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!("DELETE FROM crm_companies WHERE id = $1", company(4))
        .execute(&pool)
        .await
        .unwrap();
    insert_company_alias(&pool, company(4), company(3)).await;
    sqlx::query!("DELETE FROM email_links WHERE id = $1", SAM_MAILBOX)
        .execute(&pool)
        .await
        .unwrap();

    let restored = repo
        .restore(&scope(ADMIN, true), removal_id, None)
        .await
        .unwrap();
    assert_eq!(restored.restored_companies, [company(1)]);
    assert_eq!(
        restored.restored_contacts,
        sorted(vec![
            person(1, 1),
            person(1, 2),
            person(4, 1),
            person(5, 2),
            friend(10)
        ])
    );
    assert_eq!(
        (restored.skipped_companies, restored.skipped_contacts),
        (1, 3)
    );
    assert_eq!(
        (restored.remaining_companies, restored.remaining_contacts),
        (0, 0)
    );
    let delta = sqlx::query_scalar!(
        "SELECT company_id FROM crm_contacts WHERE id = $1",
        person(4, 1)
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(delta, Some(company(3)));
    let sources = sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!" FROM crm_contact_sources WHERE contact_id = ANY($1)"#,
        &restored.restored_contacts,
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(sources, 0);
    let alpha = sqlx::query!(
        "SELECT hidden, email_sync FROM crm_companies WHERE id = $1",
        company(1)
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(alpha.hidden && !alpha.email_sync);
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/mailbox_removal.sql")
)]
async fn a_members_removal_keeps_an_archived_company_and_an_admins_takes_it(pool: PgPool) {
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let before = records(&pool).await;
    // Counts an admin was shown are not what a member's removal takes.
    assert!(matches!(
        repo.remove(
            &scope(SAM, false),
            &sams_mailbox(),
            &command(&repo, SAM_MAILBOX, true).await
        )
        .await,
        Err(RemovalError::PreviewStale)
    ));
    let members = repo
        .remove(
            &scope(SAM, false),
            &sams_mailbox(),
            &command(&repo, SAM_MAILBOX, false).await,
        )
        .await
        .unwrap();
    assert_eq!(members.companies, [company(2)]);
    let alpha = [company(1), person(1, 1), person(1, 2)];
    assert_eq!(existing(&pool, &alpha).await, 3);

    let admins = repo
        .remove(
            &scope(ADMIN, true),
            &sams_mailbox(),
            &command(&repo, SAM_MAILBOX, true).await,
        )
        .await
        .unwrap();
    assert_eq!(admins.companies, [company(1)]);
    assert_eq!(admins.contacts, [person(1, 1), person(1, 2)]);
    assert_eq!(existing(&pool, &alpha).await, 0);

    // A restore brings the exclusion back: the company, archived with its
    // sync off, and its domain.
    repo.restore(&scope(ADMIN, true), admins.removal_id.unwrap(), None)
        .await
        .unwrap();
    let company = sqlx::query!(
        r#"SELECT c.hidden, c.email_sync, d.domain FROM crm_companies c
           JOIN crm_domains d ON d.company_id = c.id WHERE c.id = $1"#,
        company(1)
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(company.hidden && !company.email_sync);
    assert_eq!(company.domain, "alpha.example");
    assert_eq!(records(&pool).await["blocked"], before["blocked"]);
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/mailbox_removal.sql")
)]
async fn a_removal_refuses_a_changed_set_and_replays_a_repeated_request(pool: PgPool) {
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let stale = command(&repo, SAM_MAILBOX, false).await;
    sqlx::query!(
        "INSERT INTO favorite (user_id, entity_type, entity_id) VALUES ($1, 'crm_contact', $2)",
        KIM,
        friend(1).to_string(),
    )
    .execute(&pool)
    .await
    .unwrap();
    assert!(matches!(
        repo.remove(&scope(SAM, false), &sams_mailbox(), &stale)
            .await,
        Err(RemovalError::PreviewStale)
    ));
    assert_eq!(existing(&pool, &removable_people()).await, 8);

    let fresh = command(&repo, SAM_MAILBOX, false).await;
    let first = repo
        .remove(&scope(SAM, false), &sams_mailbox(), &fresh)
        .await
        .unwrap();
    assert_eq!(first.contacts.len(), 5);
    let again = repo
        .remove(&scope(SAM, false), &sams_mailbox(), &fresh)
        .await
        .unwrap();
    assert!(again.replayed);
    assert_eq!(
        (again.removal_id, &again.companies, &again.contacts),
        (first.removal_id, &first.companies, &first.contacts)
    );
    // A removal that took every person the mailbox found leaves it unlisted;
    // a retry finds the removal from its key, if the caller may see it.
    for actor in [scope(SAM, false), scope(ADMIN, true)] {
        let replayed = repo.replayed_removal(&actor, &fresh).await.unwrap();
        assert_eq!(replayed.map(|r| r.removal_id), Some(first.removal_id));
    }
    assert!(
        repo.replayed_removal(&scope(KIM, false), &fresh)
            .await
            .unwrap()
            .is_none()
    );
    let unknown = RemovalCommand {
        request_key: Uuid::now_v7(),
        ..fresh.clone()
    };
    assert!(
        repo.replayed_removal(&scope(SAM, false), &unknown)
            .await
            .unwrap()
            .is_none()
    );
    let kims = SharedMailbox {
        link_id: KIM_MAILBOX,
        email: "kim@removal.example".into(),
        user_id: KIM.into(),
        sharing: true,
        is_shared_inbox: false,
    };
    let reused = RemovalCommand {
        link_id: KIM_MAILBOX,
        ..fresh
    };
    assert!(matches!(
        repo.remove(&scope(ADMIN, true), &kims, &reused).await,
        Err(RemovalError::RequestReused)
    ));
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/mailbox_removal.sql")
)]
async fn only_the_owner_once_stopped_or_an_admin_removes_and_restores(pool: PgPool) {
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let request = command(&repo, SAM_MAILBOX, false).await;
    assert!(matches!(
        repo.remove(&scope(KIM, false), &sams_mailbox(), &request)
            .await,
        Err(RemovalError::PermissionRequired)
    ));
    sqlx::query!(
        "UPDATE crm_email_consent SET enabled = TRUE WHERE team_id = $1 AND user_id = $2",
        TEAM,
        SAM,
    )
    .execute(&pool)
    .await
    .unwrap();
    // The caller's view said stopped; the transaction reads the consent again.
    assert!(matches!(
        repo.remove(&scope(SAM, false), &sams_mailbox(), &request)
            .await,
        Err(RemovalError::StillSharing)
    ));
    assert!(matches!(
        repo.remove(&scope(ADMIN, true), &sams_mailbox(), &request)
            .await,
        Err(RemovalError::StillSharing)
    ));
    assert_eq!(existing(&pool, &removable_people()).await, 8);
    sqlx::query!(
        "UPDATE crm_email_consent SET enabled = FALSE WHERE team_id = $1 AND user_id = $2",
        TEAM,
        SAM,
    )
    .execute(&pool)
    .await
    .unwrap();
    // Someone no longer an admin is refused inside the transaction.
    assert!(matches!(
        repo.remove(&scope(KIM, true), &sams_mailbox(), &request)
            .await,
        Err(RemovalError::PermissionRequired)
    ));
    let removal_id = repo
        .remove(&scope(SAM, false), &sams_mailbox(), &request)
        .await
        .unwrap()
        .removal_id
        .unwrap();
    assert!(matches!(
        repo.restore(&scope(KIM, false), removal_id, None).await,
        Err(RemovalError::RemovalUnavailable)
    ));
    let restored = repo
        .restore(&scope(ADMIN, true), removal_id, None)
        .await
        .unwrap();
    assert_eq!(restored.restored_contacts.len(), 6);
    assert!(matches!(
        repo.restore(&scope(ADMIN, true), removal_id, None).await,
        Err(RemovalError::RemovalUnavailable)
    ));
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/mailbox_removal.sql")
)]
async fn an_admin_stops_sharing_and_the_members_history_says_so(pool: PgPool) {
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    sqlx::query!(
        "UPDATE crm_email_consent SET enabled = TRUE WHERE team_id = $1 AND user_id = $2",
        TEAM,
        SAM,
    )
    .execute(&pool)
    .await
    .unwrap();
    assert!(matches!(
        repo.stop_sharing(&scope(KIM, false), &sams_mailbox(), Uuid::now_v7())
            .await,
        Err(RemovalError::PermissionRequired)
    ));
    let stop = repo
        .stop_sharing(&scope(ADMIN, true), &sams_mailbox(), Uuid::now_v7())
        .await
        .unwrap()
        .expect("Sam was sharing");
    let consent = sqlx::query!(
        "SELECT enabled, selected_enabled FROM crm_email_consent WHERE team_id = $1 AND user_id = $2",
        TEAM,
        SAM,
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(!consent.enabled && !consent.selected_enabled);
    let history = sqlx::query!(
        "SELECT event_id, action, actor_kind, link_id FROM crm_email_policy_audit WHERE team_id = $1 AND user_id = $2",
        TEAM,
        SAM,
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(history.len(), 1);
    assert_eq!(
        (
            history[0].event_id,
            history[0].action.as_str(),
            history[0].actor_kind.as_str(),
            history[0].link_id
        ),
        (stop, "stopped_by_admin", "system", SAM_MAILBOX)
    );
    // Nothing left to stop.
    assert!(
        repo.stop_sharing(&scope(ADMIN, true), &sams_mailbox(), Uuid::now_v7())
            .await
            .unwrap()
            .is_none()
    );

    // A retry whose removal committed before Sam shared again stops nothing.
    let key = Uuid::now_v7();
    sqlx::query!(
        r#"INSERT INTO crm_record_removals
           (id, team_id, link_id, mailbox, mailbox_user_id, removed_by, request_key,
            purge_after, company_count, contact_count)
           VALUES ($1, $2, $3, 'sam@removal.example', $4, $5, $6, now() + interval '30 days', 0, 0)"#,
        Uuid::now_v7(),
        TEAM,
        SAM_MAILBOX,
        SAM,
        ADMIN,
        key,
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        "UPDATE crm_email_consent SET enabled = TRUE WHERE team_id = $1 AND user_id = $2",
        TEAM,
        SAM,
    )
    .execute(&pool)
    .await
    .unwrap();
    assert!(
        repo.stop_sharing(&scope(ADMIN, true), &sams_mailbox(), key)
            .await
            .unwrap()
            .is_none()
    );
    let sharing = sqlx::query_scalar!(
        "SELECT enabled FROM crm_email_consent WHERE team_id = $1 AND user_id = $2",
        TEAM,
        SAM,
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(sharing);
}

async fn share(pool: &PgPool, enabled: bool) {
    sqlx::query!(
        "UPDATE crm_email_consent SET enabled = $3 WHERE team_id = $1 AND user_id = $2",
        TEAM,
        SAM,
        enabled,
    )
    .execute(pool)
    .await
    .unwrap();
}

async fn admin_removal(repo: &CompaniesRepositoryImpl) -> Uuid {
    repo.remove(
        &scope(ADMIN, true),
        &sams_mailbox(),
        &command(repo, SAM_MAILBOX, true).await,
    )
    .await
    .unwrap()
    .removal_id
    .expect("Sam's mailbox added records only it holds")
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/mailbox_removal.sql")
)]
async fn every_removal_after_an_admin_stop_answers_to_that_stop(pool: PgPool) {
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    share(&pool, true).await;
    let stop = repo
        .stop_sharing(&scope(ADMIN, true), &sams_mailbox(), Uuid::now_v7())
        .await
        .unwrap()
        .expect("Sam was sharing");
    assert_eq!(
        repo.standing_admin_stop(TEAM, &sams_mailbox())
            .await
            .unwrap(),
        Some(stop)
    );
    // A removal and a Restore leave the sharing as the stop left it, so the
    // owner's counts stay keyed to the stop and go out once.
    let removal = admin_removal(&repo).await;
    repo.restore(&scope(ADMIN, true), removal, None)
        .await
        .unwrap();
    admin_removal(&repo).await;
    assert_eq!(
        repo.standing_admin_stop(TEAM, &sams_mailbox())
            .await
            .unwrap(),
        Some(stop)
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/mailbox_removal.sql")
)]
async fn an_admin_stop_stands_only_until_the_owner_shares_again(pool: PgPool) {
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    assert_eq!(
        repo.standing_admin_stop(TEAM, &sams_mailbox())
            .await
            .unwrap(),
        None
    );
    share(&pool, true).await;
    repo.stop_sharing(&scope(ADMIN, true), &sams_mailbox(), Uuid::now_v7())
        .await
        .unwrap()
        .expect("Sam was sharing");
    // The older Settings toggle, which writes no history entry.
    share(&pool, true).await;
    share(&pool, false).await;
    assert_eq!(
        repo.standing_admin_stop(TEAM, &sams_mailbox())
            .await
            .unwrap(),
        None
    );
}

/// What a merge does to a selective sharer whose rules name a merged record,
/// sharing or not: a new rule revision, one version step, and its history
/// entry.
async fn merge_into_kims_rules(pool: &PgPool) {
    let mut tx = pool.begin().await.unwrap();
    let revision = CompaniesRepositoryImpl::insert_rule_revision(
        &mut tx,
        TEAM,
        KIM,
        crm_core::email_privacy::EmailConsentOwnerKind::Member,
        KIM_MAILBOX,
        &EmailRuleSet {
            schema_version: 1,
            include: vec![EmailInclusionRule::Address {
                address: "pat@partner.example".into(),
            }],
        },
    )
    .await
    .unwrap();
    sqlx::query!(
        r#"WITH merged AS (
               UPDATE crm_email_consent SET active_rule_revision = $3
               WHERE team_id = $1 AND user_id = $2
               RETURNING team_id, user_id, link_id, consent_incarnation, policy_version
           )
           INSERT INTO crm_email_policy_audit
               (team_id, user_id, event_id, link_id, consent_incarnation, policy_version,
                action, actor_kind, next_revision, details)
           SELECT team_id, user_id, $4, link_id, consent_incarnation, policy_version,
                  'records_merged', 'system', $3, '{}'::jsonb
           FROM merged"#,
        TEAM,
        KIM,
        revision,
        Uuid::now_v7(),
    )
    .execute(&mut *tx)
    .await
    .unwrap();
    tx.commit().await.unwrap();
}

/// Kim's selective sharing on or off, as the older toggle does it: no
/// history entry.
async fn kim_shares(pool: &PgPool, selected_enabled: bool) {
    sqlx::query!(
        "UPDATE crm_email_consent SET selected_enabled = $3 WHERE team_id = $1 AND user_id = $2",
        TEAM,
        KIM,
        selected_enabled,
    )
    .execute(pool)
    .await
    .unwrap();
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/mailbox_removal.sql")
)]
async fn a_merge_of_the_owners_rule_records_leaves_an_admin_stop_standing(pool: PgPool) {
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let kims = SharedMailbox {
        link_id: KIM_MAILBOX,
        email: "kim@removal.example".into(),
        user_id: KIM.into(),
        sharing: true,
        is_shared_inbox: false,
    };
    kim_shares(&pool, true).await;
    let stop = repo
        .stop_sharing(&scope(ADMIN, true), &kims, Uuid::now_v7())
        .await
        .unwrap()
        .expect("Kim was sharing");
    // Merges between the stop's refused removal and the admin's retry.
    merge_into_kims_rules(&pool).await;
    merge_into_kims_rules(&pool).await;
    assert_eq!(
        repo.standing_admin_stop(TEAM, &kims).await.unwrap(),
        Some(stop)
    );
    // Sharing again and stopping without a history entry still ends it.
    kim_shares(&pool, true).await;
    kim_shares(&pool, false).await;
    assert_eq!(repo.standing_admin_stop(TEAM, &kims).await.unwrap(), None);
}

#[cfg(feature = "trash_purge")]
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/mailbox_removal.sql")
)]
async fn the_trash_deletes_a_removal_for_good_once_its_time_is_over(pool: PgPool) {
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let removal_id = repo
        .remove(
            &scope(SAM, false),
            &sams_mailbox(),
            &command(&repo, SAM_MAILBOX, false).await,
        )
        .await
        .unwrap()
        .removal_id
        .unwrap();
    assert_eq!(purge_trash(&pool, Utc::now()).await.purged, 0);
    sqlx::query!(
        "UPDATE crm_record_removals SET purge_after = now() - interval '1 minute' WHERE id = $1",
        removal_id,
    )
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(purge_trash(&pool, Utc::now()).await.purged, 1);
    let copies = sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!" FROM crm_removed_records WHERE removal_id = $1"#,
        removal_id,
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(copies, 0);
    assert!(matches!(
        repo.restore(&scope(SAM, false), removal_id, None).await,
        Err(RemovalError::RemovalUnavailable)
    ));
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/mailbox_removal.sql")
)]
async fn a_renamed_person_is_kept(pool: PgPool) {
    use crm_core::companies_repo::CompaniesRepository as _;
    let repo = CompaniesRepositoryImpl::new(pool);
    repo.set_contact_name_for_viewer(&TEAM, &friend(1), "Ada", false, None)
        .await
        .unwrap();
    let found = repo.qualify(TEAM, SAM_MAILBOX, true).await.unwrap();
    assert!(!found.contacts.contains(&friend(1)));
    assert_eq!(found.contacts.len(), 7);
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/mailbox_removal.sql")
)]
async fn a_company_whose_email_sync_was_turned_off_is_kept_with_its_people(pool: PgPool) {
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    sqlx::query!(
        "UPDATE crm_companies SET email_sync = FALSE WHERE id = $1",
        company(2),
    )
    .execute(&pool)
    .await
    .unwrap();
    let found = repo.qualify(TEAM, SAM_MAILBOX, true).await.unwrap();
    // The archived company's sync is off too; an admin may still lift its
    // exclusion.
    assert_eq!(found.companies, [company(1)]);
    assert!(!found.contacts.contains(&person(2, 1)));
    assert!(!found.contacts.contains(&person(2, 2)));
    assert_eq!(found.contacts.len(), 6);
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/mailbox_removal.sql")
)]
async fn a_removal_past_its_time_is_gone_before_the_purge_runs(pool: PgPool) {
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let removal_id = repo
        .remove(
            &scope(SAM, false),
            &sams_mailbox(),
            &command(&repo, SAM_MAILBOX, false).await,
        )
        .await
        .unwrap()
        .removal_id
        .unwrap();
    sqlx::query!(
        "UPDATE crm_record_removals SET purge_after = now() - interval '1 minute' WHERE id = $1",
        removal_id,
    )
    .execute(&pool)
    .await
    .unwrap();
    assert!(repo.removals(&scope(ADMIN, true)).await.unwrap().is_empty());
    assert!(
        repo.removal(&scope(ADMIN, true), removal_id)
            .await
            .unwrap()
            .is_none()
    );
    assert!(matches!(
        repo.restore(&scope(ADMIN, true), removal_id, None).await,
        Err(RemovalError::RemovalUnavailable)
    ));
    assert_eq!(existing(&pool, &members_removable_people()).await, 0);
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/mailbox_removal.sql")
)]
async fn a_retry_that_waited_on_its_first_attempt_returns_that_removal(pool: PgPool) {
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let retry = command(&repo, SAM_MAILBOX, false).await;
    // Stands in for the first attempt: it holds a person the retry must lock,
    // then commits its removal under the same request key.
    let mut first = pool.begin().await.unwrap();
    sqlx::query!(
        "SELECT id FROM crm_contacts WHERE id = $1 FOR UPDATE",
        friend(1)
    )
    .fetch_one(&mut *first)
    .await
    .unwrap();
    let first_pid = sqlx::query_scalar!(r#"SELECT pg_backend_pid() AS "pid!""#)
        .fetch_one(&mut *first)
        .await
        .unwrap();

    let waiting = tokio::spawn({
        let repo = repo.clone();
        let retry = retry.clone();
        async move {
            repo.remove(&scope(SAM, false), &sams_mailbox(), &retry)
                .await
        }
    });
    // Only the retry can wait on `first`, and only once its replay lookup
    // missed and it went on to lock the people it removes.
    tokio::time::timeout(std::time::Duration::from_secs(10), async {
        loop {
            let blocked = sqlx::query_scalar!(
                r#"SELECT EXISTS (
                       SELECT 1 FROM pg_stat_activity
                       WHERE datname = current_database() AND $1 = ANY(pg_blocking_pids(pid))
                   ) AS "blocked!""#,
                first_pid,
            )
            .fetch_one(&pool)
            .await
            .unwrap();
            if blocked {
                return;
            }
            assert!(
                !waiting.is_finished(),
                "the retry never waited on the first attempt"
            );
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("the retry never waited on the first attempt");

    let first_id = Uuid::now_v7();
    sqlx::query!(
        r#"INSERT INTO crm_record_removals
           (id, team_id, link_id, mailbox, mailbox_user_id, removed_by, request_key,
            purge_after, company_count, contact_count)
           VALUES ($1, $2, $3, 'sam@removal.example', $4, $4, $5, now() + interval '30 days', 0, 1)"#,
        first_id,
        TEAM,
        SAM_MAILBOX,
        SAM,
        retry.request_key,
    )
    .execute(&mut *first)
    .await
    .unwrap();
    sqlx::query!(
        r#"INSERT INTO crm_removed_records (removal_id, record_type, record_id, snapshot)
           SELECT $1, 'contact', c.id, jsonb_build_object('contact', to_jsonb(c.*))
           FROM crm_contacts c WHERE c.id = $2"#,
        first_id,
        friend(1),
    )
    .execute(&mut *first)
    .await
    .unwrap();
    sqlx::query!("DELETE FROM crm_contacts WHERE id = $1", friend(1))
        .execute(&mut *first)
        .await
        .unwrap();
    first.commit().await.unwrap();

    let answered = waiting.await.unwrap().unwrap();
    assert!(answered.replayed);
    assert_eq!(answered.removal_id, Some(first_id));
    assert!(answered.companies.is_empty());
    assert_eq!(answered.contacts, [friend(1)]);
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/mailbox_removal.sql")
)]
async fn a_member_whose_crm_access_was_revoked_removes_and_restores_nothing(pool: PgPool) {
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let access = |allowed: bool| {
        sqlx::query!(
            "UPDATE team_user SET crm_access = $3 WHERE team_id = $1 AND user_id = $2",
            TEAM,
            SAM,
            allowed,
        )
        .execute(&pool)
    };
    let retry = command(&repo, SAM_MAILBOX, false).await;
    access(false).await.unwrap();
    assert!(matches!(
        repo.remove(&scope(SAM, false), &sams_mailbox(), &retry)
            .await,
        Err(RemovalError::Crm(CrmError::AccessDenied))
    ));
    assert!(repo.removals(&scope(ADMIN, true)).await.unwrap().is_empty());

    access(true).await.unwrap();
    let removal_id = repo
        .remove(&scope(SAM, false), &sams_mailbox(), &retry)
        .await
        .unwrap()
        .removal_id
        .unwrap();
    access(false).await.unwrap();
    assert!(matches!(
        repo.restore(&scope(SAM, false), removal_id, None).await,
        Err(RemovalError::Crm(CrmError::AccessDenied))
    ));
    assert_eq!(
        repo.removal(&scope(ADMIN, true), removal_id)
            .await
            .unwrap()
            .map(|r| r.removal.companies),
        Some(1)
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/mailbox_removal.sql")
)]
async fn mailbox_teardown_keeps_a_person_renamed_after_it_qualified_them(pool: PgPool) {
    use crm_core::companies_repo::CompaniesRepository as _;
    let gate = std::sync::Arc::new(super::ContactWriteGate::default());
    let mut repo = CompaniesRepositoryImpl::new(pool.clone());
    repo.before_teardown_locks_people = Some(gate.clone());
    let tearing_down = repo.clone();
    let teardown = tokio::spawn(async move {
        tearing_down
            .depopulate_link_in_team(&TEAM, &SAM_MAILBOX)
            .await
    });
    gate.entered.notified().await;
    // Renaming takes the person's row, never the company locks teardown holds.
    repo.set_contact_name_for_viewer(&TEAM, &person(2, 1), "Renamed", true, None)
        .await
        .unwrap();
    gate.resume.notify_one();
    teardown.await.unwrap().unwrap();

    let gone: Vec<Uuid> = members_removable_people()
        .into_iter()
        .filter(|id| *id != person(2, 1))
        .collect();
    assert_eq!(existing(&pool, &gone).await, 0);
    assert_eq!(
        existing(&pool, &[person(2, 1), company(2)]).await,
        2,
        "the renamed person stays, and their company with them"
    );
    let sources = sqlx::query_scalar!(
        "SELECT link_id FROM crm_contact_sources WHERE contact_id = $1",
        person(2, 1),
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert!(sources.is_empty(), "without the mailbox's source");
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/mailbox_removal.sql")
)]
async fn mailbox_teardown_deletes_what_a_members_removal_takes_and_keeps_the_rest_without_it(
    pool: PgPool,
) {
    use crm_core::companies_repo::CompaniesRepository as _;
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let team_records = || {
        sqlx::query_scalar!(
            r#"SELECT id AS "id!" FROM crm_companies WHERE team_id = $1
               UNION ALL SELECT id FROM crm_contacts WHERE team_id = $1"#,
            TEAM,
        )
        .fetch_all(&pool)
    };
    let before = team_records().await.unwrap();
    let mut gone = members_removable_people();
    gone.push(company(2));

    repo.depopulate_link_in_team(&TEAM, &SAM_MAILBOX)
        .await
        .unwrap();

    let after = team_records().await.unwrap();
    assert_eq!(existing(&pool, &gone).await, 0);
    assert_eq!(
        sorted(after),
        sorted(before.into_iter().filter(|id| !gone.contains(id)).collect()),
        "everything someone worked on stays, with the archived company's people"
    );
    let sources = sqlx::query!(
        r#"SELECT s.contact_id, s.link_id FROM crm_contact_sources s
           JOIN crm_contacts c ON c.id = s.contact_id WHERE c.team_id = $1"#,
        TEAM,
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        sources
            .iter()
            .map(|s| (s.contact_id, s.link_id))
            .collect::<Vec<_>>(),
        [(person(4, 2), KIM_MAILBOX)],
        "what stays loses the mailbox's source"
    );
    // Only Kim's earlier rule named a deleted person, so its history learns of it.
    let events = sqlx::query!(
        "SELECT source_kind, source_id FROM crm_email_policy_source_events WHERE team_id = $1",
        TEAM,
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        events
            .iter()
            .map(|e| (e.source_kind.as_str(), e.source_id))
            .collect::<Vec<_>>(),
        [("contact", friend(10))]
    );
    assert_eq!(
        records(&pool).await["blocked"],
        serde_json::json!(["blocked.example"])
    );
}

async fn found_addresses(pool: &PgPool, ids: &[Uuid]) -> Vec<(String, String)> {
    sqlx::query!(
        r#"SELECT lower(c.email) AS "email!", split_part(lower(c.email), '@', 2) AS "domain!"
           FROM crm_contact_sources s JOIN crm_contacts c ON c.id = s.contact_id
           WHERE s.link_id = $1 AND c.team_id = $2
             AND (cardinality($3::uuid[]) = 0 OR c.id = ANY($3))
           ORDER BY c.id"#,
        SAM_MAILBOX,
        TEAM,
        ids,
    )
    .fetch_all(pool)
    .await
    .unwrap()
    .into_iter()
    .map(|row| (row.domain, row.email))
    .collect()
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/mailbox_removal.sql")
)]
async fn tearing_down_each_correspondent_leaves_what_mailbox_teardown_leaves(pool: PgPool) {
    use crm_core::companies_repo::CompaniesRepository as _;
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let team_records = || {
        sqlx::query_scalar!(
            r#"SELECT id AS "id!" FROM crm_companies WHERE team_id = $1
               UNION ALL SELECT id FROM crm_contacts WHERE team_id = $1"#,
            TEAM,
        )
        .fetch_all(&pool)
    };
    let before = team_records().await.unwrap();
    let mut gone = members_removable_people();
    gone.push(company(2));

    for (domain, email) in found_addresses(&pool, &[]).await {
        repo.depopulate_contact(&TEAM, &SAM_MAILBOX, &domain, &email)
            .await
            .unwrap();
    }

    let after = team_records().await.unwrap();
    assert_eq!(existing(&pool, &gone).await, 0);
    assert_eq!(
        sorted(after),
        sorted(before.into_iter().filter(|id| !gone.contains(id)).collect()),
        "everything someone worked on stays, with the archived company's people"
    );
    let sources = sqlx::query!(
        r#"SELECT s.contact_id, s.link_id FROM crm_contact_sources s
           JOIN crm_contacts c ON c.id = s.contact_id WHERE c.team_id = $1"#,
        TEAM,
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        sources
            .iter()
            .map(|s| (s.contact_id, s.link_id))
            .collect::<Vec<_>>(),
        [(person(4, 2), KIM_MAILBOX)],
        "what stays loses the mailbox's source"
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/mailbox_removal.sql")
)]
async fn a_correspondent_renamed_while_their_teardown_waits_stays(pool: PgPool) {
    use crm_core::companies_repo::CompaniesRepository as _;
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    // Leave the person their company's last, so a teardown that qualified
    // them before the rename would delete the company and them with it.
    for (domain, email) in found_addresses(&pool, &[person(2, 2)]).await {
        repo.depopulate_contact(&TEAM, &SAM_MAILBOX, &domain, &email)
            .await
            .unwrap();
    }
    assert_eq!(existing(&pool, &[person(2, 2)]).await, 0);
    let [(domain, email)] = <[_; 1]>::try_from(found_addresses(&pool, &[person(2, 1)]).await)
        .expect("Sam's mailbox found the person");
    let mut rename = pool.begin().await.unwrap();
    sqlx::query!(
        "UPDATE crm_contacts SET name = 'Renamed', manually_created = TRUE WHERE id = $1",
        person(2, 1),
    )
    .execute(&mut *rename)
    .await
    .unwrap();
    let teardown = tokio::spawn(async move {
        repo.depopulate_contact(&TEAM, &SAM_MAILBOX, &domain, &email)
            .await
    });
    tokio::time::timeout(std::time::Duration::from_secs(10), async {
        while !sqlx::query_scalar!(
            r#"SELECT EXISTS (SELECT 1 FROM pg_stat_activity
                              WHERE datname = current_database() AND wait_event_type = 'Lock')
               AS "waiting!""#
        )
        .fetch_one(&pool)
        .await
        .unwrap()
        {
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("the teardown waits for the rename");
    rename.commit().await.unwrap();

    let outcome = teardown.await.unwrap().unwrap();
    assert!(outcome.source_deleted && !outcome.contact_deleted && !outcome.company_deleted);
    assert_eq!(
        existing(&pool, &[person(2, 1), company(2)]).await,
        2,
        "the renamed person stays, and their company with them"
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/mailbox_removal.sql")
)]
async fn trash_restore_preserves_new_archive_email_semantics(pool: PgPool) {
    use crm_core::companies_repo::CompaniesRepository;

    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let id = company(1);
    // A new archive can retain a contact-scoped veto without any domain.
    sqlx::query!("DELETE FROM crm_domains WHERE company_id = $1", id)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query!(
        "UPDATE crm_companies SET archive_preserves_email = TRUE WHERE id = $1",
        id,
    )
    .execute(&pool)
    .await
    .unwrap();
    let removed = repo
        .remove(
            &scope(ADMIN, true),
            &sams_mailbox(),
            &command(&repo, SAM_MAILBOX, true).await,
        )
        .await
        .unwrap();
    assert!(removed.companies.contains(&id));
    repo.restore(&scope(ADMIN, true), removed.removal_id.unwrap(), None)
        .await
        .unwrap();
    repo.set_company_hidden_for_viewer(&TEAM, &id, false, None)
        .await
        .unwrap();
    assert!(
        !sqlx::query_scalar!("SELECT email_sync FROM crm_companies WHERE id = $1", id)
            .fetch_one(&pool)
            .await
            .unwrap()
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/mailbox_removal.sql")
)]
async fn mailbox_teardown_keeps_mail_preserving_archives(pool: PgPool) {
    use crm_core::companies_repo::CompaniesRepository;

    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let id = company(1);
    sqlx::query!(
        "UPDATE crm_companies SET archive_preserves_email = TRUE, email_sync = TRUE WHERE id = $1",
        id,
    )
    .execute(&pool)
    .await
    .unwrap();
    let members = repo.qualify(TEAM, SAM_MAILBOX, false).await.unwrap();
    assert!(!members.companies.contains(&id));
    assert!(!members.contacts.contains(&person(1, 1)));
    assert!(!members.contacts.contains(&person(1, 2)));
    let admins = repo.qualify(TEAM, SAM_MAILBOX, true).await.unwrap();
    assert!(admins.companies.contains(&id));
    assert_eq!(admins.archived_companies, 1);

    repo.depopulate_link_in_team(&TEAM, &SAM_MAILBOX)
        .await
        .unwrap();
    assert_eq!(existing(&pool, &[id, person(1, 1), person(1, 2)]).await, 3);
    let company = sqlx::query!(
        "SELECT hidden, email_sync, archive_preserves_email FROM crm_companies WHERE id = $1",
        id,
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(company.hidden);
    assert!(company.email_sync);
    assert!(company.archive_preserves_email);
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/mailbox_removal.sql")
)]
async fn private_restore_locks_private_records_before_planning_and_maps_contention(pool: PgPool) {
    use crate::companies_repo::ContactWriteGate;
    use std::sync::Arc;
    use std::time::Duration;

    let base_repo = CompaniesRepositoryImpl::new(pool.clone());
    let removed = base_repo
        .remove(
            &scope(SAM, false),
            &sams_mailbox(),
            &command(&base_repo, SAM_MAILBOX, false).await,
        )
        .await
        .unwrap();
    let removal_id = removed.removal_id.unwrap();

    // Mark `friend(1)` (`friend1@personal.example`) as a private snapshot owned by SAM.
    sqlx::query(
        "UPDATE crm_removed_records
         SET snapshot = jsonb_set(snapshot, '{contact}', (snapshot->'contact') || jsonb_build_object('visibility', 'private', 'user_id', $3::text))
         WHERE removal_id = $1 AND record_id = $2",
    )
    .bind(removal_id)
    .bind(friend(1))
    .bind(SAM)
    .execute(&pool)
    .await
    .unwrap();

    // 1. Holding exclusive `crm-private-records:{team}` past the 5s `lock_timeout`
    // maps to retryable `RemovalError::Crm(CrmError::Contended)` rather than 500.
    let mut lock_holder = pool.begin().await.unwrap();
    CompaniesRepositoryImpl::lock_private_records(&mut lock_holder, TEAM, true)
        .await
        .unwrap();
    let contended = base_repo
        .restore(
            &scope(SAM, false),
            removal_id,
            Some(&[RemovedRecord::Contact { id: friend(1) }]),
        )
        .await;
    lock_holder.rollback().await.unwrap();
    assert!(
        matches!(contended, Err(RemovalError::Crm(CrmError::Contended))),
        "expected Contended on private-records lock timeout, got {contended:?}"
    );

    // 2. Interleaving race: KIM creates a Team contact at `friend1@personal.example`
    // (holding shared `crm-private-records:{team}`, uncommitted) while SAM restores
    // private `friend(1)`. Restore must acquire exclusive `crm-email:{team}` first,
    // wait for exclusive `crm-private-records:{team}` BEFORE `plan_restore`, and
    // skip `friend(1)` once KIM commits instead of restoring a second holder.
    let mut kim_create_tx = pool.begin().await.unwrap();
    CompaniesRepositoryImpl::lock_private_records(&mut kim_create_tx, TEAM, false)
        .await
        .unwrap();
    let kim_contact_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO crm_contacts (id, team_id, email, name, manually_created, first_interaction, last_interaction, created_by)
         VALUES ($1, $2, 'friend1@personal.example', 'Kim Team Holder', TRUE, now(), now(), $3)",
    )
    .bind(kim_contact_id)
    .bind(TEAM)
    .bind(KIM)
    .execute(&mut *kim_create_tx)
    .await
    .unwrap();

    let gate = Arc::new(ContactWriteGate::default());
    let plan_gate = Arc::new(ContactWriteGate::default());
    let gated_repo = CompaniesRepositoryImpl::new(pool.clone())
        .with_before_restore_private_lock(gate.clone())
        .with_before_plan_restore(plan_gate.clone());
    let restore_task = tokio::spawn(async move {
        gated_repo
            .restore(
                &scope(SAM, false),
                removal_id,
                Some(&[RemovedRecord::Contact { id: friend(1) }]),
            )
            .await
    });

    tokio::time::timeout(Duration::from_secs(5), gate.entered.notified())
        .await
        .expect("restore should reach private-records lock before planning");

    // Verify restore already holds exclusive `crm-email:{team}` before taking
    // exclusive `crm-private-records:{team}` (IR-4 lock-order invariant).
    let mut probe_tx = pool.begin().await.unwrap();
    let email_lock_free: bool =
        sqlx::query_scalar("SELECT pg_try_advisory_xact_lock_shared(hashtextextended($1, 0))")
            .bind(format!("crm-email:{TEAM}"))
            .fetch_one(&mut *probe_tx)
            .await
            .unwrap();
    probe_tx.rollback().await.unwrap();
    assert!(
        !email_lock_free,
        "restore must hold exclusive crm-email:{{team}} before taking crm-private-records:{{team}}"
    );

    // KIM commits her Team contact before restore acquires `crm-private-records:{team}`.
    kim_create_tx.commit().await.unwrap();
    gate.resume.notify_one();

    // Pause immediately before `plan_restore` and prove `crm-private-records:{team}`
    // is ALREADY held exclusively before conflict planning starts.
    tokio::time::timeout(Duration::from_secs(5), plan_gate.entered.notified())
        .await
        .expect("restore should acquire private-records lock before plan_restore");
    let mut private_probe_tx = pool.begin().await.unwrap();
    let private_lock_free: bool =
        sqlx::query_scalar("SELECT pg_try_advisory_xact_lock_shared(hashtextextended($1, 0))")
            .bind(format!("crm-private-records:{TEAM}"))
            .fetch_one(&mut *private_probe_tx)
            .await
            .unwrap();
    private_probe_tx.rollback().await.unwrap();
    assert!(
        !private_lock_free,
        "restore must hold exclusive crm-private-records:{{team}} before plan_restore runs"
    );
    plan_gate.resume.notify_one();

    let outcome = restore_task.await.unwrap().unwrap();
    assert!(outcome.restored_contacts.is_empty(), "{outcome:?}");
    assert_eq!(outcome.skipped_contacts, 1);

    let holders: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT ct.id, ct.visibility
         FROM crm_contact_emails ce
         JOIN crm_contacts ct ON ct.id = ce.contact_id
         WHERE ce.team_id = $1 AND ce.email = 'friend1@personal.example'",
    )
    .bind(TEAM)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(holders, vec![(kim_contact_id, "team".to_owned())]);
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/mailbox_removal.sql")
)]
async fn a_person_whose_private_company_is_gone_stays_in_the_trash(pool: PgPool) {
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let removal_id = repo
        .remove(
            &scope(SAM, false),
            &sams_mailbox(),
            &command(&repo, SAM_MAILBOX, false).await,
        )
        .await
        .unwrap()
        .removal_id
        .unwrap();
    let parents: Vec<(Uuid, Option<String>)> = sqlx::query_as(
        "SELECT record_id, snapshot->>'parent_visibility' FROM crm_removed_records
         WHERE removal_id = $1 AND record_id = ANY($2) ORDER BY record_id",
    )
    .bind(removal_id)
    .bind([person(4, 1), person(5, 2)])
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        parents,
        [
            (person(4, 1), Some("team".to_owned())),
            (person(5, 2), Some("team".to_owned())),
        ]
    );

    // Delta and epsilon were private to Sam when their people were removed.
    // Delta is gone since; epsilon is still in CRM.
    sqlx::query(
        "UPDATE crm_removed_records
         SET snapshot = snapshot || jsonb_build_object('parent_visibility', 'private')
         WHERE removal_id = $1 AND record_id = ANY($2)",
    )
    .bind(removal_id)
    .bind([person(4, 1), person(5, 2)])
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query("UPDATE crm_companies SET visibility = 'private', user_id = $2 WHERE id = $1")
        .bind(company(5))
        .bind(SAM)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM crm_companies WHERE id = $1")
        .bind(company(4))
        .execute(&pool)
        .await
        .unwrap();

    let restored = repo
        .restore(&scope(SAM, false), removal_id, None)
        .await
        .unwrap();
    assert_eq!(restored.restored_companies, [company(2)]);
    assert_eq!(
        restored.restored_contacts,
        sorted(vec![
            person(2, 1),
            person(2, 2),
            person(5, 2),
            friend(1),
            friend(10)
        ])
    );
    assert_eq!(
        (
            restored.skipped_companies,
            restored.skipped_contacts,
            restored.remaining_companies,
            restored.remaining_contacts
        ),
        (0, 0, 0, 1)
    );
    assert_eq!(existing(&pool, &[person(4, 1)]).await, 0);
    let epsilon = sqlx::query_scalar!(
        "SELECT company_id FROM crm_contacts WHERE id = $1",
        person(5, 2)
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(epsilon, Some(company(5)));

    let again = repo
        .restore(
            &scope(SAM, false),
            removal_id,
            Some(&[RemovedRecord::Contact { id: person(4, 1) }]),
        )
        .await
        .unwrap();
    assert!(again.restored_contacts.is_empty());
    assert_eq!((again.skipped_contacts, again.remaining_contacts), (0, 1));
    assert_eq!(existing(&pool, &[person(4, 1)]).await, 0);
}
