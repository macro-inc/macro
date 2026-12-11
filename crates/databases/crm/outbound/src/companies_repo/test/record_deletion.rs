use macro_db_migrator::MACRO_DB_MIGRATIONS;
use sqlx::PgPool;
use uuid::Uuid;

#[cfg(feature = "trash_purge")]
use super::helpers::purge_trash;
use crate::companies_repo::CompaniesRepositoryImpl;
use crm_core::mailbox_removal::{
    RemovalError, RemovalKind, RemovalScope, RemovedRecord, RestoreConflict, RestoreConflictReason,
    deletion::{DeletionCommand, DeletionSet, MAX_DELETE_CASCADE},
    service::MailboxRemovalRepository,
};
use crm_core::model::{CrmError, CrmPermissionRole};

const TEAM: Uuid = Uuid::from_u128(0x7e000000_0000_0000_0000_000000000001);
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

fn scope(actor: &str) -> RemovalScope {
    RemovalScope {
        team_id: TEAM,
        actor: actor.into(),
        admin: actor == ADMIN,
    }
}

fn companies(ids: &[Uuid]) -> Vec<RemovedRecord> {
    ids.iter()
        .map(|&id| RemovedRecord::Company { id })
        .collect()
}

fn command(records: Vec<RemovedRecord>, set: &DeletionSet, block_domains: bool) -> DeletionCommand {
    DeletionCommand {
        records,
        revision: set.revision(),
        request_key: Uuid::now_v7(),
        block_domains,
    }
}

/// Every row a deletion takes or adds, as stored, without edit times.
async fn state(pool: &PgPool) -> serde_json::Value {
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
               'phones', (SELECT jsonb_agg(to_jsonb(p.*) ORDER BY p.contact_id, p.phone)
                          FROM crm_contact_phones p JOIN crm_contacts c ON c.id = p.contact_id
                          WHERE c.team_id = $1),
               'contact_aliases', (SELECT jsonb_agg(to_jsonb(a.*) ORDER BY a.retired_id)
                                   FROM crm_contact_aliases a),
               'company_aliases', (SELECT jsonb_agg(to_jsonb(a.*) ORDER BY a.retired_id)
                                   FROM crm_company_aliases a),
               'deal_copies', (SELECT jsonb_agg(to_jsonb(d.*) ORDER BY d.company_id)
                               FROM crm_company_deal_copies d),
               'blocked', (SELECT jsonb_agg(jsonb_build_object('domain', domain,
                                    'archive_company_id', archive_company_id) ORDER BY domain)
                           FROM crm_blocked_domains WHERE team_id = $1)
           ) AS "state!""#,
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

async fn blocks(pool: &PgPool) -> Vec<(String, Option<Uuid>, Option<Uuid>)> {
    sqlx::query!(
        "SELECT domain, archive_company_id, removal_id FROM crm_blocked_domains
         WHERE team_id = $1 ORDER BY domain",
        TEAM,
    )
    .fetch_all(pool)
    .await
    .unwrap()
    .into_iter()
    .map(|row| (row.domain, row.archive_company_id, row.removal_id))
    .collect()
}

const CONTACT_NOTE: Uuid = Uuid::from_u128(0xd0000000_0000_0000_0000_000000000001);
const COMPANY_NOTE: Uuid = Uuid::from_u128(0xd0000000_0000_0000_0000_000000000002);

/// A reply in company 10's discussion that mentions a document.
async fn add_reply_with_a_mention(pool: &PgPool) -> Uuid {
    let reply = Uuid::from_u128(0xd0000000_0000_0000_0000_000000000003);
    sqlx::query!(
        r#"INSERT INTO comms_messages (id, sender_id, content, parent_entity_type, parent_entity_id, thread_id)
           VALUES ($1, $2, 'Sent the quote', 'crm_company', 'c0000000-0000-0000-0000-000000000010', $3)"#,
        reply,
        ADMIN,
        COMPANY_NOTE,
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"INSERT INTO comms_entity_mentions (id, entity_type, entity_id, source_entity_type, source_entity_id)
           VALUES ($1, 'document', 'quote', 'message', $2)"#,
        Uuid::now_v7(),
        reply.to_string(),
    )
    .execute(pool)
    .await
    .unwrap();
    reply
}

