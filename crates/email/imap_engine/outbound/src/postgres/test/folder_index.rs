//! The typed synchronization index on real PostgreSQL: range reads, fenced page
//! writes, pending vanishes, expiry and identity across passes.
use super::*;
use imap_engine_core::fingerprint::MessageFingerprint;
use imap_engine_core::inbound_ports::{ImapCommands, ImapMailbox};
use imap_engine_core::service::test::{
    TestCipher,
    fake_server::{FakeMessage, FakeServer},
};
use imap_engine_core::service::{Engine, VerificationScopeKey};
use imap_engine_core::sync_core::{ServerCaps, UidRange, identity::Locator};
use std::sync::Arc;

async fn binding(pool: &PgPool) -> Binding {
    let link = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO email_links(id,macro_id,provider)VALUES($1,'owner','IMAP')",
        link
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!("INSERT INTO imap_accounts(link_id,user_id,sync_generation,grant_generation,credential_ciphertext,state)VALUES($1,'owner',1,1,decode('01','hex'),$2)",link,serde_json::to_value(AccountState::default()).unwrap()).execute(pool).await.unwrap();
    Binding {
        link_id: link,
        sync_generation: SyncGeneration::new(1),
        grant_generation: GrantGeneration::new(1),
    }
}

fn engine(repository: Arc<PgRepository>, server: &Arc<FakeServer>) -> Engine {
    Engine::new_for_test(
        VerificationScopeKey::derive("synthetic-test-auth-key").unwrap(),
        repository,
        Arc::new(TestCipher),
        Arc::new(server.clone()),
        tokio_util::task::TaskTracker::new(),
        tokio_util::sync::CancellationToken::new(),
    )
}

fn two_folders(caps: ServerCaps) -> Arc<FakeServer> {
    let server = FakeServer::new(caps)
        .folder("inbox", "INBOX", FolderRole::Inbox)
        .folder("archive", "Archive", FolderRole::Archive);
    server.with(|s| {
        s.append("INBOX", FakeMessage::numbered(1));
    });
    server
}

async fn live_locations(pool: &PgPool, link: Uuid) -> Vec<(String, i64, String)> {
    sqlx::query!(
        r#"SELECT folder_id, uid, message_id AS "message_id!" FROM imap_message_locations
        WHERE link_id = $1 AND vanished_at IS NULL AND message_id IS NOT NULL ORDER BY folder_id, uid"#,
        link
    )
    .fetch_all(pool)
    .await
    .unwrap()
    .into_iter()
    .map(|r| (r.folder_id, r.uid, r.message_id))
    .collect()
}

async fn reservations(pool: &PgPool, link: Uuid) -> Vec<(String, String)> {
    sqlx::query!(
        "SELECT folder_id, message_id FROM imap_move_reservations WHERE link_id = $1 ORDER BY folder_id, message_id",
        link
    )
    .fetch_all(pool)
    .await
    .unwrap()
    .into_iter()
    .map(|row| (row.folder_id, row.message_id))
    .collect()
}

fn move_to(folder: &str) -> ActionRequest {
    ActionRequest {
        action: email_api_client_core::models::MessageAction::MoveToFolder(
            email_api_client_core::models::ProviderId::new(folder).unwrap(),
        ),
        expected_version: None,
    }
}

