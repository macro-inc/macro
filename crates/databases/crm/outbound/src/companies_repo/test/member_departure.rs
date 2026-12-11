//! A member's private records when their membership ends: the `team_user`
//! trigger makes them Team, and a restore brings back a former member's
//! private copies Team.

use std::sync::Arc;
use std::time::Duration;

use macro_db_migrator::MACRO_DB_MIGRATIONS;
use sqlx::PgPool;
use uuid::Uuid;

use crate::companies_repo::{CompaniesRepositoryImpl, ContactWriteGate};
use crm_core::mailbox_removal::{
    RemovalCommand, RemovalScope, SharedMailbox, service::MailboxRemovalRepository,
};

const TEAM: Uuid = Uuid::from_u128(0x7e000000_0000_0000_0000_000000000001);
const SAM_MAILBOX: Uuid = Uuid::from_u128(0x11000000_0000_0000_0000_000000000001);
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

fn team() -> (String, Option<String>) {
    ("team".to_owned(), None)
}

fn private_to(owner: &str) -> (String, Option<String>) {
    ("private".to_owned(), Some(owner.to_owned()))
}

async fn make_private(pool: &PgPool, id: Uuid, owner: &str) {
    sqlx::query("UPDATE crm_companies SET visibility = 'private', user_id = $2 WHERE id = $1")
        .bind(id)
        .bind(owner)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("UPDATE crm_contacts SET visibility = 'private', user_id = $2 WHERE id = $1")
        .bind(id)
        .bind(owner)
        .execute(pool)
        .await
        .unwrap();
}

