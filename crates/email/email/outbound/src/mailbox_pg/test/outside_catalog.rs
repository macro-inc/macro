//! Exchange keeps mail deleted for good under Recoverable Items, which no
//! folder listing shows and where Graph still reads it by id. Discovery reads
//! those folders apart, and a read that finds a message in one leaves it out
//! of Macro, whichever page or notification queued the read. Mail in any other
//! folder the catalog lacks is read as before.

use super::notified_reads::{catalog_due, imported, notify, seed};
use super::outlook_import::{ADA, Gateway, gateway};
use crate::mailbox_pg::PgMailboxSync;
use email_core::mailbox::recoverable_items::RecoverableItems;
use email_core::mailbox::unlisted_recheck::{
    BatchProgress, LinkRecheck, UnlistedRecheckRepository,
};
use email_core::mailbox::*;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use outlook_emulator::{Fault, FaultError, MessageChange, NewMessage, OutlookEmulator, Route};
use sqlx::PgPool;
use uuid::Uuid;

fn moved_to(folder: &str) -> MessageChange {
    MessageChange {
        folder: Some(folder.into()),
        ..MessageChange::default()
    }
}

/// The emulator's id of the seeded message, which the import stored.
fn imported_message(emulator: &OutlookEmulator) -> String {
    emulator
        .messages(ADA)
        .unwrap()
        .into_iter()
        .find(|message| message.subject == "Imported")
        .unwrap()
        .id
}

struct Stored {
    in_trash: bool,
    missing: bool,
    folder: Option<String>,
}

async fn stored(db: &PgPool, link: Uuid, provider_id: &str) -> Option<Stored> {
    sqlx::query!(
        r#"
        SELECT COALESCE((mailbox_state->>'in_trash')::boolean,false) AS "in_trash!",
            COALESCE((mailbox_state->>'provider_missing')::boolean,false) AS "missing!",
            provider_folder_id
        FROM email_messages WHERE link_id = $1 AND provider_id = $2
    "#,
        link,
        provider_id
    )
    .fetch_optional(db)
    .await
    .unwrap()
    .map(|row| Stored {
        in_trash: row.in_trash,
        missing: row.missing,
        folder: row.provider_folder_id,
    })
}

/// The Recoverable Items folders the catalog's stream keeps.
async fn recoverable_ids(db: &PgPool, link: Uuid) -> Option<Vec<String>> {
    sqlx::query_scalar!(
        "SELECT recoverable_folder_ids FROM email_sync_streams WHERE link_id = $1 AND kind = 'folder_catalog'",
        link
    )
    .fetch_one(db)
    .await
    .unwrap()
}

/// The sync service as the Outlook workers build it, with the
/// `enable-outlook-recoverable-items` switch set to `on`.
fn service(
    repo: &PgMailboxSync,
    emulator: &OutlookEmulator,
    on: bool,
) -> MailboxSyncService<PgMailboxSync, Gateway, PgMailboxSync> {
    let switch = RecoverableItems::default();
    switch.set(on);
    MailboxSyncService::new(
        repo.clone(),
        gateway(emulator),
        gateway(emulator),
        repo.clone(),
    )
    .with_recoverable_items(switch)
}

/// Makes every stream due and runs discovery, folder pages and message reads
/// until none has work left.
async fn sync(db: &PgPool, repo: &PgMailboxSync, emulator: &OutlookEmulator, link: Uuid, on: bool) {
    sqlx::query!(
        "UPDATE email_sync_streams SET next_run_at = now() WHERE link_id = $1",
        link
    )
    .execute(db)
    .await
    .unwrap();
    let service = service(repo, emulator, on);
    for _ in 0..20 {
        let discovered = service.discover_once().await.unwrap();
        let enumerated = service.enumerate_once().await.unwrap();
        let reconciled = service.reconcile_once().await.unwrap();
        if !discovered && !enumerated && !reconciled {
            return;
        }
    }
    panic!("the mailbox kept finding work");
}

/// Holds every stream back, so only a notified message read runs.
async fn hold_streams(db: &PgPool, link: Uuid) {
    sqlx::query!(
        "UPDATE email_sync_streams SET next_run_at = now() + interval '1 hour' WHERE link_id = $1",
        link
    )
    .execute(db)
    .await
    .unwrap();
}

