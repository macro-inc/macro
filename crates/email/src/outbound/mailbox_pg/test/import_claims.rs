//! Which queued message a read claims: new mail first, then a new import's
//! messages, then the rest of the imports in the order they came due, never
//! a mailbox whose import reads hold both of its import slots.

use crate::domain::mailbox::claim::MessageClaim;
use crate::domain::mailbox::{MailboxSyncRepository, MessageLease};
use crate::outbound::mailbox_pg::PgMailboxSync;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use sqlx::PgPool;
use uuid::Uuid;

/// An Outlook mailbox whose import run started `import_started_seconds_ago`.
async fn importing_mailbox(db: &PgPool, address: &str, import_started_seconds_ago: f64) -> Uuid {
    let link = macro_uuid::generate_uuid_v7();
    sqlx::query!(r#"
        INSERT INTO email_links (id,macro_id,fusionauth_user_id,email_address,provider,grant_generation)
        VALUES ($1,'macro|' || $2,'outlook-owner',$2,'OUTLOOK',1)
    "#,link,address).execute(db).await.unwrap();
    sqlx::query!(
        r#"
        INSERT INTO email_sync_streams (id,link_id,generation,kind,scope_id,import_started_at)
        VALUES ($1,$2,1,'folder_catalog','mail',now() - make_interval(secs => $3))
    "#,
        macro_uuid::generate_uuid_v7(),
        link,
        import_started_seconds_ago
    )
    .execute(db)
    .await
    .unwrap();
    link
}

/// Queues `count` messages for `link`, due `due_seconds_ago`.
async fn queue(db: &PgPool, link: Uuid, is_import: bool, count: i32, due_seconds_ago: f64) {
    sqlx::query!(
        r#"
        INSERT INTO email_message_reconciliation (link_id,generation,provider_id,is_import,available_at)
        SELECT $1,1,$2 || '-' || n,$3,now() - make_interval(secs => $5) FROM generate_series(1,$4) n
    "#,
        link,
        if is_import { "import" } else { "live" },
        is_import,
        count,
        due_seconds_ago
    )
    .execute(db)
    .await
    .unwrap();
}

async fn claim(repo: &PgMailboxSync) -> Option<MessageLease> {
    repo.claim_message(macro_uuid::generate_uuid_v7())
        .await
        .unwrap()
        .into_lease()
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_new_imports_messages_are_read_after_new_mail_and_before_older_imports(db: PgPool) {
    let older = importing_mailbox(&db, "older@example.com", 7200.0).await;
    let past_window = importing_mailbox(&db, "past-window@example.com", 1200.0).await;
    let new = importing_mailbox(&db, "new@example.com", 60.0).await;
    queue(&db, older, true, 1, 1800.0).await;
    queue(&db, past_window, true, 1, 600.0).await;
    queue(&db, past_window, false, 1, 0.0).await;
    queue(&db, new, true, 1, 0.0).await;
    let repo = PgMailboxSync::new(db.clone(), crate::domain::models::UserProvider::Outlook);

    let mut order = Vec::new();
    while let Some(lease) = claim(&repo).await {
        order.push((lease.mailbox.link_id, lease.claim));
    }

    assert_eq!(
        order,
        [
            (past_window, MessageClaim::Live),
            (new, MessageClaim::NewImport),
            (older, MessageClaim::Import),
            (past_window, MessageClaim::Import),
        ],
        "an import started 20 minutes ago waits its turn"
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_import_claim_passes_over_a_mailbox_reading_in_both_import_slots(db: PgPool) {
    let first = importing_mailbox(&db, "first@example.com", 7200.0).await;
    let second = importing_mailbox(&db, "second@example.com", 7200.0).await;
    queue(&db, first, true, 5, 600.0).await;
    queue(&db, second, true, 1, 0.0).await;
    let repo = PgMailboxSync::new(db.clone(), crate::domain::models::UserProvider::Outlook);

    let held = [claim(&repo).await.unwrap(), claim(&repo).await.unwrap()];
    assert!(held.iter().all(|lease| lease.mailbox.link_id == first));
    let next = claim(&repo).await.unwrap();
    assert_eq!(next.mailbox.link_id, second);
    assert!(
        claim(&repo).await.is_none(),
        "the first mailbox's other messages wait while two of its reads are in flight"
    );

    // A lease that ran out without an outcome holds no slot.
    sqlx::query!(
        "UPDATE email_message_reconciliation SET lease_until = now() - interval '1 second' WHERE lease_id = $1",
        held[0].lease_id
    )
    .execute(&db)
    .await
    .unwrap();
    assert_eq!(claim(&repo).await.unwrap().mailbox.link_id, first);
}