async fn visibility(pool: &PgPool, id: Uuid) -> (String, Option<String>) {
    sqlx::query_as(
        "SELECT visibility, user_id FROM crm_companies WHERE id = $1
         UNION ALL SELECT visibility, user_id FROM crm_contacts WHERE id = $1",
    )
    .bind(id)
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn leave(pool: &PgPool, user: &str) {
    sqlx::query("DELETE FROM team_user WHERE team_id = $1 AND user_id = $2")
        .bind(TEAM)
        .bind(user)
        .execute(pool)
        .await
        .unwrap();
}

async fn team_events(pool: &PgPool) -> i64 {
    sqlx::query_scalar(
        "SELECT count(*) FROM crm_email_policy_source_events
         WHERE team_id = $1 AND source_kind = 'team'",
    )
    .bind(TEAM)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// Sam's member removal of his own mailbox: beta (company 2) and its people,
/// among others, go to the Trash.
async fn remove_sams_mailbox(repo: &CompaniesRepositoryImpl) -> Uuid {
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
    repo.remove(&sams_scope(), &mailbox, &command)
        .await
        .unwrap()
        .removal_id
        .unwrap()
}

fn sams_scope() -> RemovalScope {
    RemovalScope {
        team_id: TEAM,
        actor: SAM.into(),
        admin: false,
    }
}

/// The Trash copy of `id` as it would be had `owner` kept it private.
async fn make_copy_private(pool: &PgPool, removal_id: Uuid, id: Uuid, owner: &str) {
    sqlx::query(
        "UPDATE crm_removed_records
         SET snapshot = jsonb_set(snapshot, ARRAY[record_type],
             snapshot->record_type || jsonb_build_object('visibility', 'private', 'user_id', $3::text))
         WHERE removal_id = $1 AND record_id = $2",
    )
    .bind(removal_id)
    .bind(id)
    .bind(owner)
    .execute(pool)
    .await
    .unwrap();
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn every_private_record_table_is_released_when_its_owner_leaves(pool: PgPool) {
    let tables: Vec<String> = sqlx::query_scalar(
        "SELECT table_name::text FROM information_schema.columns
         WHERE table_schema = 'public' AND table_name LIKE 'crm%' AND column_name = 'visibility'
         ORDER BY 1",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        tables,
        ["crm_companies", "crm_contacts"],
        "a table with private records joins crm_release_departed_member_records \
         and the owner check in restore_records"
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/mailbox_removal.sql")
)]
async fn a_member_leaving_makes_their_private_records_team(pool: PgPool) {
    make_private(&pool, company(2), SAM).await;
    make_private(&pool, friend(1), SAM).await;
    make_private(&pool, company(3), KIM).await;
    make_private(&pool, friend(2), KIM).await;

    leave(&pool, SAM).await;

    assert_eq!(visibility(&pool, company(2)).await, team());
    assert_eq!(visibility(&pool, friend(1)).await, team());
    assert_eq!(visibility(&pool, company(3)).await, private_to(KIM));
    assert_eq!(visibility(&pool, friend(2)).await, private_to(KIM));
    // Kim's sharing rules name records, so they are checked again.
    assert_eq!(team_events(&pool).await, 1);
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/mailbox_removal.sql")
)]
async fn a_member_leaving_without_private_records_changes_nothing(pool: PgPool) {
    make_private(&pool, company(3), KIM).await;

    leave(&pool, SAM).await;

    assert_eq!(visibility(&pool, company(3)).await, private_to(KIM));
    assert_eq!(team_events(&pool).await, 0);
}

/// Puts the owner checks before the membership cascade. Postgres runs a
/// deleted account's foreign-key actions in trigger-name order, which follows
/// the constraints' OIDs, so recreating the keys decides it.
async fn check_owners_before_ending_membership(pool: &PgPool) {
    for _ in 0..3 {
        for statement in [
            "ALTER TABLE crm_companies DROP CONSTRAINT crm_companies_visibility_owner_fk",
            r#"ALTER TABLE crm_companies ADD CONSTRAINT crm_companies_visibility_owner_fk
               FOREIGN KEY (user_id) REFERENCES "User"(id)"#,
            "ALTER TABLE crm_contacts DROP CONSTRAINT crm_contacts_visibility_owner_fk",
            r#"ALTER TABLE crm_contacts ADD CONSTRAINT crm_contacts_visibility_owner_fk
               FOREIGN KEY (user_id) REFERENCES "User"(id)"#,
            "ALTER TABLE team_user DROP CONSTRAINT team_user_user_id_fkey",
            r#"ALTER TABLE team_user ADD CONSTRAINT team_user_user_id_fkey
               FOREIGN KEY (user_id) REFERENCES "User"(id) ON UPDATE CASCADE ON DELETE CASCADE"#,
        ] {
            sqlx::query(statement).execute(pool).await.unwrap();
        }
        let last: String = sqlx::query_scalar(
            r#"SELECT c.conname::text FROM pg_trigger t JOIN pg_constraint c ON c.oid = t.tgconstraint
               WHERE t.tgrelid = '"User"'::regclass AND t.tgtype & 8 = 8
                 AND c.conname IN ('team_user_user_id_fkey', 'crm_companies_visibility_owner_fk',
                                   'crm_contacts_visibility_owner_fk')
               ORDER BY t.tgname DESC LIMIT 1"#,
        )
        .fetch_one(pool)
        .await
        .unwrap();
        if last == "team_user_user_id_fkey" {
            return;
        }
    }
    panic!("the membership cascade never sorted after the owner checks");
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/mailbox_removal.sql")
)]
async fn deleting_an_account_makes_its_private_records_team(pool: PgPool) {
    make_private(&pool, company(2), SAM).await;
    make_private(&pool, person(4, 1), SAM).await;
    check_owners_before_ending_membership(&pool).await;

    sqlx::query(r#"DELETE FROM "User" WHERE id = $1"#)
        .bind(SAM)
        .execute(&pool)
        .await
        .expect("a private record's owner can delete their account");

    assert_eq!(visibility(&pool, company(2)).await, team());
    assert_eq!(visibility(&pool, person(4, 1)).await, team());
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/mailbox_removal.sql")
)]
async fn deleting_a_team_takes_its_private_records(pool: PgPool) {
    make_private(&pool, company(2), SAM).await;

    sqlx::query("DELETE FROM team WHERE id = $1")
        .bind(TEAM)
        .execute(&pool)
        .await
        .unwrap();

    let left: i64 = sqlx::query_scalar("SELECT count(*) FROM crm_companies WHERE team_id = $1")
        .bind(TEAM)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(left, 0);
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/mailbox_removal.sql")
)]
async fn a_former_members_private_copies_come_back_team(pool: PgPool) {
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let removal_id = remove_sams_mailbox(&repo).await;
    make_copy_private(&pool, removal_id, company(2), KIM).await;
    make_copy_private(&pool, removal_id, person(2, 1), KIM).await;
    make_copy_private(&pool, removal_id, friend(1), SAM).await;

    leave(&pool, KIM).await;
    let restored = repo.restore(&sams_scope(), removal_id, None).await.unwrap();

    assert!(restored.restored_companies.contains(&company(2)));
    assert_eq!(visibility(&pool, company(2)).await, team());
    assert_eq!(visibility(&pool, person(2, 1)).await, team());
    // Sam is still a member, so his copy stays his.
    assert_eq!(visibility(&pool, friend(1)).await, private_to(SAM));
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/mailbox_removal.sql")
)]
async fn a_deleted_accounts_private_copies_come_back_team(pool: PgPool) {
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let removal_id = remove_sams_mailbox(&repo).await;
    make_copy_private(&pool, removal_id, company(2), KIM).await;

    sqlx::query(r#"DELETE FROM "User" WHERE id = $1"#)
        .bind(KIM)
        .execute(&pool)
        .await
        .unwrap();
    let restored = repo.restore(&sams_scope(), removal_id, None).await.unwrap();

    assert!(restored.restored_companies.contains(&company(2)));
    assert_eq!(visibility(&pool, company(2)).await, team());
}

/// Wait until the leave is blocked on another transaction's locks.
pub(super) async fn blocked<T>(pool: &PgPool, leaving: &tokio::task::JoinHandle<T>) {
    tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            let waiting: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM pg_stat_activity
                                WHERE datname = current_database() AND wait_event_type = 'Lock')",
            )
            .fetch_one(pool)
            .await
            .unwrap();
            if waiting {
                return;
            }
            assert!(!leaving.is_finished(), "the leave never waited");
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("the leave waits");
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/mailbox_removal.sql")
)]
async fn leaving_waits_for_a_restore_of_the_members_private_copy(pool: PgPool) {
    let removal_id = remove_sams_mailbox(&CompaniesRepositoryImpl::new(pool.clone())).await;
    make_copy_private(&pool, removal_id, company(2), KIM).await;
    let gate = Arc::new(ContactWriteGate::default());
    let repo =
        CompaniesRepositoryImpl::new(pool.clone()).with_after_restore_owner_lock(gate.clone());
    let restore = tokio::spawn(async move { repo.restore(&sams_scope(), removal_id, None).await });
    tokio::time::timeout(Duration::from_secs(5), gate.entered.notified())
        .await
        .expect("the restore locks Kim's membership");

    let leaving = {
        let pool = pool.clone();
        tokio::spawn(async move { leave(&pool, KIM).await })
    };
    blocked(&pool, &leaving).await;
    gate.resume.notify_one();
    restore.await.unwrap().unwrap();
    leaving.await.unwrap();

    // Restored private to Kim, then made Team as she left.
    assert_eq!(visibility(&pool, company(2)).await, team());
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/mailbox_removal.sql")
)]
async fn leaving_and_a_writer_holding_the_members_record_do_not_deadlock(pool: PgPool) {
    make_private(&pool, company(2), SAM).await;
    // Sam's pending preview goes with his membership; a writer's
    // invalidation of the team's previews would wait on its deletion.
    sqlx::query(
        "INSERT INTO crm_email_policy_previews
         (team_id, user_id, owner_kind, link_id, preview_id, context_id, policy_version, definition,
          observed_token, observed_fingerprint, request_hash, expires_at)
         VALUES ($1, $2, 'member', $3, $4, $5, 0, '{}', '{}', repeat('0', 64),
                 decode(repeat('00', 32), 'hex'), now() + interval '5 minutes')",
    )
    .bind(TEAM)
    .bind(SAM)
    .bind(SAM_MAILBOX)
    .bind(Uuid::now_v7())
    .bind(Uuid::now_v7())
    .execute(&pool)
    .await
    .unwrap();

    // Kim's edit, as a CRM writer takes its locks: her membership, then the
    // records it touches, then the team's previews.
    let mut writer = pool.begin().await.unwrap();
    sqlx::query("SELECT 1 FROM team_user WHERE team_id = $1 AND user_id = $2 FOR SHARE")
        .bind(TEAM)
        .bind(KIM)
        .execute(&mut *writer)
        .await
        .unwrap();
    sqlx::query("SELECT 1 FROM crm_companies WHERE id = $1 FOR UPDATE")
        .bind(company(2))
        .execute(&mut *writer)
        .await
        .unwrap();
    let leaving = {
        let pool = pool.clone();
        tokio::spawn(async move { leave(&pool, SAM).await })
    };
    blocked(&pool, &leaving).await;
    sqlx::query("SELECT crm_email_policy_reconcile_team($1, NULL)")
        .bind(TEAM)
        .execute(&mut *writer)
        .await
        .expect("the writer never waits on the leave");
    writer.commit().await.unwrap();
    leaving.await.unwrap();

    assert_eq!(visibility(&pool, company(2)).await, team());
}
