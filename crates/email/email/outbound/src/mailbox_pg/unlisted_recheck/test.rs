use super::*;
use macro_db_migrator::MACRO_DB_MIGRATIONS;

/// An Outlook link whose import finished and whose discovery recorded one
/// Recoverable Items folder, `deletions-id`. The catalog lists Inbox and
/// Deleted Items, and once listed `old-id`.
async fn discovered_link(db: &PgPool) -> MailboxKey {
    let link = macro_uuid::generate_uuid_v7();
    sqlx::query!(r#"
        INSERT INTO email_links (id,macro_id,fusionauth_user_id,email_address,provider,grant_generation)
        VALUES ($1,'macro|outlook-test@example.com','outlook-owner','outlook-test@example.com','OUTLOOK',1)
    "#,link).execute(db).await.unwrap();
    sqlx::query!(r#"
        INSERT INTO email_sync_streams (id,link_id,generation,kind,scope_id,initial_complete,next_run_at,import_started_at,import_completed_at,recoverable_folder_ids)
        VALUES ($1,$2,1,'folder_catalog','mail',true,now() + interval '1 hour',now() - interval '1 day',now() - interval '1 day',ARRAY['deletions-id'])
    "#,macro_uuid::generate_uuid_v7(),link).execute(db).await.unwrap();
    sqlx::query!(r#"
        INSERT INTO email_mailbox_folders (link_id,provider_id,display_name,role,catalog_generation,deleted_at)
        VALUES ($1,'inbox-id','Inbox','inbox',1,NULL),($1,'deleteditems-id','Deleted Items','trash',1,NULL),
            ($1,'old-id','Old','other',1,now() - interval '1 day')
    "#,link).execute(db).await.unwrap();
    sqlx::query!(
        "INSERT INTO email_threads (id,link_id) VALUES ($1,$2)",
        macro_uuid::generate_uuid_v7(),
        link
    )
    .execute(db)
    .await
    .unwrap();
    MailboxKey {
        link_id: link,
        sync_generation: 1,
        grant_generation: 1,
    }
}

/// Stores a message in `folder`, marked gone at the provider when `missing`.
async fn message(db: &PgPool, mailbox: MailboxKey, folder: Option<&str>, missing: bool) -> Uuid {
    let id = macro_uuid::generate_uuid_v7();
    sqlx::query!(
        r#"
        INSERT INTO email_messages (id,thread_id,link_id,provider_id,provider_folder_id,mailbox_state)
        SELECT $1,t.id,$2,$5,$3,jsonb_build_object('provider_missing',$4::boolean)
        FROM email_threads t WHERE t.link_id = $2
    "#,
        id,
        mailbox.link_id,
        folder,
        missing,
        provider_id(id)
    )
    .execute(db)
    .await
    .unwrap();
    id
}

fn provider_id(message: Uuid) -> String {
    format!("provider-{message}")
}

fn repo(db: &PgPool) -> PgMailboxSync {
    PgMailboxSync::new(db.clone(), email_core::models::UserProvider::Outlook)
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn messages_in_folders_the_catalog_does_not_list_are_candidates_recoverable_first(
    db: PgPool,
) {
    let mailbox = discovered_link(&db).await;
    let unknown = message(&db, mailbox, Some("unknown-id"), false).await;
    let once_listed = message(&db, mailbox, Some("old-id"), false).await;
    let deleted_for_good = message(&db, mailbox, Some("deletions-id"), false).await;
    message(&db, mailbox, Some("inbox-id"), false).await;
    message(&db, mailbox, Some("deleteditems-id"), false).await;
    message(&db, mailbox, Some("deletions-id"), true).await;
    message(&db, mailbox, None, false).await;

    assert_eq!(
        repo(&db).link_recheck(mailbox.link_id).await.unwrap(),
        LinkRecheck::Due {
            mailbox,
            candidates: vec![
                Candidate {
                    message_id: deleted_for_good,
                    recoverable: true,
                },
                Candidate {
                    message_id: unknown,
                    recoverable: false,
                },
                Candidate {
                    message_id: once_listed,
                    recoverable: false,
                },
            ],
        }
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_batch_queues_only_what_is_still_a_candidate_and_its_progress_counts_the_outcome(
    db: PgPool,
) {
    let repo = repo(&db);
    let mailbox = discovered_link(&db).await;
    let deleted_for_good = message(&db, mailbox, Some("deletions-id"), false).await;
    let unknown = message(&db, mailbox, Some("unknown-id"), false).await;
    let found = message(&db, mailbox, Some("unknown-id"), false).await;
    let inbox = message(&db, mailbox, Some("inbox-id"), false).await;

    let mut queued = repo
        .queue_batch(mailbox, &[deleted_for_good, unknown, found, inbox])
        .await
        .unwrap()
        .unwrap();
    queued.sort();
    let mut expected = vec![
        provider_id(deleted_for_good),
        provider_id(unknown),
        provider_id(found),
    ];
    expected.sort();
    assert_eq!(queued, expected, "a message in a listed folder stays out");
    let imports = sqlx::query_scalar!(
        "SELECT count(*) FROM email_message_reconciliation WHERE link_id = $1 AND generation = 1 AND is_import AND provider = 'OUTLOOK'",
        mailbox.link_id
    )
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(imports, Some(3));
    assert_eq!(
        repo.link_recheck(mailbox.link_id).await.unwrap(),
        LinkRecheck::Importing,
        "a rerun waits for the queued batch"
    );
    assert_eq!(
        repo.batch_progress(mailbox, &queued).await.unwrap(),
        BatchProgress::Running { pending: 3 }
    );

    // The workers settle one as deleted for good, give up on one, and find
    // the last outside Recoverable Items.
    sqlx::query!(
        "UPDATE email_messages SET mailbox_state = mailbox_state || '{\"provider_missing\":true}' WHERE id = $1",
        deleted_for_good
    )
    .execute(&db)
    .await
    .unwrap();
    sqlx::query!(
        "DELETE FROM email_message_reconciliation WHERE link_id = $1 AND provider_id = ANY($2)",
        mailbox.link_id,
        &[provider_id(deleted_for_good), provider_id(found)]
    )
    .execute(&db)
    .await
    .unwrap();
    sqlx::query!(
        "UPDATE email_message_reconciliation SET available_at = 'infinity' WHERE link_id = $1 AND provider_id = $2",
        mailbox.link_id,
        provider_id(unknown)
    )
    .execute(&db)
    .await
    .unwrap();
    assert_eq!(
        repo.batch_progress(mailbox, &queued).await.unwrap(),
        BatchProgress::Done {
            settled: 1,
            abandoned: 1,
        }
    );

    // A rerun leaves the settled message out and reads the abandoned one again.
    let requeued = repo
        .queue_batch(mailbox, &[deleted_for_good, unknown])
        .await
        .unwrap()
        .unwrap();
    assert_eq!(requeued, vec![provider_id(unknown)]);
    let revived = sqlx::query!(
        "SELECT revision, available_at <> 'infinity' AS \"due!\" FROM email_message_reconciliation WHERE link_id = $1 AND provider_id = $2",
        mailbox.link_id,
        provider_id(unknown)
    )
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!((revived.revision, revived.due), (2, true));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_link_that_changes_refuses_the_batch_and_interrupts_its_wait(db: PgPool) {
    let repo = repo(&db);
    let mailbox = discovered_link(&db).await;
    let candidate = message(&db, mailbox, Some("deletions-id"), false).await;
    let queued = repo
        .queue_batch(mailbox, &[candidate])
        .await
        .unwrap()
        .unwrap();

    sqlx::query!(
        "UPDATE email_links SET mailbox_unavailable_at = now() WHERE id = $1",
        mailbox.link_id
    )
    .execute(&db)
    .await
    .unwrap();
    assert_eq!(
        repo.batch_progress(mailbox, &queued).await.unwrap(),
        BatchProgress::Interrupted
    );
    assert_eq!(repo.queue_batch(mailbox, &[candidate]).await.unwrap(), None);
    assert_eq!(
        repo.link_recheck(mailbox.link_id).await.unwrap(),
        LinkRecheck::Inactive
    );

    sqlx::query!(
        "UPDATE email_links SET mailbox_unavailable_at = NULL, sync_generation = 2 WHERE id = $1",
        mailbox.link_id
    )
    .execute(&db)
    .await
    .unwrap();
    assert_eq!(
        repo.batch_progress(mailbox, &queued).await.unwrap(),
        BatchProgress::Interrupted,
        "the batch belongs to the old generation"
    );
    assert_eq!(repo.queue_batch(mailbox, &[candidate]).await.unwrap(), None);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_link_without_recorded_recoverable_folders_or_a_complete_catalog_is_undiscovered(
    db: PgPool,
) {
    let repo = repo(&db);
    let mailbox = discovered_link(&db).await;
    message(&db, mailbox, Some("deletions-id"), false).await;

    sqlx::query!(
        "UPDATE email_sync_streams SET recoverable_folder_ids = NULL WHERE link_id = $1 AND kind = 'folder_catalog'",
        mailbox.link_id
    )
    .execute(&db)
    .await
    .unwrap();
    assert_eq!(
        repo.link_recheck(mailbox.link_id).await.unwrap(),
        LinkRecheck::Undiscovered
    );

    sqlx::query!(
        "UPDATE email_sync_streams SET recoverable_folder_ids = '{}', initial_complete = false WHERE link_id = $1 AND kind = 'folder_catalog'",
        mailbox.link_id
    )
    .execute(&db)
    .await
    .unwrap();
    assert_eq!(
        repo.link_recheck(mailbox.link_id).await.unwrap(),
        LinkRecheck::Undiscovered
    );

    assert_eq!(
        repo.link_recheck(macro_uuid::generate_uuid_v7())
            .await
            .unwrap(),
        LinkRecheck::NotOutlook
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_link_whose_mail_is_all_in_listed_folders_has_no_candidates(db: PgPool) {
    let mailbox = discovered_link(&db).await;
    message(&db, mailbox, Some("inbox-id"), false).await;
    message(&db, mailbox, Some("deleteditems-id"), false).await;
    message(&db, mailbox, None, false).await;

    assert_eq!(
        repo(&db).link_recheck(mailbox.link_id).await.unwrap(),
        LinkRecheck::Due {
            mailbox,
            candidates: Vec::new(),
        }
    );
}
