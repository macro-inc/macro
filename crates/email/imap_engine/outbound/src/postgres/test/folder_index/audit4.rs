//! Audit 4: feed rebuilds, deadlines and exact accounting over PostgreSQL.
use super::audit2::*;
use super::*;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use imap_engine_core::inbound_ports::{ImapDrafts, ImapMailbox};
use imap_engine_core::service::folder_sync::SyncLimits;
use imap_engine_core::service::test::folder_sync::gmail_server;

const ONE_BATCH_A_PASS: SyncLimits = SyncLimits {
    folder_window_budget: 64,
    exact_attempt_budget: 256,
    backfill_batch: 2,
    backfill_batches_per_pass: 1,
    pass_work_budget: imap_engine_core::service::folder_sync::PASS_WORK_BUDGET,
};

async fn read_message(engine: &Engine, binding: Binding, id: &str) -> Message {
    let read: Option<Message> = engine
        .message(binding, OperationClass::Interactive, &MessageId::from(id))
        .await
        .unwrap();
    read.unwrap()
}

fn source(message: &FakeMessage) -> String {
    STANDARD.encode([message.header.as_slice(), message.body.as_slice()].concat())
}

/// An initial-listing cursor for `folder` at the state `position` was issued for.
fn initial_cursor(position: &JournalPosition) -> JournalPosition {
    let mut cursor: serde_json::Value =
        serde_json::from_slice(&STANDARD.decode(position.as_str()).unwrap()).unwrap();
    cursor["initial_after"] = serde_json::Value::String(String::new());
    JournalPosition::new(STANDARD.encode(serde_json::to_vec(&cursor).unwrap()))
}

#[sqlx::test(migrations = false)]
async fn a_source_change_with_the_same_epoch_never_serves_the_old_identity(pool: PgPool) {
    schema(&pool).await;
    let binding = binding(&pool).await;
    let server = gmail_server();
    server.with(|s| {
        for n in 2..=5 {
            let mut message = FakeMessage::numbered(n);
            message.labels = Some(vec!["\\Inbox".into()]);
            message.native.message_id = Some(format!("g:a{n}"));
            s.append("[Gmail]/All Mail", message);
        }
    });
    let repository = Arc::new(PgRepository::new(pool.clone()));
    let engine = limited(repository.clone(), &server, ONE_BATCH_A_PASS);
    settle(&engine, binding).await;
    let before = changes(&engine, binding, "inbox", None).await;
    assert_eq!(before.changed.len(), 5);
    // All Mail is listed at another path with the same UIDVALIDITY, and UID 2 there
    // is a different message.
    let mut replacement = Vec::new();
    server.with(|s| {
        s.delete_folder("[Gmail]/All Mail");
    });
    server.add(CatalogFolder {
        folder: Folder {
            sync_enabled: true,
            id: "all2".into(),
            parent_id: None,
            name: "All Mail".into(),
            role: FolderRole::Archive,
            has_children: false,
            total_items: None,
        },
        path: "[Google Mail]/All Mail".into(),
        detected_role: Some(FolderRole::Archive),
        virtual_label: Some("\\All".into()),
        physical: true,
    });
    server.with(|s| {
        for n in 1..=5 {
            let mut message = FakeMessage::numbered(100 + n);
            message.labels = Some(vec!["\\Inbox".into()]);
            message.native.message_id = Some(format!("g:b{n}"));
            replacement.push(message.clone());
            s.append("[Google Mail]/All Mail", message);
        }
        s.folders.get_mut("feed:inbox").unwrap().catalog.path = "[Google Mail]/All Mail".into();
    });
    assert!(!pass(&engine, binding).await, "the rebuild is still owed");
    // Stopped mid-rebuild, read through a fresh load: the old identity at UID 2 is
    // never answered with the new source's message.
    let old = engine
        .message(
            binding,
            OperationClass::Interactive,
            &MessageId::from("g:a2"),
        )
        .await;
    let other = source(&replacement[1]);
    assert!(
        !matches!(&old, Ok(Some(message)) if message.mime_base64.contains(&other)),
        "{old:?}"
    );
    // Both cursor kinds from the old projection are outdated.
    for position in [before.position.clone(), initial_cursor(&before.position)] {
        let outdated = engine
            .changes(
                binding,
                OperationClass::Interactive,
                &FolderId::from("inbox"),
                Some(&position),
            )
            .await;
        assert!(
            matches!(outdated, Err(Error::CursorOutdated)),
            "{outdated:?}"
        );
    }
    // A consumer that starts mid-rebuild learns every later row from the journal.
    let early = changes(&engine, binding, "inbox", None).await;
    settle(&engine, binding).await;
    let later = changes(&engine, binding, "inbox", Some(early.position)).await;
    let mut seen = early.changed;
    seen.extend(later.changed);
    seen.sort();
    seen.dedup();
    assert_eq!(seen, ["g:b1", "g:b2", "g:b3", "g:b4", "g:b5"]);
    let read: Option<Message> = engine
        .message(
            binding,
            OperationClass::Interactive,
            &MessageId::from("g:b2"),
        )
        .await
        .unwrap();
    assert_eq!(read.unwrap().mime_base64, other);
}

