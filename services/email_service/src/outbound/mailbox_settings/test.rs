use super::*;
use chrono::Utc;
use email::outbound::mailbox_pg::PgMailboxSync;
use imap_engine::domain::models;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use sqlx::PgPool;

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn keyword_deletion_reads_organization_even_when_the_full_message_is_too_large(db: PgPool) {
    let link = Uuid::now_v7();
    sqlx::query!(
        r#"
        INSERT INTO email_links (id, macro_id, fusionauth_user_id, email_address, provider, grant_generation)
            VALUES ($1, 'macro|imap@example.com', 'imap-owner', 'imap@example.com', 'IMAP', 1)
        "#,
        link,
    )
    .execute(&db)
    .await
    .unwrap();
    let engine = super::super::email_api::imap::fake::FakeImapEngine::new();
    engine.reply(
        "folders",
        Ok(serde_json::to_value(vec![models::Folder {
            sync_enabled: true,
            id: imap_engine::domain::models::FolderId::new("inbox").unwrap(),
            parent_id: None,
            name: "INBOX".into(),
            role: models::FolderRole::Inbox,
            has_children: false,
            total_items: Some(2),
        }])
        .unwrap()),
    );
    engine.reply(
        "changes",
        Ok(serde_json::to_value(models::ChangePage {
            changed: vec![
                imap_engine::domain::models::MessageId::new("oversized").unwrap(),
                imap_engine::domain::models::MessageId::new("unrelated").unwrap(),
            ],
            removed: vec![],
            position: imap_engine::domain::models::JournalPosition::new("complete".to_owned()),
            has_more: false,
            reader_revision: 1,
        })
        .unwrap()),
    );
    for (id, tags) in [
        ("oversized", vec!["keep", "remove"]),
        ("unrelated", vec!["keep"]),
    ] {
        engine.reply(
            "organization",
            Ok(serde_json::to_value(models::Message {
                id: imap_engine::domain::models::MessageId::new(id).unwrap(),
                thread_id: imap_engine::domain::models::ThreadId::new("thread").unwrap(),
                folder_id: imap_engine::domain::models::FolderId::new("inbox").unwrap(),
                flags: vec!["\\Seen".into()],
                tags: tags.into_iter().map(str::to_owned).collect(),
                version: "organization-version".into(),
                mime_base64: String::new(),
                source_complete: false,
                classification: None,
                received_at: Utc::now(),
                size: 100 * 1024 * 1024,
                is_sent: false,
                draft_correlation: None,
            })
            .unwrap()),
        );
    }
    let gateway = super::super::email_api::imap::ImapMailboxGateway {
        engine: engine.clone(),
        class: models::OperationClass::Interactive,
        health: PgMailboxSync::new(db, email::domain::models::UserProvider::Imap),
    };
    let result = imap_category_messages(
        &gateway,
        email::domain::mailbox::MailboxKey {
            link_id: link,
            sync_generation: 1,
            grant_generation: 1,
        },
        "remove",
    )
    .await;
    // The fake answers no `message` call: removing a keyword never reads full MIME.
    assert!(engine.calls_to("message").is_empty());
    assert_eq!(
        engine
            .calls_to("organization")
            .iter()
            .map(|call| call.args["id"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>(),
        ["oversized", "unrelated"]
    );
    let messages = result.unwrap();
    assert_eq!(messages.len(), 1);
    assert_eq!(messages[0].id.as_str(), "oversized");
    assert_eq!(messages[0].categories, ["keep", "remove"]);
    assert_eq!(messages[0].version.as_deref(), Some("organization-version"));
}