async fn discussions(pool: &PgPool) -> serde_json::Value {
    sqlx::query_scalar!(
        r#"SELECT jsonb_build_object(
               'messages', (SELECT jsonb_agg(to_jsonb(m.*) ORDER BY m.id) FROM comms_messages m),
               'threads', (SELECT jsonb_agg(to_jsonb(t.*) ORDER BY t.root_id) FROM comms_message_threads t),
               'mentions', (SELECT jsonb_agg(to_jsonb(e.*) ORDER BY e.id) FROM comms_entity_mentions e)
           ) AS "discussions!""#,
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn message_parents(pool: &PgPool) -> Vec<(Uuid, String)> {
    sqlx::query!("SELECT id, parent_entity_type FROM comms_messages ORDER BY id")
        .fetch_all(pool)
        .await
        .unwrap()
        .into_iter()
        .map(|row| (row.id, row.parent_entity_type))
        .collect()
}

/// The rows a delete cascades to that the Trash copy did not keep before:
/// a phone, the old ids merges retired, a deal copy and an archive's block.
async fn add_cascading_rows(pool: &PgPool) {
    sqlx::query!(
        r#"INSERT INTO crm_contact_phones (contact_id, phone, source)
           VALUES ('a000000c-0000-0000-0000-000000000001', '+14155550100', 'manual')"#
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"INSERT INTO crm_company_deal_copies (company_id, pipeline_id, row_id, copied, source_values, stage_label)
           VALUES ('c0000000-0000-0000-0000-00000000000c', 'db000000-0000-0000-0000-0000000000aa',
                   'db000000-0000-0000-0000-0000000000ab', TRUE, '{"stage": "s"}', 'Lead')"#
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"INSERT INTO crm_blocked_domains (team_id, domain, archive_company_id)
           VALUES ('7e000000-0000-0000-0000-000000000001', 'alpha.example',
                   'c0000000-0000-0000-0000-000000000001')"#
    )
    .execute(pool)
    .await
    .unwrap();
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/mailbox_removal.sql")
)]
async fn a_deletion_takes_companies_with_their_people_and_a_restore_brings_back_every_row(
    pool: PgPool,
) {
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    add_cascading_rows(&pool).await;
    // The archived company 01, company 02, company 0c that another was
    // merged into, and a person another was merged into.
    let records: Vec<RemovedRecord> = companies(&[company(0xc), company(1), company(2)])
        .into_iter()
        .chain([RemovedRecord::Contact { id: friend(4) }])
        .collect();
    let before = state(&pool).await;
    let set = repo.deletion_set(&scope(ADMIN), &records).await.unwrap();
    assert_eq!(set.companies, [company(1), company(2), company(0xc)]);
    let mut people = vec![
        person(1, 1),
        person(1, 2),
        person(2, 1),
        person(2, 2),
        person(0xc, 1),
        friend(4),
    ];
    people.sort_unstable();
    assert_eq!(set.contacts, people);
    // The archived company's own block goes with it, so its domain is offered.
    assert_eq!(set.domains, ["alpha.example", "beta.example", "mu.example"]);
    assert_eq!(set.synced_companies, 3);
    assert_eq!(set.discussions, 0);

    let deleted = repo
        .delete_records(&scope(ADMIN), &command(records.clone(), &set, true))
        .await
        .unwrap();
    assert!(!deleted.replayed);
    let outcome = deleted.outcome;
    assert_eq!(outcome.companies, set.companies);
    assert_eq!(outcome.contacts, set.contacts);
    assert_eq!(outcome.blocked_domains, set.domains);
    let gone: Vec<Uuid> = set.companies.iter().chain(&set.contacts).copied().collect();
    assert_eq!(existing(&pool, &gone).await, 0);
    assert_eq!(
        blocks(&pool).await,
        [
            ("alpha.example".into(), None, Some(outcome.removal_id)),
            ("beta.example".into(), None, Some(outcome.removal_id)),
            ("blocked.example".into(), None, None),
            ("mu.example".into(), None, Some(outcome.removal_id)),
        ]
    );
    let trash = repo.removals(TEAM, None).await.unwrap();
    assert_eq!(trash.len(), 1);
    assert_eq!(trash[0].kind, RemovalKind::Deletion);
    assert_eq!(
        (trash[0].link_id, trash[0].mailbox.as_deref()),
        (None, None)
    );
    assert_eq!((trash[0].companies, trash[0].contacts), (3, 6));
    assert_eq!(trash[0].removed_by, ADMIN);
    let detail = repo
        .removal(TEAM, outcome.removal_id, None)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(detail.companies.len(), 3);

    let restored = repo
        .restore(&scope(ADMIN), outcome.removal_id, None)
        .await
        .unwrap();
    assert_eq!(restored.restored_companies, set.companies);
    assert_eq!(restored.restored_contacts, set.contacts);
    assert_eq!(state(&pool).await, before);
    assert!(repo.removals(TEAM, None).await.unwrap().is_empty());
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/mailbox_removal.sql")
)]
async fn an_explicit_block_of_the_same_domain_outlives_the_deletions_restore(pool: PgPool) {
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let records = companies(&[company(2)]);
    let set = repo.deletion_set(&scope(ADMIN), &records).await.unwrap();
    let outcome = repo
        .delete_records(&scope(ADMIN), &command(records, &set, true))
        .await
        .unwrap()
        .outcome;
    assert_eq!(outcome.blocked_domains, ["beta.example"]);
    repo.set_domain_blocked(&TEAM, "beta.example", true, Some(ADMIN))
        .await
        .unwrap();
    repo.restore(&scope(ADMIN), outcome.removal_id, None)
        .await
        .unwrap();
    assert_eq!(
        blocks(&pool).await,
        [
            ("beta.example".into(), None, None),
            ("blocked.example".into(), None, None),
        ]
    );
}