#[sqlx::test(migrations = false)]
async fn a_slow_first_changedsince_chunk_is_cut_and_resumes_as_windows_after_a_reload(
    pool: PgPool,
) {
    schema(&pool).await;
    let binding = binding(&pool).await;
    let server = FakeServer::new(ServerCaps {
        condstore: true,
        ..ServerCaps::default()
    })
    .folder("inbox", "INBOX", FolderRole::Inbox);
    server.with(|s| {
        for n in 1..=1_200 {
            s.append("INBOX", FakeMessage::numbered(n));
        }
    });
    engine(Arc::new(PgRepository::new(pool.clone())), &server)
        .sync_now(binding, SyncScope::All)
        .await
        .unwrap();
    server.with(|s| {
        for uid in 1..=1_200 {
            s.set_flags("INBOX", uid, &["\\Seen"]);
        }
        // The first chunk would arrive long after the pass's deadline.
        s.slow_stream = Some(std::time::Duration::from_secs(600));
    });
    let impatient = limited(
        Arc::new(PgRepository::new(pool.clone())),
        &server,
        SyncLimits {
            pass_work_budget: std::time::Duration::from_secs(3),
            ..SyncLimits::default()
        },
    );
    server.transcript();
    // Every read stops at the pass deadline, so the pass ends well before the chunk.
    let outcome = tokio::time::timeout(
        std::time::Duration::from_secs(60),
        pass(&impatient, binding),
    )
    .await
    .expect("the pass ends at its deadline");
    assert!(!outcome, "the cut sweep is owed");
    assert!(server.transcript().iter().any(|c| c == "STREAM CUT"));
    let stored = sqlx::query!(
        "SELECT scan_kind, scan_after FROM imap_folder_state WHERE link_id = $1 AND folder_id = 'inbox'",
        binding.link_id
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(stored.scan_kind.as_deref(), Some("changed_since"));
    // After a reload the sweep continues in bounded windows, not the stream.
    let reloaded = engine(Arc::new(PgRepository::new(pool.clone())), &server);
    reloaded.sync_now(binding, SyncScope::All).await.unwrap();
    let sweeps = server
        .transcript()
        .into_iter()
        .filter(|c| c.contains("CHANGEDSINCE"))
        .collect::<Vec<_>>();
    assert!(
        !sweeps.is_empty() && sweeps.iter().all(|c| !c.starts_with("UID FETCH 1:1200")),
        "{sweeps:?}"
    );
    let unseen = sqlx::query_scalar!(
        "SELECT count(*) FROM imap_message_locations WHERE link_id = $1 AND NOT ('\\Seen' = ANY (flags))",
        binding.link_id
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(unseen, Some(0));
}

#[sqlx::test(migrations = false)]
async fn a_narrowed_window_keeps_its_end_across_a_yield_and_a_reload(pool: PgPool) {
    schema(&pool).await;
    let binding = binding(&pool).await;
    let server = FakeServer::new(ServerCaps::default()).folder("inbox", "INBOX", FolderRole::Inbox);
    server.with(|s| {
        for n in 1..=1_000 {
            s.append("INBOX", FakeMessage::numbered(n));
        }
        // Every row three times: the first 1,000-UID window overflows its row limit.
        s.repeat_rows = 3;
    });
    let one_window = SyncLimits {
        folder_window_budget: 1,
        ..SyncLimits::default()
    };
    let first = limited(
        Arc::new(PgRepository::new(pool.clone())),
        &server,
        one_window,
    );
    server.transcript();
    assert!(!pass(&first, binding).await);
    assert!(
        server.transcript().iter().any(|c| c == "UID FETCH 1:1000"),
        "the full window was tried"
    );
    let narrowed = sqlx::query_scalar!(
        "SELECT scan_window_end FROM imap_folder_state WHERE link_id = $1 AND folder_id = 'inbox'",
        binding.link_id
    )
    .fetch_one(&pool)
    .await
    .unwrap()
    .expect("the narrowed end is stored");
    assert!(narrowed < 1_000);
    // A reloaded engine starts from the narrowed window, not the overflowing one.
    let reloaded = limited(
        Arc::new(PgRepository::new(pool.clone())),
        &server,
        one_window,
    );
    pass(&reloaded, binding).await;
    let fetches = server
        .transcript()
        .into_iter()
        .filter(|c| c.starts_with("UID FETCH"))
        .collect::<Vec<_>>();
    assert_eq!(
        fetches.first(),
        Some(&format!("UID FETCH 1:{narrowed}")),
        "{fetches:?}"
    );
    server.with(|s| s.repeat_rows = 1);
    settle(&reloaded, binding).await;
    assert_eq!(live_locations(&pool, binding.link_id).await.len(), 1_000);
}

#[sqlx::test(migrations = false)]
async fn a_narrowed_window_end_is_stored_before_the_narrowed_fetch_fails(pool: PgPool) {
    schema(&pool).await;
    let overflowing = |server: &Arc<FakeServer>| {
        server.with(|s| {
            for n in 1..=1_000 {
                s.append("INBOX", FakeMessage::numbered(n));
            }
            s.repeat_rows = 3;
        })
    };
    // The same overflowing folder on another link, stopped right after the
    // first narrowing, shows which end the narrowed retry asks for.
    let probe = FakeServer::new(ServerCaps::default()).folder("inbox", "INBOX", FolderRole::Inbox);
    overflowing(&probe);
    let probe_binding = binding(&pool).await;
    let one_window = SyncLimits {
        folder_window_budget: 1,
        ..SyncLimits::default()
    };
    pass(
        &limited(
            Arc::new(PgRepository::new(pool.clone())),
            &probe,
            one_window,
        ),
        probe_binding,
    )
    .await;
    let narrowed = sqlx::query_scalar!(
        "SELECT scan_window_end FROM imap_folder_state WHERE link_id = $1 AND folder_id = 'inbox'",
        probe_binding.link_id
    )
    .fetch_one(&pool)
    .await
    .unwrap()
    .expect("the narrowed end is stored");
    let retry = format!("UID FETCH 1:{narrowed}");
    assert!(!"UID FETCH 1:1000".starts_with(&retry));

    let binding = binding(&pool).await;
    let server = FakeServer::new(ServerCaps::default()).folder("inbox", "INBOX", FolderRole::Inbox);
    overflowing(&server);
    server.with(|s| s.failures.push(retry.clone()));
    let engine = engine(Arc::new(PgRepository::new(pool.clone())), &server);
    let _ = engine.sync_now(binding, SyncScope::All).await;
    assert!(
        server.transcript().contains(&format!("{retry} FAILED")),
        "the narrowed fetch failed"
    );
    let stored = sqlx::query_scalar!(
        "SELECT scan_window_end FROM imap_folder_state WHERE link_id = $1 AND folder_id = 'inbox'",
        binding.link_id
    )
    .fetch_optional(&pool)
    .await
    .unwrap()
    .flatten();
    assert_eq!(
        stored,
        Some(narrowed),
        "the narrowed end was committed before the command that failed"
    );
}

#[sqlx::test(migrations = false)]
async fn two_sent_copies_of_one_submission_in_a_page_take_its_id_once(pool: PgPool) {
    schema(&pool).await;
    let binding = binding(&pool).await;
    let server = FakeServer::new(ServerCaps::default())
        .folder("inbox", "INBOX", FolderRole::Inbox)
        .folder("sent", "Sent", FolderRole::Sent);
    let repository = Arc::new(PgRepository::new(pool.clone()));
    let engine = engine(repository.clone(), &server);
    engine.sync_now(binding, SyncScope::All).await.unwrap();
    let draft: imap_engine_core::models::Draft = engine
        .create_draft(
            binding,
            OperationClass::Interactive,
            imap_engine_core::models::DraftInput {
                correlation: Uuid::now_v7(),
                revision: 1,
                reply_to: None,
                content: serde_json::json!({
                    "message_id": "synthetic-copy@example.net",
                    "message": {
                        "link_id": binding.link_id,
                        "subject": "Synthetic message",
                        "to": [{"email": "recipient@example.net"}],
                        "body_text": "Synthetic body",
                    },
                    "from": {"email": "owner@example.net"},
                }),
            },
        )
        .await
        .unwrap();
    // Submitted and waiting for its Sent copy.
    sqlx::query!(
        r#"UPDATE imap_state_entries
        SET document = jsonb_set(jsonb_set(jsonb_set(document,
            '{submission}', '"accepted"'), '{sent_copy_pending}', 'true'), '{draft,isDraft}', 'false')
        WHERE link_id = $1 AND kind = 'draft' AND key = $2"#,
        binding.link_id,
        draft.id.as_str(),
    )
    .execute(&pool)
    .await
    .unwrap();
    // The server holds two copies with the submission's Message-ID, read in one page.
    server.with(|s| {
        for n in 1..=2 {
            let mut copy = FakeMessage::numbered(n);
            copy.header =
                b"Message-ID: <synthetic-copy@example.net>\r\nSubject: Synthetic message\r\n\r\n"
                    .to_vec();
            s.append("Sent", copy);
        }
    });
    engine.sync_now(binding, SyncScope::All).await.unwrap();
    let sent = live_locations(&pool, binding.link_id)
        .await
        .into_iter()
        .filter(|(folder, _, _)| folder == "sent")
        .collect::<Vec<_>>();
    assert_eq!(
        sent,
        [
            ("sent".to_owned(), 1, draft.id.to_string()),
            ("sent".to_owned(), 2, draft.id.to_string())
        ]
    );
    let pending = sqlx::query_scalar!(
        r#"SELECT (document->>'sent_copy_pending')::boolean AS "pending!" FROM imap_state_entries
        WHERE link_id = $1 AND kind = 'draft' AND key = $2"#,
        binding.link_id,
        draft.id.as_str(),
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(!pending, "the submission's copy is accepted");
    let page = changes(&engine, binding, "sent", None).await;
    assert_eq!(page.changed, std::slice::from_ref(&draft.id));
    // One copy goes: the other keeps the message in Sent.
    let after = page.position;
    server.with(|s| {
        s.expunge("Sent", 1);
    });
    engine.sync_now(binding, SyncScope::All).await.unwrap();
    let delta = changes(&engine, binding, "sent", Some(after)).await;
    assert!(!delta.removed.contains(&draft.id), "{delta:?}");
}

#[sqlx::test(migrations = false)]
async fn a_message_its_canonical_feed_loses_in_a_remap_is_read_from_all_mail(pool: PgPool) {
    schema(&pool).await;
    let binding = binding(&pool).await;
    // A label feed in the Inbox role outranks All Mail as a canonical folder.
    let mut priority = label_feed("work", "Work");
    priority.folder.role = FolderRole::Inbox;
    let server = gmail_server().add(priority);
    let mut message = FakeMessage::numbered(2);
    message.labels = Some(vec!["Work".into()]);
    message.native.message_id = Some("g:a2".into());
    let expected = source(&message);
    server.with(|s| {
        s.append("[Gmail]/All Mail", message);
    });
    let repository = Arc::new(PgRepository::new(pool.clone()));
    let engine = limited(repository.clone(), &server, ONE_BATCH_A_PASS);
    settle(&engine, binding).await;
    assert_eq!(
        read_message(&engine, binding, "g:a2").await.folder_id,
        FolderId::from("work")
    );
    // The feed is remapped to a label the message does not carry; All Mail keeps it.
    server.with(|s| {
        s.folders
            .get_mut("feed:work")
            .unwrap()
            .catalog
            .virtual_label = Some("Later".into());
    });
    settle(&engine, binding).await;
    let read = read_message(&engine, binding, "g:a2").await;
    assert_eq!(read.folder_id, FolderId::from("all"));
    assert_eq!(read.mime_base64, expected);
}

#[sqlx::test(migrations = false)]
async fn a_round_cancelled_inside_the_first_changedsince_chunk_resumes_as_windows(pool: PgPool) {
    schema(&pool).await;
    let binding = binding(&pool).await;
    let server = FakeServer::new(ServerCaps {
        condstore: true,
        ..ServerCaps::default()
    })
    .folder("inbox", "INBOX", FolderRole::Inbox);
    server.with(|s| {
        for n in 1..=1_200 {
            s.append("INBOX", FakeMessage::numbered(n));
        }
    });
    let first = engine(Arc::new(PgRepository::new(pool.clone())), &server);
    first.sync_now(binding, SyncScope::All).await.unwrap();
    server.with(|s| {
        for uid in 1..=1_200 {
            s.set_flags("INBOX", uid, &["\\Seen"]);
        }
        s.slow_stream = Some(std::time::Duration::from_secs(600));
    });
    // The round is cancelled from outside while the first chunk is still arriving.
    let cancelled = tokio::time::timeout(
        std::time::Duration::from_secs(2),
        first.sync_now(binding, SyncScope::All),
    )
    .await;
    assert!(cancelled.is_err());
    sqlx::query!(
        "UPDATE imap_accounts SET lease_until = now() - interval '1 second' WHERE link_id = $1",
        binding.link_id
    )
    .execute(&pool)
    .await
    .unwrap();
    let stored = sqlx::query_scalar!(
        "SELECT scan_kind FROM imap_folder_state WHERE link_id = $1 AND folder_id = 'inbox'",
        binding.link_id
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        stored.as_deref(),
        Some("changed_since"),
        "saved before the command"
    );
    server.transcript();
    let reloaded = engine(Arc::new(PgRepository::new(pool.clone())), &server);
    reloaded.sync_now(binding, SyncScope::All).await.unwrap();
    let sweeps = server
        .transcript()
        .into_iter()
        .filter(|c| c.contains("CHANGEDSINCE"))
        .collect::<Vec<_>>();
    assert!(
        !sweeps.is_empty() && sweeps.iter().all(|c| !c.starts_with("UID FETCH 1:1200")),
        "{sweeps:?}"
    );
}

#[sqlx::test(migrations = false)]
async fn a_disabled_feed_keeps_reading_its_all_mail_rows(pool: PgPool) {
    schema(&pool).await;
    let binding = binding(&pool).await;
    let mut priority = label_feed("work", "Work");
    priority.folder.role = FolderRole::Inbox;
    let server = gmail_server().add(priority);
    let mut message = FakeMessage::numbered(2);
    message.labels = Some(vec!["Work".into()]);
    message.native.message_id = Some("g:a2".into());
    let expected = source(&message);
    server.with(|s| {
        s.append("[Gmail]/All Mail", message);
    });
    let repository = Arc::new(PgRepository::new(pool.clone()));
    let engine = engine(repository.clone(), &server);
    settle(&engine, binding).await;
    assert_eq!(
        read_message(&engine, binding, "g:a2").await.folder_id,
        FolderId::from("work")
    );
    // The feed is disabled: the catalog now lists the label's own mailbox, whose UID 2
    // with the same UIDVALIDITY is another message.
    let other = FakeMessage::numbered(900);
    let wrong = source(&other);
    server.with(|s| {
        let feed = s.folders.get_mut("feed:work").unwrap();
        feed.catalog.folder.sync_enabled = false;
        feed.catalog.path = "feed:work".into();
        feed.uid_validity = 1;
        feed.uid_next = 3;
        feed.messages.insert(2, other);
    });
    settle(&engine, binding).await;
    // Read through a fresh load while the feed is disabled.
    let reloaded = super::engine(Arc::new(PgRepository::new(pool.clone())), &server);
    let read = read_message(&reloaded, binding, "g:a2").await;
    assert_ne!(read.mime_base64, wrong, "never another mailbox's message");
    assert_eq!(read.mime_base64, expected);
}

#[sqlx::test(migrations = false)]
async fn a_rebuild_interrupted_after_its_reset_resumes_after_a_reload(pool: PgPool) {
    schema(&pool).await;
    let binding = binding(&pool).await;
    let server = gmail_server().add(label_feed("work", "Work"));
    server.with(|s| {
        for n in 2..=4 {
            let mut message = FakeMessage::numbered(n);
            message.labels = Some(vec!["Work".into(), "Later".into()]);
            message.native.message_id = Some(format!("g:a{n}"));
            s.append("[Gmail]/All Mail", message);
        }
    });
    let first = limited(
        Arc::new(PgRepository::new(pool.clone())),
        &server,
        ONE_BATCH_A_PASS,
    );
    settle(&first, binding).await;
    assert_eq!(listing(&first, binding, "work").await.len(), 3);
    // Remap to a label every message keeps, and fail the database write that follows
    // the rebuild's reset (the second write of the feed's folder row).
    server.with(|s| {
        s.folders
            .get_mut("feed:work")
            .unwrap()
            .catalog
            .virtual_label = Some("Later".into());
    });
    sqlx::raw_sql(
        r"
        CREATE SEQUENCE a5_trip;
        CREATE FUNCTION a5_fail_second_write() RETURNS trigger LANGUAGE plpgsql AS $$
        BEGIN
            IF nextval('a5_trip') = 2 THEN
                RAISE EXCEPTION 'injected failure after the reset';
            END IF;
            RETURN NEW;
        END $$;
        CREATE TRIGGER a5_fail_second_write BEFORE INSERT ON imap_state_entries
            FOR EACH ROW WHEN (NEW.kind = 'folder' AND NEW.key = 'work')
            EXECUTE FUNCTION a5_fail_second_write();
        ",
    )
    .execute(&pool)
    .await
    .unwrap();
    assert!(first.sync_now(binding, SyncScope::All).await.is_err());
    sqlx::raw_sql(
        "DROP TRIGGER a5_fail_second_write ON imap_state_entries; DROP FUNCTION a5_fail_second_write();",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        "UPDATE imap_accounts SET lease_until = now() - interval '1 second' WHERE link_id = $1",
        binding.link_id
    )
    .execute(&pool)
    .await
    .unwrap();
    // A reloaded engine finishes the rebuild: every retained message is projected
    // again and a consumer that starts now learns each one.
    let reloaded = limited(
        Arc::new(PgRepository::new(pool.clone())),
        &server,
        ONE_BATCH_A_PASS,
    );
    let early = changes(&reloaded, binding, "work", None).await;
    settle(&reloaded, binding).await;
    let later = changes(&reloaded, binding, "work", Some(early.position)).await;
    let mut seen = early.changed;
    seen.extend(later.changed);
    seen.sort();
    seen.dedup();
    assert_eq!(seen, ["g:a2", "g:a3", "g:a4"]);
    let mut listed = listing(&reloaded, binding, "work").await;
    listed.sort();
    assert_eq!(listed, ["g:a2", "g:a3", "g:a4"]);
}

/// Gmail stops listing All Mail: INBOX is listed as its own mailbox, enabled or not,
/// with the same numeric UIDVALIDITY and another message at UID 1.
async fn losing_the_gmail_plan_never_reads_inbox_uids_under_old_ids(pool: PgPool, enabled: bool) {
    schema(&pool).await;
    let binding = binding(&pool).await;
    let server = gmail_server();
    let repository = Arc::new(PgRepository::new(pool.clone()));
    let engine = engine(repository.clone(), &server);
    settle(&engine, binding).await;
    assert_eq!(
        read_message(&engine, binding, "g:a1").await.folder_id,
        FolderId::from("inbox")
    );
    let before = changes(&engine, binding, "inbox", None).await;
    assert_eq!(before.changed, ["g:a1"]);
    let other = FakeMessage::numbered(500);
    let wrong = source(&other);
    server.with(|s| {
        s.delete_folder("[Gmail]/All Mail");
        let mut inbox = s.folders.remove("feed:inbox").unwrap();
        inbox.catalog.path = "INBOX".into();
        inbox.catalog.virtual_label = None;
        inbox.catalog.physical = enabled;
        inbox.catalog.folder.sync_enabled = enabled;
        inbox.uid_validity = 1;
        inbox.uid_next = 1;
        inbox.refuses = false;
        s.folders.insert("INBOX".into(), inbox);
        s.append("INBOX", other);
    });
    let never_wrong = |read: &Result<Option<Message>, Error>| !matches!(read, Ok(Some(message)) if message.mime_base64.contains(&wrong));
    pass(&engine, binding).await;
    // Right after the catalog change, through a fresh load: the old id and cursor.
    let fresh = super::engine(Arc::new(PgRepository::new(pool.clone())), &server);
    let old = fresh
        .message(
            binding,
            OperationClass::Interactive,
            &MessageId::from("g:a1"),
        )
        .await;
    assert!(never_wrong(&old), "{old:?}");
    let outdated = fresh
        .changes(
            binding,
            OperationClass::Interactive,
            &FolderId::from("inbox"),
            Some(&before.position),
        )
        .await;
    assert!(
        matches!(outdated, Err(Error::CursorOutdated)),
        "{outdated:?}"
    );
    settle(&engine, binding).await;
    let old = engine
        .message(
            binding,
            OperationClass::Interactive,
            &MessageId::from("g:a1"),
        )
        .await;
    assert!(never_wrong(&old), "{old:?}");
    let listed = listing(&engine, binding, "inbox").await;
    if enabled {
        // INBOX's own UID 1 is indexed as its own message.
        assert_eq!(listed.len(), 1, "{listed:?}");
        assert_ne!(listed[0], "g:a1");
        assert_eq!(
            read_message(&engine, binding, listed[0].as_str())
                .await
                .mime_base64,
            wrong
        );
    } else {
        assert!(listed.is_empty(), "{listed:?}");
    }
}

#[sqlx::test(migrations = false)]
async fn losing_the_gmail_plan_retires_an_enabled_inbox_projection(pool: PgPool) {
    losing_the_gmail_plan_never_reads_inbox_uids_under_old_ids(pool, true).await;
}

#[sqlx::test(migrations = false)]
async fn losing_the_gmail_plan_retires_a_disabled_inbox_projection(pool: PgPool) {
    losing_the_gmail_plan_never_reads_inbox_uids_under_old_ids(pool, false).await;
}

#[sqlx::test(migrations = false)]
async fn a_scan_paused_before_inbox_became_a_feed_and_back_reindexes_its_prefix(pool: PgPool) {
    schema(&pool).await;
    let binding = binding(&pool).await;
    let server = FakeServer::new(ServerCaps {
        gmail: true,
        condstore: true,
        ..ServerCaps::default()
    })
    .folder("inbox", "INBOX", FolderRole::Inbox);
    server.with(|s| {
        for n in 1..=1_500 {
            s.append("INBOX", FakeMessage::numbered(n));
        }
    });
    // One window a pass: the first pass commits UIDs up to 1,000 and pauses.
    let one_window = SyncLimits {
        folder_window_budget: 1,
        ..SyncLimits::default()
    };
    let paused = limited(
        Arc::new(PgRepository::new(pool.clone())),
        &server,
        one_window,
    );
    assert!(!pass(&paused, binding).await);
    let after = sqlx::query_scalar!(
        "SELECT scan_after FROM imap_folder_state WHERE link_id = $1 AND folder_id = 'inbox'",
        binding.link_id
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(after.is_some_and(|after| after > 0), "{after:?}");
    let scanned = live_locations(&pool, binding.link_id)
        .await
        .into_iter()
        .find(|(folder, uid, _)| folder == "inbox" && *uid == 5)
        .unwrap()
        .2;
    // Gmail's All Mail appears, with the same numeric UIDVALIDITY: INBOX becomes a
    // label feed over it.
    let inbox = server.with(|s| s.folders.remove("INBOX").unwrap());
    server.add(CatalogFolder {
        folder: Folder {
            sync_enabled: true,
            id: "all".into(),
            parent_id: None,
            name: "All Mail".into(),
            role: FolderRole::Archive,
            has_children: false,
            total_items: None,
        },
        path: "[Gmail]/All Mail".into(),
        detected_role: Some(FolderRole::Archive),
        virtual_label: Some("\\All".into()),
        physical: true,
    });
    let mut feed = inbox.catalog.clone();
    feed.path = "[Gmail]/All Mail".into();
    feed.virtual_label = Some("\\Inbox".into());
    feed.physical = false;
    server.add(feed);
    let mut all_mail_five = None;
    server.with(|s| {
        let mut message = FakeMessage::numbered(9_000);
        message.labels = Some(vec!["\\Inbox".into()]);
        message.native.message_id = Some("g:projected".into());
        s.append("[Gmail]/All Mail", message);
        // All Mail's own UIDs 2 to 10, unlabelled: UID 5 is another message than
        // INBOX's UID 5.
        for n in 2..=10 {
            let message = FakeMessage::numbered(9_000 + n);
            if n == 5 {
                all_mail_five = Some(source(&message));
            }
            s.append("[Gmail]/All Mail", message);
        }
    });
    let wrong = all_mail_five.unwrap();
    // One backfill batch a pass: right after INBOX becomes a feed, the rows of its
    // own scan never answer under All Mail's path.
    let projecting = limited(
        Arc::new(PgRepository::new(pool.clone())),
        &server,
        ONE_BATCH_A_PASS,
    );
    pass(&projecting, binding).await;
    let fresh = super::engine(Arc::new(PgRepository::new(pool.clone())), &server);
    let read = fresh
        .message(
            binding,
            OperationClass::Interactive,
            &MessageId::from(scanned.as_str()),
        )
        .await;
    assert!(
        !matches!(&read, Ok(Some(message)) if message.mime_base64.contains(&wrong)),
        "{read:?}"
    );
    let engine = engine(Arc::new(PgRepository::new(pool.clone())), &server);
    settle(&engine, binding).await;
    assert_eq!(listing(&engine, binding, "inbox").await, ["g:projected"]);
    // All Mail is hidden again: INBOX is its own mailbox at the same epoch.
    server.with(|s| {
        s.delete_folder("[Gmail]/All Mail");
        s.folders.remove("feed:inbox");
        s.folders.insert("INBOX".into(), inbox);
    });
    let reloaded = super::engine(Arc::new(PgRepository::new(pool.clone())), &server);
    settle(&reloaded, binding).await;
    let listed = listing(&reloaded, binding, "inbox").await;
    assert_eq!(
        listed.len(),
        1_500,
        "the prefix below the old scan cursor is indexed"
    );
    assert!(!listed.contains(&MessageId::from("g:projected")));
}

fn all_mail_entry() -> CatalogFolder {
    CatalogFolder {
        folder: Folder {
            sync_enabled: true,
            id: "all".into(),
            parent_id: None,
            name: "All Mail".into(),
            role: FolderRole::Archive,
            has_children: false,
            total_items: None,
        },
        path: "[Gmail]/All Mail".into(),
        detected_role: Some(FolderRole::Archive),
        virtual_label: Some("\\All".into()),
        physical: true,
    }
}

fn gmail_caps() -> ServerCaps {
    ServerCaps {
        gmail: true,
        condstore: true,
        ..ServerCaps::default()
    }
}

#[sqlx::test(migrations = false)]
async fn an_excluded_scanned_folder_included_again_as_a_feed_never_reads_all_mail_uids(
    pool: PgPool,
) {
    schema(&pool).await;
    let binding = binding(&pool).await;
    // All Mail hidden: the custom folder Work is scanned as its own mailbox. Its
    // Inbox role makes it the messages' canonical folder, so point reads use its rows.
    let server = FakeServer::new(gmail_caps()).folder("work", "Work", FolderRole::Inbox);
    server.with(|s| {
        for n in 1..=6 {
            let mut message = FakeMessage::numbered(n);
            message.labels = Some(vec!["Work".into()]);
            message.native.message_id = Some(format!("g:w{n}"));
            s.append("Work", message);
        }
    });
    let engine = engine(Arc::new(PgRepository::new(pool.clone())), &server);
    settle(&engine, binding).await;
    assert_eq!(listing(&engine, binding, "work").await.len(), 6);
    // Excluded: the entry keeps its path, unmonitored.
    server.with(|s| {
        let work = &mut s.folders.get_mut("Work").unwrap().catalog;
        work.physical = false;
        work.folder.sync_enabled = false;
    });
    settle(&engine, binding).await;
    // All Mail is shown and Work included again: now a label feed over All Mail,
    // whose UID 5 is another message without the label, past the first backfill batch.
    let mut occupant = None;
    server.add(all_mail_entry());
    server.with(|s| {
        for n in 1..=6 {
            let message = FakeMessage::numbered(100 + n);
            if n == 5 {
                occupant = Some(source(&message));
            }
            s.append("[Gmail]/All Mail", message);
        }
        for n in 1..=6 {
            let mut message = FakeMessage::numbered(n);
            message.labels = Some(vec!["Work".into()]);
            message.native.message_id = Some(format!("g:w{n}"));
            s.append("[Gmail]/All Mail", message);
        }
        let work = &mut s.folders.get_mut("Work").unwrap().catalog;
        work.folder.sync_enabled = true;
        work.path = "[Gmail]/All Mail".into();
        work.virtual_label = Some("Work".into());
    });
    let wrong = occupant.unwrap();
    let projecting = limited(
        Arc::new(PgRepository::new(pool.clone())),
        &server,
        ONE_BATCH_A_PASS,
    );
    pass(&projecting, binding).await;
    let fresh = super::engine(Arc::new(PgRepository::new(pool.clone())), &server);
    let read = fresh
        .message(
            binding,
            OperationClass::Interactive,
            &MessageId::from("g:w5"),
        )
        .await;
    assert!(
        !matches!(&read, Ok(Some(message)) if message.mime_base64.contains(&wrong)),
        "{read:?}"
    );
    settle(&engine, binding).await;
    let mut listed = listing(&engine, binding, "work").await;
    listed.sort();
    assert_eq!(listed, ["g:w1", "g:w2", "g:w3", "g:w4", "g:w5", "g:w6"]);
}

#[sqlx::test(migrations = false)]
async fn excluding_gmail_spam_keeps_its_indexed_messages_readable(pool: PgPool) {
    schema(&pool).await;
    let binding = binding(&pool).await;
    let server = FakeServer::new(gmail_caps())
        .add(all_mail_entry())
        .add(CatalogFolder {
            folder: Folder {
                sync_enabled: true,
                id: "spam".into(),
                parent_id: None,
                name: "Spam".into(),
                role: FolderRole::Junk,
                has_children: false,
                total_items: None,
            },
            path: "[Gmail]/Spam".into(),
            detected_role: Some(FolderRole::Junk),
            virtual_label: Some("\\Spam".into()),
            physical: true,
        });
    let mut first = None;
    server.with(|s| {
        for n in 1..=3 {
            let mut message = FakeMessage::numbered(n);
            message.labels = Some(vec!["\\Spam".into()]);
            message.native.message_id = Some(format!("g:s{n}"));
            if n == 1 {
                first = Some(source(&message));
            }
            s.append("[Gmail]/Spam", message);
        }
    });
    let expected = first.unwrap();
    let engine = engine(Arc::new(PgRepository::new(pool.clone())), &server);
    settle(&engine, binding).await;
    assert_eq!(listing(&engine, binding, "spam").await.len(), 3);
    // Excluded: unmonitored, same mailbox and path, label kept.
    server.with(|s| {
        let spam = &mut s.folders.get_mut("[Gmail]/Spam").unwrap().catalog;
        spam.physical = false;
        spam.folder.sync_enabled = false;
    });
    settle(&engine, binding).await;
    let fresh = super::engine(Arc::new(PgRepository::new(pool.clone())), &server);
    assert_eq!(
        read_message(&fresh, binding, "g:s1").await.mime_base64,
        expected
    );
    assert_eq!(listing(&fresh, binding, "spam").await.len(), 3);
}