#[sqlx::test(migrations = false)]
async fn a_move_keeps_its_id_through_the_indexed_fingerprint_lookup(pool: PgPool) {
    schema(&pool).await;
    let binding = binding(&pool).await;
    let server = two_folders(ServerCaps::default());
    let repository = Arc::new(PgRepository::new(pool.clone()));
    let engine = engine(repository.clone(), &server);
    engine.sync_now(binding, SyncScope::All).await.unwrap();
    let before = live_locations(&pool, binding.link_id).await;
    assert_eq!(before.len(), 1);
    server.with(|s| s.move_message("INBOX", 1, "Archive"));
    engine.sync_now(binding, SyncScope::All).await.unwrap();
    let after = live_locations(&pool, binding.link_id).await;
    assert_eq!(after, [("archive".into(), 1, before[0].2.clone())]);
    let pending = sqlx::query_scalar!(
        "SELECT count(*) FROM imap_message_locations WHERE link_id = $1 AND vanished_at IS NOT NULL",
        binding.link_id
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(pending, Some(0), "the consumed pending vanish is deleted");
    // No header document is stored on a location; the digest is a checked column.
    for invalid in [vec![0u8; 31], vec![0u8; 33]] {
        let result = sqlx::query!(
            "UPDATE imap_message_locations SET fingerprint = $2 WHERE link_id = $1",
            binding.link_id,
            invalid
        )
        .execute(&pool)
        .await;
        assert_eq!(
            result
                .unwrap_err()
                .as_database_error()
                .unwrap()
                .code()
                .as_deref(),
            Some("23514")
        );
    }
    let unreadable_with_message = sqlx::query!(
        "UPDATE imap_message_locations SET unreadable_reason = 'header_too_large' WHERE link_id = $1",
        binding.link_id
    )
    .execute(&pool)
    .await;
    assert!(unreadable_with_message.is_err());
}

#[sqlx::test(migrations = false)]
async fn the_same_digest_never_crosses_links(pool: PgPool) {
    schema(&pool).await;
    let a = binding(&pool).await;
    let b = binding(&pool).await;
    let server_a = two_folders(ServerCaps::default());
    let server_b = two_folders(ServerCaps::default());
    let repository = Arc::new(PgRepository::new(pool.clone()));
    engine(repository.clone(), &server_a)
        .sync_now(a, SyncScope::All)
        .await
        .unwrap();
    engine(repository.clone(), &server_b)
        .sync_now(b, SyncScope::All)
        .await
        .unwrap();
    let foreign = live_locations(&pool, b.link_id).await;
    let original = live_locations(&pool, a.link_id).await[0].2.clone();
    // B's copy vanishes and A's copy arrives in Archive: A must not take B's pending id.
    server_b.with(|s| {
        s.expunge("INBOX", 1);
    });
    engine(repository.clone(), &server_b)
        .sync_now(b, SyncScope::All)
        .await
        .unwrap();
    server_a.with(|s| {
        let copy = s.folders["INBOX"].messages[&1].clone();
        s.append("Archive", copy);
    });
    engine(repository.clone(), &server_a)
        .sync_now(a, SyncScope::All)
        .await
        .unwrap();
    let after = live_locations(&pool, a.link_id).await;
    assert_eq!(after.len(), 2);
    assert_ne!(after[0].2, foreign[0].2);
    assert_ne!(after[1].2, foreign[0].2);
    assert!(after.iter().any(|l| l.2 == original));
}

#[sqlx::test(migrations = false)]
async fn a_uidvalidity_change_keeps_identity_through_pending_vanishes(pool: PgPool) {
    schema(&pool).await;
    let binding = binding(&pool).await;
    let server = two_folders(ServerCaps::default());
    let repository = Arc::new(PgRepository::new(pool.clone()));
    let engine = engine(repository.clone(), &server);
    engine.sync_now(binding, SyncScope::All).await.unwrap();
    let before = live_locations(&pool, binding.link_id).await;
    server.with(|s| s.recreate("INBOX"));
    engine.sync_now(binding, SyncScope::All).await.unwrap();
    let epoch = sqlx::query_scalar!(
        "SELECT uid_validity FROM imap_folder_state WHERE link_id = $1 AND folder_id = 'inbox'",
        binding.link_id
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(epoch, 2);
    assert_eq!(live_locations(&pool, binding.link_id).await, before);
}

#[sqlx::test(migrations = false)]
async fn a_move_without_copyuid_resolves_its_placeholder(pool: PgPool) {
    schema(&pool).await;
    let binding = binding(&pool).await;
    let server = two_folders(ServerCaps::default());
    let repository = Arc::new(PgRepository::new(pool.clone()));
    let engine = engine(repository.clone(), &server);
    engine.sync_now(binding, SyncScope::All).await.unwrap();
    let id = live_locations(&pool, binding.link_id).await[0].2.clone();
    engine
        .apply(
            binding,
            OperationClass::Interactive,
            &MessageId::from(id.as_str()),
            ActionRequest {
                action: email_api_client_core::models::MessageAction::MoveToFolder(
                    email_api_client_core::models::ProviderId::new("archive").unwrap(),
                ),
                expected_version: None,
            },
        )
        .await
        .unwrap();
    // The source stays as move evidence until a scan sees it gone; the destination
    // is a reservation until a scan finds the message there.
    assert_eq!(
        live_locations(&pool, binding.link_id).await,
        [("inbox".into(), 1, id.clone())]
    );
    assert_eq!(
        reservations(&pool, binding.link_id).await,
        [("archive".to_owned(), id.clone())]
    );
    engine.sync_now(binding, SyncScope::All).await.unwrap();
    assert_eq!(
        live_locations(&pool, binding.link_id).await,
        [("archive".into(), 1, id)]
    );
    assert!(reservations(&pool, binding.link_id).await.is_empty());
}

#[sqlx::test(migrations = false)]
async fn range_reads_window_ends_writes_and_expiry(pool: PgPool) {
    schema(&pool).await;
    let binding = binding(&pool).await;
    let server = FakeServer::new(ServerCaps::default()).folder("inbox", "INBOX", FolderRole::Inbox);
    server.with(|s| {
        for n in 1..=5 {
            s.append("INBOX", FakeMessage::numbered(n));
        }
    });
    let repository = Arc::new(PgRepository::new(pool.clone()));
    engine(repository.clone(), &server)
        .sync_now(binding, SyncScope::All)
        .await
        .unwrap();
    let mut account = repository
        .acquire_scoped(binding, StateSelection::Sync)
        .await
        .unwrap();
    let key = FolderKey {
        folder_id: "inbox".into(),
        uid_validity: UidValidity::new(1).unwrap(),
    };
    assert_eq!(
        repository.window_end(&account, &key, 0, 2).await.unwrap(),
        Uid::new(2)
    );
    assert_eq!(
        repository.window_end(&account, &key, 3, 5).await.unwrap(),
        None
    );
    let range = repository
        .read_range(
            &account,
            &key,
            UidRange {
                first: Uid::new(2).unwrap(),
                last: Uid::new(4).unwrap(),
            },
        )
        .await
        .unwrap();
    assert_eq!(
        range.iter().map(|r| r.uid.get()).collect::<Vec<_>>(),
        [2, 3, 4]
    );
    let vanished_id = range[0].message_id.clone().unwrap();
    let now = Utc::now();
    repository
        .apply(
            &mut account,
            PageCommit {
                vanished: vec![Locator {
                    folder_id: "inbox".into(),
                    uid_validity: UidValidity::new(1),
                    uid: Uid::new(2),
                }],
                unreadable: vec![(
                    key.clone(),
                    Uid::new(9).unwrap(),
                    UnreadableReason::HeaderTooLarge,
                )],
                ..PageCommit::default()
            },
            now,
        )
        .await
        .unwrap();
    assert_eq!(
        repository.window_end(&account, &key, 0, 2).await.unwrap(),
        Uid::new(3)
    );
    let rows = repository
        .read_uids(
            &account,
            &key,
            &[Uid::new(2).unwrap(), Uid::new(9).unwrap()],
        )
        .await
        .unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(
        rows[0].message_id, None,
        "an unreadable location is read back for retry"
    );
    assert_eq!(repository.unreadable_count(&account).await.unwrap(), 1);
    // A stale revision is fenced.
    account.revision -= 1;
    assert!(matches!(
        repository
            .apply(&mut account, PageCommit::default(), now)
            .await,
        Err(Error::Conflict)
    ));
    account.revision += 1;
    let far = now + chrono::Duration::days(30);
    assert_eq!(
        repository
            .maintain(
                &mut account,
                now,
                now,
                far - chrono::Duration::days(60),
                1000
            )
            .await
            .unwrap()
            .deleted_messages,
        0
    );
    assert_eq!(
        repository
            .maintain(
                &mut account,
                now,
                now + chrono::Duration::seconds(1),
                far - chrono::Duration::days(60),
                1000
            )
            .await
            .unwrap()
            .deleted_messages,
        1
    );
    assert!(
        repository
            .messages(&account, &[vanished_id])
            .await
            .unwrap()
            .is_empty()
    );
    repository.release(&account).await.unwrap();
    assert_eq!(live_locations(&pool, binding.link_id).await.len(), 4);
}

#[sqlx::test(migrations = false)]
async fn page_writes_keep_only_the_retained_journal(pool: PgPool) {
    schema(&pool).await;
    let binding = binding(&pool).await;
    let repository = Arc::new(PgRepository::new(pool.clone()));
    let mut account = repository
        .acquire_scoped(binding, StateSelection::Sync)
        .await
        .unwrap();
    let mut folder = FolderState::new(
        Folder {
            sync_enabled: true,
            id: "inbox".into(),
            parent_id: None,
            name: "INBOX".into(),
            role: FolderRole::Inbox,
            has_children: false,
            total_items: None,
        },
        "INBOX".into(),
    );
    folder.uid_validity = UidValidity::new(1);
    folder.sequence = JOURNAL_RETAINED + 2;
    folder.journal = (1..=3)
        .map(|sequence| Change {
            sequence,
            id: MessageId::from(format!("m:{sequence}").as_str()),
            removed: false,
        })
        .collect();
    repository
        .apply(
            &mut account,
            PageCommit {
                folders: vec![folder],
                ..PageCommit::default()
            },
            Utc::now(),
        )
        .await
        .unwrap();
    repository.release(&account).await.unwrap();
    let kept = sqlx::query_scalar!(
        r#"SELECT sequence AS "sequence!" FROM imap_state_entries WHERE link_id = $1 AND kind = 'change' ORDER BY sequence"#,
        binding.link_id
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(kept, [3]);
}

#[sqlx::test(migrations = false)]
async fn two_moves_without_copyuid_to_one_folder_keep_both_reservations(pool: PgPool) {
    schema(&pool).await;
    let binding = binding(&pool).await;
    let server = two_folders(ServerCaps::default());
    server.with(|s| {
        s.append("INBOX", FakeMessage::numbered(2));
    });
    let repository = Arc::new(PgRepository::new(pool.clone()));
    let engine = engine(repository.clone(), &server);
    engine.sync_now(binding, SyncScope::All).await.unwrap();
    let live = live_locations(&pool, binding.link_id).await;
    let (first, second) = (live[0].2.clone(), live[1].2.clone());
    engine
        .apply(
            binding,
            OperationClass::Interactive,
            &MessageId::from(first.as_str()),
            move_to("archive"),
        )
        .await
        .unwrap();
    engine
        .apply(
            binding,
            OperationClass::Interactive,
            &MessageId::from(second.as_str()),
            move_to("archive"),
        )
        .await
        .unwrap();
    let mut expected = vec![
        ("archive".to_owned(), first.clone()),
        ("archive".to_owned(), second.clone()),
    ];
    expected.sort();
    assert_eq!(reservations(&pool, binding.link_id).await, expected);
    // Destination first: the Archive pass alone resolves both by their reservations.
    engine
        .sync_at(
            binding,
            SyncScope::Folders {
                ids: vec!["archive".into()],
            },
            Utc::now(),
        )
        .await
        .unwrap();
    let archive = live_locations(&pool, binding.link_id)
        .await
        .into_iter()
        .filter(|(folder, _, _)| folder == "archive")
        .map(|(_, _, id)| id)
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(archive, [first, second].into_iter().collect());
}

#[sqlx::test(migrations = false)]
async fn two_uids_sharing_an_emailid_commit_in_one_page(pool: PgPool) {
    schema(&pool).await;
    let binding = binding(&pool).await;
    let server = FakeServer::new(ServerCaps {
        objectid: true,
        ..ServerCaps::default()
    })
    .folder("inbox", "INBOX", FolderRole::Inbox);
    server.with(|s| {
        for n in 1..=2 {
            let mut copy = FakeMessage::numbered(n);
            copy.native.message_id = Some("o:shared".into());
            s.append("INBOX", copy);
        }
    });
    let repository = Arc::new(PgRepository::new(pool.clone()));
    engine(repository.clone(), &server)
        .sync_now(binding, SyncScope::All)
        .await
        .unwrap();
    assert_eq!(
        live_locations(&pool, binding.link_id).await,
        [
            ("inbox".into(), 1, "o:shared".into()),
            ("inbox".into(), 2, "o:shared".into())
        ]
    );
}

#[sqlx::test(migrations = false)]
async fn expiry_is_fenced_even_when_it_only_deletes_locations(pool: PgPool) {
    schema(&pool).await;
    let binding = binding(&pool).await;
    let server = two_folders(ServerCaps {
        objectid: true,
        ..ServerCaps::default()
    });
    server.with(|s| {
        s.folders
            .get_mut("INBOX")
            .unwrap()
            .messages
            .get_mut(&1)
            .unwrap()
            .native
            .message_id = Some("o:kept".into());
    });
    let repository = Arc::new(PgRepository::new(pool.clone()));
    let engine = engine(repository.clone(), &server);
    engine.sync_now(binding, SyncScope::All).await.unwrap();
    // A copy sharing its EMAILID keeps the message live while the inbox location is pending.
    server.with(|s| {
        let copy = s.folders["INBOX"].messages[&1].clone();
        s.append("Archive", copy);
    });
    engine.sync_now(binding, SyncScope::All).await.unwrap();
    let mut account = repository
        .acquire_scoped(binding, StateSelection::Sync)
        .await
        .unwrap();
    let now = Utc::now();
    repository
        .apply(
            &mut account,
            PageCommit {
                vanished: vec![Locator {
                    folder_id: "inbox".into(),
                    uid_validity: UidValidity::new(1),
                    uid: Uid::new(1),
                }],
                ..PageCommit::default()
            },
            now - chrono::Duration::hours(1),
        )
        .await
        .unwrap();
    account.revision -= 1;
    let stale = repository
        .maintain(
            &mut account,
            now,
            now,
            now - chrono::Duration::days(2),
            1000,
        )
        .await;
    assert!(matches!(stale, Err(Error::Conflict)), "{stale:?}");
    account.revision += 1;
    let round = repository
        .maintain(
            &mut account,
            now,
            now,
            now - chrono::Duration::days(2),
            1000,
        )
        .await
        .unwrap();
    assert_eq!((round.expired, round.deleted_messages), (1, 0));
    repository.release(&account).await.unwrap();
    assert_eq!(live_locations(&pool, binding.link_id).await.len(), 1);
}

#[sqlx::test(migrations = false)]
async fn expiry_keeps_live_younger_and_fallback_messages_and_runs_in_batches(pool: PgPool) {
    schema(&pool).await;
    let binding = binding(&pool).await;
    let server = FakeServer::new(ServerCaps::default()).folder("inbox", "INBOX", FolderRole::Inbox);
    server.with(|s| {
        for n in 1..=5 {
            s.append("INBOX", FakeMessage::numbered(n));
        }
    });
    let repository = Arc::new(PgRepository::new(pool.clone()));
    engine(repository.clone(), &server)
        .sync_now(binding, SyncScope::All)
        .await
        .unwrap();
    let mut account = repository
        .acquire_scoped(binding, StateSelection::Sync)
        .await
        .unwrap();
    let now = Utc::now();
    let old = now - chrono::Duration::hours(1);
    let at = |uid| Locator {
        folder_id: "inbox".into(),
        uid_validity: UidValidity::new(1),
        uid,
    };
    repository
        .apply(
            &mut account,
            PageCommit {
                vanished: vec![at(Uid::new(1)), at(Uid::new(2)), at(Uid::new(3))],
                ..PageCommit::default()
            },
            old,
        )
        .await
        .unwrap();
    repository
        .apply(
            &mut account,
            PageCommit {
                vanished: vec![at(Uid::new(4))],
                ..PageCommit::default()
            },
            now,
        )
        .await
        .unwrap();
    let cutoff = now - chrono::Duration::minutes(10);
    let reservations_before = now - chrono::Duration::days(2);
    let first = repository
        .maintain(&mut account, now, cutoff, reservations_before, 2)
        .await
        .unwrap();
    assert_eq!(first.expired, 2, "one bounded batch");
    assert!(first.more(2));
    let second = repository
        .maintain(&mut account, now, cutoff, reservations_before, 2)
        .await
        .unwrap();
    assert_eq!(second.expired, 1);
    assert_eq!(first.deleted_messages + second.deleted_messages, 3);
    repository.release(&account).await.unwrap();
    // The younger pending vanish and the live location remain.
    let remaining = sqlx::query_scalar!(
        "SELECT count(*) FROM imap_message_locations WHERE link_id = $1",
        binding.link_id
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(remaining, Some(2));
}

#[sqlx::test(migrations = false)]
async fn a_uidvalidity_reset_retires_old_rows_in_bounded_fenced_rounds(pool: PgPool) {
    schema(&pool).await;
    let binding = binding(&pool).await;
    let server = FakeServer::new(ServerCaps::default()).folder("inbox", "INBOX", FolderRole::Inbox);
    server.with(|s| {
        for n in 1..=5 {
            s.append("INBOX", FakeMessage::numbered(n));
        }
    });
    let repository = Arc::new(PgRepository::new(pool.clone()));
    engine(repository.clone(), &server)
        .sync_now(binding, SyncScope::All)
        .await
        .unwrap();
    let mut account = repository
        .acquire_scoped(binding, StateSelection::Sync)
        .await
        .unwrap();
    let mut folder = account.state.folders["inbox"].clone();
    folder.uid_validity = UidValidity::new(2);
    repository
        .reset_folder(&mut account, &folder)
        .await
        .unwrap();
    let now = Utc::now();
    let round = repository
        .maintain(
            &mut account,
            now,
            now - chrono::Duration::minutes(10),
            now - chrono::Duration::days(2),
            3,
        )
        .await
        .unwrap();
    assert_eq!(round.retired, 3);
    let round = repository
        .maintain(
            &mut account,
            now,
            now - chrono::Duration::minutes(10),
            now - chrono::Duration::days(2),
            3,
        )
        .await
        .unwrap();
    assert_eq!(round.retired, 2);
    repository.release(&account).await.unwrap();
    assert!(live_locations(&pool, binding.link_id).await.is_empty());
}

#[sqlx::test(migrations = false)]
async fn a_flag_change_neither_reads_nor_rewrites_stored_headers(pool: PgPool) {
    schema(&pool).await;
    let binding = binding(&pool).await;
    let server = FakeServer::new(ServerCaps {
        condstore: true,
        ..ServerCaps::default()
    })
    .folder("inbox", "INBOX", FolderRole::Inbox);
    server.with(|s| {
        s.append("INBOX", FakeMessage::numbered(1));
    });
    let repository = Arc::new(PgRepository::new(pool.clone()));
    let engine = engine(repository.clone(), &server);
    engine.sync_now(binding, SyncScope::All).await.unwrap();
    let header = || {
        sqlx::query_scalar!(
            r#"SELECT body FROM imap_state_entries WHERE link_id = $1 AND kind = 'message'"#,
            binding.link_id
        )
        .fetch_one(&pool)
    };
    let before = header().await.unwrap().expect("headers in the body column");
    let account = repository
        .acquire_scoped(binding, StateSelection::Sync)
        .await
        .unwrap();
    let id = live_locations(&pool, binding.link_id).await[0].2.clone();
    let metadata = repository
        .messages(
            &account,
            std::slice::from_ref(&MessageId::from(id.as_str())),
        )
        .await
        .unwrap();
    assert!(
        metadata[0].mime_base64.is_empty(),
        "metadata reads leave headers out"
    );
    repository.release(&account).await.unwrap();
    server.with(|s| s.set_flags("INBOX", 1, &["\\Seen"]));
    engine.sync_now(binding, SyncScope::All).await.unwrap();
    assert_eq!(header().await.unwrap(), Some(before));
    let read = repository
        .read_scoped(
            binding,
            StateSelection::Message(MessageId::from(id.as_str())),
        )
        .await
        .unwrap();
    assert!(!read.state.messages[&id].mime_base64.is_empty());
}

#[sqlx::test(migrations = false)]
async fn sent_drafts_finds_only_the_requested_message_ids(pool: PgPool) {
    schema(&pool).await;
    let binding = binding(&pool).await;
    let repository = Arc::new(PgRepository::new(pool.clone()));
    for (key, message_id) in [
        ("m:wanted", "<wanted@example.net>"),
        ("m:other", "other@example.net"),
    ] {
        sqlx::query!(
            "INSERT INTO imap_state_entries (link_id, kind, key, document) VALUES ($1, 'draft', $2, $3)",
            binding.link_id,
            key,
            serde_json::json!({
                "draft": {"id": key, "conversationId": "t", "version": "v", "isDraft": false, "appRevision": 1, "contentFingerprint": "f"},
                "input": {"correlation": Uuid::now_v7(), "revision": 1, "reply_to": null, "content": {"message_id": message_id, "body_html": "large"}},
                "attachments": {},
                "submission": null
            }),
        )
        .execute(&pool)
        .await
        .unwrap();
    }
    let account = repository
        .acquire_scoped(binding, StateSelection::Sync)
        .await
        .unwrap();
    assert!(
        account.state.drafts.is_empty(),
        "sync no longer loads drafts"
    );
    let found = repository
        .sent_drafts(&account, &["wanted@example.net".to_owned()])
        .await
        .unwrap();
    repository.release(&account).await.unwrap();
    assert_eq!(found.len(), 1);
    let (key, draft) = &found["wanted@example.net"];
    assert_eq!(key, "m:wanted");
    assert_eq!(
        draft.input.content,
        serde_json::json!({"message_id": "<wanted@example.net>"})
    );
}

#[sqlx::test(migrations = false)]
async fn identity_lookups_return_at_most_the_fanout_limit(pool: PgPool) {
    schema(&pool).await;
    let binding = binding(&pool).await;
    let repository = Arc::new(PgRepository::new(pool.clone()));
    let fingerprint = MessageFingerprint::new(b"popular", Utc::now(), 1);
    let limit = imap_engine_core::sync_core::IDENTITY_FANOUT_LIMIT;
    for uid in 1..=(limit as i64 + 10) {
        sqlx::query!(
            "INSERT INTO imap_message_locations (link_id, folder_id, uid_validity, uid, message_id, fingerprint, vanished_at) VALUES ($1, 'inbox', 1, $2, 'm:popular', $3, now())",
            binding.link_id,
            uid,
            fingerprint.as_bytes().to_vec(),
        )
        .execute(&pool)
        .await
        .unwrap();
    }
    let account = repository
        .acquire_scoped(binding, StateSelection::Sync)
        .await
        .unwrap();
    let candidates = repository
        .candidates(&account, &[fingerprint], None, Utc::now())
        .await
        .unwrap();
    let locations = repository
        .locations_of(&account, &[MessageId::from("m:popular")])
        .await
        .unwrap();
    repository.release(&account).await.unwrap();
    assert_eq!(candidates.len(), limit);
    assert_eq!(locations.len(), limit);
}

#[sqlx::test(migrations = false)]
async fn scan_progress_and_repairs_survive_a_reload(pool: PgPool) {
    schema(&pool).await;
    let binding = binding(&pool).await;
    let repository = Arc::new(PgRepository::new(pool.clone()));
    let mut account = repository
        .acquire_scoped(binding, StateSelection::Sync)
        .await
        .unwrap();
    let mut folder = FolderState::new(
        Folder {
            sync_enabled: true,
            id: "inbox".into(),
            parent_id: None,
            name: "INBOX".into(),
            role: FolderRole::Inbox,
            has_children: false,
            total_items: None,
        },
        "INBOX".into(),
    );
    folder.uid_validity = UidValidity::new(7);
    folder.physical = true;
    let started = imap_engine_core::sync_core::MailboxStatus {
        uid_validity: Some(UidValidity::new(7).unwrap()),
        uid_next: Some(UidNext::new(90_001).unwrap()),
        messages: 90_000,
        highest_modseq: Some(ModSeq::new(55).unwrap()),
    };
    folder.progress = SyncProgress {
        scan: Some(imap_engine_core::sync_core::ScanProgress {
            after: 64_000,
            started,
            kind: imap_engine_core::sync_core::ScanKind::ChangedSince {
                modseq: ModSeq::new(40).unwrap(),
            },
            window_end: None,
        }),
        rescan_required: true,
        repair_due: Some(Utc::now()),
        unreadable_due: Some(Utc::now()),
        repair_after: Some(1_000),
        rebuilding: false,
        status_checked_at: None,
        backfill_after: None,
        last_pass_at: Some(Utc::now()),
    };
    repository
        .apply(
            &mut account,
            PageCommit {
                folders: vec![folder.clone()],
                ..PageCommit::default()
            },
            Utc::now(),
        )
        .await
        .unwrap();
    repository.release(&account).await.unwrap();
    let reloaded = repository
        .acquire_scoped(binding, StateSelection::Sync)
        .await
        .unwrap();
    let progress = &reloaded.state.folders["inbox"].progress;
    assert_eq!(progress.scan, folder.progress.scan);
    assert!(progress.rescan_required);
    assert!(progress.repair_due.is_some());
    repository.release(&reloaded).await.unwrap();
}

/// Audit 2: the real driver over PostgreSQL across yields, reloads and resets.
pub(super) mod audit2 {
    use super::*;
    use imap_engine_core::service::folder_sync::SyncLimits;
    use imap_engine_core::service::test::folder_sync::gmail_server;

    /// More passes than any test needs to complete a sync.
    pub(super) const SETTLE_ROUNDS: usize = 200;

    pub(super) const TWO_WINDOWS: SyncLimits = SyncLimits {
        folder_window_budget: 2,
        exact_attempt_budget: 256,
        backfill_batch: 500,
        backfill_batches_per_pass: 64,
        pass_work_budget: imap_engine_core::service::folder_sync::PASS_WORK_BUDGET,
    };

    pub(super) fn limited(
        repository: Arc<PgRepository>,
        server: &Arc<FakeServer>,
        limits: SyncLimits,
    ) -> Engine {
        engine(repository, server).with_sync_limits(limits)
    }

    /// One pass; true when it completed.
    pub(super) async fn pass(engine: &Engine, binding: Binding) -> bool {
        engine.sync_now(binding, SyncScope::All).await.unwrap() == serde_json::Value::Bool(true)
    }

    /// Passes until one completes; a pass that never completes fails the test
    /// instead of hanging it.
    pub(super) async fn settle(engine: &Engine, binding: Binding) {
        for _ in 0..SETTLE_ROUNDS {
            if pass(engine, binding).await {
                return;
            }
        }
        panic!("still yielding after {SETTLE_ROUNDS} passes");
    }

    pub(super) async fn changes(
        engine: &Engine,
        binding: Binding,
        folder: &str,
        position: Option<JournalPosition>,
    ) -> ChangePage {
        engine
            .changes(
                binding,
                OperationClass::Interactive,
                &FolderId::from(folder),
                position.as_ref(),
            )
            .await
            .unwrap()
    }

    /// Every id an initial Changes listing of `folder` returns, across pages.
    pub(super) async fn listing(engine: &Engine, binding: Binding, folder: &str) -> Vec<MessageId> {
        let mut ids = Vec::new();
        let mut position = None;
        loop {
            let page = changes(engine, binding, folder, position).await;
            ids.extend(page.changed);
            if !page.has_more {
                return ids;
            }
            position = Some(page.position);
        }
    }

    pub(super) fn inbox_with(messages: u32) -> Arc<FakeServer> {
        let server = FakeServer::new(ServerCaps::default())
            .folder("inbox", "INBOX", FolderRole::Inbox)
            .folder("zeta", "Zeta", FolderRole::Other);
        server.with(|s| {
            for n in 1..=messages {
                s.append("INBOX", FakeMessage::numbered(n));
            }
        });
        server
    }

    #[sqlx::test(migrations = false)]
    async fn a_first_scan_cut_by_its_budget_resumes_after_a_reload(pool: PgPool) {
        schema(&pool).await;
        let binding = binding(&pool).await;
        let server = inbox_with(2_500);
        let repository = Arc::new(PgRepository::new(pool.clone()));
        let engine = limited(repository.clone(), &server, TWO_WINDOWS);
        assert!(!pass(&engine, binding).await, "the first round yields");
        let stored = sqlx::query!(
            "SELECT uid_validity, scan_after, scan_kind FROM imap_folder_state WHERE link_id = $1 AND folder_id = 'inbox'",
            binding.link_id
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(
            stored.uid_validity, 1,
            "the selected epoch is stored with the position"
        );
        assert_eq!(stored.scan_kind.as_deref(), Some("full"));
        let after = stored.scan_after.unwrap();
        assert!(after > 0);
        // Each execute loads the account afresh: the cursor survives the reload.
        server.transcript();
        pass(&engine, binding).await;
        let transcript = server.transcript();
        let first = transcript
            .iter()
            .find(|c| c.starts_with("UID FETCH"))
            .unwrap();
        assert!(
            first.starts_with(&format!("UID FETCH {}:", after + 1)),
            "{first}"
        );
        settle(&engine, binding).await;
        assert_eq!(live_locations(&pool, binding.link_id).await.len(), 2_500);
        assert_eq!(listing(&engine, binding, "inbox").await.len(), 2_500);
    }

    #[sqlx::test(migrations = false)]
    async fn a_uidvalidity_change_during_an_unfinished_first_scan_rebuilds(pool: PgPool) {
        schema(&pool).await;
        let binding = binding(&pool).await;
        let server = inbox_with(2_500);
        let repository = Arc::new(PgRepository::new(pool.clone()));
        let engine = limited(repository.clone(), &server, TWO_WINDOWS);
        assert!(!pass(&engine, binding).await);
        let old = live_locations(&pool, binding.link_id).await;
        assert!(!old.is_empty());
        server.with(|s| s.recreate("INBOX"));
        // Fail the rebuild right after its reset, before any new window commits and
        // before maintenance retires the old rows.
        server.with(|s| s.failures.push("UID FETCH".into()));
        assert!(engine.sync_now(binding, SyncScope::All).await.is_err());
        let state = sqlx::query!(
            "SELECT uid_validity, scan_after FROM imap_folder_state WHERE link_id = $1 AND folder_id = 'inbox'",
            binding.link_id
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(
            state.uid_validity, 2,
            "a rebuild, not a resume of the old cursor"
        );
        // Old rows still live in the table are no folder's membership any more.
        assert!(listing(&engine, binding, "inbox").await.is_empty());
        let read = repository
            .read_scoped(
                binding,
                StateSelection::Message(MessageId::from(old[0].2.as_str())),
            )
            .await
            .unwrap();
        assert!(
            read.state.locations.is_empty(),
            "an old locator is not addressable"
        );
        settle(&engine, binding).await;
        let live = sqlx::query_scalar!(
            "SELECT count(*) FROM imap_message_locations WHERE link_id = $1 AND vanished_at IS NULL AND uid_validity = 2",
            binding.link_id
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(live, Some(2_500));
        let stale = sqlx::query_scalar!(
            "SELECT count(*) FROM imap_message_locations WHERE link_id = $1 AND vanished_at IS NULL AND uid_validity = 1",
            binding.link_id
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(stale, Some(0), "retired from the queue");
        assert_eq!(listing(&engine, binding, "inbox").await.len(), 2_500);
    }

    #[sqlx::test(migrations = false)]
    async fn an_identical_delivery_elsewhere_cannot_take_a_moved_identity(pool: PgPool) {
        schema(&pool).await;
        let binding = binding(&pool).await;
        let server = two_folders(ServerCaps::default()).folder("other", "Other", FolderRole::Other);
        let repository = Arc::new(PgRepository::new(pool.clone()));
        let engine = engine(repository.clone(), &server);
        engine.sync_now(binding, SyncScope::All).await.unwrap();
        let id = live_locations(&pool, binding.link_id).await[0].2.clone();
        engine
            .apply(
                binding,
                OperationClass::Interactive,
                &MessageId::from(id.as_str()),
                move_to("archive"),
            )
            .await
            .unwrap();
        server.with(|s| {
            s.append("Other", FakeMessage::numbered(1));
        });
        engine
            .sync_at(
                binding,
                SyncScope::Folders {
                    ids: vec!["inbox".into(), "other".into()],
                },
                Utc::now(),
            )
            .await
            .unwrap();
        let other = live_locations(&pool, binding.link_id)
            .await
            .into_iter()
            .find(|(folder, _, _)| folder == "other")
            .unwrap();
        assert_ne!(other.2, id, "the identical delivery takes its own id");
        engine.sync_now(binding, SyncScope::All).await.unwrap();
        let archive = live_locations(&pool, binding.link_id)
            .await
            .into_iter()
            .find(|(folder, _, _)| folder == "archive")
            .unwrap();
        assert_eq!(archive.2, id, "the destination keeps the moved id");
    }

    #[sqlx::test(migrations = false)]
    async fn a_reservation_that_is_the_last_reference_takes_its_message_on_expiry(pool: PgPool) {
        schema(&pool).await;
        let binding = binding(&pool).await;
        let server = two_folders(ServerCaps::default());
        let repository = Arc::new(PgRepository::new(pool.clone()));
        let engine = engine(repository.clone(), &server);
        engine.sync_now(binding, SyncScope::All).await.unwrap();
        let id = live_locations(&pool, binding.link_id).await[0].2.clone();
        engine
            .apply(
                binding,
                OperationClass::Interactive,
                &MessageId::from(id.as_str()),
                move_to("archive"),
            )
            .await
            .unwrap();
        // The moved copy never appears: the destination expunged it at once.
        server.with(|s| {
            let uid = *s.folders["Archive"].messages.keys().last().unwrap();
            s.expunge("Archive", uid);
        });
        engine.sync_now(binding, SyncScope::All).await.unwrap();
        let mut account = repository
            .acquire_scoped(binding, StateSelection::Sync)
            .await
            .unwrap();
        let later = Utc::now() + chrono::Duration::hours(1);
        // The source location expires; the reservation still holds the message.
        repository
            .maintain(
                &mut account,
                later,
                later,
                later - chrono::Duration::days(2),
                1000,
            )
            .await
            .unwrap();
        let messages = |pool: PgPool, id: String| async move {
            sqlx::query_scalar!(
                "SELECT count(*) FROM imap_state_entries WHERE link_id = $1 AND kind = 'message' AND key = $2",
                binding.link_id,
                id
            )
            .fetch_one(&pool)
            .await
            .unwrap()
        };
        assert_eq!(messages(pool.clone(), id.clone()).await, Some(1));
        let expired = later + chrono::Duration::days(2);
        let round = repository
            .maintain(
                &mut account,
                expired,
                expired,
                expired - chrono::Duration::days(1),
                1000,
            )
            .await
            .unwrap();
        assert_eq!((round.expired_reservations, round.deleted_messages), (1, 1));
        repository.release(&account).await.unwrap();
        assert_eq!(messages(pool.clone(), id).await, Some(0));
    }

    pub(super) fn label_feed(id: &str, label: &str) -> CatalogFolder {
        CatalogFolder {
            folder: Folder {
                sync_enabled: true,
                id: id.into(),
                parent_id: None,
                name: label.into(),
                role: FolderRole::Other,
                has_children: false,
                total_items: None,
            },
            path: "[Gmail]/All Mail".into(),
            detected_role: Some(FolderRole::Other),
            virtual_label: Some(label.into()),
            physical: false,
        }
    }

    #[sqlx::test(migrations = false)]
    async fn gmail_feeds_journal_retained_edits_and_reconcile_a_reenabled_feed(pool: PgPool) {
        schema(&pool).await;
        let binding = binding(&pool).await;
        let server = gmail_server();
        server.with(|s| {
            let mut second = FakeMessage::numbered(2);
            second.labels = Some(vec!["\\Inbox".into()]);
            second.native.message_id = Some("g:a2".into());
            s.append("[Gmail]/All Mail", second);
        });
        let repository = Arc::new(PgRepository::new(pool.clone()));
        let engine = engine(repository.clone(), &server);
        engine.sync_now(binding, SyncScope::All).await.unwrap();
        let mut inbox = listing(&engine, binding, "inbox").await;
        inbox.sort();
        assert_eq!(inbox, ["g:a1", "g:a2"]);
        let cursor = changes(&engine, binding, "inbox", None).await.position;
        // A read change on All Mail is journaled in the Inbox feed that keeps it.
        server.with(|s| s.set_flags("[Gmail]/All Mail", 1, &["\\Seen"]));
        engine.sync_now(binding, SyncScope::All).await.unwrap();
        let delta = changes(&engine, binding, "inbox", Some(cursor)).await;
        assert_eq!(delta.changed, ["g:a1"]);
        // Disable the feed, expunge a member while it is off, then re-enable it.
        server.with(|s| {
            s.folders
                .get_mut("feed:inbox")
                .unwrap()
                .catalog
                .folder
                .sync_enabled = false;
        });
        engine.sync_now(binding, SyncScope::All).await.unwrap();
        server.with(|s| {
            s.expunge("[Gmail]/All Mail", 2);
        });
        // All Mail's departure runs while the feed is off, so it leaves the feed row.
        engine.sync_now(binding, SyncScope::All).await.unwrap();
        server.with(|s| {
            s.folders
                .get_mut("feed:inbox")
                .unwrap()
                .catalog
                .folder
                .sync_enabled = true;
        });
        engine.sync_now(binding, SyncScope::All).await.unwrap();
        assert_eq!(listing(&engine, binding, "inbox").await, ["g:a1"]);
        let rows = sqlx::query_scalar!(
            r#"SELECT message_id AS "message_id!" FROM imap_message_locations
            WHERE link_id = $1 AND folder_id = 'inbox' AND vanished_at IS NULL"#,
            binding.link_id
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        assert_eq!(rows, ["g:a1"], "the stale membership was removed");
    }

    #[sqlx::test(migrations = false)]
    async fn a_remapped_feed_drops_rows_its_new_label_does_not_keep(pool: PgPool) {
        schema(&pool).await;
        let binding = binding(&pool).await;
        let server = gmail_server().add(label_feed("work", "Work"));
        server.with(|s| s.set_labels("[Gmail]/All Mail", 1, &["\\Inbox", "Work"]));
        let repository = Arc::new(PgRepository::new(pool.clone()));
        let engine = engine(repository.clone(), &server);
        engine.sync_now(binding, SyncScope::All).await.unwrap();
        assert_eq!(listing(&engine, binding, "work").await, ["g:a1"]);
        let cursor = changes(&engine, binding, "work", None).await.position;
        server.with(|s| {
            s.folders
                .get_mut("feed:work")
                .unwrap()
                .catalog
                .virtual_label = Some("Later".into());
        });
        engine.sync_now(binding, SyncScope::All).await.unwrap();
        assert!(listing(&engine, binding, "work").await.is_empty());
        // A remap restarts the projection's journal: the old cursor is outdated and
        // the client lists the feed again.
        let outdated = engine
            .changes(
                binding,
                OperationClass::Interactive,
                &FolderId::from("work"),
                Some(&cursor),
            )
            .await;
        assert!(
            matches!(outdated, Err(Error::CursorOutdated)),
            "{outdated:?}"
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_feed_backfill_survives_a_reload_between_batches(pool: PgPool) {
        schema(&pool).await;
        let binding = binding(&pool).await;
        let server = gmail_server();
        server.with(|s| {
            s.set_labels("[Gmail]/All Mail", 1, &["Work"]);
            for n in 2..=6 {
                let mut message = FakeMessage::numbered(n);
                message.labels = Some(vec!["Work".into()]);
                message.native.message_id = Some(format!("g:a{n}"));
                s.append("[Gmail]/All Mail", message);
            }
        });
        let repository = Arc::new(PgRepository::new(pool.clone()));
        let engine = limited(
            repository.clone(),
            &server,
            SyncLimits {
                folder_window_budget: 64,
                exact_attempt_budget: 256,
                backfill_batch: 2,
                backfill_batches_per_pass: 1,
                pass_work_budget: imap_engine_core::service::folder_sync::PASS_WORK_BUDGET,
            },
        );
        settle(&engine, binding).await;
        server.add(label_feed("work", "Work"));
        assert!(!pass(&engine, binding).await, "one backfill batch per pass");
        let after = sqlx::query_scalar!(
            "SELECT backfill_after FROM imap_folder_state WHERE link_id = $1 AND folder_id = 'work'",
            binding.link_id
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(after, Some(2), "the cursor is stored with its batch");
        // Between batches a member is expunged; the next load continues from the cursor.
        server.with(|s| {
            s.expunge("[Gmail]/All Mail", 4);
        });
        settle(&engine, binding).await;
        let mut work = listing(&engine, binding, "work").await;
        work.sort();
        assert_eq!(work, ["g:a1", "g:a2", "g:a3", "g:a5", "g:a6"]);
    }

    #[sqlx::test(migrations = false)]
    async fn sixty_five_uids_sharing_an_emailid_are_read_by_full_key(pool: PgPool) {
        schema(&pool).await;
        let binding = binding(&pool).await;
        let server = FakeServer::new(ServerCaps {
            objectid: true,
            ..ServerCaps::default()
        })
        .folder("inbox", "INBOX", FolderRole::Inbox);
        server.with(|s| {
            for n in 1..=65 {
                let mut copy = FakeMessage::numbered(n);
                copy.native.message_id = Some("o:shared".into());
                s.append("INBOX", copy);
            }
        });
        let repository = Arc::new(PgRepository::new(pool.clone()));
        let engine = engine(repository.clone(), &server);
        engine.sync_now(binding, SyncScope::All).await.unwrap();
        let cursor = changes(&engine, binding, "inbox", None).await.position;
        // A flag change on the 65th UID: past any per-message fanout cap.
        server.with(|s| s.set_flags("INBOX", 65, &["\\Flagged"]));
        engine
            .sync_at(
                binding,
                SyncScope::All,
                Utc::now() + chrono::Duration::hours(1),
            )
            .await
            .unwrap();
        let flags = sqlx::query_scalar!(
            "SELECT flags FROM imap_message_locations WHERE link_id = $1 AND uid = 65",
            binding.link_id
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(flags, ["\\Flagged"]);
        // Expunging the first 64 in one window keeps the message in the folder.
        server.with(|s| {
            for uid in 1..=64 {
                s.expunge("INBOX", uid);
            }
        });
        engine.sync_now(binding, SyncScope::All).await.unwrap();
        let delta = changes(&engine, binding, "inbox", Some(cursor)).await;
        assert!(delta.removed.is_empty(), "{delta:?}");
        assert_eq!(listing(&engine, binding, "inbox").await, ["o:shared"]);
    }

    #[sqlx::test(migrations = false)]
    async fn retiring_only_unreadable_rows_commits_and_continues(pool: PgPool) {
        schema(&pool).await;
        let binding = binding(&pool).await;
        let server = inbox_with(3);
        server.with(|s| {
            for uid in 1..=3 {
                s.oversized.insert(("INBOX".into(), uid));
            }
        });
        let repository = Arc::new(PgRepository::new(pool.clone()));
        let engine = engine(repository.clone(), &server);
        engine.sync_now(binding, SyncScope::All).await.unwrap();
        let mut account = repository
            .acquire_scoped(binding, StateSelection::Sync)
            .await
            .unwrap();
        let mut folder = account.state.folders["inbox"].clone();
        folder.uid_validity = UidValidity::new(2);
        repository
            .reset_folder(&mut account, &folder)
            .await
            .unwrap();
        let now = Utc::now();
        let first = repository
            .maintain(&mut account, now, now, now - chrono::Duration::days(2), 2)
            .await
            .unwrap();
        assert_eq!((first.retired, first.retired_unreadable), (0, 2));
        assert!(
            first.more(2),
            "an unreadable-only batch asks for another round"
        );
        let second = repository
            .maintain(&mut account, now, now, now - chrono::Duration::days(2), 2)
            .await
            .unwrap();
        assert_eq!(second.retired_unreadable, 1);
        assert!(!second.more(2));
        repository.release(&account).await.unwrap();
        let left = sqlx::query_scalar!(
            "SELECT count(*) FROM imap_message_locations WHERE link_id = $1",
            binding.link_id
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(left, Some(0));
    }

    #[sqlx::test(migrations = false)]
    async fn due_cleanup_runs_when_the_provider_cannot_be_listed(pool: PgPool) {
        schema(&pool).await;
        let binding = binding(&pool).await;
        let server = inbox_with(1);
        let repository = Arc::new(PgRepository::new(pool.clone()));
        let engine = engine(repository.clone(), &server);
        engine.sync_now(binding, SyncScope::All).await.unwrap();
        sqlx::query!(
            "UPDATE imap_message_locations SET vanished_at = now() - interval '1 hour' WHERE link_id = $1",
            binding.link_id
        )
        .execute(&pool)
        .await
        .unwrap();
        server.with(|s| s.failures.push("LIST".into()));
        assert!(engine.sync_now(binding, SyncScope::All).await.is_err());
        let left = sqlx::query_scalar!(
            "SELECT count(*) FROM imap_message_locations WHERE link_id = $1",
            binding.link_id
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(left, Some(0), "expired before LIST failed");
    }

    #[sqlx::test(migrations = false)]
    async fn expiry_keeps_an_app_sent_fallback_and_a_message_with_a_younger_sibling(pool: PgPool) {
        schema(&pool).await;
        let binding = binding(&pool).await;
        let repository = Arc::new(PgRepository::new(pool.clone()));
        let raw = base64::Engine::encode(
            &base64::engine::general_purpose::STANDARD,
            b"From: owner@example.net\r\nMessage-ID: <sent@example.net>\r\n\r\nFull body",
        );
        let mut account = repository.acquire(binding).await.unwrap();
        let message = |id: &str, complete: bool| Message {
            id: id.into(),
            thread_id: "t:one".into(),
            folder_id: "sent".into(),
            flags: Vec::new(),
            tags: Vec::new(),
            version: "v1".into(),
            mime_base64: raw.clone(),
            source_complete: complete,
            classification: None,
            received_at: Utc::now(),
            size: 64,
            is_sent: complete,
            draft_correlation: complete.then(Uuid::now_v7),
        };
        account
            .state
            .messages
            .insert("m:sent".into(), message("m:sent", true));
        account
            .state
            .messages
            .insert("m:plain".into(), message("m:plain", false));
        account.state.folders.insert(
            "sent".into(),
            FolderState::new(
                Folder {
                    sync_enabled: true,
                    id: "sent".into(),
                    parent_id: None,
                    name: "Sent".into(),
                    role: FolderRole::Sent,
                    has_children: false,
                    total_items: None,
                },
                "Sent".into(),
            ),
        );
        repository.save(&mut account).await.unwrap();
        repository.release(&account).await.unwrap();
        // The fallback's only remote locator, two expired locators of the plain
        // message and its younger sibling.
        for (uid, id, age) in [
            (1_i64, "m:sent", 60),
            (2, "m:plain", 60),
            (3, "m:plain", 60),
            (4, "m:plain", 1),
        ] {
            sqlx::query!(
                "INSERT INTO imap_message_locations (link_id, folder_id, uid_validity, uid, message_id, fingerprint, vanished_at)
                VALUES ($1, 'sent', 1, $2, $3, $4, now() - make_interval(mins => $5))",
                binding.link_id,
                uid,
                id,
                MessageFingerprint::new(id.as_bytes(), Utc::now(), 1).as_bytes().to_vec(),
                age,
            )
            .execute(&pool)
            .await
            .unwrap();
        }
        let mut account = repository
            .acquire_scoped(binding, StateSelection::Sync)
            .await
            .unwrap();
        let now = Utc::now();
        let round = repository
            .maintain(
                &mut account,
                now,
                now - chrono::Duration::minutes(10),
                now - chrono::Duration::days(2),
                1000,
            )
            .await
            .unwrap();
        repository.release(&account).await.unwrap();
        assert_eq!((round.expired, round.deleted_messages), (3, 0));
        let read = repository
            .read_scoped(binding, StateSelection::Message("m:sent".into()))
            .await
            .unwrap();
        assert_eq!(
            read.state.messages["m:sent"].mime_base64, raw,
            "the full local source stays"
        );
        let read = repository
            .read_scoped(binding, StateSelection::Message("m:plain".into()))
            .await
            .unwrap();
        assert!(read.state.messages.contains_key("m:plain"));
        let left = sqlx::query_scalar!(
            "SELECT uid FROM imap_message_locations WHERE link_id = $1",
            binding.link_id
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        assert_eq!(left, [4]);
    }

    #[sqlx::test(migrations = false)]
    async fn changes_pages_only_the_current_incarnation_while_old_rows_await_retirement(
        pool: PgPool,
    ) {
        schema(&pool).await;
        let binding = binding(&pool).await;
        let server = inbox_with(2_500);
        let repository = Arc::new(PgRepository::new(pool.clone()));
        let engine = limited(repository.clone(), &server, TWO_WINDOWS);
        settle(&engine, binding).await;
        // Recreated with the newest messages first, so the rows awaiting retirement
        // hold the smallest message ids and sort ahead of the current ones.
        server.with(|s| {
            let folder = s.folders.get_mut("INBOX").unwrap();
            folder.uid_validity += 1;
            let messages = std::mem::take(&mut folder.messages);
            folder.uid_next = 1;
            for (_, message) in messages.into_iter().rev() {
                folder.messages.insert(folder.uid_next, message);
                folder.uid_next += 1;
            }
        });
        // The rebuild indexes its first window, then fails on the second window's
        // headers: the new incarnation has 1,000 readable rows (their old rows were
        // consumed as identity evidence) and the other old rows are still live,
        // waiting for retirement.
        server.with(|s| s.failures.push("UID FETCH 1001,".into()));
        server.transcript();
        let result = engine.sync_now(binding, SyncScope::All).await;
        assert!(result.is_err(), "{result:?} {:?}", server.transcript());
        let old_live = sqlx::query_scalar!(
            "SELECT count(*) FROM imap_message_locations WHERE link_id = $1 AND uid_validity = 1 AND vanished_at IS NULL",
            binding.link_id
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(old_live, Some(1_500));
        // Old rows share the message ids and sort first: a listing that let them into
        // DISTINCT and LIMIT would lose the current members.
        assert_eq!(listing(&engine, binding, "inbox").await.len(), 1_000);
    }
}

/// Audit 3: the real driver over PostgreSQL across round boundaries and reloads.
mod audit3 {
    use super::audit2::*;
    use super::*;
    use imap_engine_core::service::folder_sync::SyncLimits;
    use imap_engine_core::service::test::folder_sync::gmail_server;

    #[sqlx::test(migrations = false)]
    async fn a_changedsince_read_error_resumes_as_bounded_windows_after_a_reload(pool: PgPool) {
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
        let repository = Arc::new(PgRepository::new(pool.clone()));
        let engine = engine(repository.clone(), &server);
        engine.sync_now(binding, SyncScope::All).await.unwrap();
        server.with(|s| {
            for uid in 1..=1_200 {
                s.set_flags("INBOX", uid, &["\\Seen"]);
            }
            s.fail_stream_read = true;
        });
        assert!(engine.sync_now(binding, SyncScope::All).await.is_err());
        let stored = sqlx::query!(
            "SELECT scan_kind, scan_after FROM imap_folder_state WHERE link_id = $1 AND folder_id = 'inbox'",
            binding.link_id
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(stored.scan_kind.as_deref(), Some("changed_since"));
        server.transcript();
        engine.sync_now(binding, SyncScope::All).await.unwrap();
        let transcript = server.transcript();
        let sweeps = transcript
            .iter()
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
    async fn a_repair_cursor_survives_a_round_boundary_and_a_reload(pool: PgPool) {
        schema(&pool).await;
        let binding = binding(&pool).await;
        let server = FakeServer::new(ServerCaps {
            condstore: true,
            ..ServerCaps::default()
        })
        .folder("inbox", "INBOX", FolderRole::Inbox);
        let repository = Arc::new(PgRepository::new(pool.clone()));
        let engine = limited(repository.clone(), &server, TWO_WINDOWS);
        settle(&engine, binding).await;
        server.with(|s| {
            for n in 1..=2_001 {
                s.append("INBOX", FakeMessage::numbered(n));
                s.omitted_headers.insert(("INBOX".into(), n));
            }
        });
        let later = |minutes: i64| Utc::now() + chrono::Duration::minutes(minutes);
        let mut minutes = 1;
        // Bounded, so a repair that restarts every round fails instead of hanging.
        while engine
            .sync_outcome_at(binding, SyncScope::All, later(minutes))
            .await
            .unwrap()
            != imap_engine_core::service::folder_sync::PassOutcome::Complete
        {
            minutes += 1;
            assert!(minutes < 200, "the sync never completed");
        }
        server.with(|s| {
            s.omitted_headers.remove(&("INBOX".into(), 2_001));
        });
        minutes += 6;
        // The first round repairs two pages and stores its cursor; the reloaded second
        // round continues above it.
        engine
            .sync_outcome_at(binding, SyncScope::All, later(minutes))
            .await
            .unwrap();
        let cursor = sqlx::query_scalar!(
            "SELECT repair_after FROM imap_folder_state WHERE link_id = $1 AND folder_id = 'inbox'",
            binding.link_id
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(cursor, Some(2_000));
        engine
            .sync_outcome_at(binding, SyncScope::All, later(minutes + 1))
            .await
            .unwrap();
        let readable = sqlx::query_scalar!(
            "SELECT count(*) FROM imap_message_locations WHERE link_id = $1 AND uid = 2001 AND message_id IS NOT NULL",
            binding.link_id
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(readable, Some(1));
    }

    #[sqlx::test(migrations = false)]
    async fn a_folder_renamed_by_recreation_keeps_message_ids_while_retirement_is_queued(
        pool: PgPool,
    ) {
        schema(&pool).await;
        let binding = binding(&pool).await;
        let server = FakeServer::new(ServerCaps::default())
            .folder("inbox", "INBOX", FolderRole::Inbox)
            .folder("old", "Old", FolderRole::Other);
        server.with(|s| {
            for n in 1..=3 {
                s.append("Old", FakeMessage::numbered(n));
            }
        });
        let repository = Arc::new(PgRepository::new(pool.clone()));
        let engine = engine(repository.clone(), &server);
        engine.sync_now(binding, SyncScope::All).await.unwrap();
        let before = live_locations(&pool, binding.link_id)
            .await
            .into_iter()
            .map(|(_, _, id)| id)
            .collect::<std::collections::BTreeSet<_>>();
        // The server renames Old to New: the old folder leaves the catalog and the same
        // messages appear under a new folder id in the same pass.
        server.with(|s| s.delete_folder("Old"));
        let server = server.folder("new", "New", FolderRole::Other);
        server.with(|s| {
            for n in 1..=3 {
                s.append("New", FakeMessage::numbered(n));
            }
        });
        engine.sync_now(binding, SyncScope::All).await.unwrap();
        let after = live_locations(&pool, binding.link_id)
            .await
            .into_iter()
            .filter(|(folder, _, _)| folder == "new")
            .map(|(_, _, id)| id)
            .collect::<std::collections::BTreeSet<_>>();
        assert_eq!(
            after, before,
            "the queued old incarnation is not live, so its ids move"
        );
    }

    #[sqlx::test(migrations = false)]
    async fn retirement_advances_a_durable_uid_cursor(pool: PgPool) {
        schema(&pool).await;
        let binding = binding(&pool).await;
        let server = inbox_with(2_500);
        let repository = Arc::new(PgRepository::new(pool.clone()));
        let engine = engine(repository.clone(), &server);
        engine.sync_now(binding, SyncScope::All).await.unwrap();
        let mut account = repository
            .acquire_scoped(binding, StateSelection::Sync)
            .await
            .unwrap();
        let mut folder = account.state.folders["inbox"].clone();
        folder.uid_validity = UidValidity::new(2);
        repository
            .reset_folder(&mut account, &folder)
            .await
            .unwrap();
        let now = Utc::now();
        let mut cursors = Vec::new();
        loop {
            let round = repository
                .maintain(
                    &mut account,
                    now,
                    now - chrono::Duration::minutes(10),
                    now - chrono::Duration::days(2),
                    1_000,
                )
                .await
                .unwrap();
            let cursor = sqlx::query_scalar!(
                "SELECT after_uid FROM imap_location_retirements WHERE link_id = $1",
                binding.link_id
            )
            .fetch_optional(&pool)
            .await
            .unwrap();
            cursors.push(cursor);
            if !round.more(1_000) {
                break;
            }
        }
        repository.release(&account).await.unwrap();
        assert_eq!(cursors, [Some(1_000), Some(2_000), None]);
    }

    #[sqlx::test(migrations = false)]
    async fn a_reenabled_feed_journals_edits_made_while_it_was_off_across_reloads(pool: PgPool) {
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
        let engine = limited(
            repository.clone(),
            &server,
            SyncLimits {
                folder_window_budget: 64,
                exact_attempt_budget: 256,
                backfill_batch: 2,
                backfill_batches_per_pass: 1,
                pass_work_budget: imap_engine_core::service::folder_sync::PASS_WORK_BUDGET,
            },
        );
        settle(&engine, binding).await;
        let cursor = changes(&engine, binding, "inbox", None).await.position;
        server.with(|s| {
            s.folders
                .get_mut("feed:inbox")
                .unwrap()
                .catalog
                .folder
                .sync_enabled = false;
        });
        settle(&engine, binding).await;
        // Read while the feed is off: only All Mail sees it.
        server.with(|s| s.set_flags("[Gmail]/All Mail", 4, &["\\Seen"]));
        settle(&engine, binding).await;
        server.with(|s| {
            s.folders
                .get_mut("feed:inbox")
                .unwrap()
                .catalog
                .folder
                .sync_enabled = true;
        });
        // One backfill batch per pass; every pass reloads the account.
        assert!(!pass(&engine, binding).await);
        settle(&engine, binding).await;
        let delta = changes(&engine, binding, "inbox", Some(cursor)).await;
        assert!(
            delta.changed.contains(&MessageId::from("g:a4")),
            "{delta:?}"
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_disabled_feed_keeps_its_backfill_cursor(pool: PgPool) {
        schema(&pool).await;
        let binding = binding(&pool).await;
        let server = gmail_server();
        server.with(|s| {
            for n in 2..=6 {
                let mut message = FakeMessage::numbered(n);
                message.labels = Some(vec!["Work".into()]);
                message.native.message_id = Some(format!("g:a{n}"));
                s.append("[Gmail]/All Mail", message);
            }
        });
        let repository = Arc::new(PgRepository::new(pool.clone()));
        let engine = limited(
            repository.clone(),
            &server,
            SyncLimits {
                folder_window_budget: 64,
                exact_attempt_budget: 256,
                backfill_batch: 2,
                backfill_batches_per_pass: 1,
                pass_work_budget: imap_engine_core::service::folder_sync::PASS_WORK_BUDGET,
            },
        );
        settle(&engine, binding).await;
        server.add(label_feed("work", "Work"));
        assert!(!pass(&engine, binding).await);
        server.with(|s| {
            s.folders
                .get_mut("feed:work")
                .unwrap()
                .catalog
                .folder
                .sync_enabled = false;
        });
        pass(&engine, binding).await;
        pass(&engine, binding).await;
        let after = sqlx::query_scalar!(
            "SELECT backfill_after FROM imap_folder_state WHERE link_id = $1 AND folder_id = 'work'",
            binding.link_id
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(after, Some(2), "suspended while disabled");
    }

    #[sqlx::test(migrations = false)]
    async fn a_remapped_feed_lists_only_rebuilt_rows_between_batches(pool: PgPool) {
        schema(&pool).await;
        let binding = binding(&pool).await;
        let server = gmail_server().add(label_feed("work", "Work"));
        server.with(|s| {
            s.set_labels("[Gmail]/All Mail", 1, &["Work"]);
            for n in 2..=6 {
                let mut message = FakeMessage::numbered(n);
                message.labels = Some(vec!["Work".into()]);
                message.native.message_id = Some(format!("g:a{n}"));
                s.append("[Gmail]/All Mail", message);
            }
        });
        let repository = Arc::new(PgRepository::new(pool.clone()));
        let engine = limited(
            repository.clone(),
            &server,
            SyncLimits {
                folder_window_budget: 64,
                exact_attempt_budget: 256,
                backfill_batch: 2,
                backfill_batches_per_pass: 1,
                pass_work_budget: imap_engine_core::service::folder_sync::PASS_WORK_BUDGET,
            },
        );
        settle(&engine, binding).await;
        assert_eq!(listing(&engine, binding, "work").await.len(), 6);
        // Remap to a label only the first two messages carry.
        server.with(|s| {
            s.set_labels("[Gmail]/All Mail", 1, &["Work", "Later"]);
            s.set_labels("[Gmail]/All Mail", 2, &["Work", "Later"]);
            s.folders
                .get_mut("feed:work")
                .unwrap()
                .catalog
                .virtual_label = Some("Later".into());
        });
        assert!(!pass(&engine, binding).await, "the rebuild is still owed");
        // Mid-rebuild, after a reload: only rows of the new projection are listed.
        let listed = listing(&engine, binding, "work").await;
        assert!(
            listed.iter().all(|id| id == "g:a1" || id == "g:a2"),
            "{listed:?}"
        );
        settle(&engine, binding).await;
        let mut listed = listing(&engine, binding, "work").await;
        listed.sort();
        assert_eq!(listed, ["g:a1", "g:a2"]);
    }

    #[sqlx::test(migrations = false)]
    async fn a_surviving_copy_in_another_folder_becomes_canonical_past_sixty_four_rows(
        pool: PgPool,
    ) {
        schema(&pool).await;
        let binding = binding(&pool).await;
        let server = FakeServer::new(ServerCaps {
            objectid: true,
            ..ServerCaps::default()
        })
        .folder("alpha", "Alpha", FolderRole::Other)
        .folder("zulu", "Zulu", FolderRole::Other);
        server.with(|s| {
            let mut survivor = FakeMessage::numbered(100);
            survivor.native.message_id = Some("o:shared".into());
            s.append("Zulu", survivor);
        });
        let repository = Arc::new(PgRepository::new(pool.clone()));
        let engine = engine(repository.clone(), &server);
        engine.sync_now(binding, SyncScope::All).await.unwrap();
        // The later copies make Alpha canonical, and their 64 rows sort ahead of
        // the survivor's.
        server.with(|s| {
            for n in 1..=64 {
                let mut copy = FakeMessage::numbered(n);
                copy.native.message_id = Some("o:shared".into());
                s.append("Alpha", copy);
            }
        });
        engine.sync_now(binding, SyncScope::All).await.unwrap();
        let read = repository
            .read_scoped(binding, StateSelection::Message("o:shared".into()))
            .await
            .unwrap();
        assert_eq!(
            read.state.messages["o:shared"].folder_id,
            FolderId::from("alpha")
        );
        server.with(|s| {
            for uid in 1..=64 {
                s.expunge("Alpha", uid);
            }
        });
        engine.sync_now(binding, SyncScope::All).await.unwrap();
        let read = repository
            .read_scoped(binding, StateSelection::Message("o:shared".into()))
            .await
            .unwrap();
        assert_eq!(
            read.state.messages["o:shared"].folder_id,
            FolderId::from("zulu")
        );
        assert!(
            read.state
                .locations
                .iter()
                .any(|l| l.folder_id == FolderId::from("zulu") && l.uid == Uid::new(1))
        );
    }

    #[sqlx::test(migrations = false)]
    async fn destination_reservations_are_found_past_sixty_four_others(pool: PgPool) {
        schema(&pool).await;
        let binding = binding(&pool).await;
        let server = two_folders(ServerCaps::default()).folder("other", "Other", FolderRole::Other);
        let repository = Arc::new(PgRepository::new(pool.clone()));
        let engine = engine(repository.clone(), &server);
        engine.sync_now(binding, SyncScope::All).await.unwrap();
        let id = live_locations(&pool, binding.link_id).await[0].2.clone();
        engine
            .apply(
                binding,
                OperationClass::Interactive,
                &MessageId::from(id.as_str()),
                move_to("archive"),
            )
            .await
            .unwrap();
        let fingerprint = sqlx::query_scalar!(
            "SELECT fingerprint FROM imap_move_reservations WHERE link_id = $1",
            binding.link_id
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        // 70 newer reservations of the same digest for other folders and messages.
        for n in 0..70 {
            sqlx::query!(
                "INSERT INTO imap_move_reservations (link_id, folder_id, message_id, fingerprint, reserved_at)
                VALUES ($1, $2, $3, $4, now() + make_interval(secs => $5))",
                binding.link_id,
                format!("crowd{n}"),
                format!("m:crowd{n}"),
                fingerprint,
                f64::from(n),
            )
            .execute(&pool)
            .await
            .unwrap();
        }
        // An identical delivery to a third folder takes neither the moved id nor a
        // crowd reservation; the destination still resolves the moved id.
        server.with(|s| {
            s.append("Other", FakeMessage::numbered(1));
        });
        // The source UID departs first and its pending evidence expires, so the
        // destination's reservation is the only evidence left for the moved id.
        engine
            .sync_outcome_at(
                binding,
                SyncScope::Folders {
                    ids: vec!["inbox".into()],
                },
                Utc::now(),
            )
            .await
            .unwrap();
        engine
            .sync_outcome_at(
                binding,
                SyncScope::All,
                Utc::now() + chrono::Duration::minutes(30),
            )
            .await
            .unwrap();
        let live = live_locations(&pool, binding.link_id).await;
        let other = live
            .iter()
            .find(|(folder, _, _)| folder == "other")
            .unwrap();
        assert!(
            other.2 != id && !other.2.starts_with("m:crowd"),
            "{other:?}"
        );
        let archive = live
            .iter()
            .find(|(folder, _, _)| folder == "archive")
            .unwrap();
        assert_eq!(archive.2, id);
    }

    #[sqlx::test(migrations = false)]
    async fn an_app_written_location_in_a_never_synced_folder_is_not_retired(pool: PgPool) {
        schema(&pool).await;
        let binding = binding(&pool).await;
        let repository = Arc::new(PgRepository::new(pool.clone()));
        let mut account = repository.acquire(binding).await.unwrap();
        account.state.messages.insert(
            "m:copied".into(),
            Message {
                id: "m:copied".into(),
                thread_id: "t:copied".into(),
                folder_id: "excluded".into(),
                flags: Vec::new(),
                tags: Vec::new(),
                version: "v1".into(),
                mime_base64: String::new(),
                source_complete: false,
                classification: None,
                received_at: Utc::now(),
                size: 64,
                is_sent: false,
                draft_correlation: None,
            },
        );
        // A COPYUID destination in a folder the engine never scans: no typed state.
        account.state.locations.push(Location::new(
            "excluded".into(),
            UidValidity::new(9).unwrap(),
            Uid::new(42).unwrap(),
            "m:copied".into(),
            MessageFingerprint::new(b"copied", Utc::now(), 1),
        ));
        repository.save(&mut account).await.unwrap();
        let now = Utc::now() + chrono::Duration::days(3);
        let round = repository
            .maintain(&mut account, now, now, now, 1_000)
            .await
            .unwrap();
        repository.release(&account).await.unwrap();
        assert_eq!((round.retired, round.expired), (0, 0));
        let read = repository
            .read_scoped(binding, StateSelection::Message("m:copied".into()))
            .await
            .unwrap();
        assert!(
            read.state
                .locations
                .iter()
                .any(|l| l.folder_id == FolderId::from("excluded") && l.uid == Uid::new(42))
        );
    }
}

mod audit4;
