use super::*;
use crate::domain::mailbox::claim::StreamClaim;
use crate::domain::mailbox::schedule::POLL_INTERVALS;
use email_api_client::domain::models::MailboxState;
use macro_db_migrator::MACRO_DB_MIGRATIONS;

async fn queued_rechecks(db: &PgPool, link: Uuid) -> i64 {
    sqlx::query_scalar!(
        r#"SELECT count(*) AS "count!" FROM email_projection_outbox WHERE link_id = $1 AND payload->>'kind' = 'attachment_recheck'"#,
        link
    )
    .fetch_one(db)
    .await
    .unwrap()
}

async fn folders_rechecked(db: &PgPool, link: Uuid) -> bool {
    sqlx::query_scalar!(
        r#"SELECT bool_and(attachments_rechecked) AS "rechecked!" FROM email_sync_streams WHERE link_id = $1 AND kind = 'mail_folder'"#,
        link
    )
    .fetch_one(db)
    .await
    .unwrap()
}

/// A mailbox whose import completed while another worker held the recheck's
/// advisory lock: its only message has an attachment whose file was never
/// stored, and its attachment recheck is still due.
async fn completed_with_recheck_due(db: &PgPool) -> (PgMailboxSync, MailboxKey) {
    let (repo, link) = super::super::test::fixture(db).await;
    sqlx::query!(
        "INSERT INTO email_sync_streams (id,link_id,generation,kind,scope_id,initial_complete) VALUES ($1,$2,1,'folder_catalog','mail',true)",
        macro_uuid::generate_uuid_v7(),
        link
    )
    .execute(db)
    .await
    .unwrap();
    let stream = repo
        .claim_stream(macro_uuid::generate_uuid_v7(), StreamClaim::LongestDue)
        .await
        .unwrap()
        .into_lease()
        .unwrap();
    repo.commit_page(
        &stream,
        &MailboxChangePage {
            changed: vec![ProviderId::new("with-attachment").unwrap()],
            removed: vec![],
            position: StreamPosition::Checkpoint(StreamToken::new("finished".into())),
            reader_revision: 1,
        },
        POLL_INTERVALS,
    )
    .await
    .unwrap();
    let read = repo
        .claim_message(macro_uuid::generate_uuid_v7())
        .await
        .unwrap()
        .into_lease()
        .unwrap();
    let mut message =
        super::super::test::snapshot(link, "with-attachment", MailboxState::default(), "v1");
    message.content.message.attachments = vec![
        serde_json::from_value(serde_json::json!({
            "db_id": macro_uuid::generate_uuid_v7(),
            "provider_id": "pdf",
            "filename": "contract.pdf",
            "mime_type": "application/pdf",
            "size_bytes": 10
        }))
        .unwrap(),
    ];
    message.content.message.has_attachments = true;
    repo.ingest(&read, message).await.unwrap();

    let mut elsewhere = db.begin().await.unwrap();
    sqlx::query!(
        "SELECT pg_advisory_xact_lock(hashtextextended('email.outlook.attachment-recheck:' || $1::uuid::text, 0)) AS locked",
        link
    )
    .fetch_one(&mut *elsewhere)
    .await
    .unwrap();
    let completed = repo.complete_message(&read).await.unwrap();
    elsewhere.rollback().await.unwrap();

    assert!(completed.is_some(), "the import completes all the same");
    assert_eq!(queued_rechecks(db, link).await, 0);
    assert!(!folders_rechecked(db, link).await, "the recheck stays due");
    (repo, read.mailbox)
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_imports_attachment_recheck_runs_on_one_worker_once(db: PgPool) {
    let (repo, mailbox) = completed_with_recheck_due(&db).await;

    // The next settles queue the recheck, then find it done.
    repo.recheck_attachments(mailbox).await.unwrap();
    repo.recheck_attachments(mailbox).await.unwrap();

    assert_eq!(queued_rechecks(&db, mailbox.link_id).await, 1);
    assert!(folders_rechecked(&db, mailbox.link_id).await);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_recheck_for_a_mailbox_reconnected_since_queues_nothing(db: PgPool) {
    let (repo, mailbox) = completed_with_recheck_due(&db).await;
    sqlx::query!(
        "UPDATE email_links SET sync_generation = sync_generation + 1 WHERE id = $1",
        mailbox.link_id
    )
    .execute(&db)
    .await
    .unwrap();

    repo.recheck_attachments(mailbox).await.unwrap();

    assert_eq!(queued_rechecks(&db, mailbox.link_id).await, 0);
    assert!(!folders_rechecked(&db, mailbox.link_id).await);
}
