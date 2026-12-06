use super::fake::FakeImapEngine;
use super::*;
use email::domain::models::UserProvider;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use sqlx::{PgPool, postgres::PgPoolOptions};
use uuid::Uuid;

fn gateway(engine: Arc<FakeImapEngine>, db: PgPool) -> ImapMailboxGateway {
    ImapMailboxGateway {
        engine,
        class: models::OperationClass::Interactive,
        health: email::outbound::mailbox_pg::PgMailboxSync::new(db, UserProvider::Imap),
    }
}

fn engine_binding(link_id: Uuid, sync_generation: i64, grant_generation: i64) -> models::Binding {
    models::Binding {
        link_id,
        sync_generation: imap_engine::domain::models::SyncGeneration::new(sync_generation),
        grant_generation: imap_engine::domain::models::GrantGeneration::new(grant_generation),
    }
}

#[tokio::test]
async fn an_imap_catalog_not_found_is_an_error_not_a_graph_mailbox_absence() {
    let engine = FakeImapEngine::new();
    engine.reply("folders", Err(models::Error::NotFound));
    let mailbox = MailboxKey {
        link_id: Uuid::now_v7(),
        sync_generation: 3,
        grant_generation: 7,
    };
    // NotFound must neither report healthy credentials nor require a database write.
    let db = PgPoolOptions::new()
        .connect_lazy("postgres://unused:unused@localhost/unused")
        .unwrap();
    db.close().await;
    let gateway = gateway(engine.clone(), db);
    assert!(matches!(
        gateway.folders(mailbox).await,
        Err(EmailApiError::NotFound)
    ));
    let calls = engine.calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(
        calls[0].binding,
        Some(engine_binding(mailbox.link_id, 3, 7))
    );
    assert_eq!(calls[0].class, Some(models::OperationClass::Interactive));
}

#[tokio::test]
async fn a_background_gateway_admits_its_reads_in_its_own_class() {
    let engine = FakeImapEngine::new();
    engine.reply("folders", Ok(serde_json::json!([])));
    let db = PgPool::connect_lazy("postgres://unused@127.0.0.1:1/unused").unwrap();
    db.close().await;
    let mailbox = MailboxKey {
        link_id: Uuid::now_v7(),
        sync_generation: 1,
        grant_generation: 1,
    };
    let _ = gateway(engine.clone(), db)
        .with_operation_class(models::OperationClass::Import)
        .folders(mailbox)
        .await;
    assert_eq!(
        engine.calls_to("folders")[0].class,
        Some(models::OperationClass::Import)
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_empty_imap_catalog_is_success_without_graph_mailbox_classification(db: PgPool) {
    let engine = FakeImapEngine::new();
    engine.reply("folders", Ok(serde_json::json!([])));
    let link = Uuid::now_v7();
    sqlx::query!(
        r#"
        INSERT INTO email_links (id, macro_id, fusionauth_user_id, email_address, provider, grant_generation)
            VALUES ($1, 'macro|imap@example.com', 'imap-owner', 'imap@example.com', 'IMAP', 1)
        "#,
        link,
    ).execute(&db).await.unwrap();
    let catalog = gateway(engine.clone(), db)
        .folders(MailboxKey {
            link_id: link,
            sync_generation: 1,
            grant_generation: 1,
        })
        .await
        .unwrap();
    assert!(matches!(catalog, MailFolderCatalog::Folders(folders) if folders.is_empty()));
    assert_eq!(
        engine.calls_to("folders")[0].binding,
        Some(engine_binding(link, 1, 1))
    );
}

#[tokio::test]
async fn typed_busy_and_size_failures_reach_the_adapter_without_health_writes() {
    for engine_error in [models::Error::AccountBusy, models::Error::MessageTooLarge] {
        let engine = FakeImapEngine::new();
        engine.reply("mime", Err(engine_error));
        let link = Uuid::now_v7();
        let db = PgPool::connect_lazy("postgres://unused@127.0.0.1:1/unused").unwrap();
        db.close().await;
        let error = gateway(engine, db)
            .mime(
                MailboxKey {
                    link_id: link,
                    sync_generation: 1,
                    grant_generation: 1,
                },
                "m:source",
            )
            .await
            .unwrap_err();
        if engine_error == models::Error::AccountBusy {
            assert!(
                matches!(error, EmailApiError::RateLimited { retry_after: Some(delay), origin: RateLimitOrigin::Local } if delay == std::time::Duration::from_secs(5))
            );
        } else {
            assert!(matches!(error, EmailApiError::ContentTooLarge));
            assert!(!error.is_transient());
        }
    }
}

#[tokio::test]
async fn conditional_command_reads_live_organization_instead_of_the_catalog_cache() {
    use email::domain::mailbox::commands::MailboxCommandGateway;

    let engine = FakeImapEngine::new();
    engine.reply("live_organization", Err(models::Error::NotFound));
    let mailbox = MailboxKey {
        link_id: Uuid::now_v7(),
        sync_generation: 3,
        grant_generation: 7,
    };
    let db = PgPool::connect_lazy("postgres://unused@127.0.0.1:1/unused").unwrap();
    db.close().await;
    assert!(matches!(
        gateway(engine.clone(), db)
            .live_organization(mailbox, &ProviderId::new("m:source").unwrap(), &[])
            .await,
        Err(EmailApiError::NotFound)
    ));
    let calls = engine.calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].method, "live_organization");
    assert_eq!(calls[0].args["id"], "m:source");
    assert_eq!(
        calls[0].binding,
        Some(engine_binding(mailbox.link_id, 3, 7))
    );
}

#[tokio::test]
async fn a_corrupt_imap_source_does_not_hide_the_other_recent_messages() {
    let mailbox = MailboxKey {
        link_id: Uuid::now_v7(),
        sync_generation: 1,
        grant_generation: 1,
    };
    let mime = b"From: sender@example.net\r\nTo: reader@example.net\r\n\
        Message-ID: <synthetic-recent@example.net>\r\nSubject: Still readable\r\n\r\nFixture";
    let good = models::Message {
        id: imap_engine::domain::models::MessageId::new("good").unwrap(),
        thread_id: imap_engine::domain::models::ThreadId::new("thread").unwrap(),
        folder_id: imap_engine::domain::models::FolderId::new("inbox").unwrap(),
        flags: Vec::new(),
        tags: Vec::new(),
        version: "1".into(),
        mime_base64: STANDARD.encode(mime),
        source_complete: true,
        classification: None,
        received_at: chrono::Utc::now(),
        size: 100,
        is_sent: false,
        draft_correlation: None,
    };
    let corrupt = models::Message {
        id: imap_engine::domain::models::MessageId::new("corrupt").unwrap(),
        mime_base64: "!invalid".into(),
        ..good.clone()
    };
    let engine = FakeImapEngine::new();
    engine.reply(
        "recent_inbox",
        Ok(serde_json::to_value([corrupt, good]).unwrap()),
    );
    let db = PgPoolOptions::new()
        .connect_lazy("postgres://unused:unused@localhost/unused")
        .unwrap();
    db.close().await;

    let recent = gateway(engine.clone(), db)
        .recent(mailbox, 2)
        .await
        .unwrap();
    assert_eq!(recent.len(), 1);
    assert_eq!(recent[0].subject.as_deref(), Some("Still readable"));
    assert_eq!(engine.calls_to("recent_inbox").len(), 1);
}