#[cfg(feature = "trash_purge")]
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/mailbox_removal.sql")
)]
async fn a_purged_deletions_blocks_stay_as_ordinary_blocks(pool: PgPool) {
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let records = companies(&[company(2)]);
    let set = repo.deletion_set(&scope(ADMIN), &records).await.unwrap();
    repo.delete_records(&scope(ADMIN), &command(records, &set, true))
        .await
        .unwrap();
    let later = chrono::Utc::now() + chrono::Duration::days(31);
    assert_eq!(purge_trash(&pool, later).await.purged, 1);
    assert_eq!(
        blocks(&pool).await,
        [
            ("beta.example".into(), None, None),
            ("blocked.example".into(), None, None),
        ]
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/mailbox_removal.sql")
)]
async fn only_the_teams_delete_role_deletes_and_restores_deletions(pool: PgPool) {
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let records = companies(&[company(2)]);
    assert!(matches!(
        repo.deletion_set(&scope(SAM), &records).await,
        Err(RemovalError::DeletionPermissionRequired(
            CrmPermissionRole::Admin
        ))
    ));
    let set = repo.deletion_set(&scope(ADMIN), &records).await.unwrap();
    assert!(matches!(
        repo.delete_records(&scope(SAM), &command(records.clone(), &set, false))
            .await,
        Err(RemovalError::DeletionPermissionRequired(
            CrmPermissionRole::Admin
        ))
    ));

    // Kim becomes an admin; the team then lets only owners delete.
    sqlx::query!(
        "UPDATE team_user SET team_role = 'admin' WHERE team_id = $1 AND user_id = $2",
        TEAM,
        KIM
    )
    .execute(&pool)
    .await
    .unwrap();
    let deleted = repo
        .delete_records(&scope(KIM), &command(records.clone(), &set, false))
        .await
        .unwrap()
        .outcome;
    sqlx::query!(
        r#"INSERT INTO team_crm_settings (team_id, delete_records_role) VALUES ($1, 'owner')
           ON CONFLICT (team_id) DO UPDATE SET delete_records_role = 'owner'"#,
        TEAM
    )
    .execute(&pool)
    .await
    .unwrap();
    assert!(matches!(
        repo.restore(&scope(KIM), deleted.removal_id, None).await,
        Err(RemovalError::DeletionPermissionRequired(
            CrmPermissionRole::Owner
        ))
    ));
    assert!(matches!(
        repo.deletion_set(&scope(KIM), &companies(&[company(3)]))
            .await,
        Err(RemovalError::DeletionPermissionRequired(
            CrmPermissionRole::Owner
        ))
    ));
    repo.restore(&scope(ADMIN), deleted.removal_id, None)
        .await
        .unwrap();
    assert_eq!(existing(&pool, &[company(2)]).await, 1);
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/mailbox_removal.sql")
)]
async fn a_changed_set_is_refused_and_a_retry_gets_the_first_deletion(pool: PgPool) {
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let records = companies(&[company(2)]);
    let set = repo.deletion_set(&scope(ADMIN), &records).await.unwrap();
    let first = command(records.clone(), &set, false);
    sqlx::query!(
        r#"INSERT INTO crm_contacts (id, company_id, email, team_id, first_interaction, last_interaction)
           VALUES ('a0000002-0000-0000-0000-000000000003', $1, 'new@beta.example', $2,
                   '2026-01-01', '2026-02-01')"#,
        company(2),
        TEAM,
    )
    .execute(&pool)
    .await
    .unwrap();
    assert!(matches!(
        repo.delete_records(&scope(ADMIN), &first).await,
        Err(RemovalError::PreviewStale)
    ));
    assert_eq!(existing(&pool, &[company(2)]).await, 1);

    let set = repo.deletion_set(&scope(ADMIN), &records).await.unwrap();
    let again = command(records, &set, false);
    let deleted = repo.delete_records(&scope(ADMIN), &again).await.unwrap();
    let replayed = repo.delete_records(&scope(ADMIN), &again).await.unwrap();
    assert!(replayed.replayed);
    assert_eq!(replayed.outcome, deleted.outcome);
    let other = DeletionCommand {
        records: companies(&[company(3)]),
        ..again
    };
    assert!(matches!(
        repo.delete_records(&scope(ADMIN), &other).await,
        Err(RemovalError::RequestReused)
    ));
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/mailbox_removal.sql")
)]
async fn a_deletion_keeps_its_records_discussions_in_the_trash_and_a_restore_brings_them_back(
    pool: PgPool,
) {
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let reply = add_reply_with_a_mention(&pool).await;
    // Company 10 has a discussion, as does person 1 of company 05.
    let records = companies(&[company(0x10), company(5)]);
    let before = (state(&pool).await, discussions(&pool).await);
    let set = repo.deletion_set(&scope(ADMIN), &records).await.unwrap();
    assert_eq!(set.discussions, 2);

    let removal_id = repo
        .delete_records(&scope(ADMIN), &command(records, &set, false))
        .await
        .unwrap()
        .outcome
        .removal_id;
    assert_eq!(
        existing(&pool, &[company(0x10), company(5), person(5, 1)]).await,
        0
    );
    assert_eq!(
        message_parents(&pool).await,
        [
            (CONTACT_NOTE, "crm_contact_removed".to_owned()),
            (COMPANY_NOTE, "crm_company_removed".to_owned()),
            (reply, "crm_company_removed".to_owned()),
        ]
    );

    repo.restore(&scope(ADMIN), removal_id, None).await.unwrap();
    assert_eq!((state(&pool).await, discussions(&pool).await), before);
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/mailbox_removal.sql")
)]
async fn a_preview_counts_a_discussion_only_while_one_of_its_messages_is_left(pool: PgPool) {
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let records = companies(&[company(0x10)]);
    sqlx::query!(
        "UPDATE comms_messages SET deleted_at = now() WHERE id = $1",
        COMPANY_NOTE
    )
    .execute(&pool)
    .await
    .unwrap();
    let set = repo.deletion_set(&scope(ADMIN), &records).await.unwrap();
    assert_eq!(set.discussions, 0);

    add_reply_with_a_mention(&pool).await;
    let set = repo.deletion_set(&scope(ADMIN), &records).await.unwrap();
    assert_eq!(set.discussions, 1);
}