fn recoverable_items_reads(emulator: &OutlookEmulator) -> usize {
    emulator
        .requests()
        .iter()
        .filter(|request| request.path.contains("recoverableitemsroot"))
        .count()
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn mail_emptied_out_of_deleted_items_leaves_macro_instead_of_showing_as_archived(db: PgPool) {
    let emulator = OutlookEmulator::start(seed()).await.unwrap();
    let (repo, link, _) = imported(&db, &emulator).await;
    let message = imported_message(&emulator);
    emulator
        .update_message(ADA, &message, &moved_to("deleteditems"))
        .unwrap();
    sync(&db, &repo, &emulator, link, true).await;
    let deleted = stored(&db, link, &message).await.unwrap();
    assert!(deleted.in_trash && !deleted.missing);
    assert_eq!(
        recoverable_ids(&db, link).await.map(|ids| ids.len()),
        Some(3),
        "discovery keeps Deletions, Versions and Purges"
    );

    // Deleted Items' next page lists it as removed, and its read finds it in
    // Recoverable Items.
    emulator
        .update_message(ADA, &message, &moved_to("recoverableitemsdeletions"))
        .unwrap();
    sync(&db, &repo, &emulator, link, true).await;

    assert!(stored(&db, link, &message).await.unwrap().missing);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_notified_message_deleted_for_good_leaves_macro(db: PgPool) {
    let emulator = OutlookEmulator::start(seed()).await.unwrap();
    let (repo, link, attempt) = imported(&db, &emulator).await;
    sync(&db, &repo, &emulator, link, true).await;
    let message = imported_message(&emulator);
    let arrived = emulator
        .deliver(
            ADA,
            &NewMessage {
                subject: Some("Arrived".into()),
                ..NewMessage::default()
            },
        )
        .unwrap()
        .id;
    hold_streams(&db, link).await;
    // Deleted for good straight out of the Inbox (Shift+Delete), one stored
    // and one not stored yet.
    for id in [&message, &arrived] {
        emulator
            .update_message(ADA, id, &moved_to("recoverableitemsdeletions"))
            .unwrap();
    }

    let service = service(&repo, &emulator, true);
    for id in [&message, &arrived] {
        notify(&repo, attempt, true, id).await;
        assert!(service.reconcile_once().await.unwrap());
    }

    assert!(stored(&db, link, &message).await.unwrap().missing);
    assert!(stored(&db, link, &arrived).await.is_none());
    assert!(
        !catalog_due(&db, link).await,
        "a known folder has nothing for discovery to find"
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn mail_recovered_from_recoverable_items_comes_back(db: PgPool) {
    let emulator = OutlookEmulator::start(seed()).await.unwrap();
    let (repo, link, _) = imported(&db, &emulator).await;
    let message = imported_message(&emulator);
    let inbox = stored(&db, link, &message).await.unwrap().folder;
    emulator
        .update_message(ADA, &message, &moved_to("recoverableitemsdeletions"))
        .unwrap();
    sync(&db, &repo, &emulator, link, true).await;
    assert!(stored(&db, link, &message).await.unwrap().missing);

    // Outlook's Recover deleted items puts it back in its folder.
    emulator
        .update_message(ADA, &message, &moved_to("inbox"))
        .unwrap();
    sync(&db, &repo, &emulator, link, true).await;

    let back = stored(&db, link, &message).await.unwrap();
    assert!(!back.missing && !back.in_trash);
    assert_eq!(back.folder, inbox);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn when_recoverable_items_cannot_be_read_discovery_completes_and_nothing_is_settled(
    db: PgPool,
) {
    let emulator = OutlookEmulator::start(seed()).await.unwrap();
    let (repo, link, _) = imported(&db, &emulator).await;
    let message = imported_message(&emulator);
    for error in [
        FaultError::Forbidden,
        FaultError::NotFound,
        FaultError::RateLimit,
    ] {
        emulator.inject_fault(Fault {
            mailbox: Some(ADA.into()),
            route: Some(Route::FoldersList),
            folder: Some("recoverableitemsroot".into()),
            error: Some(error),
            times: Some(1),
            ..Fault::default()
        });
        sync(&db, &repo, &emulator, link, true).await;
        assert!(!catalog_due(&db, link).await, "discovery committed");
    }
    emulator
        .update_message(ADA, &message, &moved_to("recoverableitemsdeletions"))
        .unwrap();
    emulator.inject_fault(Fault {
        mailbox: Some(ADA.into()),
        route: Some(Route::FoldersList),
        folder: Some("recoverableitemsroot".into()),
        error: Some(FaultError::Forbidden),
        ..Fault::default()
    });
    sync(&db, &repo, &emulator, link, true).await;

    assert_eq!(recoverable_ids(&db, link).await, None);
    let read = stored(&db, link, &message).await.unwrap();
    assert!(!read.missing, "read as before: shown as archived");
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_failed_read_keeps_the_recoverable_items_folders_the_last_one_found(db: PgPool) {
    let emulator = OutlookEmulator::start(seed()).await.unwrap();
    let (repo, link, _) = imported(&db, &emulator).await;
    sync(&db, &repo, &emulator, link, true).await;
    let found = recoverable_ids(&db, link).await;
    assert_eq!(found.as_ref().map(Vec::len), Some(3));
    let message = imported_message(&emulator);
    emulator
        .update_message(ADA, &message, &moved_to("recoverableitemsdeletions"))
        .unwrap();
    emulator.inject_fault(Fault {
        mailbox: Some(ADA.into()),
        route: Some(Route::FoldersList),
        folder: Some("recoverableitemsroot".into()),
        error: Some(FaultError::Forbidden),
        ..Fault::default()
    });

    sync(&db, &repo, &emulator, link, true).await;

    assert_eq!(recoverable_ids(&db, link).await, found);
    assert!(stored(&db, link, &message).await.unwrap().missing);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn with_the_flag_off_recoverable_items_are_neither_read_nor_settled(db: PgPool) {
    let emulator = OutlookEmulator::start(seed()).await.unwrap();
    let (repo, link, _) = imported(&db, &emulator).await;
    sync(&db, &repo, &emulator, link, true).await;
    let message = imported_message(&emulator);
    emulator
        .update_message(ADA, &message, &moved_to("recoverableitemsdeletions"))
        .unwrap();
    emulator.clear_requests();

    sync(&db, &repo, &emulator, link, false).await;

    assert_eq!(recoverable_items_reads(&emulator), 0);
    let read = stored(&db, link, &message).await.unwrap();
    assert!(!read.missing, "read as before: shown as archived");
    assert!(read.folder.is_some());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_message_moved_into_a_folder_made_since_the_last_discovery_keeps_its_place(db: PgPool) {
    let emulator = OutlookEmulator::start(seed()).await.unwrap();
    let (repo, link, attempt) = imported(&db, &emulator).await;
    sync(&db, &repo, &emulator, link, true).await;
    let message = imported_message(&emulator);
    hold_streams(&db, link).await;
    let receipts = emulator.create_folder(ADA, "Receipts").unwrap();
    emulator
        .update_message(ADA, &message, &moved_to(&receipts))
        .unwrap();

    notify(&repo, attempt, true, &message).await;
    assert!(
        service(&repo, &emulator, true)
            .reconcile_once()
            .await
            .unwrap()
    );

    let moved = stored(&db, link, &message).await.unwrap();
    assert!(!moved.missing);
    assert_eq!(moved.folder.as_deref(), Some(receipts.as_str()));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn the_recheck_settles_mail_stored_before_recoverable_items_were_read(db: PgPool) {
    let emulator = OutlookEmulator::start(seed()).await.unwrap();
    let (repo, link, _) = imported(&db, &emulator).await;
    let kept = imported_message(&emulator);
    let [purged, restored] = ["Purged", "Restored"].map(|subject| {
        emulator
            .deliver(
                ADA,
                &NewMessage {
                    subject: Some(subject.into()),
                    ..NewMessage::default()
                },
            )
            .unwrap()
            .id
    });
    sync(&db, &repo, &emulator, link, false).await;
    let inbox = stored(&db, link, &kept).await.unwrap().folder;

    // Deleted for good before the switch: each read found the message in a
    // folder the catalog lacks and stored it there, shown as archived.
    for id in [&kept, &purged, &restored] {
        emulator
            .update_message(ADA, id, &moved_to("recoverableitemsdeletions"))
            .unwrap();
    }
    sync(&db, &repo, &emulator, link, false).await;
    let deletions = stored(&db, link, &kept).await.unwrap().folder.unwrap();
    for id in [&kept, &purged, &restored] {
        let stale = stored(&db, link, id).await.unwrap();
        assert!(!stale.missing && stale.folder.as_deref() == Some(deletions.as_str()));
    }

    // The switch records Recoverable Items, but nothing reads those copies again.
    sync(&db, &repo, &emulator, link, true).await;
    assert!(
        recoverable_ids(&db, link)
            .await
            .unwrap()
            .contains(&deletions)
    );
    assert!(!stored(&db, link, &kept).await.unwrap().missing);

    emulator.delete_message(ADA, &purged).unwrap();
    emulator
        .update_message(ADA, &restored, &moved_to("inbox"))
        .unwrap();
    let LinkRecheck::Due {
        mailbox,
        candidates,
    } = repo.link_recheck(link).await.unwrap()
    else {
        panic!("the link is due");
    };
    assert_eq!(candidates.len(), 3);
    assert!(candidates.iter().all(|candidate| candidate.recoverable));
    let ids: Vec<Uuid> = candidates.iter().map(|c| c.message_id).collect();
    let queued = repo.queue_batch(mailbox, &ids).await.unwrap().unwrap();
    hold_streams(&db, link).await;
    let service = service(&repo, &emulator, true);
    while service.reconcile_once().await.unwrap() {}

    assert_eq!(
        repo.batch_progress(mailbox, &queued).await.unwrap(),
        BatchProgress::Done {
            settled: 2,
            abandoned: 0,
        }
    );
    assert!(stored(&db, link, &kept).await.unwrap().missing);
    assert!(stored(&db, link, &purged).await.unwrap().missing);
    let back = stored(&db, link, &restored).await.unwrap();
    assert!(!back.missing);
    assert_eq!(back.folder, inbox, "mail Graph finds elsewhere stays");
    assert_eq!(
        repo.link_recheck(link).await.unwrap(),
        LinkRecheck::Due {
            mailbox,
            candidates: Vec::new(),
        },
        "a rerun has nothing left to read"
    );
}
