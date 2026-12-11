//! A change notification names its message, and with notified reads on the
//! message is read as live work on the next message turn, without waiting for
//! any folder's page.

use super::outlook_import::{ADA, Gateway, connected, gateway};
use crate::mailbox_pg::PgMailboxSync;
use chrono::Utc;
use email_api_client_core::models::ProviderId;
use email_core::mailbox::watches::{
    MailboxWatchNotifications, MailboxWatchRepository, NotifiedMessageReads, WatchHint,
    WatchNotification,
};
use email_core::mailbox::*;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use outlook_emulator::{NewMessage, OutlookEmulator, Seed};
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use uuid::Uuid;

/// One message in the inbox and an empty folder of the user's own.
pub(super) fn seed() -> Seed {
    Seed::parse(&format!(
        "mailboxes:\n  - email: {ADA}\n    folders:\n      - name: Projects\n    messages:\n      - {{ subject: Imported, date: \"2026-10-01T09:00:00Z\" }}\n"
    ))
    .unwrap()
}

/// A connected mailbox whose import has finished, with a bound subscription
/// attempt whose client state is `secret`.
pub(super) async fn imported(
    db: &PgPool,
    emulator: &OutlookEmulator,
) -> (PgMailboxSync, Uuid, Uuid) {
    let link = connected(db).await;
    let repo = PgMailboxSync::new(db.clone(), email_core::models::UserProvider::Outlook);
    let service = MailboxSyncService::new(
        repo.clone(),
        gateway(emulator),
        gateway(emulator),
        repo.clone(),
    );
    assert!(service.discover_once().await.unwrap());
    for _ in 0..20 {
        let enumerated = service.enumerate_once().await.unwrap();
        let reconciled = service.reconcile_once().await.unwrap();
        if !enumerated && !reconciled {
            break;
        }
    }
    let importing = sqlx::query_scalar!(
        r#"SELECT count(*) AS "count!" FROM email_sync_streams WHERE link_id = $1 AND kind = 'mail_folder' AND NOT initial_complete"#,
        link
    )
    .fetch_one(db)
    .await
    .unwrap();
    assert_eq!(importing, 0, "the import finished");

    sqlx::query!(
        "INSERT INTO email_mailbox_watch_work(link_id) VALUES($1)",
        link
    )
    .execute(db)
    .await
    .unwrap();
    let lease = repo.claim_watch(Uuid::now_v7()).await.unwrap().unwrap();
    let attempt = Uuid::now_v7();
    repo.reserve_watch(
        &lease,
        attempt,
        &Sha256::digest(b"secret"),
        Utc::now() + chrono::Duration::days(3),
    )
    .await
    .unwrap();
    (repo, link, attempt)
}

pub(super) async fn notify(repo: &PgMailboxSync, attempt: Uuid, reads: bool, message: &str) {
    let switch = NotifiedMessageReads::default();
    switch.set(reads);
    MailboxWatchNotifications::new(repo.clone())
        .with_message_reads(switch)
        .receive(
            attempt,
            vec![WatchNotification {
                subscription_id: "sub".into(),
                client_state: "secret".into(),
                hint: WatchHint::Changed,
                message: Some(ProviderId::new(message).unwrap()),
            }],
        )
        .await
        .unwrap();
}