#[cfg(feature = "trash_purge")]
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/mailbox_removal.sql")
)]
async fn a_purge_deletes_the_parked_discussions_with_the_mentions_in_them(pool: PgPool) {
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let reply = add_reply_with_a_mention(&pool).await;
    let records = companies(&[company(0x10)]);
    let set = repo.deletion_set(&scope(ADMIN), &records).await.unwrap();
    repo.delete_records(&scope(ADMIN), &command(records, &set, false))
        .await
        .unwrap();

    let later = chrono::Utc::now() + chrono::Duration::days(31);
    assert_eq!(purge_trash(&pool, later).await.purged, 1);
    assert_eq!(
        message_parents(&pool).await,
        [(CONTACT_NOTE, "crm_contact".to_owned())]
    );
    let left: i64 = sqlx::query_scalar!(
        r#"SELECT (SELECT count(*) FROM comms_message_threads WHERE root_id = $1)
                + (SELECT count(*) FROM comms_entity_mentions WHERE source_entity_id = $2) AS "n!""#,
        COMPANY_NOTE,
        reply.to_string(),
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(left, 0);
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/mailbox_removal.sql")
)]
async fn a_copy_a_restore_leaves_in_the_trash_keeps_its_discussion_parked(pool: PgPool) {
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let records = vec![RemovedRecord::Contact { id: person(5, 1) }];
    let set = repo.deletion_set(&scope(ADMIN), &records).await.unwrap();
    let removal_id = repo
        .delete_records(&scope(ADMIN), &command(records, &set, false))
        .await
        .unwrap()
        .outcome
        .removal_id;
    let typed = Uuid::now_v7();
    sqlx::query!(
        r#"INSERT INTO crm_contacts (id, email, team_id, manually_created, first_interaction, last_interaction)
           VALUES ($1, 'person1@epsilon.example', $2, TRUE, '2026-03-01', '2026-03-01')"#,
        typed,
        TEAM
    )
    .execute(&pool)
    .await
    .unwrap();

    let restored = repo.restore(&scope(ADMIN), removal_id, None).await.unwrap();
    assert_eq!(restored.skipped_contacts, 1);
    assert_eq!(
        message_parents(&pool).await,
        [
            (CONTACT_NOTE, "crm_contact_removed".to_owned()),
            (COMPANY_NOTE, "crm_company".to_owned()),
        ]
    );

    sqlx::query!("DELETE FROM crm_contacts WHERE id = $1", typed)
        .execute(&pool)
        .await
        .unwrap();
    repo.restore(&scope(ADMIN), removal_id, None).await.unwrap();
    assert_eq!(
        message_parents(&pool).await,
        [
            (CONTACT_NOTE, "crm_contact".to_owned()),
            (COMPANY_NOTE, "crm_company".to_owned()),
        ]
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/mailbox_removal.sql")
)]
async fn records_out_of_reach_are_refused(pool: PgPool) {
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    // Another team's company, or one that is gone.
    assert!(matches!(
        repo.deletion_set(&scope(ADMIN), &companies(&[Uuid::now_v7()]))
            .await,
        Err(RemovalError::RecordsUnavailable)
    ));
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/mailbox_removal.sql")
)]
async fn the_preview_counts_pipelines_and_offers_only_domains_a_block_may_take(pool: PgPool) {
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    // The fixture's table becomes a pipeline whose records are its first
    // column: row 03 names company 0f, row 05 person 7.
    sqlx::query!(
        r#"INSERT INTO crm_pipeline_entities (id, team_id, database_id, name, user_id, table_id, primary_column_id)
           VALUES ('db300000-0000-0000-0000-000000000001', $1, 'db000000-0000-0000-0000-000000000001',
                   'Deals', $2, 'db100000-0000-0000-0000-000000000001', 'db200000-0000-0000-0000-000000000001')"#,
        TEAM,
        ADMIN,
    )
    .execute(&pool)
    .await
    .unwrap();
    let set = repo
        .deletion_set(
            &scope(ADMIN),
            &[
                RemovedRecord::Company { id: company(0xf) },
                RemovedRecord::Contact { id: friend(7) },
            ],
        )
        .await
        .unwrap();
    assert_eq!(set.pipelines, 1);
    assert_eq!(set.domains, ["omicron.example"]);

    // A domain a member's mailbox uses, or one the team already blocks, is
    // never offered.
    sqlx::query!(
        "UPDATE crm_domains SET domain = 'removal.example' WHERE company_id = $1",
        company(2)
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        "UPDATE crm_domains SET domain = 'blocked.example' WHERE company_id = $1",
        company(3)
    )
    .execute(&pool)
    .await
    .unwrap();
    let set = repo
        .deletion_set(&scope(ADMIN), &companies(&[company(2), company(3)]))
        .await
        .unwrap();
    assert!(set.domains.is_empty());
    assert_eq!(set.pipelines, 0);
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/mailbox_removal.sql")
)]
async fn a_restore_leaves_a_deletions_conflicting_copies_and_their_block_in_the_trash(
    pool: PgPool,
) {
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let records: Vec<RemovedRecord> = companies(&[company(2), company(3)])
        .into_iter()
        .chain([RemovedRecord::Contact { id: friend(1) }])
        .collect();
    let set = repo.deletion_set(&scope(ADMIN), &records).await.unwrap();
    let removal_id = repo
        .delete_records(&scope(ADMIN), &command(records, &set, true))
        .await
        .unwrap()
        .outcome
        .removal_id;
    // Meanwhile CRM has company 03's domain and friend 1's address again.
    let synced = Uuid::now_v7();
    sqlx::query!(
        r#"INSERT INTO crm_companies (id, team_id, first_interaction, last_interaction)
           VALUES ($1, $2, '2026-03-01', '2026-03-01')"#,
        synced,
        TEAM
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        "INSERT INTO crm_domains (company_id, team_id, domain) VALUES ($1, $2, 'gamma.example')",
        synced,
        TEAM
    )
    .execute(&pool)
    .await
    .unwrap();
    let typed = Uuid::now_v7();
    sqlx::query!(
        r#"INSERT INTO crm_contacts (id, email, team_id, manually_created, first_interaction, last_interaction)
           VALUES ($1, 'friend1@personal.example', $2, TRUE, '2026-03-01', '2026-03-01')"#,
        typed,
        TEAM
    )
    .execute(&pool)
    .await
    .unwrap();

    let restored = repo.restore(&scope(ADMIN), removal_id, None).await.unwrap();
    assert_eq!(restored.restored_companies, [company(2)]);
    assert_eq!(restored.restored_contacts, [person(2, 1), person(2, 2)]);
    assert_eq!(
        (restored.skipped_companies, restored.skipped_contacts),
        (1, 2)
    );
    assert_eq!(
        restored.conflicts,
        [
            RestoreConflict {
                record: RemovedRecord::Company { id: company(3) },
                reason: RestoreConflictReason::DomainInUse,
            },
            RestoreConflict {
                record: RemovedRecord::Contact { id: person(3, 1) },
                reason: RestoreConflictReason::CompanyLeftOut,
            },
            RestoreConflict {
                record: RemovedRecord::Contact { id: friend(1) },
                reason: RestoreConflictReason::AddressInUse,
            },
        ]
    );
    assert_eq!(
        (restored.remaining_companies, restored.remaining_contacts),
        (1, 2)
    );
    let trash = repo.removals(TEAM, None).await.unwrap();
    assert_eq!(
        trash
            .iter()
            .map(|r| (r.id, r.companies, r.contacts))
            .collect::<Vec<_>>(),
        [(removal_id, 1, 2)]
    );
    // Only the restored company's block lifts.
    assert_eq!(
        blocks(&pool).await,
        [
            ("blocked.example".into(), None, None),
            ("gamma.example".into(), None, Some(removal_id)),
        ]
    );

    // Once CRM lets go of them, they come back and so does their mail.
    sqlx::query!("DELETE FROM crm_companies WHERE id = $1", synced)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query!("DELETE FROM crm_contacts WHERE id = $1", typed)
        .execute(&pool)
        .await
        .unwrap();
    let restored = repo.restore(&scope(ADMIN), removal_id, None).await.unwrap();
    assert_eq!(restored.restored_companies, [company(3)]);
    assert_eq!(restored.restored_contacts, [person(3, 1), friend(1)]);
    assert!(restored.conflicts.is_empty());
    assert_eq!(
        blocks(&pool).await,
        [("blocked.example".into(), None, None)]
    );
    assert!(repo.removals(TEAM, None).await.unwrap().is_empty());
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/mailbox_removal.sql")
)]
async fn a_retried_deletion_after_its_restore_answers_as_before_and_deletes_nothing(pool: PgPool) {
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let records = companies(&[company(2), company(3)]);
    let set = repo.deletion_set(&scope(ADMIN), &records).await.unwrap();
    let request = command(records, &set, true);
    let first = repo
        .delete_records(&scope(ADMIN), &request)
        .await
        .unwrap()
        .outcome;
    assert_eq!(first.blocked_domains, ["beta.example", "gamma.example"]);

    let some = [RemovedRecord::Company { id: company(2) }];
    repo.restore(&scope(ADMIN), first.removal_id, Some(&some[..]))
        .await
        .unwrap();
    let retry = repo.delete_records(&scope(ADMIN), &request).await.unwrap();
    assert!(retry.replayed);
    assert_eq!(retry.outcome, first);
    assert_eq!(existing(&pool, &[company(2)]).await, 1);

    repo.restore(&scope(ADMIN), first.removal_id, None)
        .await
        .unwrap();
    let retry = repo.delete_records(&scope(ADMIN), &request).await.unwrap();
    assert!(retry.replayed);
    assert_eq!(retry.outcome, first);
    assert_eq!(existing(&pool, &[company(2), company(3)]).await, 2);
    assert_eq!(
        blocks(&pool).await,
        [("blocked.example".into(), None, None)]
    );
    // The restored deletion is out of the Trash.
    assert!(repo.removals(TEAM, None).await.unwrap().is_empty());
    assert!(
        repo.removal(TEAM, first.removal_id, None)
            .await
            .unwrap()
            .is_none()
    );
    assert!(matches!(
        repo.restore(&scope(ADMIN), first.removal_id, None).await,
        Err(RemovalError::RemovalUnavailable)
    ));
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/mailbox_removal.sql")
)]
async fn a_deletion_past_the_cap_on_records_and_their_people_is_refused(pool: PgPool) {
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let records = companies(&[company(2)]);
    let set = repo.deletion_set(&scope(ADMIN), &records).await.unwrap();
    // With the company and its two people, one past the cap.
    sqlx::query!(
        r#"INSERT INTO crm_contacts (id, company_id, email, team_id, first_interaction, last_interaction)
           SELECT gen_random_uuid(), $1, 'staff' || n || '@beta.example', $2, '2026-03-01', '2026-03-01'
           FROM generate_series(1, $3::int - 2) AS n"#,
        company(2),
        TEAM,
        i32::try_from(MAX_DELETE_CASCADE).unwrap(),
    )
    .execute(&pool)
    .await
    .unwrap();
    assert!(matches!(
        repo.deletion_set(&scope(ADMIN), &records).await,
        Err(RemovalError::DeletionTooLarge)
    ));
    assert!(matches!(
        repo.delete_records(&scope(ADMIN), &command(records, &set, false))
            .await,
        Err(RemovalError::DeletionTooLarge)
    ));
    assert_eq!(existing(&pool, &[company(2)]).await, 1);
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/mailbox_removal.sql")
)]
async fn a_deletion_that_waits_past_the_lock_timeout_is_contended(pool: PgPool) {
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let records = companies(&[company(2)]);
    let set = repo.deletion_set(&scope(ADMIN), &records).await.unwrap();
    let mut holder = pool.begin().await.unwrap();
    sqlx::query!(
        "SELECT pg_advisory_xact_lock(hashtextextended($1, 0))",
        format!("crm-email:{TEAM}")
    )
    .execute(&mut *holder)
    .await
    .unwrap();
    assert!(matches!(
        repo.delete_records(&scope(ADMIN), &command(records, &set, false))
            .await,
        Err(RemovalError::Crm(CrmError::Contended))
    ));
    holder.rollback().await.unwrap();
    assert_eq!(existing(&pool, &[company(2)]).await, 1);
}
