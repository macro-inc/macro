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

async fn imap_link_with_tags(db: &PgPool) -> (Uuid, Uuid) {
    let link = Uuid::now_v7();
    sqlx::query!(
        r#"
        INSERT INTO email_links (id, macro_id, fusionauth_user_id, email_address, provider, grant_generation)
            VALUES ($1, 'macro|imap@example.com', 'imap-owner', 'imap@example.com', 'IMAP', 1)
        "#,
        link,
    ).execute(db).await.unwrap();
    let thread = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO email_threads (id, link_id) VALUES ($1, $2)",
        thread,
        link
    )
    .execute(db)
    .await
    .unwrap();
    let message = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO email_messages (id, thread_id, link_id) VALUES ($1, $2, $3)",
        message,
        thread,
        link
    )
    .execute(db)
    .await
    .unwrap();
    for name in ["$HasAttachment", "$X-ME-Annot-2", "hello"] {
        let label = Uuid::now_v7();
        sqlx::query!(
            "INSERT INTO email_labels (id, link_id, provider_label_id, name, type) VALUES ($1, $2, $3::text, $3::text, 'User')",
            label,
            link,
            name
        )
        .execute(db)
        .await
        .unwrap();
        sqlx::query!(
            "INSERT INTO email_message_labels (message_id, label_id) VALUES ($1, $2)",
            message,
            label
        )
        .execute(db)
        .await
        .unwrap();
    }
    (link, message)
}

async fn tag_names(db: &PgPool, link: Uuid, message: Uuid) -> (Vec<String>, Vec<String>) {
    let catalog = sqlx::query_scalar!(
        "SELECT provider_label_id FROM email_labels WHERE link_id = $1 ORDER BY provider_label_id",
        link
    )
    .fetch_all(db)
    .await
    .unwrap();
    let carried = sqlx::query_scalar!(
        r#"SELECT l.provider_label_id FROM email_message_labels m JOIN email_labels l ON l.id = m.label_id
            WHERE m.message_id = $1 ORDER BY l.provider_label_id"#,
        message
    )
    .fetch_all(db)
    .await
    .unwrap();
    (catalog, carried)
}

fn settings(gmail_extensions: bool) -> serde_json::Value {
    let endpoint = serde_json::json!({
        "host": "imap.example.com", "port": 993, "tls": "implicit", "username": "imap@example.com"
    });
    serde_json::json!({
        "features": { "gmailExtensions": gmail_extensions },
        "imap": endpoint, "smtp": endpoint, "revision": 1,
        "provider": null, "helpUrl": null, "folders": []
    })
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_catalog_pass_removes_dollar_keywords_imported_as_tags_and_reindexes_without_writing_to_the_server(
    db: PgPool,
) {
    let (link, message) = imap_link_with_tags(&db).await;
    // More `$` rows than one cleanup transaction takes.
    let thread = sqlx::query_scalar!(
        "SELECT thread_id FROM email_messages WHERE id = $1",
        message
    )
    .fetch_one(&db)
    .await
    .unwrap();
    for _ in 0..150 {
        let other = Uuid::now_v7();
        sqlx::query!(
            "INSERT INTO email_messages (id, thread_id, link_id) VALUES ($1, $2, $3)",
            other,
            thread,
            link
        )
        .execute(&db)
        .await
        .unwrap();
        sqlx::query!(
            r#"INSERT INTO email_message_labels (message_id, label_id)
                SELECT $1, id FROM email_labels WHERE link_id = $2 AND provider_label_id = '$HasAttachment'"#,
            other,
            link
        )
        .execute(&db)
        .await
        .unwrap();
    }
    let engine = FakeImapEngine::new();
    engine.reply("mail_settings", Ok(settings(false)));
    let mailbox = MailboxKey {
        link_id: link,
        sync_generation: 1,
        grant_generation: 1,
    };
    gateway(engine.clone(), db.clone())
        .after_catalog(mailbox)
        .await;
    let hello = vec!["hello".to_owned()];
    assert_eq!(tag_names(&db, link, message).await, (hello.clone(), hello));
    assert!(engine.calls_to("apply").is_empty());
    // The thread's labels changed, so it is refreshed and reindexed.
    let reindexed = sqlx::query_scalar!(
        r#"SELECT count(*) AS "count!" FROM email_projection_outbox
            WHERE link_id = $1 AND payload->>'kind' = 'organization' AND payload->>'thread_id' = $2"#,
        link,
        thread.to_string()
    )
    .fetch_one(&db)
    .await
    .unwrap();
    assert!(reindexed >= 1);

    // Converged: the next pass reads nothing from the engine.
    gateway(engine.clone(), db).after_catalog(mailbox).await;
    assert_eq!(engine.calls_to("mail_settings").len(), 1);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_gmail_inbox_keeps_its_dollar_labels_and_its_server_is_read_once(db: PgPool) {
    let (link, message) = imap_link_with_tags(&db).await;
    let engine = FakeImapEngine::new();
    engine.reply("mail_settings", Ok(settings(true)));
    let mailbox = MailboxKey {
        link_id: link,
        sync_generation: 1,
        grant_generation: 2,
    };
    for _ in 0..2 {
        gateway(engine.clone(), db.clone())
            .after_catalog(mailbox)
            .await;
    }
    let all = ["$HasAttachment", "$X-ME-Annot-2", "hello"]
        .map(String::from)
        .to_vec();
    assert_eq!(tag_names(&db, link, message).await, (all.clone(), all));
    assert_eq!(engine.calls_to("mail_settings").len(), 1);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_cleanup_for_replaced_credentials_removes_nothing(db: PgPool) {
    let (link, message) = imap_link_with_tags(&db).await;
    let engine = FakeImapEngine::new();
    engine.reply("mail_settings", Ok(settings(false)));
    // A reconnect moved the inbox to grant generation 1 after this pass read
    // the server for generation 5.
    gateway(engine.clone(), db.clone())
        .after_catalog(MailboxKey {
            link_id: link,
            sync_generation: 1,
            grant_generation: 5,
        })
        .await;
    let all = ["$HasAttachment", "$X-ME-Annot-2", "hello"]
        .map(String::from)
        .to_vec();
    assert_eq!(tag_names(&db, link, message).await, (all.clone(), all));
}