async fn stored(db: &PgPool, link: Uuid, provider_id: &str) -> bool {
    sqlx::query_scalar!(
        r#"SELECT EXISTS(SELECT 1 FROM email_messages WHERE link_id = $1 AND provider_id = $2) AS "stored!""#,
        link,
        provider_id
    )
    .fetch_one(db)
    .await
    .unwrap()
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_notified_message_is_stored_on_the_next_message_read_before_any_folder_page(db: PgPool) {
    let emulator = OutlookEmulator::start(seed()).await.unwrap();
    let (repo, link, attempt) = imported(&db, &emulator).await;
    let arrived = emulator
        .deliver(
            ADA,
            &NewMessage {
                subject: Some("Arrived after the import".into()),
                text: Some("Hello".into()),
                ..NewMessage::default()
            },
        )
        .unwrap()
        .id;

    notify(&repo, attempt, true, &arrived).await;

    // Only a message read runs: no folder is enumerated.
    let service = MailboxSyncService::new(
        repo.clone(),
        gateway(&emulator),
        gateway(&emulator),
        repo.clone(),
    );
    assert!(service.reconcile_once().await.unwrap());
    assert!(stored(&db, link, &arrived).await);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn with_notified_reads_off_a_notification_only_wakes_the_folders(db: PgPool) {
    let emulator = OutlookEmulator::start(seed()).await.unwrap();
    let (repo, link, attempt) = imported(&db, &emulator).await;
    let arrived = emulator
        .deliver(
            ADA,
            &NewMessage {
                subject: Some("Arrived after the import".into()),
                text: Some("Hello".into()),
                ..NewMessage::default()
            },
        )
        .unwrap()
        .id;

    notify(&repo, attempt, false, &arrived).await;

    let queued = sqlx::query_scalar!(
        r#"SELECT count(*) AS "count!" FROM email_message_reconciliation WHERE link_id = $1"#,
        link
    )
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(queued, 0, "nothing is queued but the folders' wakeup");
    let service = MailboxSyncService::new(
        repo.clone(),
        gateway(&emulator),
        gateway(&emulator),
        repo.clone(),
    );
    assert!(!service.reconcile_once().await.unwrap());
    assert!(!stored(&db, link, &arrived).await);
    // The inbox's next page reads it, as before.
    for _ in 0..10 {
        if stored(&db, link, &arrived).await {
            break;
        }
        service.enumerate_once().await.unwrap();
        service.reconcile_once().await.unwrap();
    }
    assert!(stored(&db, link, &arrived).await);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_notified_message_in_a_folder_the_catalog_does_not_list_is_not_stored(db: PgPool) {
    let emulator = OutlookEmulator::start(seed()).await.unwrap();
    let (repo, link, attempt) = imported(&db, &emulator).await;
    // As a hidden folder, or one made since the last discovery, is unknown to
    // the catalog, so no folder page lists its mail.
    sqlx::query!(
        "UPDATE email_mailbox_folders SET deleted_at = now() WHERE link_id = $1 AND display_name = 'Projects'",
        link
    )
    .execute(&db)
    .await
    .unwrap();
    let filed = emulator
        .deliver(
            ADA,
            &NewMessage {
                subject: Some("Filed by a rule".into()),
                text: Some("Hello".into()),
                folder: Some("Projects".into()),
                ..NewMessage::default()
            },
        )
        .unwrap()
        .id;

    sqlx::query!(
        "UPDATE email_sync_streams SET next_run_at = now() + interval '1 hour' WHERE link_id = $1",
        link
    )
    .execute(&db)
    .await
    .unwrap();
    notify(&repo, attempt, true, &filed).await;
    assert!(
        !catalog_due(&db, link).await,
        "the notification queued its read"
    );

    let service = MailboxSyncService::new(
        repo.clone(),
        gateway(&emulator),
        gateway(&emulator),
        repo.clone(),
    );
    assert!(service.reconcile_once().await.unwrap());
    assert!(!stored(&db, link, &filed).await);
    assert!(
        catalog_due(&db, link).await,
        "the read wakes the catalog, which lists a folder made since"
    );
    let left = sqlx::query_scalar!(
        r#"SELECT count(*) AS "count!" FROM email_message_reconciliation WHERE link_id = $1"#,
        link
    )
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(left, 0, "the read settles without storing");
}

pub(super) async fn catalog_due(db: &PgPool, link: Uuid) -> bool {
    sqlx::query_scalar!(
        r#"SELECT next_run_at <= now() AS "due!" FROM email_sync_streams WHERE link_id = $1 AND kind = 'folder_catalog'"#,
        link
    )
    .fetch_one(db)
    .await
    .unwrap()
}

/// Puts the mailbox's folder `role` (or the one named `name`) back in its
/// import round, which began an hour ago, as a folder still importing while
/// the others have finished.
async fn importing(db: &PgPool, link: Uuid, folder: &str) {
    let updated = sqlx::query!(
        r#"
        UPDATE email_sync_streams s SET initial_complete = false, round_started_at = now() - interval '1 hour'
        FROM email_mailbox_folders f
        WHERE s.link_id = $1 AND s.kind = 'mail_folder' AND f.link_id = s.link_id
            AND f.provider_id = s.scope_id AND (f.role = $2 OR f.display_name = $2)
    "#,
        link,
        folder
    )
    .execute(db)
    .await
    .unwrap();
    assert_eq!(updated.rows_affected(), 1);
}

/// Whether the stored message's projection is import work, which never
/// notifies as new mail.
async fn projected_as_import(db: &PgPool, link: Uuid, provider_id: &str) -> bool {
    sqlx::query_scalar!(
        r#"SELECT (payload->>'is_import')::boolean AS "is_import!" FROM email_projection_outbox WHERE link_id = $1 AND payload->>'kind' = 'message' AND payload->>'provider_id' = $2"#,
        link,
        provider_id
    )
    .fetch_one(db)
    .await
    .unwrap()
}

fn service(
    repo: &PgMailboxSync,
    emulator: &OutlookEmulator,
) -> MailboxSyncService<PgMailboxSync, Gateway, PgMailboxSync> {
    MailboxSyncService::new(
        repo.clone(),
        gateway(emulator),
        gateway(emulator),
        repo.clone(),
    )
}

/// The `outlook.read_as_import` each message read recorded, in read order.
async fn reconcile_recording(
    repo: &PgMailboxSync,
    emulator: &OutlookEmulator,
) -> Vec<Option<String>> {
    let telemetry = email_core::telemetry_capture::Telemetry::default();
    let _guard = telemetry.install();
    assert!(service(repo, emulator).reconcile_once().await.unwrap());
    telemetry
        .spans("outlook.sync.reconcile")
        .iter()
        .map(|span| span.get("outlook.read_as_import").cloned())
        .collect()
}

/// An import never delays new mail: a folder that has finished its round
/// (the Inbox, which imports first) gets its new mail on the next message
/// read while another folder of the mailbox is still importing, not on its
/// next poll in the line every mailbox's folders share.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn new_mail_in_a_finished_folder_is_stored_on_the_next_message_read_while_another_folder_imports(
    db: PgPool,
) {
    let emulator = OutlookEmulator::start(seed()).await.unwrap();
    let (repo, link, attempt) = imported(&db, &emulator).await;
    importing(&db, link, "Projects").await;
    let arrived = emulator
        .deliver(
            ADA,
            &NewMessage {
                subject: Some("Arrived while Projects imports".into()),
                text: Some("Hello".into()),
                ..NewMessage::default()
            },
        )
        .unwrap()
        .id;

    notify(&repo, attempt, true, &arrived).await;

    assert_eq!(
        reconcile_recording(&repo, &emulator).await,
        [None],
        "its folder is not importing"
    );
    assert!(stored(&db, link, &arrived).await);
    assert!(
        !projected_as_import(&db, link, &arrived).await,
        "new mail notifies as new mail"
    );
}

/// A notification can name mail the import round has yet to store, such as an
/// unread message from two days ago someone flags in Outlook during the
/// import. It is stored as the round would store it, without a new-mail
/// notification.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_old_message_named_while_its_folder_imports_is_stored_as_import_work(db: PgPool) {
    let emulator = OutlookEmulator::start(seed()).await.unwrap();
    let (repo, link, attempt) = imported(&db, &emulator).await;
    let old = emulator
        .deliver(
            ADA,
            &NewMessage {
                subject: Some("Two days old".into()),
                text: Some("Hello".into()),
                read: Some(false),
                date: Some(Utc::now() - chrono::Duration::days(2)),
                ..NewMessage::default()
            },
        )
        .unwrap()
        .id;
    importing(&db, link, "inbox").await;

    notify(&repo, attempt, true, &old).await;

    assert_eq!(
        reconcile_recording(&repo, &emulator).await,
        [Some("true".to_owned())]
    );
    assert!(stored(&db, link, &old).await);
    assert!(projected_as_import(&db, link, &old).await);
}

/// Mail received after the round started is new mail in an importing folder
/// too, as the folder's live pass would read it.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn new_mail_named_while_its_own_folder_imports_is_stored_as_new_mail(db: PgPool) {
    let emulator = OutlookEmulator::start(seed()).await.unwrap();
    let (repo, link, attempt) = imported(&db, &emulator).await;
    importing(&db, link, "inbox").await;
    let arrived = emulator
        .deliver(
            ADA,
            &NewMessage {
                subject: Some("Arrived during the Inbox import".into()),
                text: Some("Hello".into()),
                ..NewMessage::default()
            },
        )
        .unwrap()
        .id;

    notify(&repo, attempt, true, &arrived).await;

    assert_eq!(
        reconcile_recording(&repo, &emulator).await,
        [Some("false".to_owned())]
    );
    assert!(stored(&db, link, &arrived).await);
    assert!(!projected_as_import(&db, link, &arrived).await);
}
